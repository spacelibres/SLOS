//! Internal digital test only. No externally supplied payload or RF access.
use super::{CAPACITY, CHIPS_PER_BYTE, DataRx, DataTx, PREFIX};
use crate::wifi::{FCS, HEADER, Station, append_fcs};

const STA: [u8; 6] = [2, 0, 0, 0, 0, 1];
const AP: [u8; 6] = [2, 0, 0, 0, 0, 2];
const PEER: [u8; 6] = [2, 0, 0, 0, 0, 3];
const RAW: [usize; 8] = [24, 32, 59, 60, 61, 124, 512, 1500];
pub const CASES: usize = RAW.len();

pub struct Trial {
    sta: Station,
    bytes: [u8; CAPACITY],
    rx: DataRx,
    index: usize,
    chips: usize,
}
impl Trial {
    pub fn begin() -> Self {
        Self {
            sta: Station::new(STA, AP, 4094).unwrap(),
            bytes: [0; CAPACITY],
            rx: DataRx::new(),
            index: 0,
            chips: 0,
        }
    }

    /// One downlink and its station reply. Discard trial on any error.
    pub fn step(&mut self) -> Option<()> {
        let seq = self.index;
        let n = *RAW.get(seq)?;
        let bytes = &mut self.bytes;
        bytes[..HEADER].fill(0);
        bytes[..2].copy_from_slice(&[8, 2]);
        bytes[4..10].copy_from_slice(&STA);
        bytes[10..16].copy_from_slice(&AP);
        bytes[16..22].copy_from_slice(&PEER);
        bytes[22..24].copy_from_slice(&((seq as u16) << 4).to_le_bytes());
        let pattern = |i: usize| (i * 29 + seq) as u8;
        for (i, v) in bytes[HEADER..n].iter_mut().enumerate() {
            *v = pattern(i);
        }
        let size = append_fcs(bytes, n).ok()?;
        let span = (PREFIX + size) * CHIPS_PER_BYTE;
        let mut down = DataTx::new(&bytes[..size]).ok()?;
        let mut seen = 0;
        let packet = self
            .rx
            .aligned(&mut down.by_ref().inspect(|_| seen += 1))
            .ok()?;
        if down.len() != 0 || seen != span || packet != &bytes[..size] {
            return None;
        }
        let frame = self.sta.receive(packet).ok()?;
        if frame.source != PEER || frame.destination != STA || frame.sequence != seq as u16 {
            return None;
        }
        let mut up = DataTx::uplink(&mut self.sta, frame.source, frame.body, bytes).ok()?;
        // Quarter-turn rotation and varying amplitude exercise both components.
        let reply = self
            .rx
            .aligned(&mut up.by_ref().map(|[sign, _]| {
                seen += 1;
                if seq & 1 == 0 {
                    [0, 47 * sign]
                } else {
                    [-30 * sign, 40 * sign]
                }
            }))
            .ok()?;
        if up.len() != 0
            || seen != span * 2
            || reply.len() != size
            || reply[..4] != [8, 1, 0, 0]
            || reply[4..10] != AP
            || reply[10..16] != STA
            || reply[16..22] != PEER
            || reply[22..24] != ((((4094 + seq) & 4095) as u16) << 4).to_le_bytes()
            || reply[HEADER..n]
                .iter()
                .enumerate()
                .any(|(i, v)| *v != pattern(i))
        {
            return None;
        }
        self.index += 1;
        self.chips += seen;
        Some(())
    }
    pub fn totals(&self) -> (usize, usize) {
        (self.index, self.chips)
    }
}

pub fn verify(line: &str) -> Option<u32> {
    let mut fields = line.strip_prefix("LINK synthetic ")?.split(' ');
    let count = fields.next()?.parse::<usize>().ok()?;
    let chips = fields.next()?.parse::<usize>().ok()?;
    let elapsed = fields.next()?.parse::<u32>().ok()?;
    let expected = RAW
        .iter()
        .map(|n| (n + FCS + PREFIX) * 2 * CHIPS_PER_BYTE)
        .sum::<usize>();
    (fields.next().is_none() && count == CASES && chips == expected && elapsed != 0)
        .then_some(elapsed)
}
