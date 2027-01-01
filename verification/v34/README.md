# 0.0.34 · C6 接收前端单板验证

2027-01-01 · Seeed XIAO ESP32-C6 rev 0.2。两次独立 RAM 加载同一份 [phy-lab ELF](images.txt)，普通镜像与实验镜像的最终重建哈希均与加载记录一致。无 Flash 写入，未调用厂商无线二进制库。没有可控 AP、外部参考或已知数据源。

**结论**　单板接收控制与 MAC 队列能同时运行，实际 Wi-Fi 接收尚未通过。每轮 4 个约 250 ms 的窗口，各有 250 次计划读回。关闭、开启指前端控制字段，AP 没有参与开关对照。

| RAM 启动 | 关累计 µs | 开累计 µs | 计划读回通过 | 事件 / 交还 | 信标 / 数据 FCS 通过 |
| --- | ---: | ---: | ---: | --- | --- |
| [第一次](c6-phy.txt) | 500002 | 500002 | 1000 | 0 / 0 | 0 / 0 |
| [第二次](c6-repeat.txt) | 500003 | 500004 | 1000 | 0 / 0 | 0 / 0 |

两个缓冲半区都分别经历关和开。每轮的 4 个数字 MAC 就绪时间均为 5 µs。关时字段为 0，开时为 103153853。两端和中间各次观测一致，复位、保护字和恢复检查通过。采样点之间的状态未知。这些数值不能证明模拟通路、频率锁定、增益校准或无线同步。缺少交还也不能单凭本试验判断具体故障所在。

每轮独立进行 USB 802.11 数据帧测试，各方向 64 帧，随后核验 2,048 帧 D0 采样，两轮合计 131,072 点且无缺帧。[最后恢复普通 RAM 镜像](c6-normal.txt)后检查 32 帧和实验命令拒绝。无无线 TX、主动校准或调谐。

## 复现

- 按[板级说明](../../boards/xiao-c6/README.md)构建 phy-lab，用 ROM RAM 加载并运行 `slos-c6 $port --phy`。每次重新加载，最后重载普通镜像。每条实验记录读两遍。寄存器来源和字段见[移植记录](../../boards/xiao-c6/PORT.md)。
- [共享 Rust 校验器](../../rt/src/c6_wifi.rs)分别验证两组开关状态及其 MAC 描述符，再核对返回位图。MCP `slos_c6_verify({}).front_v34` 仅回放两次记录，数组顺序为关、开，USB 独立列示。未公开原始缓冲、标识或帧内容。
- `cargo test --workspace --release --locked` 通过 213 项。主机和 WASM 直接运行[信标、对照、模拟交还测试](../../rt/tests/c6_front.rs)。通用向量原生与 WASM 输出 SHA-256 相同，均为 `c3077ef0c128f433d997e9ac738e13afa559adab7298bc29554595f68a665360`。可移植库另编译到 Cortex-M、Linux x86-64 与 macOS arm64。
- C6 普通、mac、wifi、phy 镜像构建通过。bus、handoff、cycle、domain 模式通过 Clippy。修复 cycle-lab 旧变量作用域问题，未重跑旧模式实机实验。phy 与 usb、stall、domain、handoff 四种组合均被拒绝。S3 普通和 rate 仅交叉编译。
- [Lean 4.19.0 与 mathlib4](../../formal/SLOS.lean)新增 7 项证明，覆盖状态编码、半区顺序、检查时刻、时长和信标字段边界。共 330 份公理报告，无 sorryAx。模型不证明芯片行为、天线接收或代码等价性。

## English

Two RAM boots passed 2,000 scheduled register checks with live MAC queues. No descriptors, beacons or data frames were returned. No controlled AP was present. Receiver initialization remains incomplete.

## 日本語

RAM 起動 2 回で受信制御の状態を合計 2,000 回確認しました。受信記述子の返却はなく、ビーコンとデータフレームは未受信です。試験用 AP は使用していません。
