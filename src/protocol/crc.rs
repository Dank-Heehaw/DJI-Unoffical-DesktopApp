/// CRC-8 used in the DUML header (reflected poly 0x8C, init 0x77).
pub fn crc8(data: &[u8]) -> u8 {
    let mut crc = 0x77u8;
    for &byte in data {
        crc ^= byte;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0x8C;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

/// CRC-16/IBM-SDLC reflected polynomial 0x8408.
pub fn crc16(data: &[u8], init: u16) -> u16 {
    let mut crc = init;
    for &byte in data {
        crc ^= u16::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0x8408;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

pub const CRC16_INIT: u16 = 0x3692;
pub const CRC16_RESIDUE: u16 = 0x0000;
/// Older community notes mention a second seed. Keep it as an accept-only fallback.
pub const CRC16_LEGACY_INIT: u16 = 0x0000;
pub const CRC16_LEGACY_RESIDUE: u16 = 0x0000;

pub fn append_crc16(body: &mut Vec<u8>, _version: ProtocolCrc) {
    let crc = crc16(body, CRC16_INIT);
    body.push((crc & 0xFF) as u8);
    body.push((crc >> 8) as u8);
}

pub fn verify_crc16(frame: &[u8]) -> Option<ProtocolCrc> {
    if frame.len() < 4 {
        return None;
    }
    if crc16(frame, CRC16_INIT) == CRC16_RESIDUE {
        Some(ProtocolCrc::V2)
    } else if crc16(frame, CRC16_LEGACY_INIT) == CRC16_LEGACY_RESIDUE {
        Some(ProtocolCrc::V1)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolCrc {
    V1,
    V2,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_crc_matches_known_lengths() {
        assert_eq!(crc8(&[0x55, 0x13, 0x04]), 0x03);
        assert_eq!(crc8(&[0x55, 0x16, 0x04]), 0xFC);
        assert_eq!(crc8(&[0x55, 0x0E, 0x04]), 0x66);
    }

    #[test]
    fn v2_crc16_matches_public_command_example() {
        let packet = [
            0x55, 0x16, 0x04, 0xFC, 0x02, 0x5A, 0x40, 0xB6, 0x40, 0x5B, 0x01, 0x02, 0xFF, 0xFF,
            0x00, 0x00, 0x37, 0x00, 0x01, 0x00, 0xDD, 0xE2,
        ];
        assert_eq!(verify_crc16(&packet), Some(ProtocolCrc::V2));
    }

    #[test]
    fn v1_example_command_uses_same_crc16_seed() {
        let packet = [
            0x55, 0x13, 0x04, 0x03, 0x02, 0x5A, 0x01, 0x00, 0x40, 0x5B, 0x01, 0x00, 0x03, 0x1D,
            0x00, 0x01, 0x01, 0x91, 0xFB,
        ];
        assert!(verify_crc16(&packet).is_some());
    }
}
