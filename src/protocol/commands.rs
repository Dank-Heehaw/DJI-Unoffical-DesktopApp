use super::frame::{finish_frame, Dialect, DUML_VERSION, SOF};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Receiver,
    BroadcastTx,
    Tx1,
    Tx2,
}

impl Target {
    fn v2_bytes(self) -> [u8; 2] {
        match self {
            Target::Receiver => [0x00, 0x00],
            Target::BroadcastTx => [0xFF, 0xFF],
            Target::Tx1 => [0x01, 0x00],
            Target::Tx2 => [0x02, 0x00],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingWrite {
    NoiseCancelMode { strong: bool },
    NoiseCancelEnabled { on: bool },
    NoiseCancelButton { on: bool },
    LowCut { on: bool },
    Stereo { on: bool },
    SafetyTrack { on: bool },
    ClipLimiter { on: bool },
    AutoOffRx { on: bool },
    AutoOffTx { on: bool },
    PowerWithCamera { on: bool },
    Leds { on: bool },
    VoiceTone { tx: u8, tone: VoiceTone },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceTone {
    Standard,
    Rich,
    Bright,
}

impl VoiceTone {
    pub fn as_byte(self) -> u8 {
        match self {
            VoiceTone::Standard => 0x00,
            VoiceTone::Rich => 0x01,
            VoiceTone::Bright => 0x02,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            VoiceTone::Standard => "Standard",
            VoiceTone::Rich => "Rich",
            VoiceTone::Bright => "Bright",
        }
    }
}

impl SettingWrite {
    pub fn label(self) -> &'static str {
        match self {
            SettingWrite::NoiseCancelMode { .. } => "Noise cancel mode",
            SettingWrite::NoiseCancelEnabled { .. } => "Noise cancel",
            SettingWrite::NoiseCancelButton { .. } => "TX button noise cancel",
            SettingWrite::LowCut { .. } => "Low cut",
            SettingWrite::Stereo { .. } => "Stereo",
            SettingWrite::SafetyTrack { .. } => "Safety track",
            SettingWrite::ClipLimiter { .. } => "Clip limiter",
            SettingWrite::AutoOffRx { .. } => "Receiver auto off",
            SettingWrite::AutoOffTx { .. } => "Transmitter auto off",
            SettingWrite::PowerWithCamera { .. } => "Power with camera",
            SettingWrite::Leds { .. } => "Transmitter LEDs",
            SettingWrite::VoiceTone { .. } => "Voice tone",
        }
    }

    fn spec(self, dialect: Dialect) -> Option<(u16, Target, u8)> {
        match (self, dialect) {
            (SettingWrite::NoiseCancelMode { strong }, Dialect::V1) => {
                Some((0x031D, Target::BroadcastTx, u8::from(strong)))
            }
            (SettingWrite::NoiseCancelMode { strong }, Dialect::V2) => {
                Some((0x0037, Target::BroadcastTx, u8::from(strong)))
            }
            (SettingWrite::NoiseCancelEnabled { on }, Dialect::V2) => {
                Some((0x0038, Target::BroadcastTx, u8::from(on)))
            }
            (SettingWrite::NoiseCancelButton { on }, Dialect::V2) => {
                Some((0x000F, Target::BroadcastTx, u8::from(on)))
            }
            (SettingWrite::LowCut { on }, Dialect::V1) => {
                Some((0x0303, Target::BroadcastTx, u8::from(on)))
            }
            (SettingWrite::LowCut { on }, Dialect::V2) => {
                Some((0x0003, Target::BroadcastTx, u8::from(on)))
            }
            (SettingWrite::Stereo { on }, _) => {
                Some((0x0008, Target::Receiver, if on { 0x02 } else { 0x00 }))
            }
            (SettingWrite::SafetyTrack { on }, _) => {
                Some((0x0021, Target::Receiver, u8::from(on)))
            }
            (SettingWrite::ClipLimiter { on }, _) => {
                Some((0x001E, Target::Receiver, u8::from(on)))
            }
            (SettingWrite::AutoOffRx { on }, _) => Some((0x0010, Target::Receiver, u8::from(on))),
            (SettingWrite::AutoOffTx { on }, Dialect::V2) => {
                Some((0x0010, Target::BroadcastTx, u8::from(on)))
            }
            (SettingWrite::PowerWithCamera { on }, _) => {
                Some((0x0020, Target::Receiver, u8::from(on)))
            }
            (SettingWrite::Leds { on }, Dialect::V1) => {
                Some((0x030A, Target::BroadcastTx, if on { 0x00 } else { 0x02 }))
            }
            (SettingWrite::Leds { on }, Dialect::V2) => {
                Some((0x000A, Target::BroadcastTx, if on { 0x00 } else { 0x02 }))
            }
            (SettingWrite::VoiceTone { tx, tone }, Dialect::V2) => {
                let target = if tx == 2 { Target::Tx2 } else { Target::Tx1 };
                Some((0x0029, target, tone.as_byte()))
            }
            _ => None,
        }
    }

    pub fn supported_on(self, dialect: Dialect) -> bool {
        self.spec(dialect).is_some()
    }
}

pub fn build_setting(dialect: Dialect, seq: u16, write: SettingWrite) -> Vec<u8> {
    let (cmd, target, value) = write
        .spec(dialect)
        .expect("setting must be supported on this dialect");
    match dialect {
        Dialect::V1 => build_v1(seq, cmd, value),
        Dialect::V2 => build_v2(seq, cmd, target, value),
    }
}

fn build_v1(seq: u16, cmd: u16, value: u8) -> Vec<u8> {
    let mut body = vec![
        SOF,
        0x13,
        DUML_VERSION,
        0x00,
        0x02,
        0x5A,
        (seq & 0xFF) as u8,
        (seq >> 8) as u8,
        0x40,
        0x5B,
        0x01,
        0x00,
        (cmd >> 8) as u8,
        (cmd & 0xFF) as u8,
        0x00,
        0x01,
        value,
    ];
    finish_frame(body.split_off(0), Dialect::V1)
}

fn build_v2(seq: u16, cmd: u16, target: Target, value: u8) -> Vec<u8> {
    let t = target.v2_bytes();
    let mut body = vec![
        SOF,
        0x16,
        DUML_VERSION,
        0x00,
        0x02,
        0x5A,
        (seq & 0xFF) as u8,
        (seq >> 8) as u8,
        0x40,
        0x5B,
        0x01,
        0x02,
        t[0],
        t[1],
        0x00,
        0x00,
        (cmd & 0xFF) as u8,
        (cmd >> 8) as u8,
        0x01,
        value,
    ];
    finish_frame(body.split_off(0), Dialect::V2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::crc::verify_crc16;
    use crate::protocol::frame::Dialect;

    #[test]
    fn v2_noise_cancel_basic_matches_public_example_layout() {
        let frame = build_setting(
            Dialect::V2,
            0xB640,
            SettingWrite::NoiseCancelMode { strong: false },
        );
        assert_eq!(frame.len(), 22);
        assert_eq!(&frame[..6], &[0x55, 0x16, 0x04, 0xFC, 0x02, 0x5A]);
        assert_eq!(
            &frame[8..20],
            &[0x40, 0x5B, 0x01, 0x02, 0xFF, 0xFF, 0x00, 0x00, 0x37, 0x00, 0x01, 0x00]
        );
        assert_eq!(&frame[20..], &[0xDD, 0xE2]);
        assert!(verify_crc16(&frame).is_some());
    }

    #[test]
    fn v1_command_is_19_bytes() {
        let frame = build_setting(
            Dialect::V1,
            1,
            SettingWrite::NoiseCancelMode { strong: true },
        );
        assert_eq!(frame.len(), 19);
        assert_eq!(frame[3], 0x03);
        assert!(verify_crc16(&frame).is_some());
    }
}
