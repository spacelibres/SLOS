# 0.0.35 · XIAO C6 单频接收试验

2027-01-01 · XIAO ESP32-C6 rev 0.2，两次独立 RAM 加载同一份 [ELF 哈希](images.txt)。工作目标为信道 6，标称 2437 MHz。仅使用本板，未连接受控 AP、外部接收机或独立频率参考。没有写 Flash、调用厂商 PHY、发起发射或执行射频校准。

**已验证**　四个开启窗口均完成小数分频字、接收基带比例的写入、窗口前后读回和恢复。四个关闭窗口无此写入。每次启动两个缓冲半区各经历一次关闭与开启。两次启动均通过前端定时检查、描述符与保护区核验。

| RAM 启动 | 关累计 µs | 开累计 µs | 分频字恢复 | 描述符交还 | 信标 / 数据帧 |
| --- | ---: | ---: | ---: | ---: | ---: |
| [第一次](c6-synth.txt) | 500004 | 500003 | 2/2 | 0 | 0 / 0 |
| [第二次](c6-repeat.txt) | 500002 | 500002 | 2/2 | 0 | 0 / 0 |

| 开启窗口读数 | 初态 | 接收前 | 停收后 | 恢复后 |
| --- | --- | --- | --- | --- |
| 0x63.4 和 0x63.5 | 0xDDDD | 0x9DDE | 0x9DDE | 0xDDDD |
| NRX | 0x170433AF | 0x170433AE | 0x170433AE | 0x170433AF |
| 0x62.12 | 0 | 4 | 4 | 0 |
| 0x62.7 | 3 | 3 | 3 | 3 |

**尚未验证**　按[板级模型及来源](../../boards/xiao-c6/PORT.md)，0x9DDE 对应约 2,437,000,122 Hz。约 +122 Hz 仅为标称模型的量化误差，未测量实际频率。0x62.7 在改变设置前后保持为 3，不能作为本次锁定成功的证据。未独立确认本振、增益表、接收校准或解调。没有完成 Wi-Fi 空口 RX、TX 或 AP 关联。无帧结果不足以确定哪一环节未工作。

## 复现与检查

- 按[专用 RAM 流程](../../boards/xiao-c6/README.md)运行 synth-lab 与 `slos-c6 $port --synth`。只有在授权范围内才能加载。每次重载，最后[恢复普通 RAM 镜像](c6-normal.txt)。重新构建的实验和普通镜像均与实机加载哈希一致。记录只含固定状态与摘要。
- 每次启动独立检查 USB 数据帧，各方向 64 帧。各 2,048 帧 D0，两次合计 131,072 个采样点。普通镜像额外核验 32 帧并拒绝实验命令。USB 与 D0 均不计入无线接收。
- Rust 工作区发布模式 217 项测试通过。主机与 WASM 均执行[分频字全域测试](../../rt/tests/c6_synth.rs)，共 65,536 个输入。另测错误顺序、发送总线门控异常、陈旧值、记录篡改和上位保持。通用原生与 WASM 向量摘要相同。可移植库交叉编译至 Cortex-M、Linux x86-64、macOS arm64 和 WASM。S3 仅交叉编译。
- C6 synth、phy、wifi、mac 和普通镜像构建通过。bus、handoff、cycle、domain 通过 Clippy。拒绝 synth 与 usb、stall、domain、handoff 四个冲突组合。
- [Lean 4.19.0 和 mathlib4](../../formal/SLOS.lean)新增 10 个定理，涉及分频字最邻近性、误差、打包、单调性、范围、索引和 NRX 比例。共 340 份公理报告，无 sorryAx。数学证明不验证芯片锁定或固件等价性。
- MCP `slos_c6_verify({}).synth_v35` 核对冻结日志，实际频率为 null，锁定为 unknown。无法通过 MCP 调谐。

## English

Both RAM boots verified divider and RX baseband changes and restoration across four active windows. The target was 2437 MHz. Actual frequency and lock remain unknown. No wireless frames were received.

## 日本語

RAM 起動 2 回で 4 つの受信区間の分周値とベースバンド設定を復元しました。目標は 2437 MHz です。実周波数とロックは未確認で、受信フレームはゼロです。
