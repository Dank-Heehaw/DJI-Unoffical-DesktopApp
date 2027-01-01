use super::commands::VoiceTone;
use super::frame::{Dialect, Frame};

#[derive(Debug, Clone, Default)]
pub struct MicState {
    pub dialect: Option<Dialect>,
    pub receiver: ReceiverState,
    pub transmitters: [Option<TxState>; 2],
}

#[derive(Debug, Clone, Default)]
pub struct ReceiverState {
    pub product_name: Option<String>,
    pub serial: Option<String>,
    pub firmware: Option<String>,
    pub gain_db: Option<i8>,
    pub noise_cancel_enabled: Option<bool>,
    pub noise_cancel_strong: Option<bool>,
    pub stereo: Option<bool>,
    pub safety_track: Option<bool>,
    pub clip_limiter: Option<bool>,
    pub auto_off: Option<bool>,
    pub power_with_camera: Option<bool>,
    pub plug_free_speaker: Option<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct TxState {
    pub unit: u8,
    pub product_name: Option<String>,
    pub serial: Option<String>,
    pub firmware: Option<String>,
    pub battery_bars: Option<u8>,
    pub charging: Option<bool>,
    pub level: Option<u8>,
    pub low_cut: Option<bool>,
    pub leds_on: Option<bool>,
    pub auto_off: Option<bool>,
    pub noise_cancel_enabled: Option<bool>,
    pub noise_cancel_strong: Option<bool>,
    pub noise_cancel_button: Option<bool>,
    pub voice_tone: Option<VoiceTone>,
}

impl MicState {
    pub fn apply_frame(&mut self, frame: &Frame) {
        let bytes = frame.payload();
        if bytes.len() < 12 {
            return;
        }
        if is_ack(bytes) {
            return;
        }
        if bytes.len() >= 12 && bytes[9] == 0x5B && bytes[10] == 0x03 {
            match bytes[11] {
                0x00 => {
                    self.dialect = Some(Dialect::V1);
                    apply_v1_heartbeat(self, bytes);
                }
                0x03 => {
                    self.dialect = Some(Dialect::V2);
                    apply_v2_push(self, bytes);
                }
                _ => {}
            }
        }
    }

    pub fn connected_tx_count(&self) -> usize {
        self.transmitters.iter().filter(|tx| tx.is_some()).count()
    }
}

fn is_ack(bytes: &[u8]) -> bool {
    bytes.len() == 14 && bytes.get(8) == Some(&0x80)
}

fn apply_v1_heartbeat(state: &mut MicState, bytes: &[u8]) {
    if ![56, 70, 84].contains(&bytes.len()) || bytes.len() < 14 {
        return;
    }
    let mut offset = 14;
    for slot in 0..2 {
        if offset + 2 > bytes.len() {
            return;
        }
        let flags = bytes[offset + 1];
        if flags & 0x20 != 0 {
            if offset + 23 > bytes.len() {
                return;
            }
            let entry = &bytes[offset..offset + 23];
            let tx = TxState {
                unit: (slot as u8) + 1,
                serial: ascii_field(&entry[9..23]),
                firmware: firmware_v1(&entry[4..8]),
                level: Some(entry[2]),
                leds_on: Some(entry[3] & 0x80 == 0),
                low_cut: Some(entry[0] & 0x04 != 0),
                noise_cancel_strong: Some(entry[0] & 0x20 != 0),
                noise_cancel_enabled: Some(entry[1] & 0x01 != 0),
                ..TxState::default()
            };
            state.transmitters[slot] = Some(tx);
            offset += 23;
        } else {
            state.transmitters[slot] = None;
            offset += 9;
        }
    }
    if offset + 22 > bytes.len() {
        return;
    }
    let rx = &bytes[offset..offset + 22];
    state.receiver.power_with_camera = Some(rx[0] & 0x01 != 0);
    state.receiver.auto_off = Some(rx[0] & 0x02 != 0);
    state.receiver.stereo = Some(rx[0] & 0x08 != 0);
    state.receiver.safety_track = Some(rx[1] & 0x80 != 0);
    state.receiver.clip_limiter = Some(rx[1] & 0x20 != 0);
    state.receiver.firmware = firmware_v1(&rx[2..6]);
    state.receiver.serial = ascii_field(&rx[7..21]);
    state.receiver.plug_free_speaker = Some(rx[21] == 0x01);
    if let Some(tx) = state.transmitters.iter().flatten().next() {
        state.receiver.noise_cancel_strong = tx.noise_cancel_strong;
        state.receiver.noise_cancel_enabled = tx.noise_cancel_enabled;
    }
}

fn apply_v2_push(state: &mut MicState, bytes: &[u8]) {
    if is_v2_status(bytes) {
        apply_v2_status(state, bytes);
        return;
    }
    apply_v2_records(state, bytes);
}

fn is_v2_status(bytes: &[u8]) -> bool {
    matches!(bytes.len(), 54 | 86 | 118) && bytes.len() >= 52
}

fn apply_v2_status(state: &mut MicState, bytes: &[u8]) {
    let flags20 = bytes[20];
    let flags21 = bytes[21];
    let flags48 = bytes[48];
    state.receiver.noise_cancel_strong = Some(flags20 & 0x08 != 0);
    state.receiver.noise_cancel_enabled = Some(flags20 & 0x20 != 0);
    state.receiver.power_with_camera = Some(flags20 & 0x80 != 0);
    state.receiver.auto_off = Some(flags21 & 0x01 != 0);
    state.receiver.stereo = Some(flags21 & 0x04 != 0);
    state.receiver.gain_db = Some(bytes[22] as i8);
    state.receiver.plug_free_speaker = Some(flags48 & 0x02 != 0);
    state.receiver.clip_limiter = Some(flags48 & 0x10 != 0);
    state.receiver.safety_track = Some(flags48 & 0x40 != 0);

    let mask = bytes[44];
    let mut seen = [false; 2];
    let slot_count = (bytes.len() - 54) / 32;
    for i in 0..slot_count {
        let start = 52 + i * 32;
        let slot = &bytes[start..start + 32];
        if slot[0] != 0x02 {
            continue;
        }
        let unit = slot[1];
        if unit != 1 && unit != 2 {
            continue;
        }
        let idx = (unit - 1) as usize;
        seen[idx] = true;
        let previous = state.transmitters[idx].clone().unwrap_or_default();
        let battery = (slot[7] >> 2) & 0x07;
        let tone = if slot[9] & 0x80 != 0 {
            Some(VoiceTone::Bright)
        } else if slot[9] & 0x40 != 0 {
            Some(VoiceTone::Rich)
        } else {
            Some(VoiceTone::Standard)
        };
        state.transmitters[idx] = Some(TxState {
            unit,
            product_name: previous.product_name,
            serial: previous.serial,
            firmware: previous.firmware,
            battery_bars: if battery == 0 { None } else { Some(battery) },
            charging: Some(slot[7] & 0x02 != 0),
            level: previous.level,
            low_cut: Some(slot[9] & 0x20 != 0),
            leds_on: Some(slot[6] & 0x02 == 0),
            auto_off: Some(slot[6] & 0x10 != 0),
            noise_cancel_strong: Some(slot[6] & 0x20 != 0),
            noise_cancel_button: Some(slot[6] & 0x80 != 0),
            noise_cancel_enabled: Some(slot[7] & 0x01 != 0),
            voice_tone: tone,
        });
    }
    for (idx, present) in seen.iter().enumerate() {
        let bit = 1 << idx;
        if mask & bit == 0 && !*present {
            state.transmitters[idx] = None;
        }
    }
}

fn apply_v2_records(state: &mut MicState, bytes: &[u8]) {
    if bytes.len() < 16 {
        return;
    }
    let mut offset = 14;
    while offset + 6 <= bytes.len().saturating_sub(2) {
        let tag = bytes[offset];
        let unit = bytes[offset + 1];
        let len = bytes[offset + 5] as usize;
        let data_start = offset + 6;
        let data_end = data_start + len;
        if data_end > bytes.len().saturating_sub(2) {
            break;
        }
        let data = &bytes[data_start..data_end];
        match tag {
            0x01 if data.len() >= 18 => {
                let firmware = firmware_v2(&data[..4]);
                let serial = ascii_field(&data[4..18]);
                assign_identity(state, unit, serial, firmware, None);
            }
            0x06 => {
                let name = ascii_field(data);
                assign_identity(state, unit, None, None, name);
            }
            0x05 if !data.is_empty() => {
                if unit == 1 || unit == 2 {
                    let idx = (unit - 1) as usize;
                    let mut tx = state.transmitters[idx].clone().unwrap_or(TxState {
                        unit,
                        ..TxState::default()
                    });
                    tx.level = Some(data[0]);
                    state.transmitters[idx] = Some(tx);
                }
            }
            _ => {}
        }
        offset = data_end;
    }
}

fn assign_identity(
    state: &mut MicState,
    unit: u8,
    serial: Option<String>,
    firmware: Option<String>,
    name: Option<String>,
) {
    if unit == 0 {
        if serial.is_some() {
            state.receiver.serial = serial;
        }
        if firmware.is_some() {
            state.receiver.firmware = firmware;
        }
        if name.is_some() {
            state.receiver.product_name = name;
        }
        return;
    }
    if unit == 1 || unit == 2 {
        let idx = (unit - 1) as usize;
        let mut tx = state.transmitters[idx].clone().unwrap_or(TxState {
            unit,
            ..TxState::default()
        });
        if serial.is_some() {
            tx.serial = serial;
        }
        if firmware.is_some() {
            tx.firmware = firmware;
        }
        if name.is_some() {
            tx.product_name = name;
        }
        state.transmitters[idx] = Some(tx);
    }
}

fn ascii_field(bytes: &[u8]) -> Option<String> {
    let text: String = bytes
        .iter()
        .copied()
        .take_while(|&b| b != 0)
        .filter(|b| b.is_ascii_graphic() || *b == b' ')
        .map(|b| b as char)
        .collect();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn firmware_v1(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 4 {
        return None;
    }
    Some(format!(
        "{:02}.{:02}.{:02}.{:02}",
        bytes[0], bytes[1], bytes[2], bytes[3]
    ))
}

fn firmware_v2(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 4 {
        return None;
    }
    Some(format!(
        "{:02}.{:02}.{:02}.{:02}",
        bytes[3], bytes[2], bytes[1], bytes[0]
    ))
}

pub fn battery_percent_estimate(bars: u8) -> u8 {
    match bars {
        1 => 100,
        2 => 85,
        3 => 70,
        4 => 55,
        5 => 40,
        6 => 20,
        7 => 5,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::frame::Frame;

    #[test]
    fn parses_v2_two_tx_status_header_and_slots() {
        let mut bytes = vec![0u8; 118];
        bytes[0] = 0x55;
        bytes[1] = 118;
        bytes[2] = 0x04;
        bytes[9] = 0x5B;
        bytes[10] = 0x03;
        bytes[11] = 0x03;
        bytes[20] = 0x28;
        bytes[21] = 0x31;
        bytes[22] = 0x0C;
        bytes[44] = 0x03;
        bytes[48] = 0x1C;
        for (i, unit) in [1u8, 2].into_iter().enumerate() {
            let start = 52 + i * 32;
            bytes[start] = 0x02;
            bytes[start + 1] = unit;
            bytes[start + 5] = 0x1A;
            bytes[start + 6] = 0xB8;
            bytes[start + 7] = 0x25;
            bytes[start + 8] = 0x04;
            bytes[start + 9] = 0x01;
        }
        let mut state = MicState::default();
        state.apply_frame(&Frame { bytes });
        assert_eq!(state.dialect, Some(Dialect::V2));
        assert_eq!(state.receiver.noise_cancel_enabled, Some(true));
        assert_eq!(state.receiver.noise_cancel_strong, Some(true));
        assert_eq!(state.receiver.gain_db, Some(12));
        assert_eq!(state.receiver.stereo, Some(false));
        assert_eq!(state.connected_tx_count(), 2);
        let tx1 = state.transmitters[0].as_ref().unwrap();
        assert_eq!(tx1.unit, 1);
        assert_eq!(tx1.battery_bars, Some(1));
        assert_eq!(tx1.charging, Some(false));
        assert_eq!(tx1.low_cut, Some(false));
        assert_eq!(tx1.voice_tone, Some(VoiceTone::Standard));
    }
}
