# Security boundary · 安全边界

SLOS 0.0.1 is a lab prototype. Run only trusted firmware on an isolated development board. Anyone with console access can read the raw D0 input. Leave sensitive circuits disconnected.

## 威胁模型

默认将 USB 输入视为不可信数据。可信基础包括板级启动、两个执行域、依赖及编译工具、硬件和 ROM。用户能访问本机串口即可读出采样。没有身份认证、保密传输、安全启动策略或物理防拆。ROM 下载模式和 USB JTAG 处于应用协议之外。

- **允许** 版本查询、只读进度查询和单条样本读取。严格匹配大写 ASCII 与 LF。遇到非法字节或超过 16 字节的行，整行丢弃至 LF。未知请求没有副作用。
- **拒绝** 写内存、改寄存器、启动射频、切换核心、修改周期、上传程序等请求。通道只传定长值。拒绝错误来源、非递增序号和未来时间戳。超过 50 ms 的数据不向主机提供。
- **故障** RT 停止后不伪造数据。GP 仍可返回 HELLO，故 HELLO 只能验证 GP。轮询发现停滞后 READ 与 HEALTH 均返回 ERR OFFLINE。恢复需要可信重启。
- **局限** 两域同权限、共享地址空间。Rust 所有权和类型限制约束正常代码的调用路径，无法防御恶意固件、越权 DMA、硬件调试器、损坏的 HAL 或直接访问寄存器的特权代码。禁止加载不受信任的应用。时延实测不能替代最坏情况分析。

## Change review

The portable crates use no external production dependencies and forbid unsafe Rust. The board and host also forbid unsafe code in their own sources. Toolchain, HAL, ROM and third-party internals are outside this assertion. Dependency checks cover Cargo's declared normal and build graph. They complement source review and do not sandbox build tools.

Review each new command, endpoint, interrupt and DMA buffer for ownership, bounds, failure mode and denial of service. Add rejection and recovery tests. Any bidirectional control requires a separate policy and an explicit authorization design. Keep device identities, raw flash backups and credentials out of this repository. Report vulnerabilities privately to the maintainers. Do not attach secrets to public issues.
