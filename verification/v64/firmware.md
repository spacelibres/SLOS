# C6 独立接收对照的固件与 ROM 分析

## 样本和方法

使用[独立 Rust 对照程序](../../comparisons/c6-beacon/README.md)链接乐鑫 Wi-Fi 和 PHY 库后得到的 REF61 ELF。本次临时刷写前核对其 SHA-256。该程序在同一块板收到 [15 次目标信标回调](reference.txt)。另用[乐鑫公开的 C6 rev0 ROM 调试 ELF](https://github.com/espressif/esp-rom-elfs)分析 ROM 入口。两个样本的身份见[摘要](images.txt)。没有反编译用户的原始 Flash 备份。

Ghidra 12.1.4 以 RISCV:LE:32:default 和 gcc 导入，反编译 40 个不重复的对照固件函数和 7 个 ROM 函数。用 LLVM 核对最终 ELF 中的符号、跳转目标、参数来源和易失寄存器访问顺序。以下地址均为相应 ELF 的虚拟地址。静态路径只能说明程序可能执行的操作。ROM 调试镜像没有逐字节比对本板掩膜 ROM。没有分发反编译代码、二进制文件或任务中的私人数据。

## 关机读数不能直接复用

总线号用十六进制，点后的寄存器号用十进制。[公开的 C6 总线实测](https://github.com/simantic-dev/esp-open-radio/blob/main/docs/open-phy-register-map.md#L2153-L2242)将 0x67 映射至主机 1 和低有效选择位 2。该块在 TX 电源关闭时仍能读取。[另一个实验](https://github.com/simantic-dev/esp-open-radio/blob/main/docs/open-phy-register-map.md#L2878-L2901)使用 IEEE 802.15.4 能量读数，只用于筛选观察点。

| 位置 | 可复查的证据 | 对本轮的意义 |
|---|---|---|
| REF61 rf_init 0x42050BE6 | 0x42050C6E、0x42050C74、0x42050C8E 分别到达 rc_cal_init、filter_dcap_set、phy_i2c_init1 | 滤波参数准备与后续初始化有不同来源 |
| phy_i2c_init1 0x40801E44 | 末尾通过 g_phyFuns 偏移 0x58，参数指向 0x67.2 与 0x26 | 与纯 Rust 的 0x2A 相差 0x0C，两者位 5 都是 1 |
| phy_close_rf_ 0x42050EB8 | 0x42050F00 调用 phy_xpd_rf 0x42050E64，其间同一接口对 0x67.2 使用 0x06，随后关闭供电 | 与停机复位后观察一致。不能将 0x06 当作开收设置，也没有证据证明整个接收期恒为 0x26 |
| filter_dcap_set 0x40801CBA | 0x40801D22 与 0x40801D36 取同一参数 phy_param + 0xED，分别用于 0x67.24 和 0x67.25 | 两个字段不是相互独立的调节量 |
| phy_i2c_master_cmd_mem_init 0x42051852 | 0x600AFC60、0x600AFC64 的命令数据也取自此参数 | 仅比较模拟寄存器无法确认后续硬件命令是否重新加载了它 |

## 滤波参数的来源

rc_cal_init 0x42050BB4 向 rc_cal_new 0x42051B86 传入三组配置。后者检测 phy_param + 0xA4 的位 23，已准备参数时可跳过重算。新计算路径经 ROM 入口 0x40001114 到达 get_rc_dout 0x40002C58。该函数对 0x61 和 0x6B 有控制写入，不能作为只读 API 使用。0x40001134 跳至 get_data_sat 0x40002EAA，执行上下限约束。未在自主驱动中调用这些例程。

针对该配置的首个滤波参数，令 r 为六位输入，先取 r 与 40 中较小者，加 56 后乘以 820，整除 3744，减 8 并限制到 0 至 30。若该分支执行且以后未覆盖，保留值 10 与输入 27、28、29、30 均相容。[Rust 枚举](../../mcp/src/c6/meter/rfpath.rs)和 [Lean 定理 rx64_filter](../../formal/SLOS.lean)分别核对这一点。未观测到实际 r、分支选择或校准时的射频输入。不能向其他芯片推广 10，也不能把 30 解释成校准结果。

## 基带使能顺序

1. REF61 的 phy_reg_init 0x40801AA2 调用 bb_reg_init_new 0x408024B4。后者涉及 0x600A981C 位 11。phy_reg_init 尾部在 0x40801B06 以 PC 相对地址跳到 0x4000136C，对应 ROM 的 mac_enable_bb 0x40004FA2。
2. Ghidra 简化了同一地址的多次写入。用 ROM 反汇编核对，0x40004FB0 设置 0x600A981C 位 28，0x40004FBA 清位 1，0x40004FC6 再置位 1。只看最终表达式会漏掉中间状态。
3. [SLOS Front::start](../../boards/xiao-c6/src/port/wifi/front.rs)只对位 1 做置位。[历史实时记录](../../boards/xiao-c6/src/port/wifi/analog.rs)也只投影位 1。此前 split 实验存在位 1 切换，但没有证明位 28 与 11 等同。位 28 与 11 的起始值、作用和安全写入边界均未确认。这里的位 28 属于基带地址，和 PMU_RF_PWC 的 TX 供电位分属两个寄存器。

本轮不改这些字段。先测量完整基带控制字和时序，再决定是否有可验证的差异。接收成功仍以纯 Rust 驱动归还原始帧且独立 FCS 核验通过为准。
