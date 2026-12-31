---
name: slos
description: Verify SpaceLibre SLOS dual-core Rust IQ delivery, analyze decimation or queue pressure, and interpret XIAO ESP32-S3 and ESP32-C6 evidence. 用于 SLOS 双核采集验证、降采样、背压和实机证据复核。
---

# SLOS

Answer in the user's language. Start with `slos_info({})` to identify the local MCP build. Keep the source of every result visible.

- **XIAO ESP32-C6** — Call `slos_c6_verify({})` for the v20 baseline and the separate v21 field `path_v21`. Only route 15 completed in the 16-route scan. All seven completed windows across the 22 controls were zero. Count the 15 timeouts separately. Reading a frozen report twice is one experiment. Report HP timer sampling, LP per-sample checks and host recomputation separately. For each 65,536-sample D0 run, the first frame seeds verification and 65,504 samples are recomputed. All five digital dump windows contained zero I and Q. Never call those windows antenna IQ. Verify USB identity independently of the port number. C6 uses its own RISC-V board directory and slos-c6 host binary.
- **S3 board evidence** — Call `slos_verify({})` to recalculate the embedded v19 summaries. Distinguish the v19 evidence from the MCP build. Report the version, normal and pressure trials separately, selected versus received pairs, all first missing and resumed frame numbers in the episodes array, and lowest observed return margin. This checks recorded aggregates only. It cannot confirm the state of a device connected today.
- **Filter behavior** — Use `slos_filter_response({"ratio":0.0625})` and `slos_filter_response({"ratio":1.125})` to compare passband and folding examples. The ratio is tone frequency divided by output rate. The result is quantized RMS amplitude relative to the synthetic input. A measured zero can be below quantization resolution. A few tones cannot establish a stopband guarantee.
- **Fixed vectors** — Call `slos_sweep({})` for 64 deterministic synthetic tones. Entry zero corresponds to frequency ratio 1/16. Use the measured folding maximum only for the sampled offsets around the first four harmonics. Report `eighth_peak` separately for ticks 126–130. The sixteenth band is still a limitation. Use the matching vectors instructions in the repository to compare physical S3, WASM and native Rust results.
- **Queue simulation** — Run `slos_queue_trial({"pause_frames":32})` for a deterministic service pause after frame 256. Queue depth is eight frames. Compare the simulation with the board's actual recovery. A frame count does not specify an exact wall-clock pause.

The built-in tools are local and read-only. If they are absent, use a trusted SLOS checkout and run `cargo test --locked --release -p slos-mcp` and `cargo test --locked --release -p slos-rt --test decimate -- --nocapture`. Check the matching verification directory before quoting any recorded numbers. Protocol and client setup live in [the repository](https://github.com/spacelibres/SLOS/blob/main/mcp/README.md).

For a new hardware test, use the board procedure in the matching checkout only when the user authorized device access. Verify the target board identity and port first. Use the ROM RAM-only load and matching probe, one subscription per boot. A timeout, missing final record, failed audit or unexpected sequence gap invalidates the trial. Preserve the failure separately. Do not infer permission to flash, tune, transmit, load binary PHY code or publish raw IQ. Never include board identifiers in public evidence.

Distinguish ADC telemetry, synthetic tests, replay, sparse raw windows and fixed-stride filtered IQ. For v19 the stride is 4,096 input positions per output pair. A queue drop leaves a real gap in delivered samples. The chip's digital counters do not establish antenna reception, physical continuity or calibrated rate. Keep `rf=0` unless independent evidence changes the conclusion.
