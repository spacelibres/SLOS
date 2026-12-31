# SLOS · SpaceLibre Operating System

[中文](#中文) · [English](#english) · [日本語](#日本語) · [Security](SECURITY.md) · [Architecture](ARCHITECTURE.md) · [Hardware test](verification/README.md)

## 中文

SLOS 0.0.2 是独立的纯 Rust 双核原型。设计借鉴[北邮 RROS](https://github.com/BUPT-OS/RROS) 分离实时任务和通用任务的思想。第一块实测板是 Seeed XIAO ESP32-S3。CPU 0 运行协作式通用服务与进度监督，CPU 1 以 1 kHz 系统定时器中断采集 D0，低优先级任务将数据组帧。两核共用 RAM 镜像，各有独立栈。诊断与数据分别走单向通道。硬件看门狗在持续失去进度时复位芯片。

目前只有软件接口级的权限限制。没有硬件内存隔离、通用抢占式调度、Linux 兼容层或最坏时延保证。D0 是原始 ADC 值。尚未接入射频 IQ，不能作为 SpaceXway 接收成功的依据。

新平台从三个独立的 `no_std` 库开始。业务代码只依赖所需的库，通过自己的板级工程提供时钟、采集、启动和输入输出。内核不依赖特定开发板。参阅[架构与移植约定](ARCHITECTURE.md)、[安全边界](SECURITY.md)和[上板步骤](boards/xiao-s3/README.md)。

## English

SLOS is an experimental Rust dual-core executive for time-sensitive applications. On the XIAO ESP32-S3, an interrupt preempts a background packetizer. The other CPU supervises both and serves USB. The one-slot diagnostic mailbox and eight-block data FIFO report drops separately. This build has no hardware sandbox, guaranteed real-time bounds or RF support.

| Package | Responsibility | Production dependencies |
| --- | --- | --- |
| [slos-ipc](ipc/src/lib.rs) | Directional endpoints, bounded stream, ADC and I/Q codecs | core |
| [slos-rt](rt/src/lib.rs) | Periodic dispatch, retry, frame assembly | slos-ipc |
| [slos-gp](gp/src/lib.rs) | Supervision, watchdog gate, freshness, command admission | slos-ipc |
| [slos-probe](probe/src/main.rs) | Explicit native serial acceptance test | serialport |
| [Example board](boards/xiao-s3) | Boot, hardware, CPU assignment and protocol output | Separate Cargo workspace |

### Verification

Use stable Rust with the 2024 edition. The default workspace members are the portable libraries. Add `--workspace` for the native verifier and architectural tests. No test opens a serial port automatically.

```sh
cargo fmt --all --check
cargo test --workspace --locked --release
cargo clippy --workspace --all-targets --locked -- -D warnings
rustup target add wasm32-unknown-unknown thumbv7em-none-eabi
cargo build --release --locked --target wasm32-unknown-unknown
cargo build --release --locked --target thumbv7em-none-eabi
```

Use Lean 4.19 and [pinned mathlib4](formal/lakefile.toml) for the abstract contracts.

```sh
cd formal
lake update
lake exe cache get
lake env lean -DwarningAsError=true SLOS.lean
```

### License

[Apache-2.0](LICENSE) covers the portable workspace, verifier, model and root documentation. [boards/xiao-s3](boards/xiao-s3/LICENSE) is a separately licensed GPL-3.0-only example. Third-party components retain their licenses. See [NOTICE](NOTICE).

## 日本語

SLOS は Rust で実装したデュアルコアの試作システムです。XIAO ESP32-S3 の CPU 0 が USB と進行監視を担当し、CPU 1 が D0 の ADC を周期的に読み取ります。タイマ割り込みによる取得とバックグラウンドでのフレーム化を分離し、ハードウェアウォッチドッグで停止を監視します。診断スロットとフレームキューの破棄数を別々に記録します。ハードウェアによるメモリ分離、ハードリアルタイム保証、無線 IQ 受信は未実装です。共通ライブラリは Apache-2.0、ボード例は GPL-3.0-only です。
