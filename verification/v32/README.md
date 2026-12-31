# SLOS 0.0.32 · C6 的 802.11 数据帧收发

2027-01-01 · [RAM 运行方式](../../boards/xiao-c6/README.md) · [接口与错误码](../../boards/xiao-c6/PORT.md) · [ELF SHA-256](images.txt)

**结论**　[实机日志](c6-mac.txt)证明 XIAO ESP32-C6 上的 Rust 代码经 USB 处理了两个方向的标准非 QoS 数据帧。未启用无线 PHY，未关联 AP，没有空口 RX、TX、ACK 或 802.11ax 协商证据。保持 `rf=0`。

## 对齐范围

| 项目 | 0.0.32 的行为 |
| --- | --- |
| [ESP-IDF 原始帧发送](https://docs.espressif.com/projects/esp-idf/en/v5.5.1/esp32c6/api-reference/network/esp_wifi.html) | 取非 QoS 数据帧子集，原始长度含头部 24–1500 字节。独立处理帧校验序列 FCS |
| [站点方向](https://docs.espressif.com/projects/esp-idf/en/v5.5.1/esp32c6/api-guides/wifi.html) | 接收 From DS，发送 To DS，重新填写三地址与 12 位序号，清除重传、省电及更多数据标志 |
| 未实现范围 | 无线初始化、硬件描述符、收发中断、扫描、关联、加密、分片、QoS、速率控制及 802.11ax 高效率物理层 |
| 依赖限制 | [Espressif Rust 无线库](https://docs.espressif.com/projects/rust/esp-radio/main/esp32c6/src/esp_radio/lib.rs.html)依赖二进制组件。ESP-IDF 也链接[预编译 Wi-Fi 库](https://github.com/espressif/esp-idf/blob/v5.5.1/components/esp_wifi/CMakeLists.txt#L74-L83)和[物理层库](https://github.com/espressif/esp-idf/blob/v5.5.1/components/esp_phy/CMakeLists.txt#L82-L89)。本次未引入这些库 |

## 实测

[独立主机程序](../../probe/src/bin/slos-c6/mac.rs)构造下行测试帧，通过 USB 送入 [C6 测试入口](../../boards/xiao-c6/src/mac.rs)。[Station](../../rt/src/wifi.rs)检查后向源地址构造上行帧，主机按字节比对完整返回帧。设备校验使用逐位算法，主机使用半字节查表。日志只发布计数，无法用汇总复原原始帧。

- 接收和返回各 64 帧。24、32、59、60、61、124、512、1500 字节各 8 次，每方向 18,976 字节，不含 FCS 与 USB 长度前缀。发送序号依次经过 4094、4095、0。
- 拒绝 11 个输入，包括两个非法长度、错误 FCS、重复重传、方向错误、保护位、QoS、错误目的或 BSSID、两类分片。另有一个残缺请求超时。后续正常帧继续通过。
- 随后核对 2,048 个 D0 数据块共 65,536 个样本。首块建立基准，主机复算 65,504 个样本，零缺口，板上峰值 85 µs。D0 与无线接收没有等价关系。
- 第一次运行时，测试命令与原来的拒绝项冲突，后续检查超时。已改用独立的 SLOSM，保留旧拒绝项，重载后完整通过。最终重载[普通镜像](c6-normal.txt)，确认专用命令被拒绝，32 个 D0 数据块通过。仅 ROM RAM 加载，未写 Flash。
- 原触发偏移实验在预检时没有返回预期版本行，已按新的优先级移出本次提交。S3 速率测试收到版本行后串口超时，之后未再枚举到该板。S3 完成编译检查，未完成本轮实机验证。

## 复核

```text
cargo test --workspace --release --locked
cargo test -p slos-rt --test wifi --release --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
```

- 工作区通过 205 项测试。[MAC 测试](../../rt/tests/wifi.rs)在原生和 WASM 运行，覆盖所有允许长度和连续 4,097 个序号位置。便携库构建目标包括 WASM、Thumb、Linux x86-64 与 macOS ARM64。原生与 WASM 的既有向量文本摘要一致。
- C6 普通与 mac-lab 构建和静态检查通过。mac-lab 分别与 usb-lab、stall-lab、domain-lab、handoff-lab 混用均被拒绝。部署的两个 ELF 与构建摘要一致。
- [Lean 4.19.0](../../formal/SLOS.lean) 加 mathlib4 `c44e0c8ee63ca166450922a373c7409c5d26b00b` 检查了 315 项公理报告，无 sorryAx。新增 8 个算术与状态命题涉及容量、序号及测试计数，不证明实现等价、FCS 正确性或射频能力。
- 本地只读 MCP 的 `slos_c6_verify({}).mac_v32` 校验已发布的主机汇总与 D0 日志，不访问设备。

**English** · The C6 processed 64 non-QoS frames each way over USB. The physical radio, AP association and Wi-Fi 6 air link remain unimplemented.

**日本語** · C6 とホスト間で非 QoS フレームを USB 経由で各方向 64 件検証しました。無線 PHY、AP 接続、Wi-Fi 6 の無線通信は未実装です。
