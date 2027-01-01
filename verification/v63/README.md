# 0.0.63 · XIAO ESP32-C6 基带 ADC 速率对照

纯 Rust 能切换并恢复 ADC 分频与数字选择。累计 1,000,014 µs 的四个接收窗口中，MAC 归还 0 帧，可复算 FCS 的帧 0，目标信标 0。单改这对字段不足以在本配置下恢复接收。未测试 C6 发射，未关联网络。

## 依据与限制

[esp-hal 字段定义](https://github.com/esp-rs/esp-hal/blob/7d67ff719af9d2b1cc31131898a4b76b110c7107/esp-hal/src/soc/esp32c6/regi2c.rs#L27-L66)与[乐鑫 BBPLL 定义](https://github.com/espressif/esp-idf/blob/v5.5.1/components/soc/esp32c6/include/soc/regi2c_bbpll.h#L61-L153)用于核对分频、复位与状态位。离线核对本地 esp-wifi-sys-esp32c6 0.4.0 的 adc_rate_set 中数字选择和分频的对应关系，libphy.a SHA-256 为 `5ebda577864f5e90a34d90317360a5957d6c5ba133446461d697d65297caf04e`。没有将该库链接进 C6 固件。

[0.0.38 第一次](../v38/c6-ref6.txt)及[复测](../v38/c6-repeat.txt)均在独立对照**结束后**读到 0x66.4 为 0x6B。[0.0.61 独立对照](../v61/reference.txt)在有目标信标回调时数字选择为 0。这两项历史记录来自不同实验，无法证明曾同时生效。本轮未重新断电，不据此判断冷启动行为。

## 实机结果

先完成 [bbadc6](c6-bbadc6.txt) 全程只读核对，确认原设置与上述两项记录均不同。再独立运行 [rate6](c6-rate6.txt)。每个 RAM 镜像按关、开、开、关运行，保留 0.0.61 的自动增益和队列流程。下表仅列开窗。每窗在设置前、就绪、停收、恢复四阶段各取两次模拟快照和一个数字字，运行中仅检查数字控制。

| 镜像 / 窗口 | 时间 µs | 就绪及停收时 0x66.4 | 分频码 | 0x600a046c | 位 29 | 数字检查 | 无线帧 |
|---|---:|---|---:|---|---:|---:|---:|
| bbadc6 / 1 | 250004 | 0x63 | 0 | 0x36100610 | 1 | 250 | 0 |
| bbadc6 / 2 | 250004 | 0x63 | 0 | 0x36100610 | 1 | 250 | 0 |
| rate6 / 1 | 250001 | 0x63 | 0 | 0x36100610 | 1 | 250 | 0 |
| rate6 / 2 | 250005 | 0x6B | 2 | 0x16100610 | 0 | 250 | 0 |

- 32 次模拟快照中 0x66 的寄存器 8、9、10 分别为 0xC2、0x96、0x03。BBPLL 锁定指示为 1，RESET_B 为 1，输入短接位为 0。实际 ADC 采样率、模拟输入波形及射频本振锁定均未知。
- [固定板端后端](../../boards/xiao-c6/src/port/wifi/synth/bbadc.rs)仅在停收且电源状态满足条件时访问模拟总线。仅最后一窗先改分频再改数字选择，停收后反序恢复至 0x63 和 0x36100610。未改主 PLL、CPU、USB、DAC 或增益表。未校准、未写 C6 Flash、未调用厂商无线库。
- 20 个活动时点的 LIVE 记录中十项计数均为零，前端选择为 0，队列未交付帧。每轮另有 2,048 个 D0 ADC 块无缺口和 USB MAC 收发各 64 帧。两者不计入无线收发。
- [S3 独立热点](s3-ap.txt)使用已验证的 0.0.56 乐鑫库对照镜像，已确认天线，使用临时随机凭据。电脑未切换连接。[第一轮](host-bbadc6.txt)和[第二轮](host-rate6.txt)各有一次并行观测和一次后续刷新。信道均为 6，电脑侧强度依次为 −19、−24、−24、−27 dBm。两副天线位置不同，刷新未与接收窗口逐帧同步。
- S3 临时写入前两份完整备份一致，结束后恢复并逐字节核对 8,388,608 字节一致。[C6](c6-normal.txt)和 [S3](s3-normal.txt) 均重载普通 SLOS 并通过探针。[镜像摘要](images.txt)区分运行镜像和仅编译的回归镜像。备份、凭据及二进制文件未提交。

## 软件复核

- [Rust 状态机](../../rt/src/c6_bbadc.rs)与[故障测试](../../rt/tests/rx_bbadc.rs)覆盖写入应答丢失、恢复失败及快照篡改。[MCP](../../mcp/src/c6/meter/bbadc.rs) 的 `slos_c6_verify({}).bbadc_v63` 离线复核两轮原始记录、历史依据和热点观测。
- 工作区 332 项和独立工程 5 项测试通过，严格 Clippy 通过。30 组互斥配置编译被拒绝。ARM 裸机、Linux、macOS、WASM 目标检查通过，原生与 WASM 的 97 条向量一致。
- [Lean 4.19.0](../../formal/SLOS.lean) 使用 mathlib4 提交 c44e0c8ee63ca166450922a373c7409c5d26b00b，533 项公理依赖检查通过。新增证明覆盖分频字段、数字选择位的保留与恢复及记录边界，不涉及模拟性能。

## 0.0.64 方向

暂停重复改增益和速率。下一步先定位天线到检测器之间是否缺少模拟接收配置。[esp-open-radio 的 E268 记录](https://github.com/simantic-dev/esp-open-radio/blob/main/docs/open-phy-register-map.md#L2878-L2901)在 2445 MHz、厂商 PHY 和 IEEE 802.15.4 条件下发现 0x67.2 位 5 等字段影响能量读数。该结果只用于筛选只读对照项，不能直接推断 Wi-Fi 配置。先核对寄存器归属、总线访问及供电隔离条件，再对比已知接收状态。未经验证不改共用收发位，不开启发射或校准。新实机操作另行确认。验收仍要求纯 Rust 队列归还原始帧，同槽复算 FCS 并匹配测试信标。

**English** · The C6 changed and restored both ADC controls. The host saw the AP four times. No frames returned in four active windows. Physical sampling rate and RF lock remain unknown. Both boards resumed ordinary SLOS.

**日本語** · C6 で ADC の両設定を切り替えて復元しました。PC は AP を 4 回確認しましたが、4 区間で受信は 0 件でした。物理サンプルレートと RF ロックは未確認です。両基板を通常の SLOS に戻しました。
