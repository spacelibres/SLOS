# 0.0.10 · ESP32-S3 数字快照与模拟接收边界

2026-12-31 · Seeed XIAO ESP32-S3 · Windows x86-64 · USB · 单板 RAM 实验

**数字采样引擎能够写入 SRAM，I 和 Q 均为零。** 本轮不调用厂商 PHY，未写 Flash，未运行第三方接收固件，未选择射频频点或配置发射。未确认接收本振锁定、射频校准或真实 IQ。所有镜像保持 `rf=0`。无独立仪器，无法做辐射审计。

## ESP-SDR 与既有接收固件

0.0.7 和 0.0.8 使用的 [Space Observatory 只收固件](https://github.com/Keven-Crick/esp32-space-observatory/blob/v1.6.23/firmware/README.md)基于 ESPARGOS/esp-sdr 的 [3ab3b65b](https://github.com/ESPARGOS/esp-sdr/blob/3ab3b65b/main/targets/esp32s3/receiver.c) 加补丁构建。本次对照 [ESP-SDR 1e8715f0 的 S3 实现](https://github.com/ESPARGOS/esp-sdr/blob/1e8715f04a7776cadf5767db8613c9cd23200b75/main/targets/esp32s3/receiver.c)。感谢 Florian Euchner、ESPARGOS 和上游贡献者公开[数字采样原理](https://github.com/ESPARGOS/esp-sdr/blob/1e8715f04a7776cadf5767db8613c9cd23200b75/docs/how-it-works.md)。

| 环节 | 上游 S3 路径 | SLOS 当前证据 |
| --- | --- | --- |
| 启动 | Wi-Fi 初始化与启动，随后准备 RX | Rust 上电、复位、隔离和共享时钟恢复，沿用 [0.0.9](../v9/README.md) |
| 调谐与校准 | rx_recalibrate、set_chanfreq，必要时 set_rf_freq_offset | 未实现。未确认射频 PLL 锁定 |
| 模拟接收 | PBUS 工作模式、关闭发送支路、接收上电、接收时钟及增益 | 只测试控制总线供电和指定存储器。未调用 ROM 的 PBUS 或 RX 时钟例程 |
| 数字快照 | SRAM 归属、四路选择、分频、单次触发与完成检查 | [Rust 端口](../../boards/xiao-s3/src/port/dump.rs)独立执行并校验，窗口固定为 1,024 字 |
| 数据有效性 | 需具备已启动和调谐的接收机 | 低 20 位 I、Q 全零。有效射频窗口为 0 |

上游[接收控制说明](https://github.com/ESPARGOS/esp-sdr/blob/1e8715f04a7776cadf5767db8613c9cd23200b75/docs/rx-controls.md)指出 RFPLL 电压窗口只能提供间接信息。这里观察的 BBPLL_CAL_DONE 是基带状态，无法证明射频本振锁定。普通和实验 ELF 都包含链接脚本定义的绝对 ROM 符号。符号存在本身不能说明代码调用了这些入口。板级依赖与调用路径中没有引入外部 PHY 库。

## 实验与对照

每次启动先验证人为丢弃慢时钟计数后的恢复，再在第二次上电通过相对时钟检查后执行五次快照。CPU 1 和 DMA 尚未启动。每个窗口换回 CPU 所有权后检查预填标记、统计分量、核对 16 个保护字并覆零读回。更改的时钟和电源配置最终按保存值恢复。见[端口说明](../../boards/xiao-s3/PORT.md)与[链接符号](layout.txt)。

| 缓存命令 | 累积配置 | 标称档 MS/s | 五次耗时范围 µs | 每次覆盖字数 | 非零 IQ 对数 |
| --- | --- | ---: | ---: | ---: | ---: |
| DUMP | 共享时钟再加 Wi-Fi 位 6 | 16 | 65–66 | 1,024 | 0 |
| DUMPBUS | 再加 CKGEN 与 PLL 控制总线供电 | 16 | 65–66 | 1,024 | 0 |
| DUMPMEM | 再加 AGC、DC 和 PBUS 存储器 | 16 | 65–66 | 1,024 | 0 |
| DUMPMID | 保持上述配置，改分频 | 40 | 27–28 | 1,024 | 0 |
| DUMPFAST | 保持上述配置，改分频 | 80 | 14–15 | 1,024 | 0 |

[启动 1](dump.txt) · [启动 2](dump2.txt) · [启动 3](dump3.txt) · [启动 4](dump4.txt) · [启动 5](dump5.txt)

每条命令读取两次相同缓存，按一次计。共 25 个窗口，25,600 个标记已被覆盖。计时包含触发、轮询和寄存器访问。名义耗时为 64、25.6、12.8 µs，主机筛选区间为 62–74、24–36、11–23 µs，并要求同配置下三档严格递减。这是板内数字计时，不能据此标定采样频率或连续 USB 吞吐。全零不能定位到唯一故障环节。

回复字段依次为事务状态、供电与时钟位、分频编码、完成位、耗时、覆盖字数、I 变化次数、Q 变化次数、满量程分量数、保护区检查、非零复样本数。状态 2 表示通道和内存归属读回成功，仍须分别检查完成与写入。标志位从低到高为 I2C 时钟、基带校准完成、CKGEN 和 PLL 总线供电、IQ 估计强制断电与上电、AGC 和 DC 及 PBUS 存储器强制上电。每次读取均使用同一固定配置，无外部写寄存器或触发入口。

初步排查时仅使用共享时钟，SRAM 归属读回为 4，通道选择读回零，驱动未触发。另一项试验未能确认 IQ 估计存储器强制上电，未纳入最终配置。上述两次为开发过程观察，不计入五次验收，未保留独立日志。下一步优先核实仅接收的时钟使能与 PBUS 供电顺序，随后用独立参考单音验证调谐与频偏。在没有可核对实现前不猜测模拟参数。

## 回归与复现

- [普通版长测](soak.txt) 2,048 帧，跨度 65.503999 秒，窗口内无缺口或漏采。累计丢弃计数为 73，不能外推全程零丢帧。[20 次短测](rounds.txt)和[最终普通版检查](final.txt)另行记录。
- [数字 IQ 回放](replay.txt)使用 0.0.8 的历史实录。校验 131,072 对，CPU 1 峰值 852 µs，拒绝坏帧后[再次检查](post.txt)。与本次零样本快照分开计数。DMA 错误、越权、panic、进度停滞分别验证故障 9、1、4、6 与看门狗复位。
- 按[仓库命令](../../README.md)和[板级步骤](../../boards/xiao-s3/README.md)复测。96 项 Rust 测试通过，另有 GP 全特性 11 项通过。符号扩展测试覆盖十位 I、Q 的全部 1,048,576 种组合。wasm32-unknown-unknown、thumbv7em-none-eabi、x86_64-unknown-linux-gnu、aarch64-apple-darwin 均完成可移植库构建。工作区和 13 种板级配置通过格式与严格 Clippy 检查。dump-lab 与 iq-lab 混合构建按预期被拒。
- Lean 4.19 和[固定 mathlib4](../../formal/lakefile.toml)验证 [97 条抽象定理](../../formal/SLOS.lean)，新增地址边界、十位有符号数范围、缺口和超时拒绝、零输入和分频时序约束。证明不覆盖真实总线时序、硬件越界行为、编译器正确性或模拟射频性能。

## 板级镜像

下列 SHA-256 对应实测 ELF，与本机重建一致。只提交源码和统计证据。

| 配置及记录 | ELF SHA-256 |
| --- | --- |
| [breach-lab](breach.txt) | 07B43273B990F9E4998F48ACA35BEFBC1D5F0ABF38199CA7F1EF206F2B7D0DC5 |
| [capture-lab](capture.txt) | 1D1D2375267F4EBBFF1C29440E161C01BEE48BC8A591849946606A8D72C35768 |
| [dma-lab](dma.txt) | 54CE7B843920174102E59522226788D7D851F45664F6988F0A9482A1F92A31FA |
| [dump-lab](dump.txt) | C3A4E4DB09D157FB5D77383EBB4FF61F51000762997AD69E184FBCC6F4FD0710 |
| [iq-lab](iq.txt) | 875C9CE1CE22EABC91F0577BE02E69272E80F0CAFDF75D0AFA94721CFBC46F37 |
| [isolation-lab](isolation.txt) | 4CCF80B9A8357B0EDF91754D481A08C0A28EFE91940B3C918AC3E1A9B620694E |
| [normal](normal.txt) | 90B86C8093B6A6D23D80141C37AADBA1E21CC89D814CEB3A8600FA409864CC75 |
| [panic-lab](panic.txt) | D550E1EF4B730E46B7BFB344AF485F24AEF44B8481EF101B3598D085AC68F922 |
| [phy-lab](phy.txt) | 8B1B42CA24DCBC4DED3100DA235A4159BF5BFB5A54E9405EF7B304F9AA95CF70 |
| [stall-lab](stall.txt) | 15BEC120E536156927A4D99DFBEFE8FC99CBC0C5E39D531643520E04DBEC1EA9 |
| [sync-lab](sync.txt) | FF2B1C7DCC5F213EA2B09EBBBA77433900A6252B077F262C6D36A18DBEA77006 |
| [timer-lab](timer.txt) | 4B5F0330B062D445201BEA96AC9FD63A1767EE61CB7EB3734C6A11B028DD5BEF |
| [transient-lab](transient.txt) | 40F96DD45292214C65AFD4C13021FB7DFB4C685268A2DBD1C333DFB5062899F7 |
