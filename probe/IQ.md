# SLOS · Rust IQ recorder

The standalone host binary talks to an **external ESP32-S3 instrument** running the [receive-only FSB1 firmware](https://github.com/Keven-Crick/esp32-space-observatory/tree/v1.3.0/firmware) based on [ESP-SDR](https://github.com/ESPARGOS/esp-sdr). SLOS firmware does not implement FSID or raw RF capture. No device image is distributed or installed by this tool. Operate only with authorized inputs. The instrument uses a vendor PHY with boot calibration. A zero post-boot counter cannot establish zero emissions.

## Use

Build at the repository root. Use one console client. The port must be a trusted instrument. Save to a new private file outside the repository. Substitute the actual port and filenames.

```sh
cargo build --release --locked -p slos-probe --bin slos-iq
slos-iq capture COM5 2437 32 survey.bin
slos-iq capture8 COM5 2437 32 survey8.bin
slos-iq inspect survey8.bin
slos-iq spectrum survey8.bin survey8.csv
observatory inspect survey8.bin
```

The first four commands after the build use the binary from target/release. The optional last command uses [SpaceXway](https://github.com/spacelibres/SpaceXway). Its snapshot decoders expect format 4. Only the generic inspector was verified with format 8.

## Accepted instrument

- Native serial 921600, 240 MHz ESP32-S3, fixed antenna path, inverted Q. Center frequency is an integer from 2402 to 2480 MHz. The local policy limits a session to 1–128 snapshots, 60 seconds with a blocking read timeout of 1.8 seconds. No arbitrary console forwarding.
- Check SYNC, FSID, uptime, temperature below 68 °C, receive-only audit and center frequency. Use bandwidth setting 14 and gain index 75. Require a complete burst, bad=0, no reported post-boot blocked tones, unchanged boot calibration count and a final status check. No output file is opened until the session passes validation. A disk I/O failure may still leave a partial file.
- Reject CRC errors before adjusting clock units. Recompute CRC after conversion. Verify count, sequence starting at zero, frequency, encoding, duration, increasing device times, no overlapping nominal sample windows and nonconstant I and Q. Byte integrity and metadata checks cannot identify the RF source. Offline inspection can also accept synthetic recordings.

## Sample interpretation

Each file record is a byte F, little-endian u32 length, f64 host receipt time in Unix seconds, 52-byte FSB1 header, payload and CRC-32/ISO-HDLC over the header and payload. The length includes the receipt time and CRC. The 240 MHz start counter is rounded to the nearest 160 MHz tick and duration is truncated in that unit. Payload bytes remain untouched. The envelope time includes USB latency.

Each snapshot contains 16,380 complex samples at nominal 16 MS/s. Format 4 packs two signed nibbles per byte, I low and inverted Q high. Firmware removes DC and applies its own per-snapshot shift. Format 8 contains signed I followed by signed inverted Q, shifted right two bits from 10-bit components. Widen before correcting the sign of Q. RMS is computed after per-snapshot mean removal in stored code units. The edge count includes both rails of both stored components. The firmware clip count measures digital packing only.

A capture is a burst sequence. The inspector subtracts nominal acquisition time from successive start differences. It reports those inter-burst gaps separately from missing sequence numbers. Never concatenate the payloads as continuous time. The spectrum uses independent 1,024-point complex FFTs, periodic Hann weights, per-window DC removal and inverse shift scaling. Each snapshot provides 15 complete nonoverlapping windows. The last 1,020 samples do not enter the spectrum. Mean powers are expressed relative to the strongest bin in each file. Bin spacing is 15,625 Hz. Absolute power and oscillator error are uncalibrated.

[实机对照记录](../verification/v7/README.md)
