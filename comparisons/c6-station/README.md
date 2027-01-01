# C6 · 独立 WPA2 联网对照

[实机结果](../../verification/v48/README.md) · [串口工具](../../probe/src/bin/slos-station.rs) · [被动扫描基线](../c6-vendor/README.md)

Rust 应用使用 esp-radio 1.0.0-rc.0 及其依赖的乐鑫预编译 Wi-Fi 和 PHY 库。smoltcp 0.12.0 在 C6 上完成 DHCPv4。这里有独立的 Cargo 工作区及锁文件。SLOS 内核、两块板的普通镜像、MCP 和 WASM 均不链接这些无线库。应用代码为 GPL-3.0-only，依赖遵循各自许可。仓库不分发厂商库、固件或备份。

## 仅构建

在本目录用安装了 rust-src 的 Espressif Rust 工具链构建。主机工具从仓库根目录构建。

```powershell
cargo build --locked --release '-Zbuild-std=core,alloc'
Set-Location ../..
cargo build --release --locked -p slos-probe --bin slos-station
```

## 单次实测

只在获准的 XIAO ESP32-C6、可信本机 USB 和本人管理的网络上操作。须明确许可临时 Flash 写入、初始化校准、扫描、认证、关联、DHCP 和恢复。刷写有断电风险。核对 USB 身份、芯片、容量及启动保护设置，保存两份全片备份到仓库外并逐字节核对，保留原件摘要。不可在保护状态不明、备份不一致或无法恢复时写入。

1. 临时启动本工程。每次启动仅处理一次请求。保持 GPIO3 和 GPIO14 可用，使用板载天线。普通 SLOS 没有这个命令。
2. 以串口名作为 `slos-station` 的唯一参数。可信上层程序用匿名管道传入两行 UTF-8，分别为网络名和口令。禁止命令行字面量、调试转储、串口录制、明文文件和可回显的终端输入。USB 链路传输明文，握手只用于识别协议，不能认证硬件。先独立核对板和镜像。
3. 收到 `WAIT LINK48` 后主机发送 `LINK?`。只在收到 `READY LINK48` 后发送两个单字节长度和两段内容。网络名 1–32 字节，口令 8–63 字节。Wi-Fi 初始化关闭 NVS。内存中的临时副本可能保留到复位，不能假设所有副本都已擦除。
4. 单独被动扫描信道 6 共 650 ms，选择网络名匹配、支持 WPA2 的最强记录并指定其 BSSID。允许连接流程使用无线发射。检查连接事件中的网络名、BSSID、信道、认证方式和连接状态。只有 DHCP 客户端收到有效配置、地址属于私网且网关不同于本机并在同一子网时才接受。随后断开。没有互联网探测。
5. 无论试验成败均恢复原片，读回全片核对原始字节，重新加载普通 SLOS 并用探针验证。发生中断时保留原件及备份，停止对照，先完成恢复。

`FAIL` 的编号 1–4 表示目标或扫描失败，5–9 表示配置或连接失败，10–11 表示租约或链路失败，12–14 表示断开状态异常，15 表示控制器初始化失败。没有完整的四行成功记录就不能宣称联网成功。超时或串口中断也必须执行恢复。

**English** · A separate Rust application uses vendor radio binaries. Use a trusted USB pipe and fresh authorization. Restore and verify the entire original flash after the trial.

**日本語** · ベンダーの無線ライブラリを使う独立した比較用アプリです。実機試験には個別の許可が必要です。試験後はフラッシュ全体を復元して照合します。
