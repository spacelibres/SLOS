//! C6 after power removal. Offline checks cannot attest that power was removed.
use crate::{
    c6_bank,
    c6_reference::{Trial, fields, parse},
    c6_synth, c6_wifi,
};
#[derive(Debug, PartialEq, Eq)]
pub struct Audit {
    pub path: [[u32; 12]; 4],
    pub trial: Trial,
    pub front: c6_wifi::FrontAudit,
}
pub fn first(mode: &str) -> Option<u32> {
    match mode {
        "sync6" | "ckgen6" | "hold6" | "live6" | "free6" | "fe6" | "analog6" | "index6"
        | "reverse6" | "bbadc6" | "rate6" | "speed6" | "edge6" | "flip6" | "rfpath6" | "bbseq6"
        | "bbrev6" | "bbread6" | "iqctrl6" | "iqstep6" | "gaincode6" | "pbus6" | "rfsel6"
        | "aux6" | "cfg6" | "track6" | "sdm6" | "noise6" | "stream6" | "pace6" => Some(23),
        "ready6" | "buf6" => Some(21),
        "queue6" => Some(19),
        "beacon6" => Some(17),
        "auto6" => Some(13),
        "swap6" => Some(15),
        "direct6" => Some(9),
        "preset6" => Some(11),
        "focus46" => Some(5),
        "quiet6" => Some(7),
        "cold6" => Some(0),
        "clock6" => Some(2),
        "agc6" | "meter6" | "span6" | "tap6" | "split6" => Some(4),
        _ => None,
    }
}
pub fn verify(mode: &str, paths: [&str; 4], rows: [&str; 8], phy: [&str; 4]) -> Option<Audit> {
    let start = first(mode)?;
    let mut enabled = [start, start + 1].map(|p| if p < 3 { 0x8d } else { 0x81 });
    if mode == "hold6" {
        enabled[1] = 0xf1;
    }
    if matches!(
        mode,
        "gaincode6"
            | "pbus6"
            | "rfsel6"
            | "aux6"
            | "cfg6"
            | "track6"
            | "sdm6"
            | "noise6"
            | "stream6"
            | "pace6"
    ) {
        enabled =
            [23, 24].map(|p| crate::c6_agc_watch::gate(crate::c6_agc_watch::release(mode, p)));
    }
    let front = c6_wifi::verify_controls(phy, enabled, 0)?;
    let mut path = [[0; 12]; 4];
    for (i, line) in paths.into_iter().enumerate() {
        let a: [u32; 12] = fields(line, "PATH", i)?;
        let p = match i {
            1 => start,
            2 => start + 1,
            _ => 255,
        };
        if a[..5] != [p, 0, 0, 1, 250]
            || a[5] > a[6]
            || a[6] > 255
            || a[7] > 250
            || a[8] > 65535
            || a[10] > 250
            || a[11] > 250
        {
            return None;
        }
        let status = phy[i]
            .split_ascii_whitespace()
            .nth(24)?
            .parse::<u32>()
            .ok()?;
        if status == 0 && (a[10] != 0 || a[11] != 0) {
            return None;
        }
        path[i] = a;
    }
    let mut steps = [[0; 4]; 2];
    let mut channel6 = 0;
    let mut window = |i: usize| {
        let p = start + i as u32;
        let offset = 4 * i;
        let samples = [
            parse(rows[offset], i + 1, 0)?,
            parse(rows[offset + 1], i + 1, 1)?,
            parse(rows[offset + 2], i + 1, 2)?,
        ];
        let [a, b, c, d, mask] = fields(
            rows[offset + 3],
            if start >= 9 { "SETUP" } else { "STEP" },
            i + 1,
        )?;
        let beacons = phy[i + 1]
            .split_ascii_whitespace()
            .nth(5)?
            .parse::<u32>()
            .ok()?;
        let returned = phy[i + 1]
            .split_ascii_whitespace()
            .nth(24)?
            .parse::<u32>()
            .ok()?;
        // Gain RAM can vary with power removal. Check the round trip and
        // reproducibility within a boot without imposing a previous SRAM image.
        if start >= 13 {
            // In reset-limit trials a marks manual gating, not a selector write.
            if a != if start >= 17 {
                0
            } else {
                i as u32 ^ u32::from(start == 15)
            } || (b | c | d) > 0x3ffff
                || mask & !beacons != 0
            {
                return None;
            }
        } else if start >= 9 {
            // Explicit write flag, before/after the optional pair, then after tuning.
            if a != (i as u32 ^ u32::from(start == 11))
                || b != 0
                || c != a * 201472
                || d > 0x3ffff
                || mask & !beacons != 0
            {
                return None;
            }
        } else if a != d
            || a == b
            || a == c
            || b == c
            || [a, b, c].iter().any(|v| *v > 0x3ffff)
            || (i == 1 && steps[0] != [a, b, c, d])
            || mask & !beacons != 0
        {
            return None;
        }
        channel6 += mask.count_ones();
        steps[i] = [a, b, c, d];
        // NEXT and LAST are sampled in that order. The finite chain can
        // skip an intermediate observation, but never reloads during RX.
        let mut previous = 0;
        for s in samples {
            let progress = match s.queue {
                13 => 0, // NEXT present, no LAST
                29 => 1, // NEXT and LAST present
                21 => 2, // exhausted
                _ => return None,
            };
            let forced = match p {
                0 => 131071,
                1 => 98303,
                _ => 97791,
            };
            let [enable, force] = crate::c6_clock::active(mode, i + 1).unwrap_or([131071, forced]);
            if s.power
                != if matches!(
                    mode,
                    "hold6"
                        | "live6"
                        | "free6"
                        | "fe6"
                        | "analog6"
                        | "index6"
                        | "reverse6"
                        | "bbadc6"
                        | "rate6"
                        | "speed6"
                        | "edge6"
                        | "flip6"
                        | "rfpath6"
                        | "bbseq6"
                        | "bbrev6"
                        | "bbread6"
                        | "iqctrl6"
                        | "iqstep6"
                        | "gaincode6"
                        | "pbus6"
                        | "rfsel6"
                        | "aux6"
                        | "cfg6"
                        | "track6"
                        | "sdm6"
                        | "noise6"
                        | "stream6"
                        | "pace6"
                ) || (mode == "ckgen6" && i == 1)
                {
                    14
                } else {
                    10
                }
                || s.clocks != enable
                || s.forced != force
                || s.control
                    != if matches!(
                        mode,
                        "gaincode6"
                            | "pbus6"
                            | "rfsel6"
                            | "aux6"
                            | "cfg6"
                            | "track6"
                            | "sdm6"
                            | "noise6"
                            | "stream6"
                            | "pace6"
                    ) || (mode == "hold6" && i == 1)
                    {
                        crate::c6_agc_watch::control(crate::c6_agc_watch::release(
                            mode,
                            23 + i as u32,
                        ))
                    } else if p < 3 {
                        75
                    } else {
                        72
                    }
                || (mode == "hold6" && i == 1 && s.selectors != 201472)
                || (matches!(
                    mode,
                    "gaincode6"
                        | "pbus6"
                        | "rfsel6"
                        | "aux6"
                        | "cfg6"
                        | "track6"
                        | "sdm6"
                        | "noise6"
                        | "stream6"
                        | "pace6"
                ) && Some(s.selectors) != crate::c6_gain_plan::for_window(mode, i + 1))
                || s.nrx != c6_synth::NRX6
                || s.limits
                    != if !(4..13).contains(&p) && p < 18 {
                        c6_bank::BASE
                    } else {
                        c6_bank::LIMITS
                    }
                || s.agc
                    != if (5..=12).contains(&p) || p >= 18 {
                        1028
                    } else {
                        0
                    }
                || progress < previous
                || progress > (returned & 3).count_ones()
            {
                return None;
            }
            previous = progress;
        }
        Some(samples)
    };
    let samples = [window(0)?, window(1)?];
    Some(Audit {
        path,
        trial: Trial {
            steps,
            samples,
            channel6,
        },
        front,
    })
}
