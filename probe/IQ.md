# SLOS · Rust IQ recorder

The standalone host binary talks to an **external ESP32-S3 instrument** running the [receive-only FSB1 firmware](https://github.com/Keven-Crick/esp32-space-observatory/tree/v1.3.0/firmware) based on [ESP-SDR](https://github.com/ESPARGOS/esp-sdr). SLOS firmware does not implement FSID or raw RF capture. The separate replay-test command targets only the SLOS iq-lab image. No device image is distributed or installed by this tool. Operate only with authorized inputs. The instrument uses a vendor PHY with boot calibration. A zero post-boot counter cannot establish zero emissions.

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

## FSB1 instrument

- Native serial 921600, 240 MHz ESP32-S3, fixed antenna path, inverted Q. Center frequency is an integer from 2402 to 2480 MHz. The snapshot mode limits a session to 1–128 snapshots, 60 seconds with a blocking read timeout of 1.8 seconds. No arbitrary console forwarding.
- Check SYNC, FSID, uptime, temperature below 68 °C, receive-only audit and center frequency. Use bandwidth setting 14 and gain index 75. Require a complete burst, bad=0, no reported post-boot blocked tones, unchanged boot calibration count and a final status check. No output file is opened until the session passes validation. A disk I/O failure may still leave a partial file.
- Reject CRC errors before adjusting clock units. Recompute CRC after conversion. Verify count, sequence starting at zero, frequency, encoding, duration, increasing device times, no overlapping nominal sample windows and nonconstant I and Q. Byte integrity and metadata checks cannot identify the RF source. Offline inspection can also accept synthetic recordings.

## Sample interpretation

Each file record is a byte F, little-endian u32 length, f64 host receipt time in Unix seconds, 52-byte FSB1 header, payload and CRC-32/ISO-HDLC over the header and payload. The length includes the receipt time and CRC. The 240 MHz start counter is rounded to the nearest 160 MHz tick and duration is truncated in that unit. Payload bytes remain untouched. The envelope time includes USB latency.

Each snapshot contains 16,380 complex samples at nominal 16 MS/s. Format 4 packs two signed nibbles per byte, I low and inverted Q high. Firmware removes DC and applies its own per-snapshot shift. Format 8 contains signed I followed by signed inverted Q, shifted right two bits from 10-bit components. Widen before correcting the sign of Q. RMS is computed after per-snapshot mean removal in stored code units. The edge count includes both rails of both stored components. The firmware clip count measures digital packing only.

A capture is a burst sequence. The inspector subtracts nominal acquisition time from successive start differences. It reports those inter-burst gaps separately from missing sequence numbers. Never concatenate the payloads as continuous time. The spectrum uses independent 1,024-point complex FFTs, periodic Hann weights, per-window DC removal and inverse shift scaling. Each snapshot provides 15 complete nonoverlapping windows. The last 1,020 samples do not enter the spectrum. Mean powers are expressed relative to the strongest bin in each file. Bin spacing is 15,625 Hz. Absolute power and oscillator error are uncalibrated.

[实机对照记录](../verification/v7/README.md)

## Continuous output from the external instrument

The [IQS1 protocol](https://github.com/ESPARGOS/esp-sdr/blob/3ab3b65b/docs/iq-stream.md) uses filtered, decimated samples. It is independent of FSB1. The 16 MS/s input clock is nominal. Output rates are 62,500, 125,000 or 250,000 complex pairs/s. The command selects 8 or 16 bits per component. Use 1–60 seconds, no simultaneous clients and a new local file.

```sh
slos-iq stream COM5 2437 60 8 250000 high8.iqs
slos-iq stream COM5 2437 30 16 125000 wide16.iqs
slos-iq check-stream high8.iqs
```

Each file contains the start line, bounded IQS1 frames and the device end report. No host timestamps are inserted between frames. The host requires CRC, frame order, sample continuity, no loss flags, a matching final frame count and zero reported device errors or losses. Integer division of the input count by the decimation must equal the received pair count. Input counts are checked against the device interval to 1%. The host compares elapsed times within 2% plus 50 ms for transport. It buffers a finite session in memory and creates a new file only after final verification. Failed attempts should be diagnosed from the console output. File metadata and device self-reports do not authenticate the source.

## Offline check against a known reference

`slos-iq tone-test FILE.iqs REF_HZ TOL_HZ` takes an independently known absolute tone frequency and a tolerance. Use a stable carrier offset by 2–45% of the nominal output rate from the selected LO. Maximum accepted tolerance is rate / 256. Use a controlled setup with a calibrated source, appropriate attenuation and an independent timebase. Do not infer hardware calibration from ordinary over-the-air recordings.

The test rejects digital rail hits. On each complete 4,096-pair window it corrects Q polarity, subtracts DC and mixes down the expected offset. The phase advance of successive 64-sample sums estimates residual frequency. The fitted tone must explain at least 95% of the AC energy and meet tolerance in every window. The tool reports unused tail samples. This cannot distinguish oscillator error from signal drift, prove analog linearity, or identify a satellite. Analog compression requires independently measured input levels and a gain sweep.

For a private wired test with the normal RF instrument disconnected, see [iq-lab](../boards/xiao-s3/README.md#wired-iq-replay). [Continuous results and limits](../verification/v8/README.md).

## Offline digital correction

`slos-iq cal-test FILE.iqs REF_HZ TOL_HZ` inherits the tone checks and requires a constant gain byte. Use only an isolated, controlled reference. The first full window trains a model in Q-corrected coordinates. Least squares fits a constant, cosine and sine to each channel at the estimated frequency. For z = DC + u exp(jt) + v exp(−jt), set k = v / conj(u). With w = z − DC, evaluate (w − k conj(w)) / (1 − |k|²). Reject ill-conditioned fits, amplitudes below four counts and |k| above 0.2.

Freeze DC and k for all later windows. Require at least one full held-out window. Each must have residual DC magnitude and image amplitude at most 2% of its fitted desired amplitude. These are lab thresholds. The ratios are amplitudes, not powers. The incomplete tail contributes to file integrity checks only. Coefficients are printed only after all checks pass. No file or device setting is changed. A coherent interferer, compression, frequency-dependent error or a bad reference can invalidate physical interpretation.

## Three-reference offline LO check

```sh
slos-iq lo-check LOW.iqs LOW_HZ HIGH.iqs HIGH_HZ HELD.iqs HELD_HZ TOL_HZ
```

Supply three independently referenced IQS1 recordings with the same nominal center, format, rate and fixed gain. Use one stable offset tone per file. This command only reads files. SLOS startup statistics lack the raw samples needed by this estimator.

All tones must be 2–45% of nominal sample rate away from center. The low and high tones must bracket center by at least 10% of rate on each side. Place the held tone between them and at least 5% of rate from both. Each file needs at least two complete 4,096-pair windows with no tail. The single-tone test enforces 95% explained AC energy and a maximum nominal frequency mismatch of rate / 256 per window.

Let x be the independently known source offset from nominal center and y the signed baseband frequency computed in nominal sample-clock units. Fit x = c + s y to the two endpoint means. Report c in Hz and (s − 1) × 10⁶ in ppm. With those parameters frozen, require every window, including the held recording, to have absolute residual at most TOL_HZ, positive and bounded by rate / 1024. The extrema suffice because the model is affine. Tolerance applies to the residual. Frequency drift between sessions or inaccurate references can bias both parameters. The output cannot establish a hardware lock or identify an RF source.
