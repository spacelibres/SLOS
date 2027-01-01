# ESP32-C6 · 官方 Wi-Fi 对照工程

**0.0.38 在独立授权下跑通两次被动扫描，每次均返回 2 条 AP 记录。** 此工程有独立的 Cargo 工作区和锁文件。它依赖乐鑫预编译的 Wi-Fi 和 PHY 库。SLOS 内核、板级项目及 MCP 均不依赖本工程。仓库只包含 Rust 源码、配置和依赖锁文件。依赖授权见各上游包。

应用采用 [esp-radio](https://docs.espressif.com/projects/rust/esp-radio/latest/esp32c6/esp_radio/) 的 Station 配置。接到一次本地请求后才初始化无线控制器。固定 2.4 GHz 信道 6，显式选择 250 ms 被动扫描。扫描 future 的轮询上限为 3 秒，不包括初始化和销毁。扫描期间通过共用的只读板级模块采样，不记录 SSID、地址和帧内容。扫描结束后返回控制状态、用时、主信道为 6 的 AP 记录数或 ERR。未设置网络名、密码、主动探测、连接或发送数据的流程。官方初始化可能运行产生射频信号的校准。普通 SLOS RAM 加载流程不适用于本工程。

## 构建检查

在此目录，使用支持 RISC-V 及 rust-src 的 Espressif Rust 工具链。首次构建需要 Cargo 下载依赖。PowerShell 下给带逗号的参数加引号。

```powershell
cargo build --locked --release '-Zbuild-std=core,alloc'
cargo clippy --locked --release '-Zbuild-std=core,alloc' --no-deps -- -D warnings
```

对照 ELF 中应存在 `esp_wifi_scan_start`、`register_chipv7_phy`、`phy_rx_table_init`、`write_gain_mem_new` 和 `set_rx_gain_table`。可用 LLVM 的符号表工具检查。该检查不涉及串口或固件加载。SLOS 纯 Rust 的 table6-lab 和普通镜像均不得包含这些符号。

## 实机对照

仅在本轮单独授权中，先读取两份完整 Flash 并逐字节核对，在仓库外保留原始备份。独立镜像通过本地 USB 周期性发送 WAIT REF38，主机探针识别后发送一次 REF6?。响应包含一条 REF 标题、两个窗口各三行 OBS 和一行 SCAN、最终 END REF。START RTOS 和 START SCAN 是本地诊断提示。探针只接受完整报告。任何异常都应恢复原 Flash 并比对全片。此过程独立于 SLOS 的 RAM 加载。详见[同板报告](../../verification/v38/README.md)。

## 验收口径

- 官方程序的 REF 结果为控制器汇总的 AP 数。扫描 API 返回错误或超时记 ERR。未执行时记 null。AP 数不等于有效信标帧数，也不能识别指定路由器。
- SLOS 侧分别记录队列归还、FCS、主信道和窗口状态。未来获得独立实机授权后，需固定同一块板、天线、位置和信道，以可单独开关的 AP 重复对照。不得将编译结果标为成功接收。
- [乐鑫扫描接口说明](https://docs.espressif.com/projects/esp-idf/en/stable/esp32c6/api-reference/network/esp_wifi.html)及[上一版离线记录](../../verification/v37/README.md)。

## English

This separate Rust workspace links vendor Wi-Fi and PHY binaries. Two separately authorized passive scans returned two channel 6 AP records each. Initialization may radiate during calibration. The requested scan is passive on channel 6 for 250 ms. The report covers aggregate counts and fixed diagnostic fields. Neither binaries nor radio dependencies are included in SLOS.

## 日本語

公式 Wi-Fi と PHY バイナリを使う独立した Rust 比較用プロジェクトです。実機の受動スキャン 2 回で、それぞれ 2 件の AP を確認しました。初期校正で電波が出る可能性があります。チャネル 6 で 250 ms のパッシブスキャンを設定し、件数と診断値を返します。
