//! Host-only FSB1 capture. A valid recording alone does not establish its source.
#![forbid(unsafe_code)]
mod fsb;
mod link;
mod spectrum;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::Path,
    time::Duration,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn show(r: &fsb::Report) {
    let samples = r.snapshots * fsb::COUNT;
    println!(
        "lo_mhz={} bits={} rate=16000000 snapshots={} iq_pairs={samples} sampled_us={:.2} inter_burst_idle_us={:.3} clipped_components={} edge_components={} rms_i={:.4} rms_q={:.4} gain={:?} shifts={:?}",
        r.mhz,
        r.bits,
        r.snapshots,
        samples as f64 / 16.,
        r.dead_ticks as f64 / 160.,
        r.clipped,
        r.edge_components,
        r.i_rms,
        r.q_rms,
        r.gain,
        r.shifts
    )
}
fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}
fn load(path: &str) -> Result<Vec<u8>> {
    let mut data = vec![];
    File::open(path)?
        .take((fsb::MAX_RECORD * fsb::LIMIT + 1) as u64)
        .read_to_end(&mut data)?;
    Ok(data)
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [op, path] if op == "inspect" => show(&fsb::inspect(&load(path)?)?),
        [op, path, dest] if op == "spectrum" => {
            save(Path::new(dest), spectrum::csv(&load(path)?)?.as_bytes())?
        }
        [op, port, freq, count, dest] if op == "capture" || op == "capture8" => {
            let path = Path::new(dest);
            if path.try_exists()? {
                return Err("use a new output file".into());
            }
            let mhz = freq.parse()?;
            let n = count.parse()?;
            let mut usb = serialport::new(port, 921600)
                .timeout(Duration::from_millis(1800))
                .dtr_on_open(false)
                .open()?;
            usb.write_request_to_send(false)?;
            std::thread::sleep(Duration::from_millis(300));
            usb.clear(serialport::ClearBuffer::Input)?;
            let mut device = link::Link::new(usb);
            device.sync()?;
            let (data, report) = device.capture(mhz, n, op == "capture8")?;
            save(path, &data)?;
            show(&report)
        }
        _ => {
            return Err(
                "slos-iq capture|capture8 PORT MHZ COUNT NEW.bin | slos-iq inspect RECORDING.bin | slos-iq spectrum RECORDING.bin NEW.csv"
                    .into(),
            );
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_replace_existing_capture() {
        let path = std::env::temp_dir().join(format!(
            "slos-iq-{}-{}.bin",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        save(&path, b"protected").unwrap();
        assert!(save(&path, b"new").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"protected");
        std::fs::remove_file(path).unwrap()
    }
}
