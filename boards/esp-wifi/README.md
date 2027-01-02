# SLOS Wi-Fi · 0.0.80

**[C6 局域网直连](DIRECT.md)** · direct 模式不需要 S3，只在 C6 上运行。与 SpaceXway 0.0.18 配套。

**[SpaceXway 接收站与自动重连](STATION.md)** · 当前双板应用请使用 station。下面保留 0.0.78 的基础回显方式。

## 0.0.78 基础回显

[实测与限制](../../verification/v78/README.md) · [GP 接口](../../gp/src/radio.rs) · [板级适配](src/port.rs) · [双板应用](examples/air/main.rs)

S3 建立单客户 WPA2 热点。C6 在信道 6 被动查找目标，按 BSSID 关联，核对租约，再把 D0 采样块逐块交给 S3。S3 只接受租约指定的对端并回送采样块。C6 必须逐块比对通过并断开连接。主机只提供一次性网络配置并读取摘要，不转发样本。

## 接入应用

- 在板级程序中初始化 HAL、分配器、esp-rtos 与 Wi-Fi 控制器。使用 [esp-radio](https://docs.rs/crate/esp-radio/1.0.0-rc.0) 和对应芯片的 esp-wifi-sys。实现依赖厂商二进制库。仓库只保存源代码、依赖声明与锁文件。分发链接镜像前需单独核对依赖许可。
- 导入 `slos_esp_wifi::{Port, Ethernet}`。关联后把 DHCP 使用的接口移交给 `Port::station(&wifi, interface)`。热点配置完成后用 `Port::access_point(&wifi)`。同一角色同时只用一个接口。控制器须活得更久。
- GP 轮询 `receive(&mut buf)`，提供 1514 字节空间。`Ok(None)` 表示暂时无帧，缓冲不足时该帧已消费并返回 Truncated。发送前用 `address()` 设置源地址，帧长 14 到 min(mtu, 1514)，不含 FCS。`send` 返回 Busy 时保留原帧并限时重试。断线后重建会话。提交成功仅表示交给驱动。
- 示例复用 comparisons/pair 的单客户 DHCP 与 UDP 封装，限定 192.168.56.1 和 .2、端口 5056，无路由转发。SLW1 以小端编码会话和序号，携带方向、带校验的 IPC 块及外层 CRC。每次只等待一个回包，100 ms 后可重发。相同的上一块只重复回复，不重复交付。CRC 不提供身份认证。

## 构建

从仓库根目录运行。需要 Espressif Rust 工具链及 rust-src、Xtensa 链接器和 espflash。进入板级目录使 Cargo 读取本地链接配置。两种角色分别构建。

```powershell
cargo build --release --locked -p slos-probe --bin slos-pair
Set-Location boards/esp-wifi
cargo +esp build --release --locked --example air --features sta --target riscv32imac-unknown-none-elf -Zbuild-std=core,alloc
cargo +esp build --release --locked --example air --features ap --target xtensa-esp32s3-none-elf -Zbuild-std=core,alloc
```

直接使用已在 PATH 中的 Espressif Cargo 时省略 +esp。两个 ELF 在对应目标目录下的 release/examples/air。只集成驱动时用 --lib 替换 --example air。

## 双板复测

仅在允许发射、校准和写入 Flash 的开发板上运行。接好 S3 天线，核对端口、芯片和容量。各板独立读两份全片私有备份，逐字节一致后才用 espflash flash 在 S3 写入 ap、C6 写入 sta。供电中断会影响恢复。普通 RAM 镜像不能替代全片备份。

1. 由主机用系统随机源生成 9 和 16 个随机字节，分别转为 18 和 32 个十六进制字符，作为临时网络名和密钥。两者只通过标准输入管道传给探针，每项一行，ASCII 编码。
2. 先启动 `slos-pair <S3端口> ap78`，写入两行并关闭输入。读到 AP UP 6 时保持进程运行，启动 `slos-pair <C6端口> sta78` 并传入同样两行。两端 115200 波特，角色握手不同。不要使用含凭据的命令行、环境变量或文件。
3. 两端都应输出 AIR 32 1024 和对应的 END，且进程均成功退出。任何单端结果均不足以证明双向交付。
4. 无论成功或失败，结束时按原板身份恢复各自全片并重新读回逐字节核对，再加载普通 SLOS RAM 镜像。探针不刷写、不恢复。不要将备份、设备标识或凭据提交到仓库。

**English** · Build the two targets separately. The S3 hosts a private single-client AP. The C6 transfers 32 ADC blocks and verifies each reply. The example uses vendor libraries and needs flash recovery after testing.

**日本語** · S3 を専用 AP、C6 を子機として別々にビルドします。C6 は ADC データ 32 ブロックの返信を照合します。試験後に各ボードのフラッシュを復元し、全バイトを確認してください。
