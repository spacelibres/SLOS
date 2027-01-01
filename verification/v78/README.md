# 0.0.78 · SLOS Wi-Fi 双向交付

2027-01-02 · [构建和复测](../../boards/esp-wifi/README.md) · [S3](ap.txt) · [C6](sta.txt) · [实测 ELF SHA-256](images.txt)

在两块 Seeed XIAO 上运行独立的无线构建。S3 用外接天线建立 2.4 GHz 信道 6 的 WPA2 测试 AP。C6 被动扫描到一个匹配目标，RSSI 为 −45 dBm，关联后获得预期的 IPv4 /24 租约。两端通过 USB 接收相同的一次性配置。电脑不转发采样，不连接测试 AP，未使用家庭网络凭据。

| 阶段 | C6 STA | S3 AP |
| --- | --- | --- |
| 业务交付 | 发送 32 块，逐块比对回包 | 接收 32 个新块并回复 |
| GP 已收 / 已提交 | 32 / 32 | 34 / 34，含 DHCP |
| GP 忙 / 拒绝 | 0 / 0 | 0 / 0 |
| 收尾 | 断开后 END ST78 | 等待末包重试后 END AP78 |

C6 的 GP 计数从租约完成后开始。32 × 32 个 ADC12 样本来自 D0，配置周期 5 ms，首样本序号依次为 1、33、…、993。每个业务包 188 字节，含 168 字节 IPC 块，每个方向的有效交付量 6,016 字节。S3 校验 CRC、方向、格式、周期、起始编号、缺口和丢块字段，核对新块时间递增。C6 比对整块、会话和序号。提交数只表示入队。接收方的校验和反向回应共同构成此次实测依据。

## 恢复与可复核范围

两板分别完成两份全片备份比对。实验后逐板写回原数据，再次读回与备份按字节比较。[恢复摘要](restore.txt)记录 C6 4,194,304 字节和 S3 8,388,608 字节一致。普通 0.0.78 RAM 镜像复测通过，[C6](c6-normal.txt) 交付 32 帧，[S3](s3-normal.txt) 通过拒绝、停顿和恢复测试。普通镜像保持 rf=0。images.txt 中 normal 为 C6 普通镜像，s3 为 S3 普通镜像，sta 和 ap 为无线实验镜像。

- 工作区 release 测试 402 项，Clippy 拒绝警告。独立 pair 4 项及 ap-witness 3 项通过。两种板级库及例程构建通过，复建例程与实测 ELF 的散列一致。Xtensa 链接器报告 S3 有 RWX 加载段，仍需部署前检查。
- 可移植库检查覆盖 wasm32-unknown-unknown、thumbv7em-none-eabi、aarch64-apple-darwin、x86_64-unknown-linux-gnu。已有 97 组原生与 WASM 向量一致。厂商无线库只在 ESP 板级目标使用。
- [Lean / mathlib4](../../formal/SLOS.lean) 共检查 589 条公理依赖输出。radio78_bounds、radio78_capacity、radio78_delivery 分别证明索引范围、封包容量和有界的接收计数转移。证明范围不含硬件、无线栈或时延。
- MCP 的 wifi_v78 只核对内嵌摘要。私有备份、原始样本及密钥不入库，离线工具无法复做物理测试或重算原 Flash。
- 本次验证了一次受控的应用层往返序列，未测长时间丢包率、空口重传数、协商的 802.11ax 模式或原始 RF IQ。无线构建不含普通 C6 镜像的 LP 复算。无需重跑寄存器实验即可继续应用集成。

**English** · The vendor-backed SLOS Wi-Fi port carried 1,024 real C6 ADC samples to an S3 AP. All 32 replies matched. Both original flash images were restored byte for byte. This test covers application delivery only.

**日本語** · ベンダー製ライブラリを使用し、C6 の ADC 実測 1,024 点を S3 に送信しました。32 ブロックすべての返信が一致し、両基板のフラッシュ復元も照合済みです。生の RF IQ は未検証です。
