# 0.0.60 · C6 被动接收的数字时钟

2027-01-01 · XIAO ESP32-C6 纯 Rust RAM 单频只收 · XIAO ESP32-S3 独立测试 AP

**C6 已在一个接收窗口实现与历史成功被动对照相同的两组低 17 位时钟设置。四个活动窗口均能完成数字计时，仍未收到帧。** 只改变这两组时钟设置无法使当前初始化流程交付信标。本次未确认射频本振锁定、实际前端时钟频率或物理层同步。

## 为什么分两步

[上版数据](../v59/README.md)显示纯 Rust 的时钟设置与早期扫描一致。这里改用[已收到 15 个目标回调的历史被动对照](../v58/reference.txt)作比较。回调不包含原始 FCS。本轮 C6 没有运行厂商无线代码。

[乐鑫时钟底层接口](https://github.com/espressif/esp-idf/blob/v5.5.1/components/hal/esp32c6/include/hal/modem_syscon_ll.h#L297-L405)区分 Wi-Fi 基带和前端时钟。[强制时钟控制](https://github.com/espressif/esp-idf/blob/v5.5.1/components/hal/esp32c6/include/hal/modem_syscon_ll.h#L457-L558)有独立的位。[C6 时钟 HAL](https://github.com/espressif/esp-idf/blob/v5.5.1/components/hal/esp32c6/modem_clock_hal.c#L104-L118)分别操作前端 APB、80 MHz、160 MHz 及校准时钟的使能。

- [free6](c6-free6.txt) 的第一窗保持上版配置。第二窗仅撤销当前低 17 位中剩余的强制时钟位 0x17DFF。普通使能不变。
- [fe6](c6-fe6.txt) 的第一窗重复释放后的状态，第二窗再清除 FE 20M 和 FE 40M 的普通使能位 0x1800。保留 APB、Wi-Fi 基带和 FE 80M、160M 普通使能。不更改高位、时钟源、增益策略、接收过滤或队列结构。
- [Rust 板级代码](../../boards/xiao-c6/src/port/wifi/modem.rs)仅在 RX 停止时切换。每窗有六组成对读回，另有 250 次完整值核对。先恢复普通使能，再恢复强制位。随后沿用原来的分频、前端和整组时钟恢复。详见[记录格式](../../boards/xiao-c6/PORT.md)。

## 实测

每次 RAM 启动包含前端关闭、自动接收、自动接收、前端关闭四个窗口。下表只列接收窗口。时间单位均为微秒。计时请求目标是 1000、4000、1000 µs。完成时间包含软件检查开销。

| 程序与窗口 | 使能低 17 位 | 强制低 17 位 | 计时响应 | 监听时长 | 队列轮询 | 归还 |
| --- | ---: | ---: | --- | ---: | ---: | ---: |
| free6 1 | 131071 | 97791 | 1002 / 4005 / 1002 | 250005 | 35010 | 0 |
| free6 2 | 131071 | 0 | 1004 / 4000 / 1004 | 250001 | 35029 | 0 |
| fe6 1 | 131071 | 0 | 1004 / 4001 / 1003 | 250002 | 34756 | 0 |
| fe6 2 | 124927 | 0 | 1005 / 4010 / 1004 | 250001 | 34751 | 0 |

四窗累计 1,000,009 µs。每次计时均在启动后观测到低电平和新的完成边沿，两个结果字段分别为目标计数和 0。计时与每微秒 80 个计数的模型相符，不能把定时器进度当成独立的天线频率测量。没有在外部引脚测量 20 或 40 MHz 波形。

20 组活动窗口 LIVE 记录中的十项统计均为零。队列始终停在首槽，未见 LAST 和事件。无原始帧可复算 FCS。两次中间配置使用不同 DMA 缓冲区，顺序固定，两次 RAM 加载之间没有物理断电，不能推断其他初始化顺序会产生相同结果。

[S3 启动回执](s3-ap.txt)对应一次临时热点会话。电脑在每次启动 C6 探针时并行刷新，探针完成后再次刷新，均命中信道 6 的同一临时目标。[第一轮](host-free6.txt)为 −22、−23 dBm，[第二轮](host-fe6.txt)为 −23、−20 dBm。电脑未切换网络。观测位置不同，未与每个 C6 窗口逐帧对时。

## 下一步

[乐鑫 PHY 启动流程](https://github.com/espressif/esp-idf/blob/v5.5.1/components/esp_phy/src/phy_init.c#L308-L345)将公共时钟、首次初始化及唤醒分开。当前 [Rust 分频路径](../../boards/xiao-c6/src/port/wifi/synth.rs)只核验了分频控制、读回和恢复。两轮粗调控制投影均为 256、读回为 172，二者语义不同。没有独立的锁定证据。

停止重复更改这两组数字时钟。下一步应先确定接收本振启动、模拟接收使能和基带输入有效的只读判据，区分总线可访问、时钟活动与接收链是否真正工作。不能照抄包含 TX 供电和射频校准的初始化。成功条件仍为纯 Rust 收回同槽有效长度、通过原始 FCS 的目标信标。C6 未做 TX 或关联测试。

## 恢复与验证

- S3 使用既有独立乐鑫库 AP 镜像和随机凭据。核对芯片、保护状态及两份全片备份后临时写入。恢复后读回全部 8,388,608 字节，与两份备份一致。C6 未写 Flash 或增益表，未校准、发射或调用厂商无线库。已重载普通 SLOS，[C6](c6-normal.txt) 与 [S3](s3-normal.txt) 均通过探针。[镜像摘要](images.txt)不含备份或凭据。
- 两轮分别核对 2048 个 D0 ADC 块和 USB MAC 往返，ADC 缺口为 0。该结果单独记账。
- 工作区 319 项测试，独立工程 4 项测试。严格 Clippy 通过。两种模式共 26 组冲突构建被拒绝。[读回测试](../../rt/tests/rx_clock.rs)覆盖 3328 个单比特修改。MCP `slos_c6_verify({}).clock_v60` 离线复核时钟、活动计时、基带和队列。
- ARM 裸机、WASM、Linux、macOS 目标检查通过，97 条原生与 WASM 向量一致。旧 live6 仅回归编译。普通 S3 及各纯 Rust C6 镜像依赖树未引入厂商无线库。
- [Lean 4.19.0](../../formal/SLOS.lean) 使用 mathlib4 提交 c44e0c8ee63ca166450922a373c7409c5d26b00b，524 项公理依赖检查通过。新增三项定理覆盖高位保留、时钟字段恢复及记录边界，证明范围限于数学模型。

**English** · The final active window matched the two low 17-bit clock projections of a prior successful passive reference. All 12 timer requests completed. No descriptors returned in four active windows. Both boards were restored.

**日本語** · 最後の受信区間では、過去に受信できた比較系と二つのクロック設定の下位 17 ビットが一致しました。計時 12 回は完了しましたが、4 区間とも記述子の返却はありません。両基板を復元しました。
