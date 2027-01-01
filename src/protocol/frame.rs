use super::crc::{append_crc16, crc8, verify_crc16, ProtocolCrc};

pub const SOF: u8 = 0x55;
pub const DUML_VERSION: u8 = 0x04;
pub const MAX_FRAME: usize = 256;
pub const MIN_FRAME: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    V1,
    V2,
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub bytes: Vec<u8>,
}

impl Frame {
    pub fn payload(&self) -> &[u8] {
        &self.bytes
    }
}

/// Pull complete CRC-valid frames out of a rolling USB byte buffer.
pub fn take_frames(buffer: &mut Vec<u8>) -> Vec<Frame> {
    let mut frames = Vec::new();
    loop {
        match find_frame(buffer) {
            FrameFind::NeedMore => break,
            FrameFind::Skip(n) => {
                buffer.drain(..n);
            }
            FrameFind::Got { frame, consumed } => {
                buffer.drain(..consumed);
                frames.push(frame);
            }
        }
    }
    frames
}

enum FrameFind {
    NeedMore,
    Skip(usize),
    Got { frame: Frame, consumed: usize },
}

fn find_frame(buffer: &[u8]) -> FrameFind {
    let Some(start) = buffer.iter().position(|&b| b == SOF) else {
        return if buffer.is_empty() {
            FrameFind::NeedMore
        } else {
            FrameFind::Skip(buffer.len())
        };
    };
    if start > 0 {
        return FrameFind::Skip(start);
    }
    if buffer.len() < 3 {
        return FrameFind::NeedMore;
    }
    if buffer[2] != DUML_VERSION {
        return FrameFind::Skip(1);
    }
    let len = buffer[1] as usize;
    if !(MIN_FRAME..=MAX_FRAME).contains(&len) {
        return FrameFind::Skip(1);
    }
    if buffer.len() < len {
        return FrameFind::NeedMore;
    }
    let candidate = &buffer[..len];
    if crc8(&candidate[..3]) != candidate[3] {
        return FrameFind::Skip(1);
    }
    match verify_crc16(candidate) {
        Some(_) => FrameFind::Got {
            frame: Frame {
                bytes: candidate.to_vec(),
            },
            consumed: len,
        },
        None => FrameFind::Skip(1),
    }
}

pub fn finish_frame(mut body: Vec<u8>, dialect: Dialect) -> Vec<u8> {
    let len = body.len() + 2;
    body[1] = len as u8;
    body[3] = crc8(&body[..3]);
    let crc = match dialect {
        Dialect::V1 => ProtocolCrc::V1,
        Dialect::V2 => ProtocolCrc::V2,
    };
    append_crc16(&mut body, crc);
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::commands::{build_setting, SettingWrite, Target};

    #[test]
    fn extracts_command_and_ack_examples() {
        let cmd = build_setting(
            Dialect::V2,
            0xB640,
            SettingWrite::NoiseCancelMode { strong: false },
        );
        let ack = {
            let mut body = vec![
                0x55, 0x0E, 0x04, 0x00, 0x5A, 0x02, 0x01, 0x00, 0x80, 0x5B, 0x01, 0x00,
            ];
            finish_frame(body.split_off(0), Dialect::V2)
        };
        let mut buf = Vec::new();
        buf.extend_from_slice(&[0x00, 0x11]);
        buf.extend_from_slice(&cmd);
        buf.extend_from_slice(&ack);
        let frames = take_frames(&mut buf);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].bytes.len(), 22);
        assert_eq!(frames[1].bytes.len(), 14);
        assert!(buf.is_empty());
        let _ = Target::BroadcastTx;
    }
}
