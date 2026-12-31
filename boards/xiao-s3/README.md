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
| HELLO | SLOS 2 0.0.3 gp=0 period=1000 rf=0 mode=normal |
| HEALTH | PROGRESS followed by the low 32 bits of the acquisition counter |
| READ | DATA followed by seven unsigned decimal fields |
| STATUS | STATUS, IRQ count, samples consumed by the background task, retries, peak ISR body µs, watchdog feeds after startup, maximum absolute inter-IRQ interval error µs |
| KERNEL | KERNEL followed by ten decimal fields described below |
| FRAME | BLOCK 168 and LF, then exactly 168 binary bytes |
| Other | ERR DENIED |

KERNEL is an additive read-only command in 0.0.3. It returns ten u32 values in order. The first is the SRAM permission health flag. The second is a boot test bitmask (0 normally, 3 for verified denials on both CPUs in isolation-lab). Next are context changes, task preemptions, switch checks, audit faults, audit restarts, completed audits, audit entry count and verified audit resumes with packetizer progress. Individual counters can wrap. Each field is read independently. A single line is not an atomic snapshot. Once offline, KERNEL is unavailable.

An idle console typically receives ERR STALE on the first READ. This removes the expired sample. Retry after the next period. ERR EMPTY means no pending sample. ERR INVALID rejects inconsistent metadata. ERR OFFLINE means the supervisor latched a fault. HELLO alone does not certify that the second core is running. Check HEALTH and advancing records with the probe.

The 400 µs ADC polling budget relies on a live clock and returning HAL calls. The sample timestamp is taken before conversion. No input voltage calibration or RF demodulation is performed.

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

### Experiments

Only load lab images on a dedicated, bare development board. These are compile-time experiments. The USB console cannot inject a fault. The watchdog resets the MCU and can start the pre-existing flash application. Ensure that application is safe to boot. Only a normal, feature-free build should be left running.

- Normal firmware uses the build commands above. Append `--soak` after the probe's port to check 2048 frames in one run.
- From boards/xiao-s3 run `cargo +esp build --release --locked --features isolation-lab`. Repeat the RAM load above. From the repository root run `cargo run --release --locked -p slos-probe -- COM5 --isolation`. Expect both boot permission probes, two preemptions with successful resumes, one fault and one fresh audit entry after quarantine. Lab features are mutually exclusive.
- Build with `--features transient-lab` to skip acquisition on IRQ 256. Load into RAM, then run the already compiled host probe with `COM5 --transient`. Expect one retry and one gap.
- Build with `--features stall-lab` to disable the interrupt on IRQ 5000. Immediately after RAM load, run the compiled probe with `COM5 --stall`. It checks OFFLINE and listens for the ROM reset reason. No more commands are sent after OFFLINE.
- Rebuild without features and reload the normal RAM firmware after the experiments. Do not copy binaries between modes.
