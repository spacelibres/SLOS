# XIAO ESP32-S3 · 0.0.3 移植约定

本移植只支持 XIAO ESP32-S3 的 RAM 镜像。可移植策略见 [scheduler.rs](../../rt/src/scheduler.rs)。板级特权代码限于 [context.rs](src/port/context.rs) 和 [pms.rs](src/port/pms.rs)。两者使用 Rust 实现。extern "C" 标记调用约定和链接器符号。SLOS 没有自编 C 驱动或汇编向量。中断出入口、寄存器窗口和浮点现场依赖 esp-hal 1.3.0 与 Xtensa 运行库，寄存器映射依赖 esp32s3 0.38.0。升级任何一项都需要重新核查布局和实机测试。

## 启动和 SRAM

1. CPU 0 配置 USB 和 TIMG0，保留 APP 核启动句柄。CPU 1 在独立启动栈上注册切换函数和 SYSTIMER 中断。两核通过 Release/Acquire 屏障串行完成权限设置与测试，再启动采集。开发时过早开启写保护会拦截中断表初始化，因此封闭代码区后禁止动态注册处理程序。
2. [链接脚本](board-ram.x)在指令之后放置独立测试字 0x534c4f53，再将 _slos_split 向上对齐至 256 字节。DRAM 别名减去 0x6f0000，链接器为别名保留空间并检查数据起点。
3. 两个 CPU 使用同一套 world 0 SRAM 权限。五条分界线取同一地址。IRAM 低 12 位取八进制 0555，允许代码读和执行，拒绝数据区取指。DRAM 低 8 位取 0xfd，代码别名只读，数据可读写。GP 检查分界线、权限、监测使能与违规位，异常时停止喂狗。没有设置永久锁、修改 eFuse 或给任务切换权限世界。
4. 仅 isolation-lab 在启动时依次让 CPU 0、CPU 1 尝试向保留字的数据别名写零。每次必须读回原值、确认本核 DRAM 违规标志及匹配的 16 字节地址窗口、清除监测记录并再次确认健康。测试不写任何运行指令。该实验仅直接检验这两个写入，未尝试执行数据或进行 DMA 访问。

## 切换和恢复

- CPU 1 使用三个静态 16 KiB 栈，分别供启动后空闲线程、组帧、自检使用。另设 8 KiB 切换栈。安装时检查栈不相交。各栈底上方 128 字节处有监测字。切换时验证源现场地址、A1 边界与 16 字节对齐、监测字、目标栈和切换缓冲地址。切入新线程前重设硬件栈监测点。跨过监测字的越界仍有可能发生。
- SYSTIMER 以中断等级 2 采集。节拍或任务完成请求本核 Software0 中断。在等级 1 退出时，HAL 屏蔽本核等级 1 至 3 的中断并使用切换栈调用处理函数。保存的是被中断任务栈上的 TrapFrame。除了有效的 A1，其他字段按原始存储复制，避免读取未初始化字段。目标现场必须容纳于 HAL 在切换栈顶预留的 256 字节内。无切换时返回原指针。任务不迁核。
- 初始现场设置 PC、栈顶 A1、窗口溢出区和 PS 的 WOE、CALL4、UM、EXCM 位。UM 用于异常向量选择，不能提供任务权限隔离。各任务共享可写内存。节拍扩展假设两次调度之间少于 2^32 个中断。
- 自检不持有锁、外设或借用的缓冲。只有它能主动提交故障并放弃原现场。等待 32 个节拍后允许从入口重新运行一次。第二次故障永久禁用该任务，直至系统重启。绝不能按此方式丢弃任意持有资源的任务栈。
- isolation-lab 令每次自检启动后的第 3 次执行持续至少 1,350 µs，不主动让出 CPU。恢复后核对栈上 32 个字及组帧进度。第一代第 6 次执行主动报告一次故障。正常镜像没有延长等待或故障注入。
- 关键调度失败、断言和栈检查失败均停止执行。看门狗依赖时钟和芯片可用，复位会丢失 RAM 运行状态。未实现任意硬件异常的局部恢复、任务地址空间隔离或最坏执行时间保证。

## 复核资料

- [esp-hal 切换接口](https://docs.rs/crate/esp-hal/1.3.0/source/src/interrupt/__rtos_implementation.rs)与 [Xtensa 调用约定参考](https://docs.rs/crate/esp-rtos/0.5.0/source/src/task/xtensa.rs)。esp-rtos 仅用作参考。
- [Espressif SRAM 权限定义](https://github.com/espressif/esp-idf/blob/v5.4.2/components/soc/esp32s3/include/soc/memprot_defs.h)与[分界线定义](https://github.com/espressif/esp-idf/blob/v5.4.2/components/hal/esp32s3/include/hal/memprot_ll.h)。
- [实机证据及验证边界](../../verification/README.md)。
