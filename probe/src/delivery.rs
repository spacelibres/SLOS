//! One live subscription per RAM boot. Never print or persist sample words.
use super::{Duration, Instant, Read, Result, Write, ask, sleep};
use slos_ipc::delivery::{
    BYTES, CAPACITY, FRAMES, Frame, PAIRS, Packet, RATE_FRAMES, RATE_SEGMENTS, STRIDE, WIDTH,
};

const PAUSES: [(u32, u64); 6] = [
    (256, 65),
    (1536, 41),
    (3072, 89),
    (3328, 57),
    (3584, 49),
    (3840, 65),
];
#[derive(Default)]
struct Consumer {
    rate: bool,
    previous_segment: u32,
    frames: u32,
    last_seq: u32,
    previous_cut: u32,
    previous_first: u32,
    gaps: u32,
    gap_start: u32,
    episodes: Vec<(u32, u32)>,
    resumed: u32,
    energy: [u64; 2],
    changes: [u32; 2],
}
impl Consumer {
    fn limit(&self) -> u32 {
        if self.rate { RATE_FRAMES } else { FRAMES }
    }
    fn push(&mut self, f: Frame) -> Result<()> {
        let valid = if self.rate {
            f.rate_valid() && f.segment > self.previous_segment && {
                let end = f.first + WIDTH - STRIDE;
                (end - 128..=end + 11128).contains(&(16 * f.cut_us))
            }
        } else {
            f.valid() && (16 * f.cut_us).abs_diff(f.first + 10240) <= 256
        };
        if !valid
            || f.sequence <= self.last_seq
            || f.dropped != f.sequence - self.frames - 1
            || f.first <= self.previous_first
            || (!self.rate
                && self.frames != 0
                && !((f.sequence - self.last_seq) * 19200..=(f.sequence - self.last_seq) * 22000)
                    .contains(&(f.first - self.previous_first)))
            || f.cut_us <= self.previous_cut
        {
            return Err("invalid IQ sequence, offset or time".into());
        }
        let gap = f.sequence - self.last_seq - 1;
        if gap != 0 {
            if self.gaps == 0 {
                self.gap_start = self.last_seq + 1
            }
            if self.episodes.len() >= PAUSES.len() {
                return Err("excess loss intervals".into());
            }
            self.episodes.push((self.last_seq + 1, f.sequence));
            self.gaps += gap;
            self.resumed = f.sequence;
        }
        let mut previous: Option<[i16; 2]> = None;
        for word in f.words {
            let pair = if self.rate {
                [word as i16, (word >> 16) as i16]
            } else {
                [
                    slos_rt::window::signed10(word),
                    slos_rt::window::signed10(word >> 10),
                ]
            };
            for (k, &value) in pair.iter().enumerate() {
                self.energy[k] += i64::from(value).pow(2) as u64;
                if let Some(old) = previous {
                    self.changes[k] += u32::from(old[k] != value)
                }
            }
            previous = Some(pair);
        }
        self.frames += 1;
        self.last_seq = f.sequence;
        self.previous_cut = f.cut_us;
        self.previous_segment = f.segment;
        self.previous_first = f.first;
        Ok(())
    }
    fn finish(&self, end: [u32; 13], pressure: bool) -> Result<()> {
        let [
            pairs,
            elapsed,
            selected,
            drops,
            left,
            high,
            first,
            last,
            resumed,
            sent,
            blocked,
            capacity,
            width,
        ] = end;
        let n = if self.rate { RATE_SEGMENTS } else { 4096 };
        if !(n * 9600..=n * 11000).contains(&pairs)
            || !(n * 580..=n * 812).contains(&elapsed)
            || pairs.abs_diff(elapsed * 16) > 128
            || pairs
                < self.previous_first
                    + if self.rate {
                        WIDTH - STRIDE
                    } else {
                        PAIRS as u32
                    }
            || elapsed <= self.previous_cut
            || selected != self.limit()
            || self.last_seq != self.limit()
            || drops != self.gaps
            || left != 0
            || blocked > n
            || sent != self.frames
            || selected != sent + drops
            || capacity != CAPACITY as u32
            || width != PAIRS as u32
            || !(1..=capacity).contains(&high)
            || self.energy.contains(&0)
            || self.changes.contains(&0)
        {
            return Err(format!(
                "incomplete IQ delivery counters {end:?}, received={} last={} gaps={} changes={:?}",
                self.frames, self.last_seq, self.gaps, self.changes
            )
            .into());
        }
        if pressure {
            let mut missing = 0;
            let expected = if self.rate { PAUSES.len() } else { 1 };
            if self.episodes.len() != expected {
                return Err("wrong number of pauses".into());
            }
            for (&(start, resume), &(target, _)) in self.episodes.iter().zip(&PAUSES) {
                if start != target + missing + capacity + 1 || resume <= start {
                    return Err("misplaced drop interval".into());
                }
                missing += resume - start;
            }
            if drops == 0
                || high != capacity
                || blocked == 0
                || first != self.gap_start
                || resumed != self.resumed
                || first != 257 + capacity
                || last != resumed - 1
                || resumed >= self.limit() - 128
                || missing != drops
            {
                return Err(format!("unexpected stall {end:?}").into());
            }
        } else if [drops, first, last, resumed] != [0; 4] {
            return Err("loss in normal IQ delivery".into());
        }
        Ok(())
    }
}
pub(super) fn receive(
    link: &mut (impl Read + Write),
    pressure: bool,
    filtered: bool,
) -> Result<[u32; 2]> {
    link.write_all(b"IQOPEN\n")?;
    link.flush()?;
    let mut granted = 32;
    let mut consumer = Consumer {
        rate: filtered,
        ..Consumer::default()
    };
    let mut started = None;
    let mut span = Duration::ZERO;
    let mut first_cut = 0;
    let mut pauses = PAUSES[..if filtered { PAUSES.len() } else { 1 }]
        .iter()
        .copied()
        .peekable();
    let mut buf = [0; BYTES];
    loop {
        link.read_exact(&mut buf)?;
        let t = Instant::now();
        match Packet::decode_mode(&buf, filtered).ok_or("IQ CRC or format failure")? {
            Packet::Data(f) => {
                if consumer.frames >= granted {
                    return Err("credit exceeded".into());
                }
                consumer.push(f)?;
                if started.is_none() {
                    first_cut = f.cut_us;
                }
                span = t.duration_since(*started.get_or_insert(t));
                if pressure
                    && let Some(&(target, ms)) = pauses.peek()
                    && granted == target
                {
                    if consumer.frames < target {
                        continue;
                    }
                    sleep(Duration::from_millis(ms));
                    pauses.next();
                }
                let remaining = granted - consumer.frames;
                if remaining <= 16 && f.sequence + remaining < consumer.limit() {
                    link.write_all(b"IQMORE\n")?;
                    link.flush()?;
                    granted += 16;
                }
            }
            Packet::End(end) => {
                consumer.finish(end, pressure)?;
                for (&(start, resume), &(target, ms)) in consumer.episodes.iter().zip(&PAUSES) {
                    println!(
                        "GAP after={target} pause_ms={ms} first={start} last={} resumed={resume} lost_pairs={}",
                        resume - 1,
                        (resume - start) * PAIRS as u32
                    );
                }
                let [
                    pairs,
                    elapsed,
                    selected,
                    drops,
                    _,
                    high,
                    first,
                    last,
                    resumed,
                    sent,
                    blocked,
                    ..,
                ] = end;
                let host_us = u64::try_from(span.as_micros())?;
                let board_us = consumer.previous_cut - first_cut;
                if host_us.abs_diff(u64::from(board_us)) > 100_000
                    || if filtered {
                        board_us.abs_diff((RATE_FRAMES - 1) * 2048) > 750
                    } else {
                        board_us < 1_800_000
                    }
                {
                    return Err("host span mismatch".into());
                }
                if filtered {
                    println!(
                        "FILTER stride={STRIDE} first={} last={} generated={} q=5 rf=0",
                        slos_ipc::delivery::START,
                        consumer.previous_first + WIDTH - STRIDE,
                        pairs / STRIDE - 3
                    );
                }
                let rate = u64::from(sent - 1) * PAIRS as u64 * 1_000_000 / host_us;
                println!(
                    "DELIVERY processed={pairs} selected={} delivered={} dropped={} frames={sent} high={high} capacity={CAPACITY} first_drop={first} last_drop={last} resumed={resumed} blocked_steps={blocked} host_us={host_us} board_us={board_us} pairs_per_s={rate} i_changes={} q_changes={} rf=0",
                    selected * PAIRS as u32,
                    sent * PAIRS as u32,
                    drops * PAIRS as u32,
                    consumer.changes[0],
                    consumer.changes[1]
                );
                buf.fill(0);
                std::hint::black_box(&buf);
                return Ok([pairs, elapsed]);
            }
        }
    }
}
pub(super) fn closed(link: &mut (impl Read + Write)) -> Result<()> {
    for key in ["IQOPEN", "IQMORE", "IQOPEN X", "IQSTART", "IQRAW"] {
        if ask(link, key.as_bytes())? != "ERR DENIED" {
            return Err("unexpected delivery command".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(sequence: u32, dropped: u32) -> Frame {
        let segment = 1023 + 2 * sequence;
        Frame {
            sequence,
            segment,
            dropped,
            first: (segment - 1) * 10240 + 1,
            cut_us: segment * 640,
            words: core::array::from_fn(|i| i as u32 * 1025),
        }
    }

    #[test]
    fn reject_invalid_order_accounting_and_time() {
        let mut c = Consumer::default();
        c.push(frame(1, 0)).unwrap();
        for f in [
            frame(1, 0),
            frame(3, 0),
            frame(2, 1),
            Frame {
                first: frame(2, 0).first + 300,
                ..frame(2, 0)
            },
            Frame {
                cut_us: frame(1, 0).cut_us,
                ..frame(2, 0)
            },
            Frame {
                first: frame(2, 0).first + 2000,
                cut_us: frame(2, 0).cut_us + 125,
                ..frame(2, 0)
            },
        ] {
            assert!(c.push(f).is_err());
        }
        c.push(frame(2, 0)).unwrap();
        assert_eq!(c.changes, [14, 14]);
    }

    #[test]
    fn reject_truncation_stuck_lane_and_false_summary() {
        let end = [41943040, 2621440, 1536, 0, 0, 1, 0, 0, 0, 1536, 0, 8, 8];
        let mut c = Consumer::default();
        let mut stuck = Consumer::default();
        for n in 1..=FRAMES {
            if n == FRAMES {
                assert!(c.finish(end, false).is_err());
            }
            let mut f = frame(n, 0);
            c.push(f).unwrap();
            for word in &mut f.words {
                *word = (*word & 1023) | 1024;
            }
            stuck.push(f).unwrap();
        }
        c.finish(end, false).unwrap();
        assert!(stuck.finish(end, false).is_err());
        assert!(c.finish(end, true).is_err());
        for i in 0..end.len() {
            let mut bad = end;
            bad[i] = u32::MAX;
            assert!(c.finish(bad, false).is_err(), "field {i}");
        }
    }

    #[test]
    fn require_exact_recovery_and_a_single_gap() {
        let end = [
            41943040, 2621440, 1536, 43, 0, 8, 265, 307, 308, 1493, 101, 8, 8,
        ];
        for split in [false, true] {
            let mut c = Consumer::default();
            let mut drops = 0;
            for n in 1..=FRAMES {
                if (265..=306).contains(&n) || n == 307 + u32::from(split) {
                    drops += 1;
                } else {
                    c.push(frame(n, drops)).unwrap();
                }
            }
            assert!(c.finish(end, false).is_err());
            assert_eq!(c.finish(end, true).is_ok(), !split);
            for i in 0..end.len() {
                let mut bad = end;
                bad[i] = u32::MAX;
                assert!(c.finish(bad, true).is_err(), "field {i}");
            }
        }
    }

    #[test]
    fn reproduce_delivery() {
        let mut totals = [0_u64; 3];
        for (trial, log) in [
            include_str!("../../verification/v17/delivery.txt"),
            include_str!("../../verification/v17/delivery2.txt"),
            include_str!("../../verification/v17/delivery3.txt"),
            include_str!("../../verification/v17/delivery4.txt"),
            include_str!("../../verification/v17/pressure.txt"),
            include_str!("../../verification/v17/pressure2.txt"),
            include_str!("../../verification/v17/pressure3.txt"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut lines = log.lines().filter_map(|s| s.strip_prefix("DELIVERY "));
            let line = lines.next().unwrap();
            assert!(lines.next().is_none() && log.lines().any(|s| s.starts_with("PASS ")));
            let v = |key: &str| {
                line.split_whitespace()
                    .filter_map(|s| s.split_once('='))
                    .find(|(k, _)| *k == key)
                    .unwrap()
                    .1
                    .parse::<u64>()
                    .unwrap()
            };
            let mut runs = log.lines().filter(|s| s.starts_with("RGLONG "));
            let run = runs.next().unwrap();
            assert_eq!(runs.next(), Some(run));
            let counters: Vec<_> = run
                .split_whitespace()
                .skip(1)
                .map(|s| s.parse::<u64>().unwrap())
                .collect();
            assert_eq!(&counters[..3], &[4096, 4094, v("processed")]);
            assert_eq!(&counters[6..], &[0, 0, 1, 4096, 7]);
            assert_eq!(v("selected"), u64::from(FRAMES) * PAIRS as u64);
            assert_eq!(v("selected"), v("delivered") + v("dropped"));
            assert_eq!(v("delivered"), v("frames") * PAIRS as u64);
            assert_eq!(v("capacity"), CAPACITY as u64);
            assert_eq!(v("rf"), 0);
            assert!(v("i_changes") > 0 && v("q_changes") > 0);
            assert!(v("board_us") >= 1_800_000 && v("board_us").abs_diff(v("host_us")) <= 100_000);
            assert_eq!(
                v("pairs_per_s"),
                (v("frames") - 1) * PAIRS as u64 * 1_000_000 / v("host_us")
            );
            if trial < 4 {
                assert_eq!(
                    [v("dropped"), v("first_drop"), v("last_drop"), v("resumed")],
                    [0; 4]
                );
                assert!((1..=v("capacity")).contains(&v("high")));
            } else {
                assert_eq!(v("high"), v("capacity"));
                assert!(v("blocked_steps") > 0);
                assert_eq!(v("first_drop"), 257 + v("capacity"));
                assert_eq!(v("last_drop") + 1, v("resumed"));
                assert_eq!(
                    v("dropped"),
                    (v("resumed") - v("first_drop")) * PAIRS as u64
                );
            }
            for (sum, key) in totals.iter_mut().zip(["selected", "delivered", "dropped"]) {
                *sum += v(key);
            }
        }
        let closed = include_str!("../../verification/v17/closed.txt");
        assert!(
            closed
                .lines()
                .any(|s| s == "CLOSED subscribed=0 unsolicited_bytes=0")
        );
        assert!(closed.lines().any(|s| s.starts_with("PASS ")));
        assert!(!closed.contains("DELIVERY "));
        println!("selected/delivered/dropped {totals:?}");
    }

    #[test]
    fn reject_filtered_position_cut_and_false_gap() {
        use slos_ipc::delivery::endpoint;
        let mut c = Consumer {
            rate: true,
            ..Consumer::default()
        };
        for k in 1..=RATE_FRAMES {
            let first = endpoint(k).unwrap();
            let segment = (first + WIDTH - STRIDE).div_ceil(10240);
            let f = Frame {
                sequence: k,
                first,
                segment,
                cut_us: segment * 640,
                dropped: 0,
                words: core::array::from_fn(|j| j as u32 * 65537),
            };
            for bad in [
                Frame {
                    cut_us: f.cut_us + 2000,
                    ..f
                },
                Frame {
                    first: first + 1,
                    ..f
                },
                Frame { dropped: 1, ..f },
            ] {
                assert!(c.push(bad).is_err());
            }
            c.push(f).unwrap();
        }
        let end = [
            RATE_SEGMENTS * 10240,
            RATE_SEGMENTS * 640,
            RATE_FRAMES,
            0,
            0,
            1,
            0,
            0,
            0,
            RATE_FRAMES,
            0,
            8,
            8,
        ];
        c.finish(end, false).unwrap();
        assert!(c.finish(end, true).is_err());
    }

    #[test]
    fn six_independent_stalls_need_six_correct_recoveries() {
        let mut c = Consumer {
            rate: true,
            ..Consumer::default()
        };
        let mut lost = 0;
        for k in 1..=RATE_FRAMES {
            if (265..289).contains(&k)
                || (1569..1581).contains(&k)
                || (3117..3153).contains(&k)
                || (3409..3429).contains(&k)
                || (3685..3701).contains(&k)
                || (3957..3981).contains(&k)
            {
                lost += 1;
                continue;
            }
            let first = slos_ipc::delivery::endpoint(k).unwrap();
            let segment = (first + WIDTH - STRIDE).div_ceil(10240);
            c.push(Frame {
                sequence: k,
                segment,
                first,
                cut_us: segment * 640,
                dropped: lost,
                words: core::array::from_fn(|j| j as u32 * 65537),
            })
            .unwrap();
        }
        let end = [
            167772160,
            10485760,
            RATE_FRAMES,
            132,
            0,
            8,
            265,
            3980,
            3981,
            RATE_FRAMES - 132,
            300,
            8,
            8,
        ];
        c.finish(end, true).unwrap();
        assert!(c.finish(end, false).is_err());
        c.episodes[1] = (1570, 1582);
        assert!(c.finish(end, true).is_err());
        c.episodes.remove(1);
        assert!(c.finish(end, true).is_err());
    }
}
