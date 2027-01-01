# SLOS · Seeed XIAO ESP32-S3

This example is GPL-3.0-only. The portable crates are Apache-2.0. Use a bare XIAO ESP32-S3 with native USB. D0 is GPIO1. Do not attach sensitive signals. Inspect the [Seeed pinout](https://wiki.seeedstudio.com/xiao_esp32s3_getting_started/) before connecting accessories.

## RAM 运行 / RAM execution

先确认设备型号和端口。以下命令会重启开发板并中断原程序。必须保留 `--ram`，重启或断电后恢复原 Flash 程序。此镜像只能用于 RAM。请勿将它作为可刷写固件。

From the repository root, build the probe with stable Rust. Install [espup](https://github.com/esp-rs/espup), the Espressif Rust toolchain, xtensa-esp-elf linker and espflash. Substitute your actual serial port for COM5. With a direct installation use the Espressif cargo binary in place of cargo +esp. The ELF path assumes the default Cargo target directory.

```sh
cargo build --release --locked -p slos-probe
cd boards/xiao-s3
cargo +esp build --release --locked
espflash board-info --port COM5 --no-stub
espflash flash --ram --no-stub --port COM5 --chip esp32s3 target/xtensa-esp32s3-none-elf/release/slos-xiao-s3
cd ../..
cargo run --release --locked -p slos-probe -- COM5
```

The board workspace uses esp-hal 1.3.0 and Rust linker support from esp-bootloader-esp-idf. The ROM loads the RAM image. No second-stage flash bootloader, Linux kernel, FreeRTOS or radio firmware is installed.

Read the [Xtensa port contract](PORT.md) before changing the HAL, linker script, stack layout or interrupt priorities.

## USB v2

Native USB Serial/JTAG, 921600 8N1, LF only. Send one command at a time. The decimal fields in DATA are core, acquisition sequence, acquisition start in microseconds since boot, raw 12-bit ADC, peak dispatch lateness in microseconds, missed periods and discarded publications.

| Request | Reply |
| --- | --- |
| HELLO | SLOS 2 0.0.38 gp=0 period=1000 rf=0 mode=normal |
| PROFILE | PROFILE, GP and RT load in ‰, packet and audit runtime in µs, packet, audit and idle stack depth in bytes, peak release-to-entry µs, rejected wait cycles |
| TIMING | timer-lab only. TIMING, one-shot firings, periodic firings, task wakes, peak deadline-to-entry µs |
| CAPTURE | capture-lab only. CAPTURE, blocks, bank A, bank B, first-to-last µs, peak block interval µs, minimum and maximum 12-bit reading |
| TAGAAAA … TAGZZZZ | TAG followed by the decimal ticket and progress counter. Four uppercase letters are required |
| HEALTH | PROGRESS followed by the low 32 bits of the acquisition counter |
| READ | DATA followed by seven unsigned decimal fields |
| STATUS | STATUS, IRQ count, samples consumed by the background task, retries, peak ISR body µs, watchdog feeds after startup, maximum absolute inter-IRQ interval error µs |
| KERNEL | KERNEL followed by ten decimal fields described below |
| OBJECTS | OBJECTS, staged frames, peak staging µs, posted notices, consumed notices, rejected notices, priority boosts, direct handoffs |
| BENCH | BENCH, stack test mask, switch callbacks, peak callback µs, samples processed, peak acquisition-to-packetizer µs, count at or above 1000 µs |
| FAULT | FAULT followed by a single unsigned code, available even offline if GP is responsive |
| FRAME | BLOCK 168 and LF, then exactly 168 binary bytes |
| Other | ERR DENIED |

KERNEL is an additive read-only command in 0.0.3. It returns ten u32 values in order. The first is the SRAM permission health flag. The second is a boot test bitmask (0 normally, 3 for verified denials on both CPUs in isolation-lab). Next are context changes, task preemptions, switch checks, audit faults, audit restarts, completed audits, audit entry count and verified audit resumes with packetizer progress. Individual counters can wrap. Each field is read independently. A single line is not an atomic snapshot. Once offline, KERNEL is unavailable.

An idle console typically receives ERR STALE on the first READ. This removes the expired sample. Retry after the next period. ERR EMPTY means no pending sample. ERR INVALID rejects inconsistent metadata. ERR OFFLINE means the supervisor latched a fault. HELLO alone does not certify that the second core is running. Check HEALTH and advancing records with the probe.

In normal mode the 400 µs ADC polling budget relies on a live clock and returning HAL calls. The sample timestamp is taken before conversion. No input voltage calibration or RF demodulation is performed.

BENCH and FAULT were added in 0.0.4. BENCH is unavailable offline. Its mask is normally zero. In isolation-lab the low four bits record denied read and write to the packet bank, then denied read and write to the audit bank. Expect 15. Timings are cumulative maxima at microsecond resolution. The callback measurement excludes some entry and exit work. The packetizer measurement starts at the sample's ISR timestamp and ends after its step, even when the FIFO is full. It excludes USB transport.

FAULT returns 0 while healthy, 1 for SRAM protection, 2 for stack or context integrity, 3 for scheduler failure, 4 for panic, 5 for resource authority, 6 for failed supervision, 7 for other execution failure, 8 for DMA staging failure and 9 for data mismatch. The first terminal reason wins until reset. Recoverable self-test faults remain in KERNEL. USB cannot clear the latch.

OBJECTS is read-only and unavailable offline. Starting in 0.0.5, valid FRAME responses go through two exclusive pool leases and a GDMA memory copy on CPU 0. The verifier checks the staged-frame counter delta against the number of accepted frames. Use one console client. Notice counts refer to the internal task queue, separate from the USB frame FIFO. Timing includes staging and byte comparison. It excludes USB transmission. Values are sampled independently and counters can wrap.

PROFILE, CAPTURE and TIMING are read-only USB v2 additions in 0.0.6. All three are refused offline. A live board returns ERR DENIED for an unavailable experiment. During an overlapping CAPTURE update the board may return ERR BUSY. The probe retries at most twice. Values are unsigned 32-bit and can wrap, including microsecond spans after about 71.6 minutes. Run tests soon after RAM load.

PROFILE estimates active service per window of at least 100 ms. GP excludes empty USB polling cycles. RT excludes time attributed to the idle thread, including input ring polling in capture-lab. Runtime counts intervals attributed to each task with the sampling ISR body subtracted. Stack depth is the maximum observed at saved context frames. Neither value bounds unobserved peaks. TIMING measures task entry relative to scheduled deadlines, independently of the PROFILE sample-to-packet latency.

### Block format

All integers are little-endian. Reject unknown formats, truncated transfers, invalid ADC values or CRC mismatches. Reopen the serial link and re-establish HELLO after framing loss. The probe stops on errors. Each valid FRAME request removes at most one block. A block older than 300 ms is consumed and rejected. READ has its own 50 ms limit.

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 4 | ASCII SLB2 |
| 4 | 4 | 1 for ADC12, 2 for signed I/Q pairs in the portable library only |
| 8 | 8 | First successful sample number, from 1 |
| 16 | 8 | First ISR timestamp in µs |
| 24 | 4 | Nominal period in ns, 1000000 on this board |
| 28 | 4 | Cumulative rejected complete frames at publication |
| 32 | 4 | Cumulative discontinuity events at assembly |
| 36 | 128 | 32 little-endian words. ADC occupies bits 0–11. I/Q packs I low, Q high, both signed i16 |
| 164 | 4 | CRC-32/ISO-HDLC of bytes 0–163 |

### Wired IQ replay

Build with `--features iq-lab` and load to RAM. The experiment reports rf=0. From the repository root run `slos-probe COM5 --iq`, then `slos-iq replay-test COM5 high8.iqs`, then the probe again. Use a validated 250 kS/s IQS1 recording with at least 257 full 8-bit frames. Only this build accepts IQTEST. Each READY reply grants one 1,052-byte transfer to the audit task. The test sends 256 good frames and one damaged frame, which closes the session. Reload for each run. [Results](../../verification/v8/README.md).

### Experiments

Only load lab images on a dedicated, bare development board. These are compile-time experiments. The USB console cannot inject a fault. The watchdog resets the MCU and can start the pre-existing flash application. Ensure that application is safe to boot. Only a normal, feature-free build should be left running.

- Normal firmware uses the build commands above. Append `--soak` after the probe's port to check 2048 frames in one run.
- From boards/xiao-s3 run `cargo +esp build --release --locked --features isolation-lab`. Repeat the RAM load above. From the repository root run `cargo run --release --locked -p slos-probe -- COM5 --isolation`. Expect both boot permission probes, two preemptions with successful resumes, one fault and one fresh audit entry after quarantine. Lab features are mutually exclusive.
- Build with `--features transient-lab` to skip acquisition on IRQ 256. Load into RAM, then run the already compiled host probe with `COM5 --transient`. Expect one retry and one gap.
- Build with `--features stall-lab` to disable the interrupt on IRQ 5000. Immediately after RAM load, run the compiled probe with `COM5 --stall`. Expect FAULT 6. The verifier checks offline rejection, reads the fault twice and listens for the ROM reset reason.
- Use the same procedure with `--features breach-lab` and `COM5 --breach` for a denied write by the self-test into reserved packet padding. Expect FAULT 1. Use `--features panic-lab` and `COM5 --panic` for an explicit self-test panic. Expect FAULT 4. Both experiments start on self-test iteration 626. Prebuild the host probe to avoid missing the reset window.
- Build with `--features sync-lab`, load into RAM and run the probe with `COM5 --sync`. Expect one preemption with one priority boost, one rejected cycle and one direct mutex handoff. Three-task inversion is also tested on the host.
- Build with `--features timer-lab`, load in RAM and use `COM5 --timer`. Check a single wake at 2,500 µs and periodic wakes starting at 4,500 µs every 8,000 µs. These deadlines are relative to service startup.
- Build with `--features capture-lab`, load in RAM and use `COM5 --capture`. The probe compares bank counts, sample cadence and host elapsed time and reads 512 frames. Each 1 kHz ISR consumes the last value of the latest completed 40-word block. Frame timestamps describe the ISR, not individual conversions. There is no anti-alias filter or raw 50 kS/s stream over USB.
- Build with `--features dma-lab`, load into RAM and run the probe with `COM5 --dma`. The first eligible frame has one destination bit flipped after hardware completion. Expect rejection before the BLOCK header, FAULT 9, offline responses and a watchdog reset.
- Rebuild without features and reload the normal RAM firmware after the experiments. Do not copy binaries between modes.

## Modem power trial

Follow the RAM procedure above with `--features phy-lab` on the **board build only**. Run `slos-probe COM5 --phy` from the host. Use an otherwise idle, dedicated S3. The image pulses the modem reset lines and temporarily powers its digital domain. Do not share this hardware with other modem users. Reload the normal RAM build afterwards.

The read-only `PHY` reply contains the result code, verified injected rollback, initial state, saved common clock bits, active state, final state, three sorted edge counts and estimated slow-clock Hz. The probe checks the result twice, then runs the ADC tests. See [port details](PORT.md) and [measurements](../../verification/v9/README.md). All builds retain `rf=0`.

## S3 digital snapshot experiment

Use the RAM procedure above with `--features dump-lab` on the board build. Verify the ELF before loading. CPU 0 stack top must be 0x3FCB0000, the NOLOAD window starts at 0x3FCD0000 and ends at 0x3FCD4040. Run `slos-probe COM5 --dump` from the host. The board performs the sequence once per boot. Repeated console reads return cached statistics. Reload the normal RAM image afterwards.

This uses empirical S3 registers identified by [ESP-SDR](https://github.com/ESPARGOS/esp-sdr). Use only a dedicated XIAO ESP32-S3. The probe validates digital completion, coverage, restoration and timing. Read `changing_unclipped_iq` separately. The observed value was zero. No firmware in this repository qualifies RF reception. See [measurements](../../verification/v10/README.md).

## Fixed RX experiment

Build with `--features rx-lab` only. Use the same RAM-only load, dedicated board and stack/window checks as for dump-lab. Run `slos-probe COM5 --rx` after startup. Do not start another firmware or a second serial client during the trial. Reload normal RAM firmware when done. If a previous reset left analog gates active, the trial may refuse to start. Recheck after removing power.

The five DUMP windows precede the original eleven receive-path snapshots and the additional DC experiment. RXPATH reports sequence identification, three clock configurations, the number of settings in the last batch, three RX readbacks, the common midpoint, sequence success and final window completion. RXBASE through RXBACK follow the DUMP field order. RXSTATS reports the slow active count, then min, max, sum and sum of squares of each offset-binary component and the two within-window change totals. See the [fixed sequence](PORT.md) and [five-boot report](../../verification/v11/README.md). Reads return cached statistics only. The host rejects unstable reports, constant or clipped active windows and changing controls. This experiment cannot establish the physical source of variation.

### DC controls and recovery in 0.0.12

Use a matching probe and board build. The unchanged `--rx` option also checks the [DC experiment](src/port/dump/rx/dc.rs). All new keys are read-only, even RXDSET and RXREBOOT. Only loading the lab image starts the sequence.

- RXDAL through RXDDH report the low and high settings of four controls. RXDREF, RXDSTEP, RXDFIT, RXDTEST and RXDRETURN use the same 4,096-pair summary format as RXSTATS. The test window is held out from both corrections.
- RXDSET contains the format number, minimum and maximum codes, first I/Q pair, final I/Q pair, two auxiliary midpoint values, extra hold time in microseconds and completion flag.
- RXDELAY and RXREBOOT use the DUMP format after a passive delay and after a second modem power/reset trial. The second trial never issues PBUS commands.
- The probe independently checks integer choices against the measured slopes, requires the held mean on each channel to be within two codes of zero and compares the peak absolute mean with both midpoint controls. Results apply only to this experimental setup. See [measurements and limitations](../../verification/v12/README.md).

### Startup history and long windows in 0.0.13

Use the same RAM-only `rx-lab` procedure and matching `slos-probe COM5 --rx`. The enlarged NOLOAD region must end at 0x3FCD4040. The guard follows the selected payload. No serial key triggers a capture.

- RXHLOW, RXHLSTART and RXHLFIX record low history, reactivation with the original order and a powered midpoint rewrite. RXHHIGH, RXHHSTART and RXHHFIX repeat for the high history. Each summary covers four separate 1,024-pair windows.
- RXGA through RXGG and RXGEND report eight independent 4,096-pair triggers. RXGSET records the format, two history codes and eight receive words. RXGLEN contains eight durations in microseconds, burst count, length and completion.
- RXLONG and RXLONGIQ report transfer and moments of a single additional 4,096-pair trigger under frozen DC correction. Single bursts permit 4,095 transitions per component. See [measurements and limitations](../../verification/v13/README.md).

### Finite two-bank handoff in 0.0.14

Use the RAM procedure above with `cargo +esp build --release --locked --features ring-lab` in the board directory. Before loading, check the ELF with `xtensa-esp-elf-nm -n` against the [port contract](PORT.md). Keep both `--ram` and `--no-stub`. Run `cargo run --release --locked -p slos-probe -- COM5 --ring` at the repository root. Use a dedicated board and verified port. Do not mix with rx-lab or any independent lab.

Each boot takes four timed snapshots and two finite ring trials after the five digital baseline windows. The console exposes cached summaries only. The probe reads each row twice, checks that writes are denied and requires observed backpressure in both trials. A successful result includes `reuse_denied=2 sustained=0 rf=0`. See the [six boot records](../../verification/v14/README.md).

### Bounded reuse in 0.0.15

Build the same `ring-lab` feature and use the matching `--ring` probe as above. Keep the verified RAM procedure. The original RING result covers only the two controls. A separate REUSE line must report 16 segments, 14 reuses, positive minimum slack, zero index gaps and one denied reuse under injected delay. Both trials run automatically at startup. USB only reads cached summaries.

RGBENCH reports a 4,096-word timing sample. RGFAST and RGSEGA through RGSEGP cover normal operation. RGLATE, RGSLOWA and RGSLOWB cover the forced delay. See the [field definitions and results](../../verification/v15/README.md). To reproduce the measurements offline, run `cargo test --release --locked -p slos-probe --bin slos-probe reproduce_reuse -- --nocapture` at the repository root.

### Single-run endurance in 0.0.16

Use the RAM-only ring-lab procedure above. Allow about four seconds for the fixed startup suite before connecting the matching probe with `--ring`. No USB command can initiate a run. Check ENDURANCE separately from the 16-segment REUSE control and the two RING controls. The long trial uses one RUN for 4,096 segments. A 64-segment near-deadline test follows. A delayed reader on segment 33 must block reuse, after which a distinct 128-segment recovery trial must pass.

Run `cargo test --locked --release -p slos-probe --bin slos-probe reproduce_endurance -- --nocapture` for offline accounting. See the [field definitions, timing evidence and limitations](../../verification/v16/README.md).

### Opt-in digital windows in 0.0.17

Use only an isolated native USB connection with authorized inputs. This image can put raw IQ on the wire. The standard image cannot. Build the probe before loading the board. Set the verified port, then run the load and probe commands together. Example from the repository root with the default Cargo output paths in PowerShell 7:

```powershell
$port = 'COM5'
cargo build --release --locked -p slos-probe
if ($LASTEXITCODE) { throw 'probe build' }
Push-Location boards/xiao-s3
try {
    cargo +esp build --release --locked --features delivery-lab
    if ($LASTEXITCODE) { throw 'board build' }
    espflash flash --ram --no-stub --port $port --chip esp32s3 target/xtensa-esp32s3-none-elf/release/slos-xiao-s3
    if ($LASTEXITCODE) { throw 'RAM load' }
    Start-Sleep -Milliseconds 120
    ../../target/release/slos-probe.exe $port --delivery
    if ($LASTEXITCODE) { throw 'delivery check' }
} finally { Pop-Location }
```

Repeat from a fresh RAM load for each option. Use `--delivery` for normal receipt, `--pressure` to withhold replenishment for 65 ms after 256 frames, or `--closed` to check silence for 3.2 s after HELLO. Connect early. The first 1,024 segments last about 655 ms. The ordinary console cannot reopen a subscription.

The startup parser accepts uppercase ASCII with LF only. HELLO returns the regular version line with mode=delivery. Send IQOPEN before segment 1,024 for 32 credits. Each IQMORE grants 16 only when the remaining allowance is at most 16. Data frames consume one credit each. The end record does not consume a credit. Invalid input stops delivery. USB commands do not start or reconfigure acquisition.

Each binary record contains 15 little-endian u32 words, including a final [CRC32](../../ipc/src/stream.rs) over the first 56 bytes.

| Magic | Words 1–13 in order |
| --- | --- |
| IQD1 | Candidate sequence, segment number, cumulative first pair index, segment end in µs, cumulative dropped frames at enqueue, eight sample words |
| IQE1 | Processed pairs, elapsed µs, selected frames, dropped frames, queued frames, peak occupancy, first and last dropped sequences, first accepted sequence after last loss, submitted frames, segment callbacks with backlog and zero credit, queue capacity, pairs per frame |

Sequences, segment numbers and pair indices start at one. I occupies bits 0–9 and Q bits 10–19, both signed. Bits 20–31 are zero. Only the first eight pairs of odd segments 1,025 through 4,095 are selected. Never concatenate these windows into a uniformly sampled waveform. The probe checks the end record against its own counters and the cached long run. The [measurement report](../../verification/v17/README.md) contains no sample payloads.

### Fixed-stride filtered IQ in 0.0.18

Use the same isolated RAM-only procedure as delivery-lab, replacing the Cargo feature with `rate-lab` and the probe flag with `--rate`, `--rate-pressure` or `--rate-closed`. Keep the same early handshake. HELLO reports mode=rate. The normal and original ring images provide no subscription.

Each IQR1 packet carries eight filtered pairs. The first pair's index is the **one-based end** of its input support. Frame n begins at `10993664 + (n − 1) × 32768`. Each later pair advances by 4,096 positions. The segment number and cut time identify the segment completing that frame. I and Q are the low and high signed 16-bit halves with five fractional bits. IQF1 carries the same terminal counters as IQE1, in filtered frames. The two wire formats reject each other's magic. See [the filter contract](../../ARCHITECTURE.md) and [measured limits](../../verification/v18/README.md).

The probe checks 864 selected frames and reports input pairs, generated filtered pairs inferred from the audited input count, selected pairs, delivered pairs and losses separately. It cannot verify antenna reception or physical sample timing. Stop using observations if the terminal record or the final audit fails.

### Extended rate-lab in 0.0.19

The same three probe options now cover 16,384 segments and 4,416 filtered frames. Allow at least 12 seconds for a trial. Start the probe immediately after the RAM load as before. As of 0.0.26, rate pressure trials pause credit replenishment after 256, 1,536, 3,072, 3,328, 3,584 and 3,840 received frames for 65, 41, 89, 57, 49 and 65 ms respectively. GAP records identify individual loss intervals. IQF1 retains the first loss across the run and the last loss and recovery across all pauses. The closed test observes 11.2 seconds after HELLO. Both the host version and image mode must match.

For the separate RF-free synthetic benchmark see [vector reproduction](../../vectors/README.md). The [0.0.19 report](../../verification/v19/README.md) distinguishes processing deadlines from USB arrival timing.


### 0.0.21

In a fresh rate-lab RAM boot for each case, run the same probe with `--rate-early` (credit before opening), `--rate-duplicate` (double open), `--rate-timeout` (split IQOPEN with 120 ms delay) or `--rate-late` (open after 900 ms). Expect no data and explicit denial of a new subscription after the run. Commands must complete within 64 segments of the first byte. The first valid subscription remains opt-in and ends with that run. See [timing and filter tests](../../verification/v21/README.md).

### 0.0.22

The synthetic example includes 82 cases. Cases 79–82 vary the segment lengths while repeating tone 1. The rate-lab command and wire format stay unchanged. [Measured results](../../verification/v22/README.md) include timing margins and remaining folding bands.

### 0.0.23

The [synthetic example](../../vectors/README.md) adds cases 83–87 at ticks 510–514. Use the matching 87-case probe. The 45-word internal exchange carries eight-window weights. See [observations and limits](../../verification/v23/README.md).

### 0.0.24

For a deliberate overload control, load the **ordinary** RAM image and run `slos-probe PORT --usb-pressure`. This sends 265 HELLO requests and a HEALTH terminator in one write and waits 320 ms before reading. Require every line and a final standard handshake. Use a fresh boot after failure. This violates the usual one-request-at-a-time pacing only for this read-only experiment. The probe reports failures by phase and byte count where available.

The [synthetic benchmark](../../vectors/README.md) now covers 92 cases including ticks 1022–1026. The two cores must share the same build because the 45-word exchange uses new coefficients.

### 0.0.25

In 0.0.25, with the ordinary RAM image and verified port, run `slos-probe PORT --flow` or `slos-probe PORT --flow-soak`. Each group ends in HEALTH after 16 HELLO requests. The probe checks every reply boundary, nondecreasing progress and post-run liveness. The long trial requests 64 pauses of 320 ms. A missing or unexpected barrier invalidates the run. The firmware and the radio transport have no new host commands. [Measurements](../../verification/v25/README.md)

### 0.0.26

With a verified ordinary RAM session, `slos-probe PORT --flow` sends 544 tagged progress queries and `--flow-soak` sends 34,816. Each response must echo its expected zero-based serial in canonical decimal and the progress counter must not regress. The fixed ticket range covers each run without wrap. The probe still checks STATUS and HELLO for post-run service. The legacy `--usb-pressure` test keeps identical HELLO replies for comparison. [Trial details](../../verification/v26/README.md)
