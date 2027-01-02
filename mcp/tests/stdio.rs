use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

fn exchange(requests: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_slos-mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    writeln!(input, "bad json").unwrap();
    writeln!(input, "{}", "X".repeat(17000)).unwrap();
    for request in requests {
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let rows: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(rows[0]["error"]["code"], -32700);
    assert_eq!(rows[1]["error"]["code"], -32600);
    rows.into_iter().skip(2).collect()
}
fn start() -> Vec<Value> {
    vec![
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    ]
}
fn call(n: &str, args: Value) -> Value {
    json!({"jsonrpc":"2.0","id":n,"method":"tools/call","params":{"name":n,"arguments":args}})
}
fn result(r: &Value) -> Value {
    assert_eq!(r["result"]["isError"], false);
    serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
}
#[test]
fn real_stdio_all_tools() {
    let mut inputs = start();
    inputs.extend([
        json!({"jsonrpc":"2.0","method":"tools/list","id":2}),
        call("slos_info", json!({})),
        call("slos_filter_response", json!({"ratio":0.0625})),
        call("slos_filter_response", json!({"ratio":1.125})),
        call("slos_queue_trial", json!({"pause_frames":32})),
        call("slos_verify", json!({})),
        call("slos_sweep", json!({})),
        call("slos_c6_verify", json!({})),
    ]);
    let r = exchange(&inputs);
    assert_eq!(r.len(), 9);
    let s3 = result(&r[6]);
    assert_eq!(
        s3["s3_v26"]["trials"][1]["episodes"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
    assert_eq!(s3["s3_v26"]["console"]["tagged"], 34816);
    let rx = result(&r[8]);
    let direct = &rx["direct_v80"];
    assert_eq!(direct["registrations"], 2);
    assert_eq!(direct["committed_blocks"], 2048);
    assert_eq!(direct["adc_samples"], 65536);
    assert_eq!(direct["resumed_at"], 256);
    assert_eq!(direct["s3_gateway"], false);
    assert_eq!(direct["rf_iq_verified"], false);
    assert_eq!(direct["restore_receipts"], true);
    assert_eq!(direct["live_access"], false);

    let station = &rx["station_v79"];
    assert_eq!(station["tcp_registrations"], 2);
    assert_eq!(station["committed_blocks"], 1024);
    assert_eq!(station["adc_samples"], 32768);
    assert_eq!(station["resumed_at"], 64);
    assert_eq!(station["rf_iq_verified"], false);
    assert_eq!(station["restore_receipts"], true);

    let wifi = &rx["wifi_v78"];
    assert_eq!(wifi["vendor_library"], true);
    assert_eq!(wifi["wifi_rx_tx_verified"], true);
    assert_eq!(wifi["rf_iq_verified"], false);
    assert_eq!(wifi["round_trips"], 32);
    assert_eq!(wifi["samples"], 1024);
    assert_eq!(wifi["restore_receipts"], true);

    let edge = &rx["adc_edge_v77"];
    for (k, order, writes) in [("baseline", [1, 2], 0), ("pulsed", [2, 1], 3)] {
        for (i, pos) in order.into_iter().enumerate() {
            let row = &edge[k][i];
            assert_eq!(row["window"], pos);
            assert_eq!(row["writes"], writes);
            assert_eq!(row["drift"], 0);
        }
    }
    let pair = &rx["adc_flow_v76"];
    assert_eq!(pair["target_beacon_verified"], false);
    assert_eq!(pair["same_constant"], true);
    for i in 0..4 {
        let r = &pair["active_windows"][i];
        assert_eq!(r["divider"], [0, 2, 0, 2][i]);
        assert_eq!(r["select"], [1, 0, 1, 0][i]);
        assert_eq!(r["constant_signed10"], serde_json::json!([-63, -63]));
        assert_eq!(r["mismatches_64"], 0);
        assert_eq!(r["changed_mask"], 0x700);
    }
    let stream = &rx["stream_v75"];
    assert_eq!(stream["target_beacon_verified"], false);
    assert_eq!(stream["rf_iq_verified"], false);
    assert_eq!(stream["same_active_routes"], true);
    assert_eq!(
        stream["upper_lags_words"],
        serde_json::json!([8, 16, 32, 64, 128, 256])
    );
    for i in 0..4 {
        let row = &stream["pure_rust"]["flow"][i];
        let active = matches!(i, 1 | 2);
        let x = if active { -63 } else { 0 };
        assert_eq!(row["constant_signed10"], serde_json::json!([x, x]));
        assert_eq!(row["upper_changed_mask"], if active { 0x700 } else { 0 });
        assert_eq!(row["upper_changes"], if active { 2304 } else { 0 });
        assert_eq!(row["upper_mismatches"][3], 0);
        assert_eq!(row["written"], 16384);
    }
    let noise = &rx["noise_v74"];
    assert_eq!(noise["different_active_controls"], false);
    assert_eq!(noise["target_beacon_verified"], false);
    assert_eq!(noise["same_active_routes"], true);
    for i in 0..4 {
        let row = &noise["pure_rust"]["noise"][i];
        assert_eq!(row["enabled_at_entry"], true);
        assert_eq!(row["polls"], 7500);
        assert_eq!(row["raw_range"], serde_json::json!([2560, 2560]));
        assert_eq!(row["projection_range"], serde_json::json!([-384, -384]));
        assert_eq!(row["changed_mask"], 0);
    }

    let sdm = &rx["sdm_v73"];
    assert_eq!(sdm["status_changed_before_fraction"], true);
    assert_eq!(sdm["same_active_routes"], true);
    assert_eq!(sdm["same_endpoints"], true);
    assert_eq!(
        sdm["pure_rust"]["sdm"][1][1],
        serde_json::json!([83, 221, 3, 4])
    );
    assert_eq!(sdm["pure_rust"]["synthesizer"]["lock"], "unknown");
    assert_eq!(sdm["target_beacon_verified"], false);

    let agc = &rx["agc_watch_v72"];
    assert_eq!(agc["target_beacon_verified"], false);
    assert_eq!(agc["same_active_routes"], true);
    for i in 0..4 {
        let held = if i == 1 { 7500 } else { 0 };
        assert_eq!(
            agc["pure_rust"]["agc_watch"][i],
            serde_json::json!([7500, 127, 127, 127, 127, 0, 0, held])
        );
    }

    let sw = &rx["rx_switch_v71"];
    assert_eq!(sw["same_intermediate_routes"], true);
    assert_eq!(sw["target_beacon_verified"], false);
    for (name, i, rf, aux) in [
        ("aux6", 5, 32768, 0),
        ("aux6", 10, 32768, 512),
        ("cfg6", 5, 32768, 512),
        ("cfg6", 10, 32959, 512),
    ] {
        let row = &sw[name]["pure_rust"]["routes"][i as usize]["pbus"];
        assert_eq!(row["before"][0], rf);
        assert_eq!(row["before"][2], aux);
        assert_eq!(row["primary_candidate"], 10);
    }

    let rf = &rx["rf_select_v70"];
    assert_eq!(rf["target_beacon_verified"], false);
    let samples = rf["pure_rust"]["routes"].as_array().unwrap();
    assert_eq!(samples.len(), 20);
    for (i, r) in samples.iter().enumerate() {
        let candidate = if i / 5 == 2 { Some(10) } else { None };
        assert_eq!(r["pbus"]["primary_candidate"].as_u64(), candidate);
        assert_eq!(r["primary_candidate"].as_u64(), candidate);
        assert!(r["secondary_candidate"].is_null());
    }

    let bus = &rx["pbus_v69"];
    assert_eq!(bus["target_beacon_verified"], false);
    assert_eq!(bus["host"].as_array().unwrap().len(), 2);
    let routes = bus["pure_rust"]["routes"].as_array().unwrap();
    assert_eq!(routes.len(), 20);
    for (i, r) in routes.iter().enumerate() {
        let s = &r["pbus"];
        assert_eq!(s["stable"], true);
        assert_eq!(s["before"][0], 0);
        assert_eq!(s["before"][1], [0, 201328, 201470, 0][i / 5]);
        assert_eq!(s["before"][2], 0);
        assert_eq!(s["range_match_mask"], 0);
        assert_eq!(s["aux_matches_rx"], false);
    }

    let plan = &rx["gain_plan_v68"];
    let saved: Value =
        serde_json::from_str(include_str!("../../verification/v68/gain-plan.json")).unwrap();
    assert_eq!(*plan, saved);
    assert_eq!(plan["rows"], json!([80, 72]));
    assert_eq!(plan["historical_v61"]["vendor_callbacks"], 14);
    assert_eq!(plan["historical_v66"]["vendor_callbacks"], 15);
    assert_eq!(
        plan["projections"][0]["primary_candidates"],
        json!([10, 16, 26, 32, 38, 44, 50, 58])
    );
    assert_eq!(plan["projections"][1]["primary_candidates"], json!([78]));
    assert_eq!(plan["gain_ram_verified"], false);
    let iq = &rx["rx_iq_v67"];
    assert_eq!(iq["target_beacon_verified"], false);
    let mut changes = [[0u32; 9]; 3];
    changes[0][3] = 0x6000_0000;
    changes[2][3] = 1 << 16;
    assert_eq!(iq["adjacent_stable_xor"], json!(changes));
    for (i, mode) in ["iqctrl6", "iqstep6"].iter().enumerate() {
        let v = &iq[*mode];
        assert_eq!(v["returned"], json!([0, 0]));
        for j in 0..2 {
            let window = &v["rx_iq"][j];
            assert_eq!(window["polls"], 250);
            assert_eq!(window["restored"], json!([2, 0, 0x2624_0c02]));
            assert_eq!(iq["historical_v66_callback_xor"][2 * i + j][0], 0x1000_0800);
            assert_eq!(iq["host"][i][j]["channel"], 6);
        }
    }
    assert_eq!(iq["iqstep6"]["rx_iq"][1]["codes"], json!([1, 0]));

    let inputs = &rx["digital_v66"];
    assert_eq!(inputs["target_beacon_verified"], false);
    assert_eq!(inputs["pure"]["returned"], json!([0, 0]));
    assert_eq!(
        inputs["reference_init_disagreement"],
        json!([0, 0, 0, 0, 0, 0, 0, 0, 0])
    );
    assert_eq!(
        inputs["outside_v65_masks"],
        json!([0, 0, 0, 0x1dff0002, 0, 0, 0x5c00, 0, 0])
    );
    assert_eq!(inputs["rx_iq_codes"]["pure"], json!([0, 0]));
    assert_eq!(inputs["rx_iq_codes"]["reference"], json!([-1, -9]));
    let comparison = &inputs["separate_reference"];
    assert_eq!(comparison["saved"], 15);
    assert_eq!(
        comparison["interval_bounds"],
        json!([[1, 1], [1, 1], [13, 13]])
    );
    assert_eq!(comparison["raw_fcs"], false);
    for row in comparison["callback_rows"].as_array().unwrap() {
        assert_eq!(
            row,
            &json!([
                268437506,
                819207,
                236077640,
                4261404674u32,
                0,
                370148880,
                639913988,
                68739840,
                54528
            ])
        );
    }

    let gates = &rx["bbseq_v65"];
    assert_eq!(gates["verified_host_observations"], 3);
    assert_eq!(gates["host"][0][0]["error"], 170);
    assert_eq!(gates["target_beacon_verified"], false);
    assert_eq!(gates["paired_inputs_equal"], true);
    assert_eq!(gates["vendor_live_readback"], false);
    for mode in ["bbseq6", "bbrev6"] {
        let trial = &gates[mode];
        assert_eq!(
            trial["analog_ranges"]["active"]["selector"],
            json!([40960, 40960])
        );
        for i in 0..4 {
            let phase = &trial["gate_sequence"][i];
            let edge = i == if mode == "bbseq6" { 2 } else { 1 };
            let active = matches!(i, 1 | 2);
            assert_eq!(phase["edge"], edge);
            assert_eq!(phase["middle"], u32::from(active && !edge) * 2);
            assert_eq!(phase["armed"], u32::from(active) * 2);
            assert_eq!(phase["restored"], 0);
            assert_eq!(phase["polls"], 250);
            assert_eq!(phase["inputs"], phase["tail_inputs"]);
            assert_eq!(
                phase["input_xor"],
                json!([
                    4,
                    0x0a40_0000u32,
                    0xe000_e000u32,
                    256,
                    1 << 29,
                    6,
                    0x6000,
                    256
                ])
            );
        }
    }
    let path = &rx["rfpath_v64"];
    assert_eq!(path["before"], path["after_pure"]);
    assert_eq!(path["pure"]["rf_path"].as_array().unwrap().len(), 5);
    assert_eq!(path["xor"], json!([0, 0, 0, 0, 0, 44, 20, 20]));
    assert_eq!(path["separate_reference"]["callbacks"], 15);
    assert_eq!(path["separate_reference"]["raw_fcs"], false);
    assert_eq!(path["reference_live_analog"], false);
    assert_eq!(path["target_beacon_verified"], false);
    assert_eq!(path["after_reference"]["bbpll4"], 107);
    assert_eq!(
        path["filter_model"]["compatible_rc_if_fresh"],
        json!([27, 28, 29, 30])
    );
    assert!(path["filter_model"]["measured_rc"].is_null());
    assert_eq!(path["bb_gate_bit28_observed"], false);
    let adc = &rx["bbadc_v63"];
    assert_eq!(adc["target_beacon_verified"], false);
    assert_eq!(adc["history"]["simultaneous"], false);
    assert_eq!(adc["rf_lock"], "unknown");
    assert!(adc["measured_adc_hz"].is_null());
    for mode in ["bbadc6", "rate6"] {
        for i in 0..2 {
            let r = &adc[mode]["adc_windows"][i];
            let changed = mode == "rate6" && i == 1;
            assert_eq!(r["before"], r["restored"]);
            assert_eq!(r["before"]["reg4"], 99);
            assert_eq!(r["digital_polls"], 250);
            assert_eq!(r["armed"], r["stopped"]);
            assert_eq!(r["armed"]["adc_div_code"], if changed { 2 } else { 0 });
            assert_eq!(r["armed"]["digital_selection"], if changed { 0 } else { 1 });
            assert_eq!(r["armed"]["reset_b"], 1);
            assert_eq!(r["armed"]["bbpll_lock"], json!([true, true]));
            assert_eq!(r["armed"]["input_short"], false);
        }
    }
    let crossover = &rx["index_v62"];
    assert_eq!(crossover["target_beacon_verified"], false);
    assert_eq!(crossover["historical_offset_from_80"], 71);
    assert_eq!(crossover["verified_host_observations"], 3);
    assert_eq!(crossover["host"][0]["follow_up"]["error"], 170);
    assert!(crossover["host"][0]["follow_up"]["rssi_dbm"].is_null());
    for (mode, order) in [("index6", [48, 50]), ("reverse6", [50, 48])] {
        for (i, index) in order.into_iter().enumerate() {
            let w = &crossover[mode]["index_windows"][i];
            assert_eq!(w["index"], index);
            assert_eq!(w["before"], w["restored"]);
            assert_eq!(w["active"], w["stopped"]);
            assert_eq!(w["polls"], 250);
            assert_eq!(w["ranges"]["gain_index"], json!([index, index]));
            assert_eq!(w["ranges"]["selector"], json!([0, 0]));
            assert_eq!(w["ranges"]["fe_gain_field"], json!([192, 192]));
        }
    }
    let analog = &rx["analog_v61"];
    assert_eq!(analog["target_beacon_verified"], false);
    assert_eq!(analog["lock"], "unknown");
    let rust = &analog["pure"]["analog_ranges"]["active"];
    let library = &analog["separate_reference"];
    assert_eq!(library["callbacks"], 14);
    assert_eq!(library["raw_fcs"], false);
    for (name, a, b) in [
        ("frequency_config", 16384, 17028),
        ("wait_bit", 0, 1),
        ("adc_selection", 1, 0),
        ("fe_gain_field", 192, 151),
        ("gain_index", 48, 50),
        ("cca_byte", 191, 191),
    ] {
        assert_eq!(rust[name], json!([a, a]));
        assert_eq!(library["active"][name], json!([b, b]));
    }
    assert_eq!(library["before_listener"]["wait_bit"], json!([1, 1]));
    assert_eq!(rust["selector"], json!([0, 0]));
    assert_eq!(library["active"]["selector"], json!([201328, 201470]));
    let clocks = &rx["clock_v60"];
    assert_eq!(clocks["timer_responses"], 12);
    assert_eq!(clocks["target_beacon_verified"], false);
    assert_eq!(clocks["c6_vendor_library"], false);
    assert!(clocks["measured_fe_frequency_hz"].is_null());
    for mode in ["free6", "fe6"] {
        for i in 0..4 {
            let state = &clocks[mode]["modem_clocks"][i];
            assert_eq!(state["before"], state["restored"]);
            assert_eq!(state["armed"], state["stopped"]);
            assert_eq!(state["polls"], 250);
        }
    }
    for field in ["enable_xor", "force_xor"] {
        assert_eq!(
            clocks["fe6"]["passive_clock_comparison"][field][1],
            serde_json::json!([0, 0, 0])
        );
    }
    let live = &rx["live_v59"];
    assert_eq!(live["target_beacon_verified"], false);
    assert_eq!(live["c6_vendor_library"], false);
    let clocks = &live["pure_rust"]["passive_clock_comparison"];
    assert_eq!(clocks["same_session"], false);
    assert_eq!(clocks["historical_callbacks"], 15);
    assert_eq!(
        clocks["enable_xor"],
        serde_json::to_value([[0x1800; 3]; 2]).unwrap()
    );
    assert_eq!(
        clocks["force_xor"],
        serde_json::to_value([[0x17dff; 3]; 2]).unwrap()
    );
    let running = &live["pure_rust"]["running"]["windows"];
    assert_eq!(running.as_array().unwrap().len(), 4);
    for window in running.as_array().unwrap() {
        assert_eq!(window["samples"].as_array().unwrap().len(), 5);
        assert_eq!(window["changed"], serde_json::json!([[], [], [], []]));
        assert_eq!(window["ambiguous"], serde_json::json!([[], [], [], []]));
        for sample in window["samples"].as_array().unwrap() {
            assert_eq!(sample["queue"], serde_json::json!([21, 21]));
            assert_eq!(sample["events"], serde_json::json!([0, 0]));
            assert_eq!(sample["control"], 2);
            assert_eq!(
                sample["paired_reads"],
                serde_json::to_value([[0, 0]; 10]).unwrap()
            );
        }
    }
    let hold = &rx["hold_v58"];
    assert_eq!(
        hold["pure_rust"]["tracking"][1]["different_from_release"],
        7500
    );
    assert_eq!(hold["pure_rust"]["tracking"][1]["changes"], 0);
    assert_eq!(hold["target_beacon_verified"], false);
    assert_eq!(hold["host"][0]["rssi_dbm"], -20);
    let passive = &hold["vendor_reference"];
    assert_eq!(passive["matched_callbacks"], 15);
    assert_eq!(
        passive["intervals"][0]["changed"],
        serde_json::json!(["nrx_error", "mpdu", "end", "fcs_error"])
    );
    assert_eq!(
        passive["intervals"][1]["callback_bounds"],
        serde_json::json!([12, 12])
    );
    assert_eq!(passive["fcs_available"], false);
    let clock = &rx["ckgen_v57"];
    assert_eq!(clock["pure_rust"]["clock_supply"][2]["restored"], 10);
    assert_eq!(clock["pure_rust"]["clock_supply"][2]["polls"], 250);
    assert_eq!(clock["host_observed_target"], false);
    assert_eq!(clock["c6_vendor_library"], false);
    let pair = &rx["pair_v56"];
    assert_eq!(pair["pure_rust"]["target_beacon_verified"], false);
    assert_eq!(
        pair["pure_rust"]["ap_on"]["returned"],
        serde_json::json!([0, 0])
    );
    assert_eq!(pair["vendor_pair"]["vendor_library"], true);
    assert_eq!(pair["vendor_pair"]["udp_roundtrips"], 16);
    let link = &rx["digital_link_v54"];
    assert_eq!(link["source"], "host synthetic");
    assert_eq!(link["pairs"], 8);
    assert_eq!(link["chips"], 456896);
    for field in ["device_access", "rf_verified", "over_air", "he_verified"] {
        assert_eq!(link[field], false);
    }
    let v51 = &rx["rx_v51"];
    assert_eq!(v51["normal"]["samples"], 1024);
    assert_eq!(v51["vendor_library"], false);
    assert_eq!(v51["rf_verified"], false);
    assert_eq!(v51["initial_build"]["mode"], "ready6");
    for (t, mode) in ["ready6", "buf6"].into_iter().enumerate() {
        let trial = &v51["trials"][t];
        assert_eq!(trial["mode"], mode);
        assert_eq!(trial["matched_beacons"], 0);
        let synth = &trial["synthesizer"];
        assert_eq!(synth["recalculated_hz"], 2_437_000_923u64);
        assert_eq!(synth["lock"], "unknown");
        assert!(synth["control_codes"].is_null() && synth["measured_hz"].is_null());
        for bank in 0..2 {
            for phase in 0..4 {
                assert_eq!(synth["readback_codes"][bank][phase], 172);
            }
        }
        for i in 1..=2 {
            assert_eq!(trial["layers"][i]["queue_completions"], 0);
            let queue = &trial["queues"][i];
            assert_eq!(queue["armed_filter"], 131072);
            assert_eq!(queue["quiescent"], true);
            let states = &queue["checkpoints"];
            assert_eq!(states[0]["ready"], u32::from(t == 1 || i == 2));
            assert_eq!(states[0]["buffer_low"], 12);
            for j in [1, 2] {
                assert_eq!(states[j]["rx_enabled"], true);
                assert_eq!(
                    states[j]["buffer_low"],
                    if t == 1 && i == 2 { 0 } else { 12 }
                );
            }
            assert_eq!(states[3]["rx_enabled"], false);
            assert_eq!(states[3]["buffer_low"], 12);
        }
    }
    let v50 = &rx["rx_v50"];
    assert_eq!(v50["normal"]["samples"], 1024);
    assert_eq!(v50["vendor_passive"]["matched_beacons"], 29);
    assert_eq!(v50["vendor_passive"]["only_interface_3"], 29);
    assert_eq!(v50["vendor_passive"]["independent_fcs"], false);
    assert_eq!(v50["active_filter_agrees"], true);
    assert_eq!(v50["pure_rust"]["matched_beacons"], 0);
    assert_eq!(v50["pure_rust"]["returned"][1], 0);
    assert_eq!(v50["rf_verified"], false);
    for i in 0..4 {
        let q = &v50["pure_rust"]["queues"][i];
        assert_eq!(q["early"], 63);
        assert_eq!(q["quiescent"], true);
        assert_eq!(q["armed_filter"], if i == 2 { 131072 } else { 896 });
    }
    let v49 = &rx["rx_v49"];
    assert_eq!(v49["normal"]["samples"], 1024);
    assert_eq!(v49["vendor_passive"]["matched_beacons"], 29);
    assert_eq!(v49["vendor_passive"]["independent_fcs"], false);
    assert_eq!(v49["vendor_passive"]["interface_mask_or"], 8);
    assert_eq!(v49["pure_rust"]["matched_beacons"], 0);
    assert_eq!(v49["pure_rust"]["returned"][1], 0);
    assert_eq!(v49["pure_rust"]["policy_masks"][2][0], 1088);
    assert_eq!(v49["rf_verified"], false);
    let v48 = &rx["rx_v48"];
    assert_eq!(v48["normal"]["samples"], 1024);
    assert_eq!(v48["vendor_station"]["dhcp_v4"], true);
    assert_eq!(v48["vendor_station"]["rssi_dbm"], -60);
    assert_eq!(v48["vendor_station"]["prefix"], 24);
    assert_eq!(v48["rust_associated"], false);
    assert_eq!(v48["rf_verified"], false);
    assert_eq!(v48["digital"]["shared"]["total_us"], 24900);
    for i in 0..2 {
        let t = &v48["trials"][i]["tracking"];
        assert_eq!(t[i]["manual_gate"], false);
        assert_eq!(t[i]["ready"], 40960);
        assert_eq!(t[1 - i]["ready"], 0);
        assert_eq!(t[i]["shutdown"], 0);
    }
    let v47 = &rx["rx_v47"];
    assert_eq!(v47["normal"]["samples"], 1024);
    assert_eq!(v47["digital"]["profile"]["symbols"], 9216);
    assert_eq!(
        v47["digital"]["profile"]["stages"]
            .as_array()
            .unwrap()
            .len(),
        14
    );
    assert_eq!(v47["rf_verified"], false);
    let stages = &v47["digital"]["profile"];
    assert_eq!(stages["additive_us"], 29646);
    assert_eq!(stages["correlation_replay_us"], 9433);
    for i in 0..2 {
        let t = &v47["trials"][i];
        assert_eq!(t["index_sweep"], false);
        for j in 0..2 {
            let v = if i == j { 0 } else { 201472 };
            let r = &t["tracking"][j];
            assert_eq!(r["preset"], i != j);
            assert_eq!(r["before"], 0);
            for key in ["after", "held", "tuned", "first"] {
                assert_eq!(r[key], v);
            }
            assert_eq!(r["changes"], 0);
            let layer = &t["layers"][j + 1];
            assert_eq!(layer["returned_mask"], 0);
            for k in ["last_nonzero_us", "next_changed_us", "event_us"] {
                assert_eq!(layer["trace"].get(k), Some(&serde_json::Value::Null));
            }
            assert_eq!(r["released"], v);
            assert_eq!(r["last"], v);
            assert_eq!(r["snapshots"], serde_json::json!([v, v, v]));
            assert_eq!(t["layers"][j + 1]["trace"]["selector_end"], v);
            assert_eq!(t["layers"][j + 1]["fcs_mask"], 0);
        }
    }
    let v46 = &rx["rx_v46"];
    assert_eq!(v46["normal"]["samples"], 1024);
    assert_eq!(v46["rf_verified"], false);
    assert_eq!(v46["quiet"]["tracking"][0]["first"], 201472);
    assert_eq!(v46["digital"]["shared_taps_histogram"][11], 143);
    assert_eq!(v46["digital"]["batch"]["fixed_us"], 254157);
    for (i, n) in [2, 3].into_iter().enumerate() {
        let t = &v46["trials"][i];
        assert_eq!(t["survey"]["routes"]["events"].as_array().unwrap().len(), n);
        assert_eq!(t["tracking"][0]["last"], 201367);
        assert_eq!(t["tracking"][1]["last"], 201470);
    }
    let path = &rx["rx_v45"];
    assert_eq!(path["normal"]["samples"], 1024);
    assert_eq!(path["rf_verified"], false);
    assert_eq!(path["digital"]["damaged_work"]["hits"], 1715);
    assert_eq!(path["digital"]["cached"]["damaged_us"], 4314);
    assert_eq!(path["trials"].as_array().unwrap().len(), 2);
    for trial in path["trials"].as_array().unwrap() {
        let layers = trial["layers"].as_array().unwrap();
        assert_eq!(layers.len(), 4);
        assert!(
            layers
                .iter()
                .all(|r| r["returned_mask"] == 0 && r["fcs_mask"] == 0)
        );
        let sweeps = trial["survey"]["routes"].as_array().unwrap();
        assert_eq!(sweeps.len(), 4);
        for s in sweeps {
            let rows = s["rows"].as_array().unwrap();
            assert_eq!(rows.len(), 17);
            for row in rows {
                assert_eq!(row["shift"].is_null(), s["test"] == true);
            }
        }
    }
    let routes = &rx["rx_v44"];
    assert_eq!(routes["rf_verified"], false);
    assert_eq!(routes["normal"]["samples"], 1024);
    assert_eq!(routes["digital"]["source"], "synthetic");
    assert_eq!(routes["trials"].as_array().unwrap().len(), 2);
    for trial in routes["trials"].as_array().unwrap() {
        let sweeps = trial["survey"]["routes"].as_array().unwrap();
        assert_eq!(sweeps.len(), 4);
        for s in sweeps {
            let rows = s["rows"].as_array().unwrap();
            assert_eq!(rows.len(), 17);
            for row in rows {
                if s["test"] == true {
                    assert!(row["shift"].is_null());
                    assert_eq!(row["period"], 0);
                } else {
                    assert_eq!(row["period"], 64);
                    assert!(row["shift"].as_u64().is_some_and(|k| k < 64 && k % 2 == 0));
                }
            }
        }
    }
    let split = &rx["rx_v43"];
    assert_eq!(split["rf_verified"], false);
    assert_eq!(split["digital"]["positive"], 12);
    assert_eq!(split["digital"]["negative"], 4);
    assert_eq!(split["digital"]["source"], "synthetic");
    assert_eq!(split["trials"].as_array().unwrap().len(), 2);
    for t in split["trials"].as_array().unwrap() {
        let s = &t["survey"];
        assert_eq!(s["wraps"], 576);
        assert_eq!(s["words"], 1179648);
        assert_eq!(s["varying"].as_array().unwrap().len(), 6);
        assert_eq!(s["decoder_connected"], false);
        for i in 0..4 {
            for j in 0..18 {
                let period = if i == 0 || i == 3 || matches!(j, 0 | 4 | 6) {
                    1
                } else if j < 4 {
                    0
                } else {
                    64
                };
                assert_eq!(s["periods"][i][j], period);
                assert_eq!(s["high_words"][i][j], if period == 64 { 16384 } else { 0 });
            }
        }
    }
    let tap = &rx["rx_v42"];
    assert_eq!(tap["digital"]["positive"], 12);
    assert_eq!(tap["digital"]["negative"], 4);
    assert_eq!(tap["digital"]["over_air"], false);
    assert_eq!(tap["reload_changed_indices"], 0);
    assert_eq!(tap["trials"].as_array().unwrap().len(), 2);
    for t in tap["trials"].as_array().unwrap() {
        let s = &t["survey"];
        assert_eq!(s["wraps"], 576);
        assert_eq!(s["last_lap_words"], 1179648);
        assert_eq!(s["upper_bits_present"], 36);
        assert_eq!(s["low_changes"], 0);
        assert_eq!(s["nonzero_by_profile"], serde_json::json!([0, 18, 18, 0]));
        assert_eq!(s["decoder_connected"], false);
        for p in 0..4 {
            for j in 0..18 {
                let period = if p == 0 || p == 3 {
                    1
                } else if j == 1 {
                    32
                } else {
                    64
                };
                assert_eq!(s["periods"][p][j], period);
            }
        }
    }
    let audit = &rx["rx_v41"];
    assert_eq!(audit["changed_indices"], 39);
    assert_eq!(audit["reload_changed_indices"], 0);
    assert_eq!(audit["reload"]["returned"], serde_json::json!([0, 0]));
    assert_eq!(audit["indices"].as_array().unwrap().len(), 39);
    assert_eq!(audit["changed_bits"], 511);
    assert_eq!(audit["digital"]["cases"], 22);
    assert_eq!(audit["digital"]["source"], "synthetic");
    assert_eq!(audit["digital"]["over_air"], false);
    assert_eq!(audit["rf_verified"], false);
    for i in 0..2 {
        let trial = &audit["trials"][i];
        assert_eq!(trial["distinct"], 75 + i);
        assert_eq!(trial["returned"], serde_json::json!([0, 0]));
        for j in 0..4 {
            assert_eq!(trial["ends"][j][0], 7500);
            assert_eq!(trial["ends"][j][4], 0);
        }
    }
    let meter = &rx["meter_v40"];
    assert_eq!(meter["timer_completions"], 36);
    assert_eq!(meter["trials"].as_array().unwrap().len(), 3);
    assert_eq!(meter["reload_changed_indices"], 0);
    for t in meter["trials"].as_array().unwrap() {
        assert_eq!(t["returned"], serde_json::json!([0, 0]));
        assert_eq!(t["restored"], 2);
        for i in 0..4 {
            assert_eq!(t["policy_masks"][i], serde_json::json!([1088, 1088, 1088]));
            assert_eq!(t["rx_info"][i], serde_json::json!([0, 0, 0, 0]));
        }
    }
    for k in [
        "gain_table_readback",
        "sync_verified",
        "rf_verified",
        "controlled_ap",
        "live_access",
    ] {
        assert_eq!(meter[k], false);
    }
    let cold = &rx["cold_v39"];
    assert_eq!(cold["synchronization"], "unverified");
    assert_eq!(cold["rf_verified"], false);
    assert_eq!(cold["trials"].as_array().unwrap().len(), 3);
    for (i, trial) in cold["trials"].as_array().unwrap().iter().enumerate() {
        assert_eq!(trial["initial_clocks"], serde_json::json!([0, 0]));
        assert_eq!(trial["returned"], serde_json::json!([0, 0]));
        assert_eq!(trial["channel6"], 0);
        for j in 0..2 {
            let w = &trial["windows"][j];
            assert_eq!(w["profile"], 2 * i + j);
            assert_eq!(w["checks"], 250);
            assert_eq!(w["cca_codes"], serde_json::json!([-65, -65]));
            assert_eq!(w["last_nonzero_polls"], 0);
        }
    }
    let direct = &cold["direct"];
    assert_eq!(direct["mode"], "agc6");
    assert_eq!(direct["returned"], serde_json::json!([0, 0]));
    assert_eq!(
        direct["windows"][1]["steps"],
        serde_json::json!([201367, 201293, 201559, 201367])
    );
    assert_eq!(direct["windows"][1]["forced"], 97791);
    assert_eq!(direct["windows"][1]["agc"], 1028);
    let paired = &rx["reference_v38"];
    assert_eq!(paired["vendor"]["ap_records"], serde_json::json!([2, 2]));
    assert_eq!(paired["controlled_ap"], false);
    assert_eq!(paired["rust_over_air"], false);
    assert_eq!(paired["rust"].as_array().unwrap().len(), 3);
    for i in 0..3 {
        let t = &paired["rust"][i];
        assert_eq!(t["retained_profile"], i > 0);
        assert_eq!(t["nrx"], paired["vendor"]["nrx"]);
        assert_eq!(t["returned"], serde_json::json!([0, 0]));
        assert_eq!(t["restored"], 2);
    }
    let bank = &rx["bank_v37"];
    assert_eq!(bank["trials"].as_array().unwrap().len(), 2);
    assert_eq!(bank["vendor_reference"], "build_only");
    assert!(bank.get("vendor_ap_count").unwrap().is_null());
    for f in [
        "table_committed",
        "table_readback_verified",
        "agc_tracking_verified",
        "controlled_ap",
        "rf_verified",
        "over_air",
    ] {
        assert_eq!(bank[f], false);
    }
    for trial in bank["trials"].as_array().unwrap() {
        assert_eq!(trial["restored"], 2);
        assert_eq!(trial["index50"], 201309);
        assert_eq!(
            trial["applied"],
            serde_json::json!([[81, 66, 66, 96], [79, 78, 78, 79]])
        );
        assert_eq!(trial["gain"]["beacon_channel6"], 0);
    }
    let gain = &rx["gain_v36"];
    assert_eq!(gain["trials"].as_array().unwrap().len(), 2);
    assert_eq!(gain["lock"], "unknown");
    for flag in [
        "calibrated",
        "agc_verified",
        "rf_verified",
        "over_air",
        "controlled_ap",
        "raw_table_embedded",
    ] {
        assert_eq!(gain[flag], false);
    }
    for trial in gain["trials"].as_array().unwrap() {
        assert_eq!(trial["distinct"], 73);
        assert_eq!(trial["slots"], 79);
        assert_eq!(trial["reference_code"], 201367);
        assert_eq!(trial["comparator"], serde_json::json!([0, 20, 0, 0]));
        assert_eq!(trial["beacon_channel6"], 0);
        assert_eq!(trial["synth"]["restored"], 2);
    }
    let synth = &rx["synth_v35"];
    assert_eq!(synth["lock"], "unknown");
    assert_eq!(synth["divider_verified"], true);
    assert!(synth["measured_hz"].is_null());
    assert_eq!(synth["rf_verified"], false);
    assert_eq!(synth["trials"].as_array().unwrap().len(), 2);
    for i in 0..2 {
        let t = &synth["trials"][i];
        assert_eq!(t["nominal_hz"], 2437000122_u32);
        assert_eq!(t["divider"], 40414);
        assert_eq!(t["restored"], 2);
        assert_eq!(t["front"]["returned"], serde_json::json!([0, 0]));
    }
    let front = &rx["front_v34"];
    assert_eq!(front["front_controls_verified"], true);
    for flag in ["phy_verified", "rf_verified", "over_air", "controlled_ap"] {
        assert_eq!(front[flag], false);
    }
    assert_eq!(front["trials"].as_array().unwrap().len(), 2);
    for i in 0..2 {
        let t = &front["trials"][i];
        assert_eq!(t["checks"], 1000);
        for field in ["returned", "data_fcs", "beacon_fcs"] {
            assert_eq!(t[field], serde_json::json!([0, 0]));
        }
        assert_eq!(t["usb"]["reported_rx"], 64);
    }
    let wifi = &rx["wifi_v33"];
    assert_eq!(wifi["digital_mac_ready"], true);
    for flag in ["phy_verified", "rf_verified", "over_air"] {
        assert_eq!(wifi[flag], false);
    }
    assert_eq!(wifi["trials"].as_array().unwrap().len(), 2);
    for i in 0..2 {
        let trial = &wifi["trials"][i];
        assert_eq!(trial["queues"], 2);
        assert_eq!(trial["returned"], 0);
        assert_eq!(trial["data_fcs"], 0);
        assert_eq!(trial["usb"]["reported_tx"], 64);
    }
    let mac = &rx["mac_v32"];
    assert_eq!(mac["link"], "usb");
    assert_eq!(mac["reported_rx"], 64);
    assert_eq!(mac["reported_tx"], 64);
    assert_eq!(mac["rf_verified"], false);
    assert_eq!(mac["he_verified"], false);
    let domain = &rx["domain_v31"];
    assert_eq!(domain["sample_identity_verified"], false);
    assert_eq!(domain["rf_verified"], false);
    for i in 0..2 {
        let trial = &domain["trials"][i];
        assert_eq!(trial["completions"], serde_json::json!([0, 48, 48, 48]));
        assert_eq!(trial["exact_windows"], 0);
        assert_eq!(trial["both_sums_windows"], 3 * i);
        assert_eq!(
            domain["handoffs"][i]["windows"]["observed_latch_completions"],
            8
        );
    }
    let win = &rx["windows_v30"];
    assert_eq!(win["rf_verified"], false);
    assert_eq!(win["length"], 6272);
    for trial in win["trials"].as_array().unwrap() {
        assert_eq!(trial["windows"]["reported_batches"], 64);
        assert_eq!(trial["windows"]["reported_synthetic"], 312);
        assert_eq!(trial["windows"]["observed_latch_completions"], 0);
        assert_eq!(trial["windows"]["private_receipts_embedded"], false);
    }
    let fir = &rx["fir_v29"];
    assert_eq!(fir["trials"][1]["segments"], 4352);
    assert_eq!(fir["reported_local_pairs_per_boot"], 112);
    assert_eq!(fir["observed_overlap_completions"], 0);
    assert_eq!(fir["private_receipts_embedded"], false);
    assert_eq!(fir["rf_verified"], false);
    let relay = &rx["relay_v28"];
    assert_eq!(relay["rf_verified"], false);
    assert_eq!(relay["capacity_batches"], 4);
    assert_eq!(relay["trials"][0]["segments"], 4352);
    assert_eq!(relay["trials"][1]["synthetic"], 624);
    assert_eq!(relay["synthetic_response"][3]["first_block_amplitude"], 0.0);
    let h = &rx["handoff_v27"];
    assert_eq!(h["filter_length"], 1024);
    assert_eq!(h["trials"][0]["segments"], 2304);
    assert_eq!(h["trials"][1]["profiles"][2]["varying_segments"], 1024);
    assert_eq!(h["rf_verified"], false);
    let v = &rx["rx_v26"];
    assert_eq!(v["bus"]["selector_readback"], json!([393, 256]));
    assert_eq!(v["trials"][1]["wraps"], 672);
    assert_eq!(v["trials"][0]["comparisons"].as_array().unwrap().len(), 6);
    assert_eq!(v["rf_verified"], false);
    assert_eq!(result(&r[8])["gate_v24"]["constant_nonzero"], 5120);
    assert_eq!(result(&r[8])["gate_v24"]["changes"], 0);
    assert_eq!(
        result(&r[8])["bus_v25"]["trials"][0]["varying_words"],
        20480
    );
    assert_eq!(result(&r[8])["bus_v25"]["trials"][1]["rf_verified"], false);
    assert!((0.000079..0.000080).contains(&result(&r[7])["interpolated_peak"].as_f64().unwrap()));
    assert_eq!(
        result(&r[7])["sixty_fourth_gain"].as_array().unwrap().len(),
        5
    );
    assert!(result(&r[7])["sixty_fourth_peak"].as_f64().unwrap() < 0.001);
    assert_eq!(result(&r[8])["usb_v23"]["synthetic_bytes"], 786432);
    assert_eq!(result(&r[8])["sense_v23"]["timeouts"], 8);
    assert_eq!(
        result(&r[7])["thirty_second_gain"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert!(result(&r[7])["thirty_second_peak"].as_f64().unwrap() < 0.001);
    assert_eq!(result(&r[8])["clock_v22"]["windows"], 36);
    assert_eq!(result(&r[7])["sixteenth_gain"].as_array().unwrap().len(), 5);
    assert!(result(&r[7])["sixteenth_peak"].as_f64().unwrap() < 0.001);
    assert_eq!(result(&r[8])["path_v21"]["timeouts"], 15);
    assert_eq!(result(&r[7])["eighth_gain"].as_array().unwrap().len(), 5);
    assert!(result(&r[7])["eighth_peak"].as_f64().unwrap() < 0.001);
    assert_eq!(result(&r[8])["written"], 8192);
    assert_eq!(result(&r[8])["rf_verified"], false);
    assert_eq!(result(&r[8])["normal"]["samples"], 65536);
    assert_eq!(r[0]["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(r[1]["result"]["tools"].as_array().unwrap().len(), 7);
    assert_eq!(result(&r[2])["device_access"], false);
    assert!((result(&r[3])["gain"].as_f64().unwrap() - 0.97480469).abs() < 1e-5);
    assert!(result(&r[4])["gain"].as_f64().unwrap() < 0.001);
    assert_eq!(result(&r[5])["dropped_frames"], 24);
    assert_eq!(result(&r[5])["resumed"], 289);
    assert_eq!(result(&r[6])["trials"].as_array().unwrap().len(), 6);
    assert_eq!(result(&r[6])["trials"][0]["received"], 35328);
    assert_eq!(result(&r[7])["gain"].as_array().unwrap().len(), 64);
    assert!(
        result(&r[7])["peak_folded_gain_over_sampled_bins"]
            .as_f64()
            .unwrap()
            < 0.001
    );
}
#[test]
fn reject_invalid_inputs_and_recover() {
    let mut inputs = start();
    inputs.insert(1, call("slos_info", json!({})));
    inputs.extend([
        call("write", json!({})),
        call("slos_verify", json!({"path":"private"})),
        call("slos_filter_response", json!({"ratio":2049})),
        call("slos_queue_trial", json!({"pause_frames":-1})),
        call("slos_queue_trial", json!({"pause_frames":0})),
    ]);
    let r = exchange(&inputs);
    assert_eq!(r[1]["error"]["code"], -32002);
    assert_eq!(r[2]["error"]["code"], -32602);
    for entry in &r[3..6] {
        assert_eq!(entry["result"]["isError"], true);
    }
    assert_eq!(result(&r[6])["dropped_frames"], 0);
}

#[test]
fn boundary_cannot_report_rf() {
    let mut rows = Vec::new();
    for i in 0..4 {
        let active = usize::from(matches!(i, 1 | 2));
        rows.push(format!(
            "BBGATE {i} 0 {} 0 {} {} {} {} 0 0",
            usize::from(i == 2) * 256,
            10 * active,
            10 * active,
            2 * active,
            2 * active
        ));
        rows.push(format!("BBPRE {i} 0 0 0 0 0 0 0 0 0 0"));
        rows.push(format!("BBPOST {i} 1 0 0 0 0 65537 0 0 0 0"));
    }
    let mut inputs = start();
    inputs.push(call("slos_c6_boundary", json!({"rows":rows})));
    rows.swap(0, 3);
    inputs.push(call("slos_c6_boundary", json!({"rows":rows})));
    let r = exchange(&inputs);
    let a = result(&r[1]);
    assert_eq!(a["rf_verified"], false);
    assert_eq!(a["windows"][2]["bb_reset"], true);
    assert_eq!(a["windows"][2]["fields"][0]["ambiguous"], true);
    assert_eq!(a["windows"][2]["fields"][5]["changed"], true);
    assert_eq!(r[2]["result"]["isError"], true);
}
