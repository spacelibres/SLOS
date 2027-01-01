# 0.0.54 · 纯 Rust 流式 DSSS 数据收发

**主机合成测试通过。板级镜像已构建，未上板。** 本版将 MAC 数据帧与数字基带连接，尚未连接 C6 的物理收发器。没有新无线接收结果。最后一份[纯 Rust 接收实测](../v51/README.md)仍为零归还。已保留 [0.0.53 只收实验](../v53/README.md)的原始镜像及同版主机，需单独获准。

## 新增数据路径

- [DataTx](../../rt/src/dsss/link.rs) 接受含 FCS 的数据帧，或调用 Station 从站点地址和载荷生成上行帧并追加一次 FCS。按 [IEEE 802.11b-1999 §18.2.3](https://simson.net/ref/1999/802.11b-1999.pdf#page=21) 的长前导格式构造 SYNC、SFD、SIGNAL、SERVICE、LENGTH 和 CRC。连续扰码、差分相位和 11 码片扩频的状态跨输出块保留。输出单位幅度的数字复数码片。
- DataRx 逐符号相关和解调。输入必须从首个 SYNC 码片开始，每码片一个复数样本。通过 PLCP、长度、原始 FCS、方向和数据子类型检查后，返回限定生命周期的帧借用。交给 Station 再核对地址、BSS、分片和重试。不能把 FCS 当作身份认证。
- 仅覆盖 1 Mbit/s、SERVICE 为零、未加密、非 QoS、无分片的三地址数据。两端各使用一个 1504 字节的帧缓冲。最大帧的 134464 个码片无需同时常驻内存。未实现芯片射频发送、滤波成形、载波同步、ACK、关联、加密链路或 Wi-Fi 6 HE 调制。没有测得实时吞吐率。

## 证据

| 检查 | 结果 |
| --- | --- |
| [数字往返](../../rt/src/dsss/link/lab.rs) | 8 组，16 帧，456896 个码片。帧长 24、32、59、60、61、124、512 和 1500 字节，均不含 FCS |
| [独立参考](../../rt/tests/dsss_link.rs) | 13 种下行帧长逐码片匹配。另测满长上行、序列号回绕、分块边界、相位旋转、连续包、截断、重复、损坏及恢复 |
| 原生与 WASM | 298 项工作区测试，32 项 WASM 测试。另有 97 条结果逐条一致。Clippy、ARM、WASM、Linux 和 macOS 交叉检查通过 |
| 固件 | S3 构建通过。C6 普通、sync6 和 dsss 三个[镜像摘要](builds.txt)。依赖与符号核查未发现厂商无线库。仅 dsss 镜像发现流式调制器符号。12 种互斥组合被拒绝 |
| [Lean 4.19.0 和 mathlib4](../../formal/SLOS.lean) | mathlib4 提交 c44e0c8ee63ca166450922a373c7409c5d26b00b，501 项公理依赖检查。新增 6 项涉及时长、索引、进位、扰码和相位的单步可逆性、分块余量。模型不证明硬件或机器码 |
| 本地 MCP | 七个工具核验通过。`slos_c6_verify({}).digital_link_v54` 运行主机合成测试，只返回汇总，来源为 host synthetic |

复现主机测试可执行 `cargo test --locked --offline --release -p slos-rt --test dsss_link`。独立参考使用高位优先的 CRC、七个独立延迟单元和单独编码的扩频序列。双方共用同一协议假设，尚未与独立设备验证互操作。板上流程见[板级说明](../../boards/xiao-c6/PORT.md)。数字往返没有启用物理收发，也不代表收到了路由器信标。

**English** · The host passed eight synthetic DSSS exchanges. Hardware radio RX/TX, timing and HE remain unverified.

**日本語** · ホストで合成 DSSS データの 8 往復を検証しました。実機の無線送受信、処理時間と HE は未確認です。
