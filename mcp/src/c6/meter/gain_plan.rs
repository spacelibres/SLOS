//! Compare the generated schedule to independent historical observations.
//! Projections cannot establish the active RF stage, DC trim, or gain RAM contents.
use super::{FIRST, Result, SECOND, Value, json, replay};
use slos_rt::{
    c6_gain_plan::{Bank, expected},
    c6_queue::{reference61, reference66},
};

fn explain(selector: u32) -> Value {
    let bb = (selector & 511) as u16;
    json!({"selector":selector,"high":selector>>9,"baseband":bb,
        "primary_candidates":Bank::Primary.candidates(bb).collect::<Vec<_>>(),
        "secondary_candidates":Bank::Secondary.candidates(bb).collect::<Vec<_>>()})
}

fn prior_sweep(log: &str) -> Result<Value> {
    let (a, _) = replay("meter6", "meter6", log, 41)?;
    let mut possible = 0;
    let mut aligned = Vec::new();
    for (index, &value) in a.gain.iter().enumerate() {
        let code = (value & 511) as u16;
        possible += usize::from(Bank::Primary.candidates(code).next().is_some());
        if Bank::Primary
            .entry(index as u8)
            .is_some_and(|row| row.bb() == code)
        {
            aligned.push(index);
        }
    }
    Ok(json!({"observed":a.gain.len(),"codes_in_schedule":possible,"same_index":aligned}))
}

pub(in crate::c6) fn verify() -> Result<Value> {
    let (old, _, a) = reference61(include_str!("../../../../verification/v61/reference.txt"))
        .ok_or("gain reference 61")?;
    let (last, _, b, _) = reference66(include_str!("../../../../verification/v66/reference.txt"))
        .ok_or("gain reference 66")?;
    let reference = |n: u32, r: &[slos_rt::c6_analog::Pair]| -> Result<Value> {
        if n == 0 || r.iter().any(|pair| pair[2] != pair[6]) {
            return Err("missing or unstable historical selector");
        }
        Ok(
            json!({"vendor_callbacks":n,"listening":r.iter().map(|pair|explain(pair[2])).collect::<Vec<_>>()}),
        )
    };
    let mut projections = Vec::new();
    for (w, sample) in a.iter().enumerate().take(3).skip(1) {
        let selector = expected(w).ok_or("fixed projection")?;
        if selector != sample[2] {
            return Err("reference and projected selection disagree");
        }
        projections.push(explain(selector));
    }
    Ok(json!({
        "rows":[Bank::Primary.addresses().count(),Bank::Secondary.addresses().count()],
        "projections":projections,
        "historical_v41":[prior_sweep(FIRST)?,prior_sweep(SECOND)?],
        "historical_v61":reference(old.target[0],&a[1..])?,
        "historical_v66":reference(last.target[0],&b[1..])?,
        "gain_ram_verified":false,"physical_gain_db":Value::Null,"live_access":false,
        "same_session":false
    }))
}

#[test]
fn synthetic_projection_protocol_rejects_mixed_windows() {
    // Only exercise the parser. No generated rows are part of the board record.
    let mut data = String::new();
    for line in include_str!("../../../../verification/v67/c6-iqctrl6.txt").lines() {
        let mut row = line
            .split_ascii_whitespace()
            .map(String::from)
            .collect::<Vec<_>>();
        match row[0].as_str() {
            "SLOS" => {
                row[2] = "0.0.68".into();
                row[3] = "gaincode6".into()
            }
            "RXIQ" => continue,
            "ANALOG" => {
                if let Some(v) = expected(row[1].parse::<usize>().unwrap() / 5) {
                    row[4] = v.to_string();
                    row[8] = v.to_string();
                }
            }
            "INPUT" => row[5] = "0".into(),
            "OBS" => {
                row[7] = "100".into();
                row[11] = expected(row[1].parse().unwrap()).unwrap().to_string()
            }
            "PHY" if row[1] == "1" => {
                row[2] = "241".into();
                row[3] = "241".into()
            }
            "TRACE" => {
                if let Some(v) = expected(row[1].parse().unwrap()) {
                    row[6] = v.to_string()
                }
            }
            "AUTO" => {
                let v = expected(1 + row[1].parse::<usize>().unwrap()).unwrap();
                row[11] = v.to_string();
                row[13] = "7500".into();
                row[14] = v.to_string()
            }
            _ => (),
        }
        data.push_str(&row.join(" "));
        data.push('\n');
        if row[0] == "INPUT" {
            let i = row[1].parse::<usize>().unwrap();
            let bb = expected(i / 5).unwrap_or(0);
            data.push_str(&format!("ROUTE {i} 0 {bb} {bb} 0\n"));
        }
    }
    let check = |s: &str| replay("gaincode6", "gaincode6", s, 68);
    check(&data).unwrap();
    for tag in ["OBS 1 ", "ANALOG 5 ", "ROUTE 5 ", "TRACE 1 ", "AUTO 0 "] {
        let line = data.lines().find(|s| s.starts_with(tag)).unwrap();
        let changed = line.replacen("201328", "201470", 1);
        assert_ne!(changed, line);
        assert!(check(&data.replace(line, &changed)).is_err());
    }
}
