# 0.0.33 · XIAO ESP32-C6 数字 MAC 初始化

2027-01-01 · Seeed XIAO ESP32-C6 rev 0.2。使用同一 [ELF 哈希](images.txt) 两次独立加载到 RAM。每次配置两个不同地址的接收链，主机各读取两遍。最后加载[普通 RAM 镜像](c6-normal.txt)，确认实验命令被拒绝且 32 帧 D0 检查通过。全程未写 Flash，未调用厂商 Wi-Fi 或 PHY 二进制库，未调谐或启动发射。

| 启动 | 数字就绪耗时 µs | 两次 NEXT 低 20 位 | 观察时长合计 µs | 接收事件 / 交还 / 数据帧 FCS 通过 | 保护字损坏 |
| --- | --- | --- | ---: | --- | ---: |
| [第一次](c6-wifi.txt) | 5、5 | 0x20100、0x40100 | 500002 | 0 / 0 / 0 | 0 |
| [第二次](c6-repeat.txt) | 5、5 | 0x20100、0x40100 | 500003 | 0 / 0 / 0 | 0 |

两次均确认指针跟随队列基址、重载后保持、复位后清零，时钟恢复。只能证明数字控制寄存器接受配置。没有观察到 DMA 消费描述符，无法确认接收格式、PHY、天线或链路。非受控环境中的零计数也不能判定天线故障。未测试空口 TX、AP 关联或 802.11ax。

每轮另经 USB 核验站点数据帧 RX/TX 各 64 帧，每方向 18,976 字节，拒绝 11 个错误请求，一次超时和序号回绕。随后各核验 2,048 帧 D0，共 131,072 点，两次均无缺帧。上述 USB 与 ADC 数据均不计入无线帧。

## 复现与检查

- 依照[板级 RAM 流程](../../boards/xiao-c6/README.md)使用 wifi-lab 和 `slos-c6 $port --wifi`。每轮重新加载。寄存器来源、状态条件和字段见[移植记录](../../boards/xiao-c6/PORT.md)。
- `cargo test --workspace --locked --release` 通过 209 项。Clippy 将警告视为错误。拒绝 wifi-lab 与 usb、stall、domain、handoff 四种实验组合。S3 仅交叉编译普通与 rate 镜像，本次未做 S3 实机验证。
- [接收校验测试](../../rt/tests/c6_wifi.rs)同时在主机和 wasm32-unknown-unknown 执行。覆盖两份日志、篡改字段、模拟交还、截断和坏 FCS。合成输入不能证明设备会产生相同数据。通用原生与 WASM 向量输出 SHA-256 同为 `c3077ef0c128f433d997e9ac738e13afa559adab7298bc29554595f68a665360`。可移植库另编译到 Cortex-M、Linux x86-64 与 macOS arm64。
- [Lean 4.19.0 与 mathlib4](../../formal/SLOS.lean) 新增 8 个 mac33 定理，覆盖半区、描述符、缓冲区、互斥范围、地址截取、控制字、长度和时间界限。共 323 份公理报告，未见 sorryAx。证明只涉及数学模型，不验证硅片行为或 Rust 实现等价性。
- MCP `slos_c6_verify({}).wifi_v33` 只回放本目录中的记录，USB 结果单列。公开证据不含设备标识、帧内容或原始采样。

## English

Both RAM boots accepted the digital MAC queue pointers. Four observation windows returned zero descriptors. USB frames were tested separately. No wireless reception, transmission or association was demonstrated.

## 日本語

RAM 起動 2 回でデジタル MAC の受信キュー設定を確認しました。4 回の観測で記述子の返却はゼロでした。USB 試験は別に実施し、無線送受信と AP 接続は未確認です。
