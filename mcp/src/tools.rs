use serde_json::{Value, json};
use slos_ipc::delivery::{CAPACITY, Fifo, Frame, PAIRS, RATE_FRAMES, STRIDE, WIDTH, endpoint};
use slos_rt::decimate::{Filter, STEP};
pub(crate) type Result<T> = std::result::Result<T, &'static str>;

pub fn list() -> Vec<Value> {
    let mut tools = Vec::new();
    for (name, description, properties, required) in [
        (
            "slos_info",
            "SLOS build, sample format and evidence limits.",
            json!({}),
            json!([]),
        ),
        (
            "slos_filter_response",
            "Run the Rust decimator on a synthetic complex tone. ratio is frequency divided by the output rate.",
            json!({"ratio":{"type":"number","minimum":0,"maximum":2048}}),
            json!(["ratio"]),
        ),
        (
            "slos_queue_trial",
            "Simulate withholding service for a number of frames after frame 256. No wall-clock model.",
            json!({"pause_frames":{"type":"integer","minimum":0,"maximum":512}}),
            json!(["pause_frames"]),
        ),
        (
            "slos_sweep",
            "Run 64 base tones and five controls each for harmonics 8, 16, 32 and 64 on this host and measure gain. One tick is 1/16 of output rate.",
            json!({}),
            json!([]),
        ),
        (
            "slos_c6_boundary",
            "Audit the 12 public BBGATE/BBPRE/BBPOST rows of one C6 sync6 run. No credentials, raw packets, files or device access. Counters alone cannot verify RF.",
            json!({"rows":{"type":"array","minItems":12,"maxItems":12,"items":{"type":"string","maxLength":207}}}),
            json!(["rows"]),
        ),
        (
            "slos_c6_verify",
            "Run a host-only synthetic DSSS data link and replay C6 READY order and RX buffer restoration at four checkpoints. Replay early queue publication, passive filter restoration and per-frame interface mask counts. Replay targeted C6 beacons, vendor callback counts and pure Rust DMA/FCS separately. Replay the independent vendor WPA2/DHCP receipt separately from pure Rust receiver controls and shared ranking. Replay opposite C6 preset orders, RX queue observations and DSSS stage times. Replay C6 gain release order, deferred sweeps, historical differences, SRAM outliers and fixed DSSS costs. Replay C6 SRAM selection, cycle decimation, independent descriptor, length and FCS checks and cached DSSS timings. Replay C6 route rotations, lane statistics, three burst searches and normal restore. Replay C6 untuned selector, Wi-Fi gate, clock and MAC-ready comparisons plus ranked burst timings. Replay digital cursor rates, exact word periods and isolated burst timing. Replay separate synthetic DSSS tests and two cold-start RX end surveys. Replay C6 CCA timer edges, 79 gain projections and RX status across three RAM loads. Replay six C6 receiver clock and AGC profiles after operator-reported power removal. Replay separate C6 vendor passive scans and SLOS pre/post receiver observations. Verify staging ports and receiver limit recovery. Replay C6 gain index response, reference recovery, channel 6 beacon counts and comparator samples. Verify C6 synthesizer divider and NRX readback (lock unknown), receiver off/on controls and beacon counts, digital MAC readiness and RX queue readbacks, USB 802.11 data frame summaries (no air link), HP and LP telemetry, digital windows, clock, path, RX selectors, circular cursor, two-bank handoff, LP queue loss, four-batch recovery checkpoints, FE clock controls and accumulator comparisons, RX latch trials, prefilter, block sums and synthetic controls, ABBA, estimator, USB backpressure and watchdog evidence. No live device access.",
            json!({}),
            json!([]),
        ),
        (
            "slos_verify",
            "Recalculate counters from the embedded 0.0.19 and 0.0.26 S3 hardware logs. No live device access.",
            json!({}),
            json!([]),
        ),
    ] {
        tools.push(json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
        "annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}}));
    }
    tools
}

pub fn call(name: &str, args: &Value) -> Result<Value> {
    let len = args.as_object().ok_or("expected object")?.len();
    match name {
        "slos_info" if len == 0 => Ok(
            json!({"version":env!("CARGO_PKG_VERSION"),"stride":STEP,"frames":RATE_FRAMES,
            "pairs_per_frame":PAIRS,"capacity_frames":CAPACITY,"format":"signed i16 I,Q with 5 fractional bits",
            "rf_verified":false,"device_access":false,"source":"compiled configuration"}),
        ),
        "slos_filter_response" if len == 1 => {
            let ratio = args["ratio"]
                .as_f64()
                .filter(|r| (0.0..=2048.0).contains(r))
                .ok_or("ratio outside 0..2048")?;
            tone(ratio)
        }
        "slos_queue_trial" if len == 1 => {
            let pause = args["pause_frames"]
                .as_u64()
                .filter(|v| *v <= 512)
                .ok_or("pause_frames must be an integer from 0 to 512")?;
            queue(pause as u32)
        }
        "slos_c6_boundary" if len == 1 => {
            let rows = args["rows"]
                .as_array()
                .filter(|x| x.len() == 12)
                .ok_or("expected four groups of three rows")?;
            let mut lines = [""; 12];
            for (dest, src) in lines.iter_mut().zip(rows) {
                *dest = src
                    .as_str()
                    .filter(|s| {
                        s.len() <= 207
                            && s.bytes()
                                .all(|b| b == b' ' || b.is_ascii_uppercase() || b.is_ascii_digit())
                    })
                    .ok_or("expected one aggregate row")?;
            }
            boundary(lines)
        }
        "slos_c6_verify" if len == 0 => crate::c6::verify(),
        "slos_sweep" if len == 0 => Ok(sweep()),
        "slos_verify" if len == 0 => crate::evidence::verify(),
        "slos_info"
        | "slos_filter_response"
        | "slos_queue_trial"
        | "slos_verify"
        | "slos_c6_boundary"
        | "slos_c6_verify"
        | "slos_sweep" => Err("unexpected parameters"),
        _ => Err("unknown tool"),
    }
}

fn tone(ratio: f64) -> Result<Value> {
    const MARK: u32 = 0xd96a99c3;
    let mut filter = Filter::default();
    let mut bank = vec![MARK; 16384];
    let mut energy = 0u64;
    let mut outputs = 0u32;
    for j in 0..32 {
        let start = j * 10240;
        for k in start..start + 10240 {
            let (q, i) = (std::f64::consts::TAU * ratio * k as f64 / f64::from(STEP)).sin_cos();
            let encode = |x: f64| (x * 480.).round() as i32 as u32 & 1023;
            bank[k % 16384] = encode(i) | (encode(q) << 10);
        }
        filter
            .consume(
                &mut bank,
                (start % 16384) as u32,
                ((start + 10240) % 16384) as u32,
                MARK,
                |_, w| {
                    for x in [w as i16, (w >> 16) as i16] {
                        energy += i64::from(x).pow(2) as u64;
                    }
                    outputs += 1;
                },
            )
            .ok_or("filter rejected input")?;
    }
    let rms = (energy as f64 / f64::from(outputs)).sqrt() / 15360.;
    Ok(
        json!({"source":"synthetic","ratio":ratio,"input_pairs":filter.consumed(),"output_pairs":outputs,
        "gain":rms,"stride":STEP,"rf_verified":false}),
    )
}

fn queue(pause: u32) -> Result<Value> {
    let mut fifo = Fifo::<true>::default();
    let mut sent = 0u32;
    for seq in 1..=RATE_FRAMES {
        let first = endpoint(seq).ok_or("sequence")?;
        let segment = (first + WIDTH - STRIDE).div_ceil(10240);
        fifo.offer(Frame {
            sequence: seq,
            first,
            segment,
            cut_us: segment * 640,
            ..Frame::default()
        })
        .ok_or("frame rejected")?;
        if seq <= 256 || seq >= 256 + pause {
            while fifo.pop().is_some() {
                sent += 1;
            }
        }
    }
    let [selected, lost, left, peak, first, last, resumed] = fifo.counters();
    if left != 0 || selected != sent + lost {
        return Err("accounting");
    }
    Ok(
        json!({"source":"simulation","selected_frames":selected,"sent_frames":sent,"dropped_frames":lost,"high":peak,"first_drop":first,"last_drop":last,"resumed":resumed}),
    )
}

fn sweep() -> Value {
    use slos_vectors::{OUTPUTS, TONES, energy, run};
    let mut bank = vec![0; 16384];
    let mut worst = 0.0_f64;
    let mut points = Vec::new();
    for tick in 1..=TONES {
        let trace = run(tick, bank.as_mut_slice().try_into().unwrap());
        let gain = (energy(&trace) as f64 / OUTPUTS as f64).sqrt() / 15360.;
        if tick >= 14 && (tick % 16 <= 2 || tick % 16 >= 14) {
            worst = worst.max(gain);
        }
        points.push(gain);
    }
    let mut band = |cases: core::ops::RangeInclusive<u32>| {
        cases
            .map(|case| {
                let trace = run(case, bank.as_mut_slice().try_into().unwrap());
                (energy(&trace) as f64 / OUTPUTS as f64).sqrt() / 15360.
            })
            .collect::<Vec<_>>()
    };
    let eighth = band(65..=69);
    let sixteenth = band(74..=78);
    let fine = band(93..=97);
    let fine_peak = fine.iter().copied().fold(0.0_f64, f64::max);
    let band64 = band(88..=92);
    let peak64 = band64.iter().copied().fold(0.0_f64, f64::max);
    let band32 = band(83..=87);
    let peak32 = band32.iter().copied().fold(0.0_f64, f64::max);
    let peak16 = sixteenth.iter().copied().fold(0.0_f64, f64::max);
    let peak = eighth.iter().copied().fold(0.0_f64, f64::max);
    json!({"interpolated_gain":fine,"interpolated_peak":fine_peak,"sixty_fourth_gain":band64,"sixty_fourth_first_tick":1022,"sixty_fourth_peak":peak64,"thirty_second_gain":band32,"thirty_second_first_tick":510,"thirty_second_peak":peak32,"sixteenth_first_tick":254,"sixteenth_gain":sixteenth,"sixteenth_peak":peak16,"eighth_first_tick":126,"eighth_gain":eighth,"eighth_peak":peak,"source":"synthetic integer vectors","first_tick":1,"ticks_per_output_rate":16,
        "gain":points,"peak_folded_gain_over_sampled_bins":worst,"rf_verified":false})
}

pub(crate) fn boundary(lines: [&str; 12]) -> Result<Value> {
    boundary_for(lines, false)
}
pub(crate) fn boundary_for(lines: [&str; 12], clock: bool) -> Result<Value> {
    use slos_rt::c6_sync::NAMES;
    let verify = if clock {
        slos_rt::c6_sync::verify_clock
    } else {
        slos_rt::c6_sync::verify
    };
    let mut windows = Vec::new();
    for (i, group) in lines.as_chunks::<3>().0.iter().enumerate() {
        let audit = verify(*group, i).ok_or("invalid C6 counter row or order")?;
        let fields: Vec<_> = NAMES
            .into_iter()
            .enumerate()
            .map(|(j, name)| {
                let pair = |x: u32| [x & 65535, x >> 16];
                json!({"name":name,"pre":pair(audit.before[j]),"post":pair(audit.after[j]),
                "changed":audit.changed&(1<<j)!=0,"ambiguous":audit.ambiguous&(1<<j)!=0})
            })
            .collect();
        windows.push(json!({"window":i,"bb_reset":audit.controls[1]==256,
            "power":[audit.controls[3],audit.controls[4]],"bb_config":&audit.controls[5..7],
            "counter_control":&audit.controls[7..],"fields":fields}));
    }
    Ok(
        json!({"windows":windows,"live_access":false,"counter_enable_verified":false,
        "phy_sync_verified":false,"rf_verified":false,"source":"supplied aggregate rows"}),
    )
}
