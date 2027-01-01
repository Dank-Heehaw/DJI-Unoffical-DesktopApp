use std::sync::mpsc::TryRecvError;

use eframe::egui::{self, Color32, RichText};

use crate::device::{DeviceCommand, DeviceEvent, DeviceHandle, LinkStatus};
use crate::protocol::commands::{SettingWrite, VoiceTone};
use crate::protocol::frame::Dialect;
use crate::protocol::state::{battery_percent_estimate, MicState};

pub struct MicApp {
    device: DeviceHandle,
    link: LinkStatus,
    state: MicState,
    logs: Vec<String>,
}

impl MicApp {
    pub fn new(device: DeviceHandle) -> Self {
        Self {
            device,
            link: LinkStatus::Searching,
            state: MicState::default(),
            logs: Vec::new(),
        }
    }

    fn poll_device(&mut self) {
        loop {
            match self.device.events.try_recv() {
                Ok(DeviceEvent::Status(status)) => self.link = status,
                Ok(DeviceEvent::State(state)) => self.state = state,
                Ok(DeviceEvent::Log(line)) => {
                    self.logs.push(line);
                    if self.logs.len() > 80 {
                        self.logs.remove(0);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.link = LinkStatus::Error("USB worker stopped".into());
                    break;
                }
            }
        }
    }

    fn send(&self, write: SettingWrite) {
        let _ = self.device.commands.send(DeviceCommand::Set(write));
    }

    fn dialect(&self) -> Dialect {
        self.state.dialect.unwrap_or(Dialect::V2)
    }
}

impl eframe::App for MicApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_device();
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));

        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("DJI Mic Mini");
                ui.separator();
                ui.label(RichText::new("Unofficial desktop controller").weak());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Reconnect").clicked() {
                        let _ = self.device.commands.send(DeviceCommand::Reconnect);
                    }
                });
            });
            ui.label(link_label(&self.link));
        });

        egui::Panel::bottom("log").resizable(true).default_size(110.0).show(ui, |ui| {
            ui.label(RichText::new("Activity").strong());
            egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                for line in &self.logs {
                    ui.monospace(line);
                }
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            match &self.link {
                LinkStatus::NeedsDriver { detail } => {
                    ui.colored_label(Color32::from_rgb(220, 160, 40), "Windows driver setup needed");
                    ui.label(detail);
                    ui.add_space(8.0);
                    ui.label("1. Use a USB-C cable that carries data, not charge-only.");
                    ui.label("2. Unplug and replug until Windows shows the receiver as a USB microphone.");
                    ui.label("3. Install WinUSB on Interface 6 only (hardware id ending in MI_06).");
                    ui.label("4. Leave Interface 0 (HID) and the audio interfaces on the stock Windows drivers.");
                    ui.add_space(8.0);
                }
                LinkStatus::Searching => {
                    ui.label("Plug the Mic Mini receiver into this PC over USB.");
                    ui.label("Bluetooth pairing of a transmitter is audio-only and cannot change settings.");
                }
                LinkStatus::Error(err) => {
                    ui.colored_label(Color32::from_rgb(220, 80, 80), err);
                }
                LinkStatus::Connected { .. } => {}
            }

            ui.columns(2, |cols| {
                receiver_panel(&mut cols[0], self);
                transmitters_panel(&mut cols[1], self);
            });
        });
    }
}

fn link_label(link: &LinkStatus) -> String {
    match link {
        LinkStatus::Searching => "Looking for a Mic Mini receiver…".into(),
        LinkStatus::NeedsDriver { .. } => "Receiver detected, control channel not open".into(),
        LinkStatus::Connected { product } => format!("Connected: {product}"),
        LinkStatus::Error(err) => format!("Error: {err}"),
    }
}

fn receiver_panel(ui: &mut egui::Ui, app: &mut MicApp) {
    ui.group(|ui| {
        ui.heading("Receiver");
        kv(ui, "Name", app.state.receiver.product_name.as_deref());
        kv(ui, "Serial", app.state.receiver.serial.as_deref());
        kv(ui, "Firmware", app.state.receiver.firmware.as_deref());
        kv(
            ui,
            "Dialect",
            app.state.dialect.map(|d| match d {
                Dialect::V1 => "v1",
                Dialect::V2 => "v2",
            }),
        );
        match app.state.receiver.gain_db {
            Some(gain) => {
                ui.label(format!("Gain dial: {gain} dB"));
                ui.small("On Mic Mini this is the physical receiver control.");
            }
            None => {
                ui.label("Gain dial: —");
            }
        }

        ui.separator();
        toggle(
            ui,
            app,
            "Noise cancel",
            app.state.receiver.noise_cancel_enabled,
            |on| SettingWrite::NoiseCancelEnabled { on },
        );
        ui.horizontal(|ui| {
            ui.label("NC mode");
            let strong = app.state.receiver.noise_cancel_strong.unwrap_or(false);
            if ui.selectable_label(!strong, "Basic").clicked() {
                app.send(SettingWrite::NoiseCancelMode { strong: false });
            }
            if ui.selectable_label(strong, "Strong").clicked() {
                app.send(SettingWrite::NoiseCancelMode { strong: true });
            }
        });
        toggle(ui, app, "Stereo", app.state.receiver.stereo, |on| {
            SettingWrite::Stereo { on }
        });
        toggle(ui, app, "Safety track", app.state.receiver.safety_track, |on| {
            SettingWrite::SafetyTrack { on }
        });
        toggle(ui, app, "Clip limiter", app.state.receiver.clip_limiter, |on| {
            SettingWrite::ClipLimiter { on }
        });
        toggle(ui, app, "Auto off (15 min)", app.state.receiver.auto_off, |on| {
            SettingWrite::AutoOffRx { on }
        });
        toggle(
            ui,
            app,
            "Power with camera",
            app.state.receiver.power_with_camera,
            |on| SettingWrite::PowerWithCamera { on },
        );
    });
}

fn transmitters_panel(ui: &mut egui::Ui, app: &mut MicApp) {
    ui.group(|ui| {
        ui.heading(format!("Transmitters ({})", app.state.connected_tx_count()));
        toggle(ui, app, "Low cut", first_tx_flag(app, |tx| tx.low_cut), |on| {
            SettingWrite::LowCut { on }
        });
        toggle(ui, app, "LEDs", first_tx_flag(app, |tx| tx.leds_on), |on| {
            SettingWrite::Leds { on }
        });
        toggle(
            ui,
            app,
            "TX auto off",
            first_tx_flag(app, |tx| tx.auto_off),
            |on| SettingWrite::AutoOffTx { on },
        );
        toggle(
            ui,
            app,
            "NC via TX button",
            first_tx_flag(app, |tx| tx.noise_cancel_button),
            |on| SettingWrite::NoiseCancelButton { on },
        );

        for idx in 0..2 {
            ui.separator();
            match app.state.transmitters[idx].clone() {
                Some(tx) => {
                    ui.strong(format!("TX{}", tx.unit));
                    kv(ui, "Name", tx.product_name.as_deref());
                    kv(ui, "Serial", tx.serial.as_deref());
                    kv(ui, "Firmware", tx.firmware.as_deref());
                    match tx.battery_bars {
                        Some(bars) => {
                            let pct = battery_percent_estimate(bars);
                            let charging = if tx.charging == Some(true) {
                                " charging"
                            } else {
                                ""
                            };
                            ui.label(format!("Battery: {bars}/7 (~{pct}%){charging}"));
                        }
                        None => {
                            ui.label("Battery: —");
                        }
                    }
                    match tx.level {
                        Some(level) => {
                            ui.add(egui::ProgressBar::new(level as f32 / 255.0).text(format!("Level {level}")));
                        }
                        None => {
                            ui.label("Level: —");
                        }
                    }
                    if tx.product_name.as_deref().is_some_and(|n| n.contains("Mini 2"))
                        || tx.voice_tone.is_some()
                    {
                        ui.horizontal(|ui| {
                            ui.label("Voice tone");
                            for tone in [VoiceTone::Standard, VoiceTone::Rich, VoiceTone::Bright] {
                                let selected = tx.voice_tone == Some(tone);
                                if ui.selectable_label(selected, tone.label()).clicked() {
                                    app.send(SettingWrite::VoiceTone { tx: tx.unit, tone });
                                }
                            }
                        });
                    }
                }
                None => {
                    ui.label(format!("TX{}: not connected", idx + 1));
                }
            }
        }
    });
}

fn first_tx_flag(app: &MicApp, f: impl Fn(&crate::protocol::state::TxState) -> Option<bool>) -> Option<bool> {
    app.state.transmitters.iter().flatten().find_map(f)
}

fn toggle(
    ui: &mut egui::Ui,
    app: &MicApp,
    label: &str,
    value: Option<bool>,
    make: impl Fn(bool) -> SettingWrite,
) {
    let mut on = value.unwrap_or(false);
    let enabled = matches!(app.link, LinkStatus::Connected { .. })
        && make(on).supported_on(app.dialect());
    ui.add_enabled_ui(enabled, |ui| {
        if ui.checkbox(&mut on, label).changed() {
            app.send(make(on));
        }
    });
    if value.is_none() {
        ui.small("waiting for status");
    }
}

fn kv(ui: &mut egui::Ui, key: &str, value: Option<&str>) {
    ui.label(format!("{key}: {}", value.unwrap_or("—")));
}
