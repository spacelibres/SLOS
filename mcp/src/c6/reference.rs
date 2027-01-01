//! Offline replay. Separate receiver modes, elapsed times and outcome units.
use crate::tools::Result;
use serde_json::{Value, json};
use slos_rt::{c6_reference as reference, c6_synth, c6_wifi};
const VENDOR: &str = include_str!("../../../verification/v38/vendor.txt");
const BEFORE: &str = include_str!("../../../verification/v38/c6-before.txt");
const AFTER: &str = include_str!("../../../verification/v38/c6-ref6.txt");
const AGAIN: &str = include_str!("../../../verification/v38/c6-repeat.txt");

fn trial(log: &str, source: &str, retained: bool) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.38 ref6 1000 rf=0") {
        return Err("reference image");
    }
    let observations = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let syn: [&str; 4] = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let nrx = lines.next().ok_or("missing NRX")?;
    let div = c6_synth::verify_reference(syn, nrx).ok_or("reference divider")?;
    if syn[0].starts_with("SYN 0 107 ") != retained
        || lines.next() != Some(div.to_string().as_str())
    {
        return Err("wrong reference profile");
    }
    let phy = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let t = reference::rust(observations, phy, retained).ok_or("invalid observations")?;
    let front = if retained {
        c6_wifi::verify_retained(phy)
    } else {
        c6_wifi::verify_auto(phy)
    }
    .ok_or("invalid receiver state")?;
    let step = if retained {
        [201408, 201328, 201470, 201408]
    } else {
        [201367, 201309, 201558, 201367]
    };
    if lines.next() != Some(front.to_string().as_str())
        || front.returned != [0, 0]
        || t.steps != [step; 2]
        || t.samples
            .iter()
            .flatten()
            .any(|s| s.selectors != step[0] || s.queue != 13)
    {
        return Err("reference summary mismatch");
    }
    let s = t.samples[0][0];
    let usb = super::mac_summary(lines, source)?;
    Ok(
        json!({"source":source,"retained_profile":retained,"steps":t.steps,"limits":s.limits,"agc_word":s.agc,"bbpll_reference":if retained{107}else{99},"power":s.power,"clocks":s.clocks,"forced_clocks":s.forced,"control":s.control,"nrx":s.nrx,"queue":s.queue,"restored":div.restored,
    "returned":front.returned,"beacons":front.beacons,"channel6":t.channel6,"usb":usb}),
    )
}
fn official(log: &str) -> Result<Value> {
    let scans = reference::vendor(log).ok_or("invalid vendor scan")?;
    let first = scans[0].samples[0];
    for scan in &scans {
        if scan.aps != 2
            || scan.samples.iter().any(|s| {
                s.nrx != c6_synth::NRX6
                    || s.limits != [79, 78, 78, 79]
                    || s.clocks != 131071
                    || s.forced != 97791
                    || s.power != 15
                    || s.agc != 1028
                    || s.control != 72
                    || s.queue != 29
                    || !matches!(s.selectors, 201470 | 201520)
            })
        {
            return Err("vendor reference mismatch");
        }
    }
    Ok(
        json!({"source":"embedded verification/v38/vendor.txt","passive":true,"channel":6,"requested_ms":250,"ap_records":scans.each_ref().map(|s|s.aps),"elapsed_us":scans.each_ref().map(|s|s.elapsed),"power":first.power,"clocks":first.clocks,"forced_clocks":first.forced,"control":first.control,"limits":first.limits,"nrx":first.nrx,"queue":first.queue,"agc_word":first.agc,"selectors":scans.each_ref().map(|w|w.samples.map(|s|s.selectors))}),
    )
}
pub(super) fn verify() -> Result<Value> {
    Ok(json!({"vendor":official(VENDOR)?,
    "rust":[trial(BEFORE,"embedded verification/v38/c6-before.txt",false)?,trial(AFTER,"embedded verification/v38/c6-ref6.txt",true)?,trial(AGAIN,"embedded verification/v38/c6-repeat.txt",true)?],
    "controlled_ap":false,"source_identified":false,"rust_over_air":false,"lock":"unknown","live_access":false}))
}

#[test]
fn separate_reference_and_retained() {
    for (log, retained) in [(BEFORE, false), (AFTER, true), (AGAIN, true)] {
        trial(log, "test", retained).unwrap();
        assert!(trial(log, "test", !retained).is_err());
        for token in [
            "OBS 2 2", "STEP 1", "SYN 3", "NRX", "PHY 0", "FRONT", "failed=0",
        ] {
            assert!(trial(&log.replacen(token, "bad", 1), "test", retained).is_err());
        }
    }
    assert!(official(&VENDOR.replace(" 2\nEND REF", " 0\nEND REF")).is_err());
    assert!(official(BEFORE).is_err());
}
