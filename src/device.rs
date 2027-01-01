use std::io::{Read, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use nusb::transfer::{Bulk, In, Out};
use nusb::MaybeFuture;

use crate::protocol::commands::{build_setting, SettingWrite};
use crate::protocol::frame::{take_frames, Dialect};
use crate::protocol::state::MicState;

pub const DJI_VID: u16 = 0x2CA3;
pub const MINI_RX_PID: u16 = 0x4011;
const CONTROL_INTERFACE: u8 = 6;
const EP_OUT: u8 = 0x06;
const EP_IN: u8 = 0x86;

#[derive(Debug, Clone)]
pub enum DeviceEvent {
    Status(LinkStatus),
    State(MicState),
    Log(String),
}

#[derive(Debug, Clone)]
pub enum DeviceCommand {
    Set(SettingWrite),
    Reconnect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkStatus {
    Searching,
    NeedsDriver { detail: String },
    Connected { product: String },
    Error(String),
}

pub struct DeviceHandle {
    pub events: Receiver<DeviceEvent>,
    pub commands: Sender<DeviceCommand>,
}

pub fn spawn_worker() -> DeviceHandle {
    let (event_tx, event_rx) = mpsc::channel();
    let (cmd_tx, cmd_rx) = mpsc::channel();
    thread::Builder::new()
        .name("dji-usb".into())
        .spawn(move || worker_loop(event_tx, cmd_rx))
        .expect("usb worker thread");
    DeviceHandle {
        events: event_rx,
        commands: cmd_tx,
    }
}

fn worker_loop(events: Sender<DeviceEvent>, commands: Receiver<DeviceCommand>) {
    let mut seq: u16 = 1;
    let mut last_status: Option<LinkStatus> = None;
    let mut emit = |status: LinkStatus| {
        if last_status.as_ref() != Some(&status) {
            last_status = Some(status.clone());
            let _ = events.send(DeviceEvent::Status(status));
        }
    };
    emit(LinkStatus::Searching);
    loop {
        match open_receiver() {
            Ok(mut session) => {
                let product = session.product.clone();
                emit(LinkStatus::Connected {
                    product: product.clone(),
                });
                let _ = events.send(DeviceEvent::Log(format!("Opened {product}")));
                if let Err(err) = run_session(&mut session, &events, &commands, &mut seq) {
                    let _ = events.send(DeviceEvent::Log(err.clone()));
                    emit(LinkStatus::Error(err));
                }
            }
            Err(OpenError::NotFound) => {
                emit(LinkStatus::Searching);
            }
            Err(OpenError::NeedsDriver(detail)) => {
                emit(LinkStatus::NeedsDriver { detail });
            }
            Err(OpenError::Other(err)) => {
                emit(LinkStatus::Error(err));
            }
        }

        let wait_until = Instant::now() + Duration::from_millis(800);
        while Instant::now() < wait_until {
            match commands.recv_timeout(Duration::from_millis(100)) {
                Ok(DeviceCommand::Reconnect) => break,
                Ok(DeviceCommand::Set(_)) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

struct Session {
    product: String,
    reader: nusb::io::EndpointRead<Bulk>,
    writer: nusb::io::EndpointWrite<Bulk>,
    buffer: Vec<u8>,
    state: MicState,
}

#[derive(Debug)]
enum OpenError {
    NotFound,
    NeedsDriver(String),
    Other(String),
}

fn open_receiver() -> Result<Session, OpenError> {
    let devices = nusb::list_devices()
        .wait()
        .map_err(|e| OpenError::Other(format!("USB list failed: {e}")))?;
    let matches: Vec<_> = devices
        .filter(|d| d.vendor_id() == DJI_VID && d.product_id() == MINI_RX_PID)
        .collect();
    if matches.is_empty() {
        if windows_receiver_present_without_driver() {
            return Err(OpenError::NeedsDriver(
                "Windows can see the DJI receiver (VID 2CA3 / PID 4011) but has not installed a working driver. Unplug and replug it with a data cable until it appears as a USB microphone. After that, bind WinUSB only to Interface 6.".into(),
            ));
        }
        return Err(OpenError::NotFound);
    }

    let mut last_err = None;
    for info in matches {
        let product = info
            .product_string()
            .unwrap_or("DJI Mic Mini RX")
            .to_string();
        match info.open().wait() {
            Ok(device) => {
                let interfaces: Vec<u8> = device
                    .configurations()
                    .flat_map(|config| config.interface_alt_settings())
                    .map(|alt| alt.interface_number())
                    .collect();
                let candidates = if interfaces.contains(&CONTROL_INTERFACE) {
                    vec![CONTROL_INTERFACE]
                } else if interfaces.len() == 1 {
                    interfaces
                } else {
                    vec![CONTROL_INTERFACE, 0]
                };
                for iface_num in candidates {
                    match device.claim_interface(iface_num).wait() {
                        Ok(interface) => {
                            let writer = match interface.endpoint::<Bulk, Out>(EP_OUT) {
                                Ok(ep) => ep.writer(64).with_num_transfers(2),
                                Err(err) => {
                                    last_err = Some(format!(
                                        "Interface {iface_num} has no bulk OUT 0x06: {err}"
                                    ));
                                    continue;
                                }
                            };
                            let reader = match interface.endpoint::<Bulk, In>(EP_IN) {
                                Ok(ep) => ep
                                    .reader(256)
                                    .with_num_transfers(4)
                                    .with_read_timeout(Duration::from_millis(150)),
                                Err(err) => {
                                    last_err = Some(format!(
                                        "Interface {iface_num} has no bulk IN 0x86: {err}"
                                    ));
                                    continue;
                                }
                            };
                            return Ok(Session {
                                product,
                                reader,
                                writer,
                                buffer: Vec::new(),
                                state: MicState::default(),
                            });
                        }
                        Err(err) => {
                            last_err = Some(format!("Could not claim interface {iface_num}: {err}"));
                        }
                    }
                }
            }
            Err(err) => {
                last_err = Some(format!("Could not open receiver: {err}"));
            }
        }
    }

    Err(OpenError::NeedsDriver(last_err.unwrap_or_else(|| {
        "The receiver is visible, but the control interface could not be opened. On Windows, bind WinUSB to Interface 6 only.".into()
    })))
}

fn run_session(
    session: &mut Session,
    events: &Sender<DeviceEvent>,
    commands: &Receiver<DeviceCommand>,
    seq: &mut u16,
) -> Result<(), String> {
    let mut scratch = [0u8; 256];
    loop {
        match commands.try_recv() {
            Ok(DeviceCommand::Set(write)) => {
                let dialect = session.state.dialect.unwrap_or(Dialect::V2);
                if !write.supported_on(dialect) {
                    let _ = events.send(DeviceEvent::Log(format!(
                        "{} is not available on firmware {:?}",
                        write.label(),
                        dialect
                    )));
                } else {
                    let frame = build_setting(dialect, *seq, write);
                    *seq = seq.wrapping_add(1);
                    session
                        .writer
                        .write_all(&frame)
                        .and_then(|_| session.writer.flush())
                        .map_err(|e| format!("Write failed: {e}"))?;
                    let _ = events.send(DeviceEvent::Log(format!("Sent {}", write.label())));
                }
            }
            Ok(DeviceCommand::Reconnect) => return Ok(()),
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
        }

        match session.reader.read(&mut scratch) {
            Ok(0) => {}
            Ok(n) => {
                session.buffer.extend_from_slice(&scratch[..n]);
                if session.buffer.len() > 4096 {
                    session.buffer.drain(..session.buffer.len() - 2048);
                }
                let frames = take_frames(&mut session.buffer);
                if !frames.is_empty() {
                    for frame in frames {
                        session.state.apply_frame(&frame);
                    }
                    let _ = events.send(DeviceEvent::State(session.state.clone()));
                }
            }
            Err(err)
                if err.kind() == std::io::ErrorKind::TimedOut
                    || err.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(err) => return Err(format!("Read failed: {err}")),
        }
    }
}

fn windows_receiver_present_without_driver() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let output = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -match 'VID_2CA3&PID_4011' } | Select-Object -ExpandProperty Status",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        match output {
            Ok(out) => {
                let text = String::from_utf8_lossy(&out.stdout);
                text.lines().any(|line| {
                    let status = line.trim();
                    !status.is_empty()
                })
            }
            Err(_) => false,
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn probe() -> String {
    let mut lines = Vec::new();
    match nusb::list_devices().wait() {
        Ok(devices) => {
            let mut found = false;
            for info in devices {
                if info.vendor_id() == DJI_VID {
                    found = true;
                    lines.push(format!(
                        "nusb: {:04x}:{:04x} {}",
                        info.vendor_id(),
                        info.product_id(),
                        info.product_string().unwrap_or("(no product string)")
                    ));
                    for iface in info.interfaces() {
                        lines.push(format!(
                            "  interface {} class {:02x}",
                            iface.interface_number(),
                            iface.class()
                        ));
                    }
                }
            }
            if !found {
                lines.push("nusb: no DJI USB device listed".into());
            }
        }
        Err(err) => lines.push(format!("nusb list failed: {err}")),
    }
    if windows_receiver_present_without_driver() {
        lines.push("windows: VID_2CA3&PID_4011 is present in PnP".into());
    }
    match open_receiver() {
        Ok(session) => lines.push(format!("open: success ({})", session.product)),
        Err(OpenError::NotFound) => lines.push("open: receiver not found".into()),
        Err(OpenError::NeedsDriver(detail)) => lines.push(format!("open: needs driver ({detail})")),
        Err(OpenError::Other(err)) => lines.push(format!("open: {err}")),
    }
    lines.join("\n")
}
