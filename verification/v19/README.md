# 0.0.19 · 延长数字 IQ 交付、反复背压与定点滤波实测

2027-01-01 · Windows x86-64 · Seeed XIAO ESP32-S3 · 同一开发板原生 USB

**三次正常订阅均完整收到 35,328 对。三次背压订阅各产生三个可定位的缺口，各恢复三次。** 七次使用同一 rate-lab 构建，独立 RAM 启动，含一次无订阅对照。ROM 仅加载 RAM，未写 Flash，未链接厂商 PHY，未设置接收频率或请求发射。最后恢复常规 RAM 镜像。本文只公开计数和可重算的合成向量，不附实时采集样本。

实测限于芯片数字路径，保持 `rf=0`。没有受控信号源、独立时频参考或外部辐射测量。不能从数字计数确定物理连续性、天线来源、绝对采样频率、射频静默或卫星接收。

## 1. 数据链路

| 试验 | 输入对数 | RUN µs | CPU 1 峰值 µs | 最小归还余量 µs | 送达对数 | 丢弃对数 | 主机跨度 µs | 实收对/秒 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [正常 1](rate.txt) | 167,921,457 | 10,495,092 | 537 | 75 | 35,328 | 0 | 9,041,268 | 3,906 |
| [正常 2](rate2.txt) | 167,919,890 | 10,494,994 | 531 | 80 | 35,328 | 0 | 9,041,403 | 3,906 |
| [正常 3](rate3.txt) | 167,920,121 | 10,495,009 | 535 | 77 | 35,328 | 0 | 9,041,312 | 3,906 |
| [暂停 1](rate-pressure.txt) | 167,919,405 | 10,494,964 | 531 | 81 | 34,752 | 576 | 9,042,021 | 3,842 |
| [暂停 2](rate-pressure2.txt) | 167,920,670 | 10,495,042 | 531 | 81 | 34,752 | 576 | 9,041,336 | 3,842 |
| [暂停 3](rate-pressure3.txt) | 167,918,786 | 10,494,925 | 530 | 82 | 34,752 | 576 | 9,042,152 | 3,842 |
| [不订阅](rate-closed.txt) | 167,920,027 | 10,495,002 | 540 | 71 | 0 | — | — | — |

- 每轮处理 16,384 段，复用 16,382 次，核验 16,383 次归还。数字索引缺口为 0。每 512 个合格段允许喂狗，末段除外，共 31 次。每 2,048 段保存一次累计计数和时间。CPU 1 的峰值含等待 CPU 0 的时间。余量按归还到下一切换阈值计算，有限实测不能给出最坏时间上界。
- 由输入计数推算，预热后每轮生成 floor(输入对数 / 4096) − 3，即 40,992 或 40,993 对。订阅只选择其中 4,416 帧，每帧 8 对 Q5 数据。首末输入索引 10,993,664 和 155,693,056，相差 35,327 × 4,096。主机速率取 (收到帧数 − 1) × 8 × 1,000,000 / 主机跨度微秒的整数部分。首末帧跨度由[上一版](../v18/README.md)约 1.767 秒增加到约 9.041 秒。
- 正常队列峰值 1 帧。三次暂停订阅均观察到下表的精确缺口。暂停位置按累计实收帧计，缺口按原始发送序号计。队列满 8 帧后保留已排队的帧，拒绝新帧。主机校验序号、累计丢弃和终帧。相同暂停时长在其他主机上可能产生不同缺口。
- 无订阅对照在 11.2 秒观察期内主动输出 0 字节。[布局](layout.txt)为主栈预留 19,472 字节，运行时高水位未独立测量。两块 64 KiB 缓冲独立于栈。

| 已收帧 | 停止补充额度 ms | 丢失序号 | 恢复序号 | 丢失对数 |
| ---: | ---: | --- | ---: | ---: |
| 256 | 65 | 265–288 | 289 | 192 |
| 1,536 | 41 | 1,569–1,580 | 1,581 | 96 |
| 3,072 | 89 | 3,117–3,152 | 3,153 | 288 |

## 2. 可复算的滤波验证

[滤波器](../../rt/src/decimate.rs)先求每 512 个输入的和，再串联四级八点滑动和，保持 4,096 倍抽取。初版沿用 1,024 点与四级四点窗口，在频率为输出速率 62/16 倍的合成测试中测得幅度比 0.02924536，未达到本版局部阈值 0.001。改动后该点量化为零。零只说明定点分辨率下的结果。

[64 个频点](tones.txt)步长为输出速率的 1/16。前两个样点的幅度比分别为 0.97494305 和 0.90294599。在第 1 至 4 倍输出频率各自 ±2 步内的已测点中，最大幅度比 0.00038768 出现在 14/16 倍。该范围不覆盖整个阻带，特别是第八倍附近。详细计算和命令见[复现说明](../../vectors/README.md)。

- [独立 i64 直接卷积](../../vectors/tests/direct.rs)对照每个输出。原生 Rust、WASM 经 wasm-bindgen 0.2.129 在 Node 执行，以及 [S3 双核合成程序](../../boards/xiao-s3/examples/vectors.rs)，每个平台均得到 64 × 37 个相同的打包结果。取[实机记录](vectors.txt)中全部 VECTOR 行，使用 LF 含末尾换行，三端 SHA-256 均为 `C10A3F11218500D7480008AE448B8A02EA7527645F79477F4E6CBE3FF6EBD840`。
- 实机合成对照共 1,024 段，单段峰值 623 µs，低于 640 µs 的测试阈值，余量仅 17 µs。计时含双核协作、分区检查和滤波，排除波形生成、实际采集切换和 USB 文本传输。该口径与上表不同，不能相加或替代。示例 ELF 的 SHA-256 为 `861FD6C5422221F58C0BF321CB647C62F6AB94255DC401217E65AF661F95DB73`。

## 3. 乐鑫公开实现的参考范围

核对 ESP-IDF v5.5.1 与 ESP-DSP 的源码。以下为设计参照，本仓库未引入这些 C 源文件或厂商静态库。

- [USB Serial/JTAG](https://github.com/espressif/esp-idf/blob/v5.5.1/components/esp_driver_usb_serial_jtag/src/usb_serial_jtag.c#L76-L122) 中 FIFO 可写、刷新及整包结束处理提示要区分写入与传输结束。SLOS 使用 60 字节短帧。[Rust 发送端](../../boards/xiao-s3/src/delivery.rs)让队列与终帧共用 40 ms 轮询期限，并检查刷新状态。底层写调用本身仍有超时，40 ms 是循环预算。
- [连续 ADC](https://github.com/espressif/esp-idf/blob/v5.5.1/components/esp_adc/adc_continuous.c#L85-L121)可报告溢出并按配置释放旧数据。SLOS 选择保留旧帧并记录舍弃新帧的序号。该参考仅涉及缓冲管理。
- [ESP-DSP 定点 FIR 抽取](https://github.com/espressif/esp-dsp/blob/master/modules/fir/fixed/dsps_fird_s16_ansi.c)提供抽取位置与舍入的对照，查阅的 Git blob 为 `d5e53ec4395e7c1b8598d8c90cfe3b170b32326e`。本版独立验证分段、定点取整、相位和卷积结果。
- [esp-phy-lib](https://github.com/espressif/esp-phy-lib)声明底层 RF 采用预编译库。[ESP-IDF 的 PHY 构建文件](https://github.com/espressif/esp-idf/blob/v5.5.1/components/esp_phy/CMakeLists.txt#L79-L92)链接 libphy.a。这些公开材料无法提供完整可复现的纯 Rust S3 RF 初始化和校准流程。

## 4. 回归和证明

- 工作区 159 项 Rust 测试通过，GP 全特性、ring-lab、delivery-lab 另跑 14、13、14 项。三个可移植库完成 wasm32-unknown-unknown、thumbv7em-none-eabi、x86_64-unknown-linux-gnu、aarch64-apple-darwin 构建。工作区、17 种板级配置及合成示例通过格式和严格 Clippy。rate-lab 分别与 iq-lab、rx-lab 混用时编译失败，符合预期。
- Lean 4.19 与[固定 mathlib4](../../formal/lakefile.toml)通过 [175 条定理](../../formal/SLOS.lean)，新增 13 条涵盖长测计数、分区、定点边界及多次缺口恢复。抽象规约未证明实际硬件时序、并发内存行为、机器码或射频链路。
- 本地 [MCP](../../mcp/README.md) 经 stdio 初始化、发现及调用五个工具。slos_sweep 复算全部 64 个频点，slos_verify 检查六轮订阅汇总及无订阅记录。后者不能复核实时载荷或当前板卡。[Skill](../../skills/slos/SKILL.md)通过格式校验。
- [原始短窗](delivery.txt)交付 12,288 对，[背压](pressure.txt)丢弃 344 对后恢复，[关闭](closed.txt)未观察到主动输出。[两次](ring.txt)[环形试验](ring2.txt)均拒绝第 33 段的过迟归还并完成 128 段恢复。[历史回放](replay.txt)通过 131,072 对及损坏帧拒绝，CPU 1 峰值 852 µs，[复查](post.txt)通过。
- [常规模式 ADC 长测](soak.txt)覆盖 2,048 帧、65.504 秒，观测区间缺口和漏采为零，累计丢弃块计数 75。[20 轮短测](rounds.txt)及[最终复查](final.txt)通过。瞬态试验观察到一次预期缺口和重试。DMA、越权、panic 和停滞分别锁存 9、1、4、6，随后均由看门狗复位。

## 5. 构建与实机核对

以下哈希在本机加载时计算，与锁定依赖离线重建的 ELF 逐项核对。没有全量回读正在运行的 RAM。

| 配置及记录 | ELF SHA-256 |
| --- | --- |
| [breach-lab](breach.txt) | 3ED1D832D218C50D421B30765E1FDC1A59B24F936E2928EEB1D8BB8A60F17030 |
| [capture-lab](capture.txt) | 755AA79088655B9BC62E66C657AA27936ACB54CB2DF9078992D537F4710DE92D |
| [delivery-lab](delivery.txt) | F985C30565289B4E3F80197E955D4D62E792C2747543CBAC61C1AE4476836876 |
| [dma-lab](dma.txt) | 7817DECF0B76BA2C51E8DA9FC5A50102ECF66E58B6BCF76229579540A42637CB |
| [dump-lab](dump.txt) | 907CA5ED1B8368668D2AE7173A53E9B9FCD0154C4A2E788376FD1AF67C481418 |
| [iq-lab](iq.txt) | 130A943F7CE320352B7265DD416EE73515BE22D8E17BFF42E85204ED59A409B5 |
| [isolation-lab](isolation.txt) | 80A64788938E67A7C48854C1AE7FAD9486EC4D0E4FB1D8DB2F18AF65ECE6CFA6 |
| [normal](normal.txt) | DE8003B347D877FACFFF12AE0A32E4F803479A4030D6273AC308E0F7EF210B53 |
| [panic-lab](panic.txt) | BFBEF4B3E66DE51EBE1DB6D81EA8A1D03EBF9795C4E023957CD85A133B232D2C |
| [phy-lab](phy.txt) | 3FE2B62A4D48DFD52D6BF4203C1383016F3D321158CC79E1E719E72B8F36CEBD |
| [rate-lab](rate.txt) | B3F5A0E49DC580F1B0B6178469185BF3B7FA660690BDD514DBCF06D334E25172 |
| [ring-lab](ring.txt) | 9BF01B3C219415C1EB21AD6F761B3F4F1F811FB5F7429576681D176E60E09795 |
| [rx-lab](rx.txt) | F7CB3E2F4BA63C50E40D597D6C72B263ADC7693111DF64A86FED7394220BB3AB |
| [stall-lab](stall.txt) | 9806D33608A704ADDFBF8166FA68F751223FC8DA4202C627ADD0A6632AAEE7C5 |
| [sync-lab](sync.txt) | 495FD48A3C99E6A439DECF2FC4DC9CD9F7822648E7E9973D83A65D092D1888FA |
| [timer-lab](timer.txt) | D00E461E0ABDB4F710A48BA58335A7B7C6A889933CDC419FE4FC8C2346EDD005 |
| [transient-lab](transient.txt) | BF02F7449184D228CFE157E81583E7E0B8B955659411A45FB5EA70AA1EFF5F66 |
