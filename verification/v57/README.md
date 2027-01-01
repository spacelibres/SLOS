# 0.0.57 · C6 接收窗口的 CKGEN 供电

2027-01-01 · XIAO ESP32-C6 · 纯 Rust RAM 只收 · 2.4 GHz 信道 6

**控制供电切换与恢复通过。两个活动窗口共 500,004 µs，均未归还接收描述符。** [S3](s3-ap.txt) 报告 AP 启动，[Windows](host-ap.txt) 前后两次查询均未显示目标网络和信道。没有同步的独立信号测量，不能沿用上版的 −37 dBm。

## 实机证据

[乐鑫 ESP-IDF](https://github.com/espressif/esp-idf/blob/v5.5.1/components/soc/esp32c6/register/soc/pmu_reg.h#L2370-L2412) 将 RF_PWC 位 28 至 31 依次定义为 TXRF I²C、RFRX PBUS、CKGEN I²C、PLL I²C。[历史扫描](../v38/README.md) 的官方高四位是 15，纯 Rust 是 10。保留位 28 关闭，单独比较位 30。仅在分频设置完成后改变控制总线供电，没有写入 CKGEN 内部配置。

操作者确认 C6 断电重接。[ckgen6](c6-ckgen6.txt) 是本轮首个 C6 RAM 程序。两个活动窗口使用相同的分频、时钟、增益和过滤配置，均省去数字基带复位脉冲。窗口使用不同的 DMA 缓冲区，未消除固定顺序及缓冲区因素。

| 窗口 | 供电高四位，前 / 启用 / 尾 / 恢复 | 完整寄存器核对次数 | 归还 |
| --- | --- | ---: | ---: |
| 关闭 0 | 0 / 0 / 0 / 0 | 250 | 0 |
| RX 1，250001 µs | 10 / 10 / 10 / 10 | 250 | 0 |
| RX 2，250003 µs | 10 / 14 / 14 / 10 | 250 | 0 |
| 关闭 3 | 0 / 0 / 0 / 0 | 250 | 0 |

- BBGATE 和两个窗口内各三次 OBS 供电读数一致。十项基带统计读数未变化，计数器是否工作仍不明确。
- 两组前端选择字段在三个采样点均为 0。[此前测试](../v46/README.md)显示强制索引可留下状态，不能根据选择字段推断自动增益正在跟踪。分频恢复两次，粗调控制码 256、读回码 172，未确认锁定。
- 两组均观察到队首，未观察到队尾推进或同槽返回。无原始帧可计算 FCS。USB MAC 和 2048 组 ADC 帧单独核验。
- 下一步应先取得与 C6 窗口同步的独立信标证据及经有效帧验证的基带计数，再区分前端和 MAC 交付问题。

## 恢复与验证

S3 运行[上一版独立 AP](../../comparisons/pair/README.md)，使用一次性随机凭据。临时写入前在仓库外核对两份 8,388,608 字节全片备份，恢复读回与两份原件逐字节一致。C6 未写 Flash 或增益表，未校准、发射或调用厂商无线库。两板随后以普通 RAM 镜像通过 [S3](s3-normal.txt) 和 [C6](c6-normal.txt) 探针。详见[镜像清单](images.txt)。

- 主工作区 309 项测试、独立对照 3 项测试及工作区 Clippy 通过。拒绝 12 组冲突特性。原 sync6 仅回归编译。
- [主机测试](../../rt/tests/ckgen.rs)检查 640 个单比特损坏及 512 种供电与复位组合。MCP 离线复核供电、基带、队列和同槽信标记录。
- ARM、WASM、Linux 和 macOS 目标检查通过。原生与 WASM 输出 97 条逐条相同。
- [Lean 4.19.0](../../formal/SLOS.lean) 使用 mathlib4 提交 c44e0c8ee63ca166450922a373c7409c5d26b00b，515 项公理依赖检查通过。新增三项检查覆盖位值、逆操作和窗口选择的数学模型，不证明硬件行为或采样间隙的状态。

**English** · The C6 changed CKGEN control power only in the second receive window and restored the original value. Both windows returned zero frames. The host did not independently observe the S3 signal.

**日本語** · C6 の第 2 受信区間だけで CKGEN 制御電源を変更し、元の値へ復元しました。両区間の受信は 0 件で、S3 の電波は独立に確認できませんでした。
