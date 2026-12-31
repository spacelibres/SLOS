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

## USB v1

Native USB Serial/JTAG, 921600 8N1, LF only. Send one command at a time. The decimal fields in DATA are core, acquisition sequence, acquisition start in microseconds since boot, raw 12-bit ADC, peak dispatch lateness in microseconds, missed periods and discarded publications.

| Request | Reply |
| --- | --- |
| HELLO | SLOS 1 0.0.1 gp=0 period=1000 rf=0 |
| HEALTH | PROGRESS followed by the low 32 bits of the acquisition counter |
| READ | DATA followed by seven unsigned decimal fields |
| Other | ERR DENIED |

An idle console typically receives ERR STALE on the first READ. This removes the expired sample. Retry after the next period. ERR EMPTY means no pending sample. ERR INVALID rejects inconsistent metadata. ERR OFFLINE means the supervisor latched a fault. HELLO alone does not certify that the second core is running. Check HEALTH and advancing records with the probe.

The 500 µs ADC polling budget relies on a live clock and returning HAL calls. The sample timestamp is taken before conversion. No input voltage calibration or RF demodulation is performed.
