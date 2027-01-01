//! Compare actual CCA timing and FE response projections across complete boots.
pub(super) mod analog;
pub(super) mod bbadc;
pub(super) mod bbseq;
pub(super) mod digital;
pub(super) mod gain_plan;
pub(super) mod hold;
pub(super) mod index;
pub(super) mod iq;
pub(super) mod pbus;
pub(super) mod rfpath;
use crate::tools::Result;
use serde_json::{Value, json};
use slos_rt::{c6_cold, c6_meter, c6_synth};

const LOGS: [(&str, &str, &str); 3] = [
    (
        "meter6",
        "meter6",
        include_str!("../../../verification/v40/c6-meter6.txt"),
    ),
    (
        "span6",
        "span6",
        include_str!("../../../verification/v40/c6-span6.txt"),
    ),
    (
        "meter6",
        "repeat",
        include_str!("../../../verification/v40/c6-repeat.txt"),
    ),
];

fn trial(mode: &str, name: &str, log: &str) -> Result<(c6_meter::Audit, Value)> {
    replay(mode, name, log, 40)
}

fn replay(mode: &str, name: &str, log: &str, version: u8) -> Result<(c6_meter::Audit, Value)> {
    let mut lines = log.lines();
    if lines.next() != Some(format!("SLOS C6 0.0.{version} {mode} 1000 rf=0").as_str()) {
        return Err("meter header");
    }
    let survey = if matches!(version, 44..=46) && mode == "split6" {
        let routes = if version == 46 {
            focus(&mut lines)?
        } else if version == 45 {
            paths45(&mut lines)?
        } else {
            routes44(&mut lines)?
        };
        let mut s = split_survey(&mut lines)?;
        s["routes"] = routes;
        Some(s)
    } else if version == 43 {
        Some(split_survey(&mut lines)?)
    } else if version == 42 {
        Some(taps(&mut lines)?)
    } else {
        None
    };
    let indexed = matches!(mode, "index6" | "reverse6") && version == 62;
    let mut receipts = Vec::new();
    if indexed {
        for i in 1..=2 {
            let v = slos_rt::c6_index::verify(lines.next().ok_or("missing index")?, mode, i)
                .ok_or("gain index readbacks")?;
            receipts.push(v);
        }
    }
    let adc = matches!(
        (mode, version),
        ("bbadc6" | "rate6", 63) | ("speed6" | "pace6", 76) | ("edge6" | "flip6", 77)
    );
    let mut adc_rows = Vec::new();
    if adc {
        for i in 1..=2 {
            adc_rows.push(
                slos_rt::c6_bbadc::verify(lines.next().ok_or("missing ADC receipt")?, mode, i)
                    .ok_or("ADC rate or restore")?,
            );
        }
    }
    let rf = mode == "rfpath6" && version == 64;
    let snapshots = if rf {
        Some(rfpath::capture(&mut lines, log)?)
    } else {
        None
    };
    let sequence = matches!(mode, "bbseq6" | "bbrev6") && version == 65;
    let mut gates65 = Vec::new();
    if sequence {
        for i in 0..4 {
            let gate = lines.next().ok_or("missing digital gate")?;
            let inputs = lines.next().ok_or("missing input controls")?;
            gates65
                .push(slos_rt::c6_bbseq::verify([gate, inputs], mode, i).ok_or("enable sequence")?);
        }
    }
    let iq = version == 67 && matches!(mode, "iqctrl6" | "iqstep6");
    let mut receipts67 = Vec::new();
    let mut routes = Vec::new();
    if iq {
        for i in 1..=2 {
            receipts67.push(
                slos_rt::c6_iq_trial::verify(lines.next().ok_or("missing RX IQ receipt")?, mode, i)
                    .ok_or("RX IQ stages or restoration")?,
            );
        }
    }
    let mut watch = Vec::new();
    let mut edges = Vec::new();
    if matches!(mode, "edge6" | "flip6") && version == 77 {
        use slos_rt::c6_edge::{selected, verify};
        for i in 1..=2 {
            let row = verify(lines.next().ok_or("missing ADC edge")?, mode, i)
                .ok_or("invalid ADC edge")?;
            edges.push(
                json!({"pulse":selected(mode,i),"states":&row[..4],"wait_us":&row[4..6],
                "polls":row[6],"drift":row[7],"tail":row[8],"writes":row[9]}),
            );
        }
    }
    let mut flow = Vec::new();
    if matches!(
        (mode, version),
        ("stream6", 75) | ("speed6" | "pace6", 76) | ("edge6" | "flip6", 77)
    ) {
        use slos_rt::{c6_stream::parse, window::signed10};
        for i in 0..4 {
            let r = parse(lines.next().ok_or("missing FLOW")?, i).ok_or("invalid FLOW")?;
            let constant = (r[20] == 0).then(|| [signed10(r[26]), signed10(r[26] >> 10)]);
            flow.push(
                json!({"owner":r[0],"start_us":r[1],"elapsed_us":r[2],"done":r[3]==1,
                "polls":r[4],"cursor_changes":r[5],"peak":r[6],"rx_ctl_edges":r[7],
                "restored":r[8]==1,"guard_changes":r[9],"erase_errors":r[10],
                "written":r[11],"nonzero_low":r[12],"changes":&r[13..15],"spans":&r[15..17],
                "rails":r[17],"nonzero_high":r[18],"upper_changes":r[19],"low_changed_mask":r[20],
                "equal_bytes":r[21],"quarter_changes":&r[22..26],"word_and":r[26],"word_or":r[27],
                "constant_signed10":constant,"upper_changed_mask":(r[26]^r[27])>>20,
                "upper_mismatches":&r[28..]}),
            );
        }
    }
    let mut noise = Vec::new();
    if matches!(
        (mode, version),
        ("noise6", 74) | ("stream6", 75) | ("pace6", 76)
    ) {
        use slos_rt::c6_noise::{MASK, parse, projection};
        for i in 0..4 {
            let row = parse(lines.next().ok_or("missing noise trace")?, i)
                .ok_or("noise controls, samples or restoration")?;
            noise.push(json!({"controls":&row[..5],"enabled_at_entry":row[0]&MASK==MASK,
                "changed_mask":row[0]^row[2],"polls":row[5],"raw_range":&row[6..8],
                "projection_range":[projection(row[6]),projection(row[7])],
                "first":row[8],"last":row[9],"changes":row[10],"drift":row[11],"changed_bits":row[12]}));
        }
    }
    let mut transitions = Vec::new();
    if mode == "sdm6" && version == 73 {
        for i in 1..=2 {
            let data = slos_rt::c6_synth::sdm::parse(lines.next().ok_or("missing SDM trace")?, i)
                .ok_or("invalid SDM gate, fraction or restore")?;
            transitions.push(data.map(u32::to_be_bytes));
        }
    }
    if matches!(
        (mode, version),
        ("track6", 72) | ("sdm6", 73) | ("noise6", 74) | ("stream6", 75) | ("pace6", 76)
    ) {
        for i in 0..4 {
            watch.push(
                slos_rt::c6_agc_watch::parse_for(mode, lines.next().ok_or("missing AGC watch")?, i)
                    .ok_or("invalid AGC watch")?,
            );
        }
    }
    let bus = matches!(
        (mode, version),
        ("pbus6", 69)
            | ("rfsel6", 70)
            | ("aux6" | "cfg6", 71)
            | ("track6", 72)
            | ("sdm6", 73)
            | ("noise6", 74)
            | ("stream6", 75)
            | ("pace6", 76)
    );
    let gaincode = bus || (mode == "gaincode6" && version == 68);
    let digital = gaincode || iq || (mode == "bbread6" && version == 66);
    let mut inputs = Vec::new();
    let analog =
        digital || sequence || rf || adc || indexed || (mode == "analog6" && version == 61);
    let mut analog_rows = Vec::new();
    if analog {
        for i in 0..20 {
            let row = lines.next().ok_or("missing analog row")?;
            analog_rows.push(
                if adc {
                    slos_rt::c6_bbadc::running_mode(row, i, &adc_rows, mode)
                } else if gaincode {
                    slos_rt::c6_gain_plan::running_mode(row, i, mode)
                } else if indexed {
                    slos_rt::c6_index::running(row, mode, i)
                } else {
                    slos_rt::c6_analog::pure(row, i)
                }
                .ok_or("analog projection")?,
            );
            if digital {
                inputs.push(
                    slos_rt::c6_digital::input(
                        lines.next().ok_or("missing live inputs")?,
                        i,
                        analog_rows[i],
                    )
                    .ok_or("live input projection")?,
                );
            }
            if gaincode {
                use slos_rt::c6_gain_plan::{Bank, Route};
                let route = Route::for_mode(
                    lines.next().ok_or("missing route")?,
                    i,
                    analog_rows[i],
                    mode,
                )
                .ok_or("bad route")?;
                routes.push(json!({"rf_pair":route.rf,"bb":route.bb,"primary_candidate":route.candidate(Bank::Primary),
                    "secondary_candidate":route.candidate(Bank::Secondary)}));
                if bus {
                    let line = lines.next().ok_or("missing PBUS")?;
                    let s = if mode == "pbus6" {
                        slos_rt::c6_pbus::Sample::passive(line, i, route)
                    } else {
                        slos_rt::c6_rx_switch::window(mode, line, i, route)
                    }
                    .ok_or("PBUS projection")?;
                    routes[i]["pbus"] = pbus::describe(s);
                }
            }
            if iq && (5..15).contains(&i) && !receipts67[i / 5 - 1].live(inputs[i]) {
                return Err("inconsistent RX IQ observation");
            }
            if sequence && !gates65[i / 5].matches_analog(analog_rows[i], i % 5) {
                return Err("gate / analog mismatch");
            }
        }
    }
    let clock_trial = analog || (matches!(mode, "free6" | "fe6") && version == 60);
    let mut phases = Vec::new();
    if clock_trial {
        for i in 0..4 {
            let row =
                slos_rt::c6_clock::verify(lines.next().ok_or("clock receipt missing")?, mode, i)
                    .ok_or("RX clock readbacks")?;
            phases.push(json!({"before":&row[..2],"after_force":&row[2..4],"armed":&row[4..6],
                "stopped":&row[6..8],"enable_restored":&row[8..10],"restored":&row[10..12],"polls":row[12]}));
        }
    }
    let live = clock_trial || (mode == "live6" && version == 59);
    let running = if live {
        Some(core::array::from_fn::<_, 20, _>(|_| {
            lines.next().unwrap_or_default()
        }))
    } else {
        None
    };
    let hold = live || (mode == "hold6" && version == 58);
    let ckgen = hold || (mode == "ckgen6" && version == 57);
    let sync = (mode == "sync6" && version == 55) || ckgen;
    let mut gates = Vec::new();
    if ckgen {
        let supply = if hold {
            slos_rt::c6_sync::held_clock
        } else {
            slos_rt::c6_sync::clock
        };
        for i in 0..4 {
            let [before, active, tail, restored, polls] =
                supply(lines.next().ok_or("clock row missing")?, i)
                    .ok_or("invalid clock power sequence")?;
            gates.push(json!({"before":before,"active":active,"tail":tail,"restored":restored,"polls":polls}));
        }
    }
    let boundary = if sync {
        let boundary_rows = core::array::from_fn(|_| lines.next().unwrap_or_default());
        if sequence {
            for (i, words) in boundary_rows.as_chunks::<3>().0.iter().enumerate() {
                let gate = slos_rt::c6_sync::verify_sequence(*words, i).ok_or("BB reset order")?;
                if !gates65[i].matches_boundary(gate.controls) {
                    return Err("BB gate mismatch");
                }
            }
        }
        Some(crate::tools::boundary_for(
            boundary_rows,
            if sequence {
                slos_rt::c6_sync::verify_sequence
            } else if hold {
                slos_rt::c6_sync::verify_hold
            } else if ckgen {
                slos_rt::c6_sync::verify_clock
            } else {
                slos_rt::c6_sync::verify
            },
        )?)
    } else {
        None
    };
    let ends = if matches!(version, 41..=51) || sync {
        Some(c6_meter::ends(lines.next().ok_or("missing ends")?).ok_or("end metadata")?)
    } else {
        None
    };
    let mut rows = [""; 26];
    let count = if version >= 47 { 16 } else { 26 };
    for row in &mut rows[..count] {
        *row = lines.next().ok_or("missing meter row")?;
    }
    let paths = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let obs = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let syn: [&str; 4] = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let nrx = lines.next().ok_or("NRX")?;
    let (summary, restored, readback, control, word) = if sync {
        let codes = core::array::from_fn(|_| lines.next().unwrap_or_default());
        let d = c6_synth::divider::verify(syn, nrx, codes).ok_or("coarse divider")?;
        (
            d.to_string(),
            d.restored,
            d.readback,
            Some(d.control),
            c6_synth::divider::TARGET,
        )
    } else {
        let d = c6_synth::verify_reference(syn, nrx).ok_or("meter divider")?;
        (d.to_string(), d.restored, d.code, None, c6_synth::CHANNEL6)
    };
    if !syn[0].starts_with("SYN 0 99 ") || lines.next() != Some(summary.as_str()) {
        return Err("meter clock");
    }
    let phy = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let path = if version == 46 && mode == "split6" {
        "focus46"
    } else {
        mode
    };
    let cold = c6_cold::verify(path, paths, obs, phy).ok_or("meter path")?;
    let a = if version >= 47 {
        c6_meter::passive47(*rows.first_chunk().ok_or("meter size")?, &cold)
    } else {
        c6_meter::verify(mode, rows, &cold)
    }
    .ok_or("meter sweep")?;
    let mut layers = Vec::new();
    let mut matches = 0;
    let mut queues = Vec::new();
    if version >= 45 {
        for (i, row) in phy.iter().enumerate() {
            let r = slos_rt::c6_wifi::layer45(
                lines.next().ok_or("missing layer")?,
                i,
                row,
                ends.ok_or("no ends")?[i],
            )
            .ok_or("layer mismatch")?;
            if version >= 50 {
                let check = if version == 51 || sync {
                    slos_rt::c6_queue::verify51
                } else {
                    slos_rt::c6_queue::verify
                };
                let q = check(lines.next().ok_or("missing queue")?, i).ok_or("queue mismatch")?;
                queues.push(
                    json!({"early":q[0],"ready":q[1],"initial_filter":q[2],"configured_filter":q[3],
                    "armed_filter":q[4],"last_filter":q[5],"stopped":q[6]==1,"restored_filter":q[7],
                    "reset_filter":q[8],"quiescent":q[9]==1}),
                );
            }
            if version == 51 || sync {
                let line = lines.next().ok_or("missing MAC states")?;
                let stages = if sync {
                    slos_rt::c6_sync::ready(line, i)
                } else {
                    slos_rt::c6_queue::ready51(line, i, mode == "buf6")
                }
                .ok_or("MAC state order or buffer mismatch")?;
                queues[i]["checkpoints"] =
                    json!(stages.map(|[flags, disable, irq, buffer, timing]| json!({
                        "ready":flags&3,"rx_enabled":flags&4!=0,"reload":flags&8!=0,
                        "disable_mask":disable,"irq_bit14":irq,"buffer_low":buffer,"field_98":timing
                    })));
            }
            if version >= 49 && matches!(i, 1 | 2) {
                let mask = slos_rt::c6_wifi::matched49(
                    lines.next().ok_or("missing target mask")?,
                    i - 1,
                    obs[4 * i - 1],
                    r,
                    row,
                )
                .ok_or("unbacked target match")?;
                matches += mask.count_ones();
            }
            layers.push(json!({"field_transitions":r[0],"events":r[1],"returned_mask":r[2],"queue_completions":r[2].count_ones(),
                "descriptor_lengths":&r[3..5],"frame_lengths":&r[5..7],"fcs_mask":r[7],"classified_mask":r[8]}));
        }
    }
    let mut tracking = Vec::new();
    if version >= 47 {
        for (i, layer) in layers.iter_mut().enumerate() {
            let t = c6_meter::trace_for_mode(
                mode,
                lines.next().ok_or("trace missing")?,
                i,
                phy[i],
                &cold.path[i],
            )
            .ok_or("trace invalid")?;
            let stamp = |x: u32| x.checked_sub(1);
            layer["trace"] = json!({"next_changed_us":stamp(t[0]),"last_nonzero_us":stamp(t[1]),"event_us":stamp(t[2]),"polls":t[3],"selector_end":t[4]});
        }
        for i in 0..2 {
            let gates = if version >= 48 {
                Some(
                    c6_meter::gates48(lines.next().ok_or("gates missing")?, i, &cold)
                        .ok_or("gates invalid")?,
                )
            } else {
                None
            };
            let transfer = lines.next().ok_or("transfer missing")?;
            let r = match gates {
                Some(g) => c6_meter::transfer48(transfer, i, &cold, g),
                None => c6_meter::transfer47(transfer, i, &cold),
            }
            .ok_or("transfer invalid")?;
            let [preset, before, after, tuned] = cold.trial.steps[i];
            let observations = cold.trial.samples[i].map(|s| s.selectors);
            let mut item = json!({"before":before,"after":after,"tuned":tuned,"held":r[2],"released":r[5],
                "policy":r[8],"first":r[9],"changes":r[10],"different_from_release":r[11],"last":r[12],"policy_delta":r[13],
                "snapshots":observations});
            if let Some(g) = gates {
                item["manual_gate"] = json!(preset == 1);
                item["gates"] = json!(&g[..10]);
                item["after_profile"] = json!(g[10]);
                item["ready"] = json!(g[11]);
                item["after_restore"] = json!(g[12]);
                item["shutdown"] = json!(g[13]);
            } else {
                item["preset"] = json!(preset == 1);
            }
            tracking.push(item);
        }
    }
    if version == 46 {
        for i in 0..2 {
            let line = lines.next().ok_or("missing tracking")?;
            let r = if mode == "quiet6" {
                c6_meter::automatic46(line, i)
            } else {
                c6_meter::release46(line, i, &a)
            }
            .ok_or("tracking mismatch")?;
            let setup = if mode == "quiet6" {
                json!({"startup_pulse":r[0]!=0,"manual":r[1],"held":r[2],"released":r[5],"sweep_deferred":true})
            } else {
                json!({"index_forced_4us_50us":[&r[..4],&r[4..8]]})
            };
            tracking.push(json!({"setup":setup,"policy":r[8],"first":r[9],"changes":r[10],"different_from_release":r[11],"last":r[12],"policy_delta":r[13]}));
        }
    }
    if lines.next() != Some(cold.front.to_string().as_str()) {
        return Err("meter summary");
    }
    let folder = if version == 55 && sync { 56 } else { version };
    let source = format!("embedded verification/v{folder}/c6-{name}.txt");
    let usb = super::mac_summary(lines, &source)?;
    let mut result = json!({
        "source":source, "mode":mode, "duration_us":a.duration_us, "counts":a.counts,
        "policy_masks":a.policy,"rx_info":a.rx_info,"distinct":a.distinct(),
        "steps":cold.trial.steps[0],"listen_us":cold.front.listen_us,
        "returned":cold.front.returned,"data_fcs":cold.front.data,
        "beacon_fcs":cold.front.beacons,"channel6":cold.trial.channel6,
        "restored":restored,"usb":usb
    });
    if version >= 50 {
        use c6_synth::{divider, packed};
        if ckgen {
            result["clock_supply"] = json!(gates);
        }
        if let Some(bb) = boundary {
            result["baseband"] = bb;
        }
        result["synthesizer"] = json!({
            "readback_codes":readback,
            "control_codes":control,
            "original_word":word,
            "recalculated_hz":divider::modeled_hz(packed(word)),
            "lock":"unknown", "measured_hz":Value::Null
        });
        result["queues"] = json!(queues);
    }
    if adc {
        result["adc_windows"] = json!(adc_rows.iter().map(|r|json!({
            "before":bbadc::describe(r.samples[0]),"armed":bbadc::describe(r.samples[1]),
            "stopped":bbadc::describe(r.samples[2]),"restored":bbadc::describe(r.samples[3]),
            "digital_polls":r.polls
        })).collect::<Vec<_>>());
    }
    if iq {
        result["rx_iq"] = json!(receipts67.iter().map(iq::describe).collect::<Vec<_>>());
    }
    if !edges.is_empty() {
        result["adc_edges"] = json!(edges);
    }
    if !flow.is_empty() {
        result["flow"] = json!(flow);
    }
    if digital {
        result["live_inputs"] = json!(inputs);
        if !watch.is_empty() {
            result["agc_watch"] = json!(watch);
            if !noise.is_empty() {
                result["noise"] = json!(noise);
            }
            if !transitions.is_empty() {
                result["sdm"] = json!(transitions);
            }
        }
        if gaincode {
            result["routes"] = json!(routes);
        }
    }
    if sequence {
        result["gate_sequence"] = json!(gates65.iter().map(bbseq::describe).collect::<Vec<_>>());
    }
    if let Some(rows) = snapshots {
        result["rf_path"] = json!(rows.map(rfpath::describe));
    }
    if indexed {
        let mut by_window = Vec::new();
        for (i, [before, on, tail, after, limits, restored, polls]) in
            receipts.into_iter().enumerate()
        {
            let start = (i + 1) * 5;
            let ranges = analog::ranges(&analog_rows[start..start + 5])?;
            by_window.push(json!({"window":i+1,"index":on>>24,"before":before,"active":on,"stopped":tail,
                "restored":after,"limits":limits,"limits_restored":restored,"polls":polls,"ranges":ranges}));
        }
        result["index_windows"] = json!(by_window);
    }
    if analog {
        result["analog_ranges"] = json!({"before":analog::ranges(&analog_rows[..5])?,
            "active":analog::ranges(&analog_rows[5..15])?,"after":analog::ranges(&analog_rows[15..])?});
    }
    if clock_trial {
        result["modem_clocks"] = json!(phases);
    }
    if let Some(rows) = running {
        let mut windows = Vec::new();
        for (i, chunk) in rows.as_chunks::<5>().0.iter().enumerate() {
            let obs = matches!(i, 1 | 2).then(|| &cold.trial.samples[i - 1]);
            let w =
                slos_rt::c6_live::verify(*chunk, i, phy[i], obs).ok_or("running RX evidence")?;
            let names = |mask: u32| {
                slos_rt::c6_sync::NAMES
                    .into_iter()
                    .enumerate()
                    .filter_map(|(j, name)| (mask & (1 << j) != 0).then_some(name))
                    .collect::<Vec<_>>()
            };
            windows.push(json!({"window":i,"samples":w.samples.map(|s|json!({
                "us":s.us,"queue":s.queue,"events":s.events,"control":s.control,
                "paired_reads":s.pairs.map(|v|[v&65535,v>>16])
            })),"changed":w.changed.map(names),"ambiguous":w.ambiguous.map(names)}));
        }
        result["running"] = json!({"counter_names":slos_rt::c6_sync::NAMES,"windows":windows});
        // The earlier baseline in 'historical' is a scan. Separate the
        // known positive passive reference, without aligning timestamps.
        let (rx, _) =
            slos_rt::c6_queue::reference58(include_str!("../../../verification/v58/reference.txt"))
                .ok_or("passive reference")?;
        if rx.target[0] == 0 || rx.checks[2][1..3] != rx.checks[3][1..3] {
            return Err("missing stable positive passive reference");
        }
        let (clock, force) = (rx.checks[2][1], rx.checks[2][2]);
        result["passive_clock_comparison"] = json!({
            "source":"verification/v58/reference.txt","historical_callbacks":rx.target[0],
            "reference_enable":clock,"reference_force":force,
            "enable_xor":cold.trial.samples.map(|w|w.map(|s|s.clocks^clock)),
            "force_xor":cold.trial.samples.map(|w|w.map(|s|s.forced^force)),
            "same_session":false
        });
    }
    if version >= 49 {
        result["matched_beacons"] = json!(matches);
        result["receiver"] = json!(cold.trial.samples.map(|w| w.map(|s| json!({
            "clocks":s.clocks,"forced":s.forced,"power":s.power,"limits":s.limits,
            "nrx":s.nrx,"agc":s.agc,"selector":s.selectors,"control":s.control,"queue":s.queue
        }))));
    }
    if version >= 45 {
        result["layers"] = json!(layers);
    }
    if version >= 47 {
        result["distinct"] = Value::Null;
        result["steps"] = Value::Null;
        result["index_sweep"] = json!(false);
    }
    if version >= 46 {
        result["tracking"] = json!(tracking);
        result["historical"] = historical(cold.trial.samples)?;
    }
    if let Some(s) = survey {
        result["survey"] = s;
    }
    if let Some(e) = ends {
        result["ends"] = json!(e)
    }
    Ok((a, result))
}

pub(super) fn verify() -> Result<Value> {
    let mut trials = Vec::new();
    let mut audits = Vec::new();
    for (mode, name, log) in LOGS {
        let (audit, report) = trial(mode, name, log)?;
        trials.push(report);
        audits.push(audit);
    }
    let (changed, mask) = audits[0].changes(&audits[2]);
    let (reloaded, reload_mask) = audits[0].changes(&audits[1]);
    let completions: usize = audits
        .iter()
        .map(|a| a.duration_us.iter().flatten().filter(|&&t| t > 0).count())
        .sum();
    Ok(json!({
        "trials":trials, "changed_indices":changed, "changed_bits":mask,
        "reload_changed_indices":reloaded,"reload_changed_bits":reload_mask,
        "timer_completions":completions,"gain_table_readback":false,"controlled_ap":false,
        "sync_verified":false,"rf_verified":false,"live_access":false
    }))
}

#[test]
fn rejects_wrong_clock_and_partial_evidence() {
    for (mode, name, log) in LOGS {
        trial(mode, name, log).unwrap();
        for token in [
            "SLOS C6", "METER 1", "CCA 4", "INDEX 16", "PATH 3", "OBS 2", "SYN 0", "FRONT",
            "failed=0",
        ] {
            assert!(trial(mode, name, &log.replacen(token, "invalid", 1)).is_err());
        }
        assert!(trial(mode, name, &format!("{log}extra")).is_err());
    }
}

const FIRST: &str = include_str!("../../../verification/v41/c6-meter6.txt");
const SECOND: &str = include_str!("../../../verification/v41/c6-repeat.txt");
const DIGITAL: &str = include_str!("../../../verification/v41/c6-dsss.txt");

fn digital(log: &str) -> Result<Value> {
    use slos_rt::dsss::fixture::*;
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.41 dsss 1000 rf=0") {
        return Err("DSSS header");
    }
    let us = verify(lines.next().ok_or("missing DSSS")?).ok_or("digital result")?;
    let mut buf = [[0; 2]; SIZE];
    if !(0..CASE_COUNT).all(|i| check(&mut buf, i)) {
        return Err("DSSS replay");
    }
    let usb = super::mac_summary(lines, "embedded verification/v41/c6-dsss.txt")?;
    Ok(json!({"source":"synthetic","cases":CASE_COUNT,"elapsed_us":us,"usb":usb,"over_air":false}))
}

pub(super) fn verify41() -> Result<Value> {
    let (a, x) = replay("meter6", "meter6", FIRST, 41)?;
    let (b, y) = replay("meter6", "repeat", SECOND, 41)?;
    let (c, reload) = replay(
        "meter6",
        "reload",
        include_str!("../../../verification/v41/c6-reload.txt"),
        41,
    )?;
    let (reloaded, reload_mask) = b.changes(&c);
    let hashes = include_str!("../../../verification/v41/images.txt");
    let mut lines = hashes.lines();
    let id = lines
        .next()
        .and_then(|s| s.strip_suffix("  c6-meter6"))
        .ok_or("meter hash")?;
    if id.len() != 64
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
        || lines.next() != Some(format!("{id}  c6-repeat").as_str())
    {
        return Err("different images");
    }
    let (n, mask) = a.changes(&b);
    let indices: Vec<_> = (0..79).filter(|&i| a.gain[i] != b.gain[i]).collect();
    Ok(
        json!({"trials":[x,y],"operator_reported_power_cycles":2,"image_sha256":id,
 "reload":reload,"reload_changed_indices":reloaded,"reload_changed_bits":reload_mask,
 "digital":digital(DIGITAL)?,"changed_indices":n,"changed_bits":mask,"indices":indices,
 "gain_table_readback":false,"controlled_ap":false,"sync_verified":false,
 "rf_verified":false,"live_access":false}),
    )
}

#[test]
fn rejects_mixed_trials() {
    for token in ["ENDS 0", "7500", "METER 0", "INDEX 21", "failed=0"] {
        assert!(replay("meter6", "meter6", &FIRST.replacen(token, "-", 1), 41).is_err());
    }
    for token in ["synthetic", "4194303", "failed=0"] {
        assert!(digital(&DIGITAL.replacen(token, "-", 1)).is_err());
    }
    assert!(replay("meter6", "meter6", LOGS[0].2, 41).is_err());
    assert!(digital(FIRST).is_err());
}

fn taps(lines: &mut std::str::Lines<'_>) -> Result<Value> {
    use slos_rt::c6_tap::{packed20, verify};
    let mut positions = [0; 3];
    let mut elapsed = [0; 3];
    let mut largest_gap = 0;
    let mut wraps = 0;
    let mut written = 0;
    let mut active_high = 0;
    let mut varying_low = 0;
    let mut periods = [[0u32; 18]; 4];
    let mut profiles = [0; 4];
    for i in 0..72 {
        let row = verify(lines.next().ok_or("missing tap")?, i).ok_or("tap bounds")?;
        let profile = i / 18;
        let divider = (i % 18).min(2);
        positions[divider] += row[3];
        elapsed[divider] += row[2];
        largest_gap = largest_gap.max(row[5]);
        wraps += row[1];
        written += row[6];
        active_high += usize::from(!packed20(&row));
        varying_low += usize::from(row[8] | row[9] != 0);
        periods[profile][i % 18] = row[21];
        profiles[profile] += usize::from(row[7] | row[12] != 0);
    }
    Ok(
        json!({"positions":positions,"elapsed_us":elapsed,"max_gap_us":largest_gap,
 "wraps":wraps,"last_lap_words":written,"nonzero_by_profile":profiles,
 "upper_bits_present":active_high,"low_changes":varying_low,"periods":periods,
 "physical_sample_rate":null,"input_verified":false,"decoder_connected":false}),
    )
}
const TAP_A: &str = include_str!("../../../verification/v42/c6-initial.txt");
const TAP_B: &str = include_str!("../../../verification/v42/c6-tap6.txt");
const BURST: &str = include_str!("../../../verification/v42/c6-drift.txt");
fn burst(log: &str) -> Result<Value> {
    use slos_rt::dsss::burst::lab::{COUNT, SIZE, VALID, check, fill, verify};
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.42 drift 1000 rf=0") {
        return Err("burst header");
    }
    let [_, us, peak] = verify(lines.next().ok_or("burst missing")?).ok_or("burst timing")?;
    let mut buf = [[0; 2]; SIZE];
    for i in 0..COUNT {
        if !check(fill(&mut buf, i).ok_or("fixture")?, i) {
            return Err("burst replay");
        }
    }
    let usb = super::mac_summary(lines, "embedded verification/v42/c6-drift.txt")?;
    Ok(
        json!({"source":"synthetic","positive":VALID,"negative":COUNT-VALID,"elapsed_us":us,"peak_us":peak,"over_air":false,"usb":usb}),
    )
}

pub(super) fn verify42() -> Result<Value> {
    let (a, x) = replay("tap6", "initial", TAP_A, 42)?;
    let (b, y) = replay("tap6", "tap6", TAP_B, 42)?;
    let (n, mask) = a.changes(&b);
    let mut images = include_str!("../../../verification/v42/images.txt").lines();
    let id = images
        .next()
        .and_then(|v| v.strip_suffix("  c6-initial"))
        .ok_or("tap image")?;
    if id.len() != 64
        || !id.bytes().all(|v| v.is_ascii_hexdigit())
        || images.next() != Some(format!("{id}  c6-tap6").as_str())
    {
        return Err("tap image mismatch");
    }
    Ok(
        json!({"trials":[x,y],"digital":burst(BURST)?,"reload_changed_indices":n,"reload_changed_bits":mask,
 "controlled_ap":false,"rf_verified":false,"live_access":false,"gain_table_readback":false}),
    )
}
#[test]
fn reject_spliced_burst_or_capture() {
    for token in ["TAP 0 ", "TAP 71 ", "ENDS ", "METER ", "failed=0"] {
        assert!(replay("tap6", "tap6", &TAP_B.replacen(token, "?", 1), 42).is_err());
    }
    assert!(burst(&BURST.replacen("65535", "65534", 1)).is_err());
    assert!(burst(TAP_A).is_err());
}

const SPLIT_A: &str = include_str!("../../../verification/v43/c6-initial.txt");
const SPLIT_B: &str = include_str!("../../../verification/v43/c6-split6.txt");
const SEARCH: &str = include_str!("../../../verification/v43/c6-drift.txt");

fn split_survey(lines: &mut std::str::Lines<'_>) -> Result<Value> {
    let mut periods = [[0u32; 18]; 4];
    let mut high = [[0u32; 18]; 4];
    let mut varying = Vec::new();
    let mut wraps = 0;
    let mut words = 0;
    for i in 0..72 {
        let row =
            slos_rt::c6_tap::split(lines.next().ok_or("missing split")?, i).ok_or("split row")?;
        periods[i / 18][i % 18] = row[21];
        high[i / 18][i % 18] = row[12];
        wraps += row[1];
        words += row[6];
        if row[8] | row[9] != 0 {
            varying.push(json!({"group":i/18,"stage":i%18,"route":row[20],
                "changes":[row[8],row[9]],"spans":[row[10],row[11]]}));
        }
    }
    Ok(
        json!({"periods":periods,"high_words":high,"varying":varying,
    "wraps":wraps,"words":words,"physical_sample_rate":null,"decoder_connected":false}),
    )
}
fn search(log: &str) -> Result<Value> {
    use slos_rt::dsss::burst::lab::{COUNT, SIZE, VALID, check_with, fill, timing};
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.43 drift 1000 rf=0") {
        return Err("search header");
    }
    let [baseline, ranked] =
        timing(lines.next().ok_or("search missing")?).ok_or("search timing")?;
    let mut buf = [[0; 2]; SIZE];
    for i in 0..COUNT {
        let input = fill(&mut buf, i).ok_or("case")?;
        if !check_with(input, i, false) || !check_with(input, i, true) {
            return Err("search replay");
        }
    }
    let usb = super::mac_summary(lines, "embedded verification/v43/c6-drift.txt")?;
    let summary = |row: [u32; 4]| {
        json!({"positive_us":row[1],"negative_us":row[2],
        "peak_us":row[3],"total_us":row[1]+row[2]})
    };
    Ok(
        json!({"source":"synthetic","positive":VALID,"negative":COUNT-VALID,
    "baseline":summary(baseline),"ranked":summary(ranked),"usb":usb,"over_air":false}),
    )
}

pub(super) fn verify43() -> Result<Value> {
    let (a, x) = replay("split6", "initial", SPLIT_A, 43)?;
    let (b, y) = replay("split6", "split6", SPLIT_B, 43)?;
    let (changed, mask) = a.changes(&b);
    let mut hashes = include_str!("../../../verification/v43/images.txt").lines();
    let id = hashes
        .next()
        .and_then(|l| l.strip_suffix("  c6-initial"))
        .ok_or("missing split image")?;
    if id.len() != 64
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
        || hashes.next() != Some(format!("{id}  c6-split6").as_str())
    {
        return Err("split image mismatch");
    }
    Ok(
        json!({"trials":[x,y],"digital":search(SEARCH)?,"reload_changed_indices":changed,
        "reload_changed_bits":mask,"controlled_ap":false,"rf_verified":false,
        "gain_table_readback":false,"live_access":false}),
    )
}
#[test]
fn rejects_mixed_split_stages() {
    for token in ["SPLIT 0 ", "SPLIT 71 ", "ENDS ", "METER ", "failed=0"] {
        assert!(replay("split6", "split6", &SPLIT_B.replacen(token, "?", 1), 43).is_err());
    }
    assert!(search(&SEARCH.replacen("65535", "65534", 1)).is_err());
    assert!(search(BURST).is_err());
}

const A44: &str = include_str!("../../../verification/v44/c6-initial.txt");
const B44: &str = include_str!("../../../verification/v44/c6-split6.txt");
const COST44: &str = include_str!("../../../verification/v44/c6-drift.txt");

fn routes44(lines: &mut std::str::Lines<'_>) -> Result<Value> {
    let mut groups = Vec::new();
    for g in 0..4 {
        let mut sweep = Vec::new();
        let mut reference = false;
        for j in 0..17 {
            let r = slos_rt::c6_tap::route_record(lines.next().ok_or("route missing")?, g * 17 + j)
                .ok_or("route")?;
            if j == 0 {
                reference = r[21] == 64;
            }
            if !reference && r[25] != 64 {
                return Err("missing rotation reference");
            }
            sweep.push(
                json!({"route":r[20],"period":r[21],"shift":(r[25]<64).then_some(r[25]),
                "variance4096":[r[22],r[23]],"covariance4096":r[24] as i32}),
            );
        }
        groups.push(json!({"reverse":g>=2,"test":g%2==0,"rows":sweep}));
    }
    Ok(Value::Array(groups))
}

fn paths45(lines: &mut std::str::Lines<'_>) -> Result<Value> {
    let mut groups = Vec::new();
    for g in 0..4 {
        let mut sweep = Vec::new();
        let mut reference = false;
        for j in 0..17 {
            let r = slos_rt::c6_tap::path_record(lines.next().ok_or("missing path")?, g * 17 + j)
                .ok_or("path controls")?;
            if j == 0 {
                reference = r[21] == 64;
            }
            if !reference && r[25] != 64 {
                return Err("no comparison cycle");
            }
            sweep.push(
                json!({"route":r[20],"divider":r[0],"owner":r[28],"period":r[21],
                "shift":(r[25]<64).then_some(r[25]),"span":&r[10..12],"jumps":r[29]}),
            );
        }
        groups.push(json!({"test":g%2==0,"rows":sweep}));
    }
    Ok(json!(groups))
}
fn costs(log: &str, version: u8) -> Result<Value> {
    use slos_rt::dsss::burst::lab::{COUNT, SIZE, VALID, check_method, fill, timing44};
    let mut lines = log.lines();
    if lines.next() != Some(format!("SLOS C6 0.0.{version} drift 1000 rf=0").as_str()) {
        return Err("cost header");
    }
    let mut ranks = Vec::new();
    let mut sums = [0u32; 5];
    let shared = if version == 48 {
        use slos_rt::dsss::burst::lab::{PROFILE_CASES, rank48, shared48};
        let s = shared48(lines.next().ok_or("shared missing")?).ok_or("shared invalid")?;
        for i in PROFILE_CASES {
            let r = rank48(lines.next().ok_or("rank missing")?, i).ok_or("rank invalid")?;
            for (sum, n) in sums.iter_mut().zip(r) {
                *sum += n;
            }
            ranks.push(json!({"case":i,"onset_us":r[0],"fixed_rank_us":r[1],"shared_rank_us":r[2],"decode_us":r[3],"hits":r[4]}));
        }
        Some(s)
    } else {
        None
    };
    let mut stages = Vec::new();
    let mut total = [0u32; 4];
    if version >= 47 {
        for i in slos_rt::dsss::burst::lab::PROFILE_CASES {
            let v = slos_rt::dsss::burst::lab::stages47(lines.next().ok_or("stage missing")?, i)
                .ok_or("stage invalid")?;
            for (sum, n) in total.iter_mut().zip(v) {
                *sum += n;
            }
            stages.push(json!({"case":i,"onset_and_rank_us":v[0],"decode_us":v[1],"correlation_replay_us":v[2],"symbols":v[3]}));
        }
    }
    let fixed = if version >= 46 {
        Some(
            slos_rt::dsss::burst::lab::fixed46(lines.next().ok_or("missing fixed")?)
                .ok_or("fixed replay")?,
        )
    } else {
        None
    };
    let cache = if version >= 45 {
        Some(
            slos_rt::dsss::burst::lab::cached45(lines.next().ok_or("cache missing")?)
                .ok_or("cache work")?,
        )
    } else {
        None
    };
    let [baseline, ranked, compact] =
        timing44(lines.next().ok_or("missing costs")?).ok_or("bad costs")?;
    let mut buf = [[0; 2]; SIZE];
    for i in 0..COUNT {
        let input = fill(&mut buf, i).ok_or("cost case")?;
        if !(0..3).all(|j| check_method(input, i, j)) {
            return Err("cost replay");
        }
    }
    let usb = super::mac_summary(
        lines,
        &format!("embedded verification/v{version}/c6-drift.txt"),
    )?;
    let summary = |r: [u32; 6]| {
        json!({"positive_us":r[1],"negative_us":r[2],"peak_us":r[3],
        "damaged_us":r[4],"truncated_us":r[5],"total_us":r[1]+r[2]})
    };
    let mut result = json!({"source":"synthetic","positive":VALID,"negative":COUNT-VALID,"baseline":summary(baseline),
        "ranked":summary(ranked),"compact":summary(compact),"usb":usb,"over_air":false});
    if version >= 47 {
        if let Some(s) = shared {
            result["shared"] = summary(s[..6].try_into().map_err(|_| "shared size")?);
            result["ranking"] = json!({"cases":ranks,"onset_us":sums[0],"fixed_rank_us":sums[1],"shared_rank_us":sums[2],"decode_us":sums[3],"hits":sums[4],"batch_us":s[7],"peak_block_us":s[8]});
        }
        result["profile"] = json!({"stages":stages,"onset_and_rank_us":total[0],"decode_us":total[1],"correlation_replay_us":total[2],"symbols":total[3],"additive_us":total[0]+total[1]});
    }
    if let Some(r) = fixed {
        result["fixed"] = summary(r[..6].try_into().map_err(|_| "fixed size")?);
        result["batch"] = json!({"repeats":8,"cached_us":r[7],"cached_peak_block_us":r[8],"fixed_us":r[10],"fixed_peak_block_us":r[11]});
        result["shared_taps_histogram"] =
            json!(slos_rt::dsss::burst::lab::overlap46().ok_or("overlap")?);
    }
    if let Some(r) = cache {
        result["cached"] = summary(r[..6].try_into().map_err(|_| "cost size")?);
        result["damaged_work"] = json!({"symbols":&r[6..9],"hits":r[9],"rebuilds":r[10]});
    }
    Ok(result)
}

pub(super) fn verify44() -> Result<Value> {
    paired(
        44,
        A44,
        B44,
        COST44,
        include_str!("../../../verification/v44/images.txt"),
        include_str!("../../../verification/v44/c6-normal.txt"),
    )
}
const A45: &str = include_str!("../../../verification/v45/c6-initial.txt");
const B45: &str = include_str!("../../../verification/v45/c6-split6.txt");
const COST45: &str = include_str!("../../../verification/v45/c6-drift.txt");
pub(super) fn verify45() -> Result<Value> {
    paired(
        45,
        A45,
        B45,
        COST45,
        include_str!("../../../verification/v45/images.txt"),
        include_str!("../../../verification/v45/c6-normal.txt"),
    )
}
fn paired(
    version: u8,
    first: &str,
    second: &str,
    drift: &str,
    images: &str,
    restore: &str,
) -> Result<Value> {
    let (a, x) = replay("split6", "initial", first, version)?;
    let (b, y) = replay("split6", "split6", second, version)?;
    let (changed, mask) = a.changes(&b);
    let mut hashes = images.lines();
    let mut ids = Vec::new();
    let names = ["initial", "split6", "drift", "normal", "quiet6"];
    for &name in &names[..if version == 46 { 5 } else { 4 }] {
        let id = hashes
            .next()
            .and_then(|l| l.strip_suffix(&format!("  c6-{name}")))
            .ok_or("image name")?;
        if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("image id");
        }
        if name == "quiet6" && ids.contains(&id) {
            return Err("quiet image mismatch");
        }
        ids.push(id);
    }
    if hashes.next().is_some() || ids[0] != ids[1] || ids[2] == ids[3] || ids[2..].contains(&ids[0])
    {
        return Err("image mismatch");
    }
    let mut normal = restore.lines();
    if normal.next() != Some(format!("SLOS C6 0.0.{version} normal 1000 rf=0").as_str()) {
        return Err("restore header");
    }
    let (_, _, restored) = super::timing_count(normal, 32)?;
    Ok(
        json!({"trials":[x,y],"digital":costs(drift,version)?,"normal":restored,
        "reload_changed_indices":changed,"reload_changed_bits":mask,"controlled_ap":false,
        "rf_verified":false,"gain_table_readback":false,"live_access":false}),
    )
}

#[test]
fn reject_corrupted_sweeps_and_costs() {
    for token in [
        "ROUTE 0 ",
        "ROUTE 67 ",
        "189 189",
        "573 573",
        "SPLIT 0 ",
        "failed=0",
    ] {
        assert!(replay("split6", "split6", &B44.replacen(token, "?", 1), 44).is_err());
    }
    assert!(costs(&COST44.replacen("65535", "0", 1), 44).is_err());
    assert!(costs(SEARCH, 44).is_err());
}

#[test]
fn reject_corrupted_paths_and_work() {
    for token in [
        "PATH45 0 ",
        "PATH45 67 ",
        "LAYER 0 ",
        "LAYER 3 ",
        "ENDS 0 ",
        "failed=0",
    ] {
        assert!(replay("split6", "split6", &B45.replacen(token, "?", 1), 45).is_err());
    }
    assert!(costs(&COST45.replacen("576", "575", 1), 45).is_err());
    assert!(costs(COST44, 45).is_err());
}

fn focus(lines: &mut std::str::Lines<'_>) -> Result<Value> {
    let mut events = Vec::new();
    let mut nonzero_cursor = 0;
    for i in 0..56 {
        let r = slos_rt::c6_tap::focus46(lines.next().ok_or("missing focus")?, i)
            .ok_or("focus mismatch")?;
        nonzero_cursor += usize::from(r[25] != 0);
        if r[26] > 0 {
            events.push(json!({"window":i,"source":r[20],"baseband_control":i%28>=24,"count":r[26],"first":r[27],"second":r[28],"last":r[29],"peak":r[30],"residual":r[31]}));
        }
    }
    Ok(
        json!({"windows":56,"front":48,"controls":8,"nonzero_post_stop_cursor":nonzero_cursor,"events":events}),
    )
}

fn historical(samples: [[slos_rt::c6_reference::Sample; 3]; 2]) -> Result<Value> {
    let reference =
        slos_rt::c6_reference::vendor(include_str!("../../../verification/v38/vendor.txt"))
            .ok_or("historical reference")?;
    let mut counts = [0u32; 9];
    for (row, w) in samples.into_iter().zip(reference) {
        for (x, y) in row.into_iter().zip(w.samples) {
            let diff = [
                x.power != y.power,
                x.clocks != y.clocks,
                x.forced != y.forced,
                x.control != y.control,
                x.limits != y.limits,
                x.nrx != y.nrx,
                x.queue != y.queue,
                x.selectors != y.selectors,
                x.agc != y.agc,
            ];
            for (n, d) in counts.iter_mut().zip(diff) {
                *n += u32::from(d);
            }
        }
    }
    Ok(
        json!({"source":"verification/v38/vendor.txt","paired_by_ordinal":6,
        "fields":["power","clocks","forced","control","limits","nrx","queue","selectors","agc"],"mismatches":counts}),
    )
}

const A46: &str = include_str!("../../../verification/v46/c6-initial.txt");
const B46: &str = include_str!("../../../verification/v46/c6-split6.txt");
const Q46: &str = include_str!("../../../verification/v46/c6-quiet6.txt");
const COST46: &str = include_str!("../../../verification/v46/c6-drift.txt");
pub(super) fn verify46() -> Result<Value> {
    let mut value = paired(
        46,
        A46,
        B46,
        COST46,
        include_str!("../../../verification/v46/images.txt"),
        include_str!("../../../verification/v46/c6-normal.txt"),
    )?;
    value["quiet"] = replay("quiet6", "quiet6", Q46, 46)?.1;
    Ok(value)
}

#[test]
fn reject_mixed_controls_and_fixed_timings() {
    for token in [
        "FOCUS 0 ",
        "FOCUS 55 ",
        "RELEASE 0 ",
        "RELEASE 1 ",
        "LAYER 3 ",
    ] {
        assert!(replay("split6", "split6", &B46.replacen(token, "?", 1), 46).is_err());
    }
    assert!(
        replay(
            "quiet6",
            "quiet6",
            &Q46.replacen("AUTO 0 0", "AUTO 0 1", 1),
            46
        )
        .is_err()
    );
    assert!(costs(&COST46.replacen("65535", "0", 1), 46).is_err());
    assert!(costs(COST45, 46).is_err());
}

const DIRECT47: &str = include_str!("../../../verification/v47/c6-direct6.txt");
const PRESET47: &str = include_str!("../../../verification/v47/c6-preset6.txt");
const COST47: &str = include_str!("../../../verification/v47/c6-drift.txt");
fn images47(images: &str) -> Result<()> {
    verify_images(images, ["direct6", "preset6", "drift", "normal"])
}
fn verify_images<const N: usize>(images: &str, names: [&str; N]) -> Result<()> {
    let mut lines = images.lines();
    let mut ids = std::collections::BTreeSet::new();
    for mode in names {
        let hash = lines
            .next()
            .and_then(|l| l.strip_suffix(&format!("  c6-{mode}")))
            .ok_or("image name")?;
        if hash.len() != 64
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
            || !ids.insert(hash.to_ascii_lowercase())
        {
            return Err("image hash");
        }
    }
    if lines.next().is_some() {
        return Err("extra image");
    }
    Ok(())
}

pub(super) fn verify47() -> Result<Value> {
    images47(include_str!("../../../verification/v47/images.txt"))?;
    let direct = replay("direct6", "direct6", DIRECT47, 47)?.1;
    let preset = replay("preset6", "preset6", PRESET47, 47)?.1;
    let mut normal = include_str!("../../../verification/v47/c6-normal.txt").lines();
    if normal.next() != Some("SLOS C6 0.0.47 normal 1000 rf=0") {
        return Err("ordinary image");
    }
    let (_, _, restored) = super::timing_count(normal, 32)?;
    Ok(
        json!({"trials":[direct,preset],"normal":restored,"digital":costs(COST47,47)?,
    "controlled_ap":false,"rf_verified":false,"live_access":false,"gain_table_readback":false}),
    )
}

#[test]
fn reject_spliced_47() {
    for (old, new) in [
        ("SETUP 1 0", "SETUP 1 1"),
        ("TRACE 1 ", "TRACE 2 "),
        ("AUTO 1 0", "AUTO 1 1"),
        ("LAYER 2 ", "?"),
        ("METER 0 ", "INDEX 0 "),
    ] {
        assert!(replay("direct6", "direct6", &DIRECT47.replacen(old, new, 1), 47).is_err());
    }
    assert!(
        replay(
            "direct6",
            "direct6",
            &PRESET47.replace("preset6", "direct6"),
            47
        )
        .is_err()
    );
    assert!(costs(&COST47.replacen("STAGE 0 ", "STAGE 1 ", 1), 47).is_err());
    let images = include_str!("../../../verification/v47/images.txt");
    let mut ids = images.lines().map(|l| &l[..64]);
    let direct = ids.next().unwrap();
    let preset = ids.next().unwrap();
    assert_ne!(direct, preset);
    assert!(images47(&images.replace(direct, preset)).is_err());
}

const AUTO48: &str = include_str!("../../../verification/v48/c6-auto6.txt");
const SWAP48: &str = include_str!("../../../verification/v48/c6-swap6.txt");
const COST48: &str = include_str!("../../../verification/v48/c6-drift.txt");
const LINK48: &str = include_str!("../../../verification/v48/station.txt");

fn station(log: &str) -> Result<Value> {
    let mut lines = log.lines();
    let mut f = lines.next().ok_or("scan missing")?.split_whitespace();
    if f.next() != Some("SCAN") || f.next() != Some("6") {
        return Err("scan target");
    }
    let n = f
        .next()
        .and_then(|s| s.parse::<u8>().ok())
        .filter(|v| *v > 0)
        .ok_or("scan count")?;
    let r = f
        .next()
        .and_then(|s| s.parse::<i8>().ok())
        .filter(|v| *v < 0)
        .ok_or("scan power")?;
    if f.next().is_some() {
        return Err("extra field");
    }
    if lines.next() != Some("WPA2 6 1") {
        return Err("association missing");
    }
    let prefix = lines
        .next()
        .and_then(|s| s.strip_prefix("DHCP 4 "))
        .and_then(|s| s.strip_suffix(" 1"))
        .and_then(|s| s.parse::<u8>().ok())
        .filter(|n| (1..=30).contains(n))
        .ok_or("lease missing")?;
    if lines.next() != Some("END LINK48") || lines.next().is_some() {
        return Err("station incomplete");
    }
    Ok(
        json!({"source":"embedded verification/v48/station.txt","vendor_library":true,"channel":6,"matches":n,"rssi_dbm":r,"same_bssid":true,"wpa2":true,"dhcp_v4":true,"prefix":prefix,"disconnected":true,"internet_tested":false}),
    )
}

pub(super) fn verify48() -> Result<Value> {
    verify_images(
        include_str!("../../../verification/v48/images.txt"),
        ["auto6", "swap6", "drift", "normal"],
    )?;
    let auto = replay("auto6", "auto6", AUTO48, 48)?.1;
    let swap = replay("swap6", "swap6", SWAP48, 48)?.1;
    let mut normal = include_str!("../../../verification/v48/c6-normal.txt").lines();
    if normal.next() != Some("SLOS C6 0.0.48 normal 1000 rf=0") {
        return Err("ordinary image");
    }
    let (_, _, restored) = super::timing_count(normal, 32)?;
    Ok(
        json!({"vendor_station":station(LINK48)?,"trials":[auto,swap],"normal":restored,"digital":costs(COST48,48)?,
        "controlled_ap":false,"rf_verified":false,"live_access":false,"rust_associated":false}),
    )
}

#[test]
fn reject_spliced_48() {
    for (old, new) in [
        ("GATES 0 ", "GATES 1 "),
        ("AUTO 0 ", "AUTO 1 "),
        ("SETUP 1 0", "SETUP 1 1"),
    ] {
        assert!(replay("auto6", "auto6", &AUTO48.replacen(old, new, 1), 48).is_err());
    }
    assert!(costs(&COST48.replace("RANK 0 ", "RANK 1 "), 48).is_err());
    for (old, new) in [
        ("SCAN 6", "SCAN 1"),
        ("WPA2 6 1", "WPA2 6 0"),
        ("DHCP 4", "DHCP 6"),
        ("END LINK48", ""),
        ("END LINK48", "END LINK48\nextra"),
    ] {
        assert!(station(&LINK48.replace(old, new)).is_err());
    }
}

const PURE49: &str = include_str!("../../../verification/v49/c6-beacon6.txt");
const REF49: &str = include_str!("../../../verification/v49/reference.txt");

fn reference49(log: &str) -> Result<Value> {
    let mut lines = log.lines();
    let mut checks = Vec::new();
    for i in 0..5 {
        let mut row = lines
            .next()
            .ok_or("missing passive stage")?
            .split_ascii_whitespace();
        if row.next() != Some("CHECK")
            || row.next().and_then(|v| v.parse::<usize>().ok()) != Some(i)
        {
            return Err("passive stage");
        }
        let mut fields = [0u32; 13];
        for v in &mut fields {
            *v = row
                .next()
                .and_then(|x| x.parse().ok())
                .ok_or("missing passive field")?;
        }
        let [
            power,
            clocks,
            forced,
            control,
            limits,
            nrx,
            queue,
            selector,
            agc,
            stable,
            p0,
            p1,
            p2,
        ] = fields;
        let listening = matches!(i, 2 | 3);
        if row.next().is_some()
            || stable != 1
            || clocks > 0x1ffff
            || clocks & 0x10600 != 0x10600
            || forced > 0x1ffff
            || power > 15
            || control > 127
            || limits & 0x808080 != 0
            || nrx > 0x1fff_ffff
            || queue > 31
            || selector > 0x3ffff
            || agc > 65535
            || (p0 | p1 | p2) & !0x452 != 0
            || (i != 0 && nrx != c6_synth::NRX6)
            || (listening && (queue & 7 != 5 || control & 64 == 0))
        {
            return Err("invalid passive checkpoint");
        }
        checks.push(json!({"power":power,"clocks":clocks,"forced":forced,"control":control,"limits":limits.to_le_bytes(),
            "nrx":nrx,"queue":queue,"selector":selector,"agc":agc,"policy":[p0,p1,p2]}));
    }
    let mut line = lines
        .next()
        .ok_or("no target count")?
        .split_ascii_whitespace();
    if line.next() != Some("TARGET") || line.next() != Some("6") {
        return Err("reference channel");
    }
    let mut report = [0u32; 5];
    for n in &mut report {
        *n = line
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("target field")?;
    }
    let [count, min, max, estimate, interfaces] = report;
    if line.next().is_some()
        || lines.next() != Some("END REF49")
        || lines.next().is_some()
        || estimate > count
        || interfaces > 15
        || (count == 0 && (min | max | interfaces) != 0)
        || (count != 0 && (min < 48 || min > max || max > 16383))
    {
        return Err("invalid beacon counts");
    }
    Ok(
        json!({"source":"embedded verification/v49/reference.txt","vendor_library":true,"associated":false,"channel":6,"matched_beacons":count,
        "signal_length_range":[min,max],"channel_estimate_valid":estimate,"interface_mask_or":interfaces,"independent_fcs":false,"checkpoints":checks}),
    )
}

pub(super) fn verify49() -> Result<Value> {
    verify_images(
        include_str!("../../../verification/v49/images.txt"),
        ["beacon6", "normal"],
    )?;
    let pure = replay("beacon6", "beacon6", PURE49, 49)?.1;
    let vendor = reference49(REF49)?;
    let mut normal = include_str!("../../../verification/v49/c6-normal.txt").lines();
    if normal.next() != Some("SLOS C6 0.0.49 normal 1000 rf=0") {
        return Err("ordinary image");
    }
    let (_, _, restored) = super::timing_count(normal, 32)?;
    let mut differences = Vec::new();
    for field in [
        "power", "clocks", "forced", "control", "limits", "nrx", "agc", "selector", "queue",
    ] {
        if (0..3).any(|i| {
            (2..=3).any(|j| pure["receiver"][1][i][field] != vendor["checkpoints"][j][field])
        }) {
            differences.push(field);
        }
    }
    let verified = pure["matched_beacons"].as_u64().ok_or("target count")? > 0;
    Ok(
        json!({"pure_rust":pure,"vendor_passive":vendor,"normal":restored,"adjusted_window_differences":differences,
        "rf_verified":verified,"live_access":false,"source_authenticated":false}),
    )
}

#[test]
fn reject_spliced_49() {
    for (old, new) in [
        ("CHECK 2", "CHECK 1"),
        ("TARGET 6", "TARGET 5"),
        ("343 343", "343 342"),
        ("0 8\nEND", "30 8\nEND"),
        ("END REF49", "END REF48"),
    ] {
        assert!(reference49(&REF49.replace(old, new)).is_err());
    }
    for (old, new) in [
        ("MATCH 0 0", "MATCH 0 1"),
        ("MATCH 1 0", "MATCH 0 0"),
        ("PATH 2 18", "PATH 2 17"),
        ("AUTO 0", "AUTO 1"),
    ] {
        assert!(replay("beacon6", "beacon6", &PURE49.replacen(old, new, 1), 49).is_err());
    }
}

const PURE50: &str = include_str!("../../../verification/v50/c6-queue6.txt");
const REF50: &str = include_str!("../../../verification/v50/reference.txt");

pub(super) fn verify50() -> Result<Value> {
    verify_images(
        include_str!("../../../verification/v50/images.txt"),
        ["queue6", "normal"],
    )?;
    let pure = replay("queue6", "queue6", PURE50, 50)?.1;
    let r = slos_rt::c6_queue::reference(REF50).ok_or("passive callback histogram")?;
    let [count, min, max, estimate, mask] = r.target;
    let checkpoints: Vec<_> = r
        .checks
        .iter()
        .zip(r.filters)
        .map(|(c, f)| {
            json!({
                "power":c[0],"clocks":c[1],"forced":c[2],"control":c[3],"limits":c[4].to_le_bytes(),
                "nrx":c[5],"queue":c[6],"selector":c[7],"agc":c[8],"policy":&c[10..],
                "passive_filter":f[0],"control_filter":f[1]
            })
        })
        .collect();
    let vendor = json!({"source":"embedded verification/v50/reference.txt","vendor_library":true,"associated":false,"channel":6,
        "matched_beacons":count,"signal_length_range":[min,max],"channel_estimate_valid":estimate,
        "interface_mask_or":mask,"interface_histogram":r.buckets,"only_interface_3":r.buckets[8],
        "independent_fcs":false,"checkpoints":checkpoints});
    let mut normal = include_str!("../../../verification/v50/c6-normal.txt").lines();
    if normal.next() != Some("SLOS C6 0.0.50 normal 1000 rf=0") {
        return Err("ordinary image");
    }
    let (_, _, restored) = super::timing_count(normal, 32)?;
    let active_filter = pure["queues"][2]["armed_filter"]
        .as_u64()
        .ok_or("active filter")?;
    let equal = (2..=3).all(|j| u64::from(r.filters[j][0]) == active_filter);
    let verified = pure["matched_beacons"].as_u64().ok_or("target count")? > 0;
    Ok(
        json!({"pure_rust":pure,"vendor_passive":vendor,"normal":restored,
        "active_filter_agrees":equal,"live_access":false,"rf_verified":verified,"source_authenticated":false}),
    )
}

#[test]
fn rejects_mismatched_queue_slots() {
    for (old, new) in [
        ("QUEUE 2 63 63", "QUEUE 2 63 31"),
        ("QUEUE 1", "QUEUE 2"),
        ("MATCH 1 0", "MATCH 1 1"),
        ("PATH 2 20", "PATH 2 18"),
    ] {
        let log = PURE50.replacen(old, new, 1);
        assert_ne!(log, PURE50);
        assert!(replay("queue6", "queue6", &log, 50).is_err());
    }
    assert!(slos_rt::c6_queue::reference(&REF50.replace("IFACE 0", "IFACE 1")).is_none());
}

const FREE60: &str = include_str!("../../../verification/v60/c6-free6.txt");
const FE60: &str = include_str!("../../../verification/v60/c6-fe6.txt");

pub(super) fn verify60() -> Result<Value> {
    let (a, free) = replay("free6", "free6", FREE60, 60)?;
    let (b, fe) = replay("fe6", "fe6", FE60, 60)?;
    let host = |log: &str| log.lines().map(hold::witness).collect::<Result<Vec<_>>>();
    let first = host(include_str!("../../../verification/v60/host-free6.txt"))?;
    let second = host(include_str!("../../../verification/v60/host-fe6.txt"))?;
    let mut normal = include_str!("../../../verification/v60/c6-normal.txt").lines();
    let mut s3 = include_str!("../../../verification/v60/s3-normal.txt").lines();
    if first.len() != 2
        || second.len() != 2
        || include_str!("../../../verification/v60/s3-ap.txt")
            .lines()
            .ne(["AP UP 6"])
        || normal.next() != Some("SLOS C6 0.0.60 normal 1000 rf=0")
        || s3.next() != Some("SLOS 2 0.0.60 gp=0 period=1000 rf=0 mode=normal")
        || !s3
            .next_back()
            .is_some_and(|l| l.starts_with("PASS 7 denied, recovery,"))
    {
        return Err("clock test receipts");
    }
    if free["modem_clocks"][2]["armed"] != fe["modem_clocks"][1]["armed"] {
        return Err("clock crossover");
    }
    let (_, _, restored) = super::timing_count(normal, 32)?;
    let matched = free["matched_beacons"].as_u64().ok_or("target count")?
        + fe["matched_beacons"].as_u64().ok_or("target count")?;
    let us = [
        a.duration_us[1],
        a.duration_us[2],
        b.duration_us[1],
        b.duration_us[2],
    ];
    Ok(
        json!({"free6":free,"fe6":fe,"target_beacon_verified":matched>0,
        "active_timer_us":us,"timer_responses":us.iter().flatten().count(),
        "measured_fe_frequency_hz":Value::Null,"host":[first,second],"c6_normal":restored,
        "s3_vendor_ap_started":true,"c6_vendor_library":false,"c6_tx_attempted":false,"live_access":false}),
    )
}

#[test]
fn require_coherent_modem_windows() {
    for (mode, src, from, to) in [
        ("free6", FREE60, "131071 0 72", "131071 97791 72"),
        ("fe6", FE60, "124927 0 72", "131071 0 72"),
        ("fe6", FE60, "16377855 16252928", "16383999 16252928"),
        (
            "fe6",
            FE60,
            "16383999 16350719 250",
            "16383999 16252928 250",
        ),
        ("fe6", FE60, "CCA 10 2 80000", "CCA 10 2 79999"),
        ("fe6", FE60, "LIVE 14 ", "LIVE 13 "),
        ("free6", FREE60, "MATCH 0 0", "MATCH 0 1"),
    ] {
        let corrupted = src.replacen(from, to, 1);
        assert_ne!(corrupted, src);
        assert!(replay(mode, mode, &corrupted, 60).is_err(), "{from}");
    }
    let swapped = FREE60.replace("free6", "fe6");
    assert!(replay("fe6", "fe6", &swapped, 60).is_err());
}

const LIVE59: &str = include_str!("../../../verification/v59/c6-live6.txt");

pub(super) fn verify59() -> Result<Value> {
    let trial = replay("live6", "live6", LIVE59, 59)?.1;
    let matched = trial["matched_beacons"].as_u64().ok_or("target count")?;
    let host = include_str!("../../../verification/v59/host-ap.txt")
        .lines()
        .map(hold::witness)
        .collect::<Result<Vec<_>>>()?;
    let mut normal = include_str!("../../../verification/v59/c6-normal.txt").lines();
    let mut s3 = include_str!("../../../verification/v59/s3-normal.txt").lines();
    if host.len() != 2
        || include_str!("../../../verification/v59/s3-ap.txt")
            .lines()
            .ne(["AP UP 6"])
        || normal.next() != Some("SLOS C6 0.0.59 normal 1000 rf=0")
        || s3.next() != Some("SLOS 2 0.0.59 gp=0 period=1000 rf=0 mode=normal")
        || !s3
            .next_back()
            .is_some_and(|l| l.starts_with("PASS 7 denied, recovery,"))
    {
        return Err("live6 board receipts");
    }
    let (_, _, restored) = super::timing_count(normal, 32)?;
    Ok(
        json!({"pure_rust":trial,"target_beacon_verified":matched>0,"host":host,
        "s3_vendor_ap_started":true,"c6_vendor_library":false,"c6_normal":restored,
        "c6_tx_attempted":false,"live_access":false,"simultaneous_measurements_verified":false}),
    )
}

#[test]
fn reject_mixed_live_sources() {
    for (a, b) in [
        ("LIVE 5 ", "LIVE 6 "),
        ("LIVE 19 ", "STALE 19 "),
        ("LIVE 6 50514 50519", "LIVE 6 50509 50519"),
        ("21 0 21 0 2", "21 0 21 16384 2"),
        ("21 0 21 0 2", "21 0 101 0 2"),
        ("CKGEN 1 10 14 14", "CKGEN 1 10 10 10"),
        ("14 131071 97791 72", "14 131071 97791 100"),
        ("MATCH 0 0", "MATCH 0 1"),
    ] {
        let altered = LIVE59.replacen(a, b, 1);
        assert_ne!(altered, LIVE59);
        assert!(replay("live6", "live6", &altered, 59).is_err(), "{a}");
    }
}

const CLOCK57: &str = include_str!("../../../verification/v57/c6-ckgen6.txt");
pub(super) fn verify57() -> Result<Value> {
    let trial = replay("ckgen6", "ckgen6", CLOCK57, 57)?.1;
    let matched = trial["matched_beacons"].as_u64().ok_or("target count")?;
    if include_str!("../../../verification/v57/s3-ap.txt")
        .lines()
        .ne(["AP UP 6"])
        || include_str!("../../../verification/v57/host-ap.txt")
            .lines()
            .ne(["WINDOWS BEFORE 0", "WINDOWS AFTER 0"])
    {
        return Err("independent AP evidence mismatch");
    }
    Ok(
        json!({"pure_rust":trial,"target_beacon_verified":matched>0,"c6_vendor_library":false,
        "s3_vendor_ap_started":true,"host_observed_target":false,"ap_emission_verified":false,
        "live_access":false,"c6_tx_attempted":false}),
    )
}

#[test]
fn reject_mixed_ckgen_evidence() {
    let result = verify57().unwrap();
    let data = &result["pure_rust"];
    assert_eq!(data["clock_supply"][2]["active"], 14);
    assert_eq!(data["baseband"]["windows"][2]["bb_reset"], false);
    assert_eq!(data["receiver"][1][0]["power"], 14);
    assert_eq!(result["target_beacon_verified"], false);
    assert_eq!(result["ap_emission_verified"], false);
    for (from, to) in [
        ("CKGEN 2 10 14 14 10 250", "CKGEN 2 10 14 14 14 250"),
        ("BBGATE 2 0 0 0 14 14", "BBGATE 2 0 256 0 14 14"),
        ("14 131071 97791", "10 131071 97791"),
        ("CKGEN 1 10 10 10", "CKGEN 1 10 11 11"),
        ("MATCH 0 0", "MATCH 0 1"),
    ] {
        let changed = CLOCK57.replacen(from, to, 1);
        assert_ne!(changed, CLOCK57);
        assert!(replay("ckgen6", "ckgen6", &changed, 57).is_err());
    }
}

const OFF56: &str = include_str!("../../../verification/v56/c6-off.txt");

const ON56: &str = include_str!("../../../verification/v56/c6-on.txt");
const AP56: &str = include_str!("../../../verification/v56/s3-ap.txt");
const STA56: &str = include_str!("../../../verification/v56/c6-sta.txt");

fn receipts56(ap: &str, sta: &str) -> Result<Value> {
    let mut records = sta.lines();
    let strength = records
        .next()
        .and_then(|s| s.strip_prefix("SCAN 6 1 "))
        .and_then(|s| s.parse::<i8>().ok())
        .filter(|r| *r < 0)
        .ok_or("pair scan")?;
    if ap
        .lines()
        .ne(["AP UP 6", "AP LEASE 1", "AP RX 16", "END AP56"])
        || records.ne(["WPA2 6 1", "DHCP 4 24 1", "UDP RX 16", "END ST56"])
    {
        return Err("incomplete paired receipts");
    }
    Ok(
        json!({"source":"verification/v56/s3-ap.txt and c6-sta.txt","vendor_library":true,
        "ap":"S3","station":"C6","channel":6,"rssi_dbm":strength,
        "wpa2":true,"dhcp_prefix":24,"udp_roundtrips":16,"payload_bytes_each":256,
        "raw_fcs_observed":false,"he_verified":false,"internet_tested":false}),
    )
}

pub(super) fn verify56() -> Result<Value> {
    let off = replay("sync6", "off", OFF56, 55)?.1;
    let on = replay("sync6", "on", ON56, 55)?.1;
    let matched = on["matched_beacons"].as_u64().ok_or("pair match count")?;
    let vendor = receipts56(AP56, STA56)?;
    Ok(
        json!({"pure_rust":{"ap_off":off,"ap_on":on,"image_version":"0.0.55","vendor_library":false,
        "target_beacon_verified":matched>0,"tx_attempted":false},
        "live_access":false,"vendor_pair":vendor}),
    )
}

#[test]
fn require_both_roles_and_terminal_receipts() {
    for (from, to) in [
        ("DHCP 4 24 1", "DHCP 4 24 0"),
        ("UDP RX 16", "UDP RX 15"),
        ("END ST56", "END AP56"),
        ("SCAN 6 1", "SCAN 6 2"),
    ] {
        assert!(receipts56(AP56, &STA56.replace(from, to)).is_err());
    }
    assert!(receipts56(&AP56.replace("AP RX 16", "AP RX 15"), STA56).is_err());
    assert!(receipts56(STA56, AP56).is_err());
    assert!(receipts56(AP56, &format!("{STA56}\nextra")).is_err());
}

#[test]
fn sync6_checks_new_evidence() {
    let v = verify56().unwrap();
    let record = &v["pure_rust"]["ap_off"];
    assert_eq!(record["matched_beacons"], 0);
    assert_eq!(record["synthesizer"]["control_codes"], json!([256, 256]));
    for (from, to) in [
        ("BBGATE 2 0 256", "BBGATE 2 0 0"),
        ("COARSE 1 402659328", "COARSE 1 402659329"),
        ("MATCH 1 0", "MATCH 1 1"),
        ("DIV55 word=40413", "DIV55 word=40414"),
    ] {
        let changed = OFF56.replacen(from, to, 1);
        assert_ne!(changed, OFF56);
        assert!(replay("sync6", "off", &changed, 55).is_err());
    }
}

const READY51: &str = include_str!("../../../verification/v51/c6-ready6.txt");
const BUF51: &str = include_str!("../../../verification/v51/c6-buf6.txt");

pub(super) fn verify51() -> Result<Value> {
    verify_images(
        include_str!("../../../verification/v51/images.txt"),
        ["first", "ready6", "buf6", "normal"],
    )?;
    let first = replay(
        "ready6",
        "first",
        include_str!("../../../verification/v51/c6-first.txt"),
        51,
    )?
    .1;
    let ready = replay("ready6", "ready6", READY51, 51)?.1;
    let buf = replay("buf6", "buf6", BUF51, 51)?.1;
    let mut normal = include_str!("../../../verification/v51/c6-normal.txt").lines();
    if normal.next() != Some("SLOS C6 0.0.51 normal 1000 rf=0") {
        return Err("ordinary image");
    }
    let (_, _, restored) = super::timing_count(normal, 32)?;
    let matches = ready["matched_beacons"].as_u64().ok_or("order matches")?
        + buf["matched_beacons"].as_u64().ok_or("buffer matches")?;
    Ok(
        json!({"initial_build":first,"trials":[ready,buf],"normal":restored,
        "checkpoints":["before_publication","armed","tail","stopped"],
        "vendor_library":false,"live_access":false,"rf_verified":matches>0,"source_authenticated":false}),
    )
}

#[test]
fn rejects_swapped_ready_and_buffer_records() {
    for (old, new) in [
        ("READYRX 1 1", "READYRX 1 0"),
        ("5 0 0 0 256", "5 0 0 12 256"),
        ("QUEUE 1 63 63 896 131072", "QUEUE 1 63 63 896 896"),
        ("MATCH 1 0", "MATCH 1 1"),
    ] {
        let log = BUF51.replacen(old, new, 1);
        assert_ne!(log, BUF51);
        assert!(replay("buf6", "buf6", &log, 51).is_err());
    }
    assert!(replay("buf6", "buf6", &READY51.replacen("ready6", "buf6", 1), 51).is_err());
}

#[test]
fn late_beacon_replay() {
    // Synthetic last-bucket completion on an existing transcript. Never
    // embedded in the report and never evidence of over-air reception.
    let log = READY51
        .replace("SETUP 1 0 0 0 32768 0", "SETUP 1 0 0 0 32768 1")
        .replace(
            "PHY 1 129 129 1 0 250 WIFI 1",
            "PHY 1 129 129 1 1 250 WIFI 1",
        )
        .replace(
            "250001 0 262400 0 1082130432 1 0",
            "250001 16384 262432 262400 1082130432 1 17",
        )
        .replace(
            "LAYER 1 0 0 0 0 0 0 0 0 0",
            "LAYER 1 0 16384 1 440 0 343 0 1 1",
        )
        .replace("MATCH 0 0", "MATCH 0 1")
        .replace("TRACE 1 0 0 0 ", "TRACE 1 250002 250002 250002 ")
        .replace(
            "returned=0,0 data=0,0 beacons=0,0",
            "returned=0,1 data=0,0 beacons=0,1",
        );
    let trial = replay("ready6", "ready6", &log, 51).unwrap().1;
    assert_eq!(trial["matched_beacons"], 1);
    assert_eq!(trial["layers"][1]["queue_completions"], 1);
    for (from, to) in [
        ("MATCH 0 1", "MATCH 0 2"),
        ("343 0 1 1", "343 0 0 1"),
        ("250002 250002 250002", "250002 250002 250003"),
        ("16384 262432 262400", "16384 262432 262432"),
    ] {
        assert!(replay("ready6", "ready6", &log.replace(from, to), 51).is_err());
    }
}
