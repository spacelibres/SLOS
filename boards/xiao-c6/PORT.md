# XIAO ESP32-C6 · 移植边界

## 入口与权限

- [Seeed 引脚表](https://wiki.seeedstudio.com/xiao_esp32c6_getting_started/)将 D0 映射至 GPIO0。USB Serial/JTAG 使用 GPIO13 和 GPIO12。只在可信开发板启动。HP 与 LP 是异构 RISC-V 核。这个移植没有 S3 的独立任务栈切换、硬件沙箱或同构双核调度能力。
- [RAM 链接脚本](board-ram.x)将 HP 代码、只读数据、LP 加载副本及 HP 栈限制在 [0x40800000, 0x40820000)。HP 栈最少 16 KiB。再保留四个独立的 64 KiB 区间，结束于 0x40860000。没有 Flash 映射。脚本依赖 esp-bootloader-esp-idf 的启动定义及 esp-hal 的中断片段。更改脚本后要重新链接并检查程序头。
- [LP 启动布局](https://github.com/espressif/esp-idf/blob/v5.5.1/components/ulp/ld/lp_core_riscv.ld)将复位入口设在偏移 0x80。HP 调用 esp-hal 停止 LP 并清空 16 KiB LP RAM，复制 LP 段至 0x50000080 并逐字节核对，再启动 LP。LP 入口由 Rust 内嵌的两条 RISC-V 汇编伪指令设置 SP 并跳转至 Rust worker。SP 起于 0x50003000 向下增长，代码结束早于 0x50001000。0x50003000 起的 20 字节邮箱只供此程序使用。LP 工作循环不能调用外部函数或依赖 HP 全局指针。
- [板级端口](src/port.rs)限制裸指针和启动汇编。两个核都运行可信代码，使用原子发布和获取操作，没有独立的密钥或权限域。硬件寄存器和邮箱的可达性没有通过形式证明。

## 实时路径

[HP 定时中断](src/main.rs)独占 SYSTIMER alarm0、ADC1 和 D0，LP 独占应答、校验值及启动标志。每次启动先在 PCR 中清除 SARADC_REG_RST_EN，再构造 HAL 驱动。该顺序来自 ROM RAM 实测，不假定不同修订版的复位状态一致。只报告原始 12 位码，无电压或输入源标定。

HP 写入样本再发布请求序号，LP 只接受上次序号加一（模 2³²）且数值不超过 4,095 的请求。LP 计算 `rotl32(previous,7) + seq` 的模 2³² 结果，再与 `adc × 65537` 异或，初始值为 0x534c4f53。LP 先写入结果再发布同序号应答。HP 同时检查结果、启动标志和应答序号。一个在途请求，超时后不复用同一序号。禁止通过 USB 修改邮箱。

从进入处理函数计时，ADC 必须在 400 µs 内完成，LP 核验须在 700 µs 内结束，处理与组帧检查点须早于 1,000 µs。峰值不含中断入口、退出及最终状态存储。共享的 Executive 和 Packetizer 在 IRQ 内完成单槽交接。GP 从八块队列取数据。只有连续的 32 个样本形成无缺口、无丢弃的块才能喂 TIMG0 看门狗。停顿、漏采或丢块导致停止喂狗。USB 延迟可能使当前请求失败。运行时未承诺最坏耗时或抗恶意主机能力。

## 数字窗口实验

[ESP-IDF 的时钟控制](https://github.com/espressif/esp-idf/blob/v5.5.1/components/esp_hw_support/modem_clock.c#L143-L147)与 [HP SRAM 分配](https://github.com/espressif/esp-idf/blob/v5.5.1/components/soc/esp32c6/register/soc/hp_system_reg.h#L43-L68)提供公开配置依据。数据窗口、通道路由、计数及触发位参照 Florian Euchner 和 ESPARGOS 贡献者的 [ESP-SDR C6 定义](https://github.com/ESPARGOS/esp-sdr/blob/1e8715f04a7776cadf5767db8613c9cd23200b75/main/targets/esp32c6/chip.h)。这些经验位义只用于固定的 C6 实验。未引入外部 C 工程、厂商 PHY、调谐或发射逻辑。

[独立 Rust 实现](src/port/dump.rs)在启动 ADC 和 LP 前检查所有权与偏移，写入四块存储区共 65,536 个哨兵字。只配置预定义数字时钟、通道路由和一次性窗口。只借用 2 号存储区，从 0x40840000 开始。先停止写入、读回状态、恢复 CPU 所有权和配置，再检查全部区域、清零并复查。任何异常均不能作为成功试验。没有对其他芯片试探寄存器。

C6D 字段依次为阶段、启动前控制值、通道、来源、耗时、被替换字数、I 变化、Q 变化、触轨分量、非零对数及越界变化。低两路各按有符号十位解释。全零结果不能证明有效数据编码、天线来源或物理连续性。不同分频仅与片内时钟进行一致性检查。


## 0.0.21 · 路径对照

`path-lab` 和 0.0.26 起的 `cycle-lab` 使用 [Seeed 的板载天线选择顺序](https://wiki.seeedstudio.com/xiao_esp32c6_getting_started/)，先拉低 GPIO3，等待 100 ms，拉低 GPIO14，再等 1 ms。仅核对输出锁存，不能以此断定开关的射频通路有效。板型和引脚用途必须在加载前确认。

固定 1,024 字、分频字段 3。前两行在显式设置天线之前运行，分别为最小与扩展数字时钟。接着在选择天线后重复扩展配置、强制对应数字时钟、再单独置位 PMU 的 RFRX_PBUS 控制位 50 µs 后采集、恢复该位再采集。最后在强制时钟条件下逐一对照来源 0 至 15。每轮检查原状态、停止写入、归还存储、恢复字段、全区域检查和清零。若发生越界或部分写入立即停机。2 ms 到期且零写入只记超时，不计有效窗口。

C6P 的前十一项同 C6D。附加项为高十二位非零字数、0x600a20b4 的位 0（仅读取）、配置编号 0–3、PMU RF_PWC 高四位、当前 ICG 状态码、复位掩码 0x4100。位义与路线编号只用于本机对照。来源选择参考上文 ESP-SDR，时钟与控制总线字段以锁定的 esp32c6 PAC 为准。主机只接受已记录的阴性特征，其他结果必须另行核查。SLOSP 只读，不重复采集。

## 0.0.22 · 时钟选择与基带 ADC 只读观测

[乐鑫时钟定义](https://github.com/espressif/esp-idf/blob/v5.5.1/components/soc/esp32c6/include/modem/modem_syscon_reg.h)标出 DATA_DUMP_MUX 位 21 和 EN 位 31。改变 MUX 前先关闭引擎。时钟配置从 3 到 11 依次为基准、追加两组 480M、再追加三组 ANAMODE、保持这些时钟切换 MUX、仅基准时钟并保持 MUX 为零、回到原基准、去掉 BB 功能时钟、去掉 FE 功能时钟、仅保留两组对应 APB 门控。这里的组名指实际设置的使能位和强制位，不推断模拟域是否有电。没有启动 Wi-Fi MAC、调谐、发射或校准。

[只读访问](src/port/dump/adc.rs)依据 [BBPLL 字段](https://github.com/espressif/esp-idf/blob/v5.5.1/components/soc/esp32c6/include/soc/regi2c_bbpll.h)、[乐鑫内部总线控制](https://github.com/espressif/esp-idf/blob/v5.5.1/components/hal/esp32c6/include/hal/regi2c_ctrl_ll.h)与 esp-hal 1.3.0 C6 实现。另对照 [esp-open-radio 的测量条件](https://github.com/simantic-dev/esp-open-radio/blob/main/docs/open-phy-register-map.md#6-esp32-c6)。每次按实际选择器确定主机，仅读 0x66 的 4、9、10 三个字节，两遍一致后恢复选择掩码和总线时钟。忙等待超时即停止，不向命令口回写旧命令。

C6C 前 12 项与 C6P 一致，随后为配置编号、CLK_CONF1、CLK_CONF1_FORCE_ON、CLK_CONF 及只读快照。快照由低到高为上述三个字节、CAL_DONE 位和主机编号。CAL_DONE 属于系统 BBPLL，不代表无线基带或模拟接收就绪。每种配置按 (1,024,3)、(4,096,3)、(1,024,1)、(1,024,0) 固定顺序采集。USB 读回不会重跑采样。

## 0.0.23 · 独立估计器与 USB 对照

字段推断依据为乐鑫 [esp-phy-lib 固定版本](https://github.com/espressif/esp-phy-lib/tree/cecd9b993c353e8c14f8f48f28a9e8aa9ab6ae83/esp32c6) 中 libphy.a 的 ram_iq_est_enable、dc_iq_est_new、rxiq_get_mis_new 与 phy_check_rx_sat。文件 SHA-256 为 8e91345c59e77d7d4e6825dffe060bab32e80b87e45a5f8dc047ea198e169457。仅离线查阅，未复制实现、链接或调用。以下地址属于 C6 的实验假设，未获官方寄存器规范保证。

启动时检查 0x600a0474 低两位均空闲。0x600a0470 的 27:26 选 1，0x600a0474 的 20:19 选 2，16:2 取 1,024 或 4,096。先置位 0，至少 1 µs 后置位 1，轮询 0x600a04a0 位 16，等待上限 2 ms，退出时依次清除并恢复两寄存器，核对读回。0x600a0478 至 0x600a0490 七字只记活动掩码，0x600a708c 的 18:12 只记极值。未确定量纲或信号来源。

每组按上述长度顺序执行。12–13 使用原有数字时钟，14–15 加开与 clock-lab 配置 5 相同的时钟，16–17 在此基础上临时开启 PMU 的 RFRX_PBUS，18–19 回到起始条件。每次结束再单独搬运路径 15 的 1,024 字。C6R 的前 12 个数沿用数字搬运报告，其余依次为配置号、标志、等待微秒、活动和监测。标志的低四位按初始、预备、触发、结束记录状态，第 4 位表示配置读回相符。活动的低七位表示非零，高字节低七位表示变化。监测低字节是最小值，次字节是最大值。正结果须重新评审。

USB 对照使用小端 u32 序号和 188 个重复的低字节异或 0xa5。PAUSE 报告连续观察到端点不就绪的最长间隔、期间 LP 确认数和喂狗次数。按轮询观测，不能证明两次观测之间端点从未就绪。无原始样本或命令重入。

## 0.0.24 · 接收时钟与前端复位

从 [ESP-IDF v5.5.1 工具清单](https://github.com/espressif/esp-idf/blob/v5.5.1/tools/tools.json)取得 [Espressif ROM 调试资料](https://github.com/espressif/esp-rom-elfs/releases)。压缩包 SHA-256 为 921f000164a421c7628fbfee55b173384aafaa51883adc65cd27bf9b0af9e9a9，esp32c6_rev0_rom.elf 为 788e1d38724aeb8fd974fa10c4a7b089c02627d35342ce84b9e0b12b239f3551。仅离线核对 set_rxclk_en 对 0x600a0910 位 15:14 的使用。字段含义由符号和对照试验推断，未假定为公开稳定的寄存器接口。程序不包含 ROM 实现，也不跳转至该函数。[乐鑫寄存器定义](https://github.com/espressif/esp-idf/blob/v5.5.1/components/soc/esp32c6/include/modem/modem_syscon_reg.h)与 PAC 的 MODEM_RST_CONF.RST_FE 用于独立复位数字前端。

使用与 clock-lab 配置 5 相同的外围时钟。44、50、68 在两条射频总线门控均关闭时，令 RST_FE 维持至少 2 µs，再释放并等待至少 10 µs。该复位清除先前的内部状态，不支持与其他无线应用并行。每次检查 RX 时钟对起始为零。46、47、52 至 67 才将其设为 3，搬运完成后恢复并读回。每个窗口先检查估计器，再单独搬运 1,024 字。偶数编号长度字段 1,024，奇数 4,096。52 至 67 依次选择路径 0 至 15，其余均为 15。68 和 69 必须重新观察到全零。

C6G 沿用 C6R 报告，标志位 6:5 增加实际接收时钟读回。固定非零与变化分开核验。门控解除和恢复配置不保证内部数据清零。此版仅 gate-lab 允许上述复位，拒绝从主机指定任何配置。

## 0.0.25 · 接收字段对照

资料沿用上述 [Espressif ROM 调试资料](https://github.com/espressif/esp-rom-elfs)和 [esp-phy-lib](https://github.com/espressif/esp-phy-lib/tree/cecd9b993c353e8c14f8f48f28a9e8aa9ab6ae83)。只离线比对 fe_reg_init、phy_get_adc_rand、fe_adc_on、接收时钟与 PBUS 相关符号的地址、字段和顺序。位 20 的物理意义及选择字段的读回映射仍待确认。不能把这些观察当作公开的寄存器规范。没有调用、链接或分发厂商 PHY。

独占启动时按 70–85 顺序执行两遍，长度分别为 1,024 和 4,096。来源固定为 15，分频字段为 3。每个窗口都在接收、发送总线门控关闭时复位 FE。74–84 在复位后仅开启 PMU 的 RFRX_PBUS，结束前关闭。按 clock-lab 的方式在施加配置前、后和恢复时读取 BBPLL，要求均为 50,566,755。此值只核验配置。

0x600a0910 的 15:14 和 9:8 分别是接收时钟和 ADC 对照字段。78–84 设置 0x600a0914 位 20。75–84 清除 0x600a090c 位 27 并设置 0x600a0904 位 0。固定命令仅限选择器 1 的子项 1、2。脉冲前后核对忙状态，等待上限 50 µs。写入命令锁存不等于接收端接受了设置。试验结束将两项重写为零，恢复软件控制字段并检查。不能据此推定未公开的模拟内部状态已经恢复。

C6B 前 12 项沿用窗口格式。后五项为配置号、标志、估计器等待微秒数、活动掩码与跨度。标志 0–4 沿用估计器，5–6 和 7–8 为时钟与 ADC 回读，9–17 和 18–26 是 0x600a0918 低 9 位及 0x600a091c 位 26:18，27 和 28 为位 20 及强制模式。活动掩码高半部记录 0x600a0918 至 0x600a0924 每字三个连续 9 位槽与两个非零实验值相符的位置。最后一字低 16 位为监测范围，高两字节分别是 I、Q 最大值减最小值，饱和于 255。窗口之间丢弃所有样本。[实测与控制表](../../verification/v25/README.md)

## 0.0.26 · 接收回读与环形时序

### 回读映射

[Espressif PHY](https://github.com/espressif/esp-phy-lib/tree/cecd9b993c353e8c14f8f48f28a9e8aa9ab6ae83) 中 C6 libphy.a 的 SHA-256 为 `8e91345c59e77d7d4e6825dffe060bab32e80b87e45a5f8dc047ea198e169457`。离线核对 ram_pbus_rd_addr 与 ram_pbus_rd_shift 的跳转表和重定位。对选择器 1，两个子项均指向 0x600a0914，移位分别为 9 和 0，宽度均为 9 位。保留 0x600a0918 和 0x600a091c 的旧 ROM 槽作为对照。未链接或运行 PHY。该结论只适用于本次 C6 实测配置。

0.0.26 的 C6B 仍有 17 个数字。旧活动掩码改由板端检查为零，第 16 项改为 0x600a0914 低 18 位。先验证初始零值。手动模式下核对命令值，再确认重写零生效，随后恢复控制字段。配置 73 没有 PBUS 写脉冲，ADC 字段置 3 时出现 (80,0)，需与手动命令区分。位 20 不在这两个回读槽内。

### 环形实验

环形控制位和写指针参考 [ESPARGOS 的 C6 实验](https://github.com/ESPARGOS/esp-sdr/blob/1e8715f04a7776cadf5767db8613c9cd23200b75/main/common/ring_capture.c)。只采用固定的 16,384 字单区。分配、归还和越界标记沿用一次性路径。0x600a9004 位 17 置一后仅以运行位启动，不发一次性触发脉冲。读取 0x600a9008 低 14 位。若观测间隔超过 10 µs，或 12 ms 仍未观察到 8 次回绕，拒绝结果。模差只在两次轮询未跨越整圈的前提下成立。该前提用最高预期数字速率与轮询间隔做一致性检查，缺少独立校时。

[Seeed 的选择说明](https://wiki.seeedstudio.com/xiao_esp32c6_getting_started/)要求 GPIO3 低电平。等待 100 ms 后 GPIO14 按低、高、高、低设置，每阶段等待至少 5 ms 并核对前后输出锁存。A 是板载陶瓷天线设置，B 是外接口设置。未知外接口终端，也没有独立测量开关的实际导通。每阶段分别按分频字段 3、1、0 执行配置 70、77、78、79、80、83、85，重复复位和空白检查。每个窗口完成后才喂狗。试验结束清零保留区，启动 D0 路径。

C6Y 依次记录 100 × 阶段编号加配置号、分频字段、选择回读、回绕数、计时微秒、累计指针推进、最大单步推进、非零字数、I 和 Q 相邻变化次数、两路方差、协方差和滞后 1、2、4、16 的复数差平方均值。末七项单位为 1/4096 码平方，向零取整。协方差以 i32 的二进制补码传输，差分超出 u32 时饱和并由主机拒绝。只在采集停止且 HP 重新获得所有权后计算。循环差分使结果与未知停止位置无关，每个滞后 k 含 k 个跨记录接缝的样本对。不能把相邻统计解释为天线带宽。

[实测](../../verification/v26/README.md)与[主机核验](../../rt/src/c6_signal.rs)区分写入速度、末圈统计和最终 D0 传输。
