//! Fixed XIAO C6 path experiment. Only accepts the all-zero negative
//! control signature. A different observation needs independent review.
pub fn negative_control(row: &str, index: usize) -> Option<()> {
    let mut fields = row
        .strip_prefix("C6P ")?
        .strip_suffix(" rf=0")?
        .split_ascii_whitespace();
    let mut r = [0u32; 17];
    for v in &mut r {
        *v = fields.next()?.parse().ok()?;
    }
    let source = match index {
        0..=5 => 15,
        6..=21 => index as u32 - 6,
        _ => return None,
    };
    let cfg = match index {
        0 => 0,
        1 | 2 => 1,
        4 => 3,
        _ => 2,
    };
    let (stage, time, n) = if source == 15 {
        (3, 60..=72, 1024)
    } else {
        (2, 2000..=2010, 0)
    };
    (fields.next().is_none()
        && time.contains(&r[4])
        && r == [
            stage,
            99328,
            794688,
            source << 15,
            r[4],
            n,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            cfg,
            if cfg == 3 { 2 } else { 0 },
            2,
            0,
        ])
    .then_some(())
}

#[test]
fn rejects_wrong_order_or_changed_evidence() {
    let r = "C6P 3 99328 794688 491520 66 1024 0 0 0 0 0 0 0 3 2 2 0 rf=0";
    negative_control(r, 4).unwrap();
    assert!(negative_control(r, 3).is_none());
    extern crate alloc;
    for i in 0..17 {
        let mut parts: alloc::vec::Vec<_> = r.split_whitespace().collect();
        parts[i + 1] = "999999";
        assert!(negative_control(&parts.join(" "), 4).is_none());
    }
    let t = "C6P 2 99328 794688 0 2001 0 0 0 0 0 0 0 0 2 0 2 0 rf=0";
    negative_control(t, 6).unwrap();
    assert!(negative_control(t, 7).is_none());
    assert!(negative_control(t, 22).is_none());
    assert!(negative_control(&t.replace("2001 0", "2001 1"), 6).is_none());
}

/// Check a frozen negative result. The two lengths at divider field 3
/// measure incremental transfer time independently of fixed startup cost.
/// Rows are never interpreted as RF, even when every deadline passes.
pub fn clock_controls<'a>(mut rows: impl Iterator<Item = &'a str>) -> Option<[u32; 9]> {
    let mut deltas = [0; 9];
    for (i, d) in deltas.iter_mut().enumerate() {
        let profile = i as u32 + 3;
        let slow = matches!(profile, 6 | 7);
        let mask = [
            97791, 1670655, 16350719, 16350719, 97791, 97791, 97280, 67071, 66560,
        ][i];
        let gate = if slow { 0x80000000 } else { 0x80200000 };
        let mut times = [0; 4];
        for (j, us) in times.iter_mut().enumerate() {
            let (n, div) = [(1024, 3), (4096, 3), (1024, 1), (1024, 0)][j];
            let mut words = rows
                .next()?
                .strip_prefix("C6C ")?
                .strip_suffix(" rf=0")?
                .split_ascii_whitespace();
            let mut r = [0u32; 17];
            for v in &mut r {
                *v = words.next()?.parse().ok()?;
            }
            *us = r[4];
            let nominal = if slow {
                [162, 642, 66, 34]
            } else {
                [66, 258, 28, 15]
            };
            if words.next().is_some()
                || us.abs_diff(nominal[j]) > 4
                || r != [
                    3,
                    n | (div << 15),
                    794688,
                    491520,
                    *us,
                    n,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    profile,
                    mask,
                    mask,
                    gate,
                    0x03039663,
                ]
            {
                return None;
            }
        }
        *d = times[1].checked_sub(times[0])?;
        if d.abs_diff(if slow { 480 } else { 192 }) > 3 {
            return None;
        }
    }
    rows.next().is_none().then_some(deltas)
}

/// Verify this particular negative experiment, not a general RF detector.
/// Reject a changed result so it can be investigated independently.
pub fn sense_controls<'a>(mut rows: impl Iterator<Item = &'a str>) -> Option<[u32; 8]> {
    let mut elapsed = [0; 8];
    for (i, t) in elapsed.iter_mut().enumerate() {
        let mut fields = rows
            .next()?
            .strip_prefix("C6R ")?
            .strip_suffix(" rf=0")?
            .split_ascii_whitespace();
        let mut r = [0u32; 17];
        for v in &mut r {
            *v = fields.next()?.parse().ok()?;
        }
        *t = r[14];
        if fields.next().is_some()
            || r[4].abs_diff(66) > 4
            || !(2000..=2010).contains(t)
            || r != [
                3,
                99328,
                794688,
                491520,
                r[4],
                1024,
                0,
                0,
                0,
                0,
                0,
                0,
                i as u32 + 12,
                16,
                *t,
                0,
                0x7f7f,
            ]
        {
            return None;
        }
    }
    rows.next().is_none().then_some(elapsed)
}

/// Accept only the experimentally observed reset/clock signature.
/// Fixed nonzero is not input activity. Any new behaviour requires review.
pub fn gate_controls<'a>(mut rows: impl Iterator<Item = &'a str>) -> Option<[u32; 26]> {
    let mut elapsed = [0; 26];
    for (i, t) in elapsed.iter_mut().enumerate() {
        let mut fields = rows
            .next()?
            .strip_prefix("C6G ")?
            .strip_suffix(" rf=0")?
            .split_ascii_whitespace();
        let mut r = [0u32; 17];
        for v in &mut r {
            *v = fields.next()?.parse().ok()?;
        }
        *t = r[14];
        let profile = i as u32 + 44;
        let route = if (52..=67).contains(&profile) {
            profile - 52
        } else {
            15
        };
        let done = route == 15;
        let clock = matches!(profile, 46 | 47 | 52..=67);
        let constant = matches!(profile, 46..=49 | 67);
        let time_ok = if done {
            r[4].abs_diff(66) <= 4
        } else {
            (2000..=2010).contains(&r[4])
        };
        if fields.next().is_some()
            || !time_ok
            || !(2000..=2010).contains(t)
            || r != [
                if done { 3 } else { 2 },
                99328,
                794688,
                route << 15,
                r[4],
                1024 * u32::from(done),
                0,
                0,
                0,
                1024 * u32::from(constant),
                0,
                0,
                profile,
                if clock { 112 } else { 16 },
                *t,
                0,
                0x7f7f,
            ]
        {
            return None;
        }
    }
    rows.next().is_none().then_some(elapsed)
}

/// Validate both lengths, including zero endpoints and fixed negative controls.
/// Counts are changes between adjacent digital words, never RF attribution.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct BusReport {
    pub changes: [u32; 2],
    pub max_span: [u32; 2],
    pub written: u32,
    pub varying_words: u32,
}
/// Historical v25 reports record the old ROM slots and activity mask.
pub fn bus_controls<'a>(rows: impl Iterator<Item = &'a str>) -> Option<BusReport> {
    check_bus(rows, false)
}
/// v26 checks the active selector readback as well as the old ROM slots.
pub fn mapped_controls<'a>(rows: impl Iterator<Item = &'a str>) -> Option<BusReport> {
    check_bus(rows, true)
}
fn check_bus<'a>(mut rows: impl Iterator<Item = &'a str>, mapped: bool) -> Option<BusReport> {
    let mut report = BusReport::default();
    for n in [1024u32, 4096] {
        for profile in 70..=85 {
            let mut fields = rows
                .next()?
                .strip_prefix("C6B ")?
                .strip_suffix(" rf=0")?
                .split_ascii_whitespace();
            let mut r = [0u32; 17];
            for v in &mut r {
                *v = fields.next()?.parse().ok()?;
            }
            let clock = matches!(profile, 71..=84);
            let varying = matches!(profile, 79..=82);
            let adc = match profile {
                72 | 81 => 2,
                73 | 82 => 3,
                _ => 0,
            };
            let flags = 16
                | (u32::from(clock) * 96)
                | (adc << 7)
                | (u32::from(matches!(profile, 75..=84)) << 28)
                | (u32::from(matches!(profile, 78..=84)) << 27);
            if fields.next().is_some()
                || r[4].abs_diff(n / 16 + 2) > 4
                || !(2000..=2010).contains(&r[14])
                || r[16] & 65535 != 0x7f7f
                || r != [
                    3,
                    n | (3 << 15),
                    794688,
                    15 << 15,
                    r[4],
                    n,
                    r[6],
                    r[7],
                    0,
                    n * u32::from(clock),
                    0,
                    0,
                    profile,
                    flags,
                    r[14],
                    if mapped {
                        crate::c6_signal::selector(profile)?
                    } else {
                        0
                    },
                    r[16],
                ]
            {
                return None;
            }
            for lane in 0..2 {
                let changes = r[6 + lane];
                let span = (r[16] >> (16 + 8 * lane)) & 255;
                if changes >= n || (changes != 0) != varying || (span != 0) != varying {
                    return None;
                }
                report.changes[lane] += changes;
                report.max_span[lane] = report.max_span[lane].max(span);
            }
            report.written += n;
            if varying {
                report.varying_words += n;
            }
        }
    }
    rows.next().is_none().then_some(report)
}
