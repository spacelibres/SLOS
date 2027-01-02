//! SpaceXway local station protocol. A TCP registration authorizes one
//! session on the private pair link. The cursor is the first unconfirmed block.
use crate::radio::Packet;
use slos_ipc::stream::{COUNT, Format};

pub const BLOCKS: u32 = 1024;
pub const PERIOD_US: u32 = 10_000;
pub const CONTROL: u16 = 7979;
pub const DATA: u16 = 7980;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Register {
    pub session: u32,
    pub cursor: u32,
}
impl Register {
    pub fn encode(self) -> [u8; 12] {
        let mut out = *b"SX79........";
        out[4..8].copy_from_slice(&self.session.to_le_bytes());
        out[8..].copy_from_slice(&self.cursor.to_le_bytes());
        out
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() != 12 || &b[..4] != b"SX79" {
            return None;
        }
        let session = u32::from_le_bytes(b[4..8].try_into().ok()?);
        let cursor = u32::from_le_bytes(b[8..].try_into().ok()?);
        (session != 0 && cursor < BLOCKS).then_some(Self { session, cursor })
    }
    pub fn resumes(self, active: Option<u32>, committed: u32) -> bool {
        self.session != 0
            && self.cursor < BLOCKS
            && committed <= BLOCKS
            && match active {
                None => committed == 0 && self.cursor == 0,
                Some(id) => {
                    self.session == id && (self.cursor == committed || self.cursor + 1 == committed)
                }
            }
    }
}
pub fn valid(p: &Packet) -> bool {
    let b = &p.block;
    !p.reply
        && p.session != 0
        && p.sequence < BLOCKS
        && b.format == Format::Adc12
        && b.first == 1 + u64::from(p.sequence) * COUNT as u64
        && b.gaps == 0
        && b.dropped_blocks == 0
        && b.period_ns == PERIOD_US * 1000
        && b.start_us > 0
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resume_only_at_cursor_or_last_unacknowledged() {
        for cursor in 0..BLOCKS {
            let r = Register {
                session: 77,
                cursor,
            };
            assert_eq!(Register::decode(&r.encode()), Some(r));
            assert!(r.resumes(Some(77), cursor));
            assert!(r.resumes(Some(77), cursor + 1));
            assert_eq!(r.resumes(None, 0), cursor == 0);
            assert!(!r.resumes(Some(76), cursor));
            assert!(!r.resumes(Some(77), cursor + 2));
            if cursor > 0 {
                assert!(!r.resumes(Some(77), cursor - 1));
            }
        }
    }
    #[test]
    fn malformed_registration_is_rejected() {
        let mut bytes = Register {
            session: 0,
            cursor: 0,
        }
        .encode();
        assert!(Register::decode(&bytes).is_none());
        bytes[4] = 1;
        assert!(Register::decode(&bytes[..11]).is_none());
        bytes[0] = 0;
        assert!(Register::decode(&bytes).is_none());
        assert!(
            Register::decode(
                &Register {
                    session: 2,
                    cursor: BLOCKS
                }
                .encode()
            )
            .is_none()
        );
    }
}
