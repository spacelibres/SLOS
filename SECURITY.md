# Security boundary · 安全边界

The optional [0.0.78 Wi-Fi build](boards/esp-wifi/README.md) runs privileged vendor libraries and calibration, transmits over the air and requires flash. The test uses a single peer and temporary credentials supplied over trusted USB. Keep backups private. Check board identity, antenna and both full backups before writing. Restore and compare the whole flash after testing. The S3 linker reported a writable executable load segment. Do not use this build for untrusted workloads or sensitive ADC data. The following RAM restrictions describe the ordinary images.

In 0.0.79 the optional station launcher executes a user-selected local SpaceXway binary. Use trusted executables and USB endpoints. This local lab service deliberately exposes the latest D0 block to processes on the same host during a session. It has no public ingress, persistent identity or application-layer authentication. A session number is a correlation field only.

The [0.0.80 direct receiver](boards/esp-wifi/DIRECT.md) trusts the local user, USB, board and radio stack. Provision only over a trusted private input pipe. Credentials, the lease, and a fresh symmetric key pass over USB in cleartext. No secure erasure of process or vendor memory is claimed. Protect the host profile salt and backups. The derived identifier is a stable pseudonym for one host profile, not a credential. The short display prefix can collide. Use the authenticated LAN protocol only on a trusted private subnet. Even without a session key, traffic can consume CPU or interrupt service.

Do not proxy loopback port 8080. Local processes can see the latest ADC data and the display prefix. The viewer projects counters only on port 8081. Set SPACEXWAY_PUBLIC and block /api/slos on any Internet-facing installation. A lost session cannot resume after a reboot.

SLOS 0.0.80 is a lab prototype. Run only trusted firmware on an isolated development board. Anyone with console access can read the raw D0 input. Leave sensitive circuits disconnected.

## XIAO ESP32-C6

[独立板级约定](boards/xiao-c6/PORT.md)使用五字节命令，无换行。默认只允许身份、汇总与下一帧 D0 查询。dump-lab 额外允许读启动时的五行数字摘要。任何 USB 命令都不能改变硬件参数、启动新的采样窗口或喂狗。LP 逐笔计算结果由 HP 复核，无法认证设备或抵御掌握固件控制权的攻击者。HP、LP 和两者共享的 RAM 均处于信任边界内。未移植 S3 的硬件栈保护和受限任务切换。失败后拒绝继续交付，已开始的响应可能完成。看门狗复位后按启动环境决定运行内容。开发板需专用并允许 RAM 试验及复位。

## XIAO ESP32-S3 威胁模型

默认将 USB 输入视为不可信数据。可信基础包括板级启动、两个执行域、依赖及编译工具、硬件和 ROM。用户能访问本机串口即可读出采样。没有身份认证、保密传输、安全启动策略或物理防拆。ROM 下载模式和 USB JTAG 处于应用协议之外。

- **允许** 版本查询、只读进度和调度统计、单条样本与固定帧读取。严格匹配大写 ASCII 与 LF。遇到非法字节或超过 16 字节的行，整行丢弃至 LF。未知请求没有副作用。
- **拒绝** 写内存、改寄存器、启动射频、切换核心、修改周期、上传程序等请求。通道只传定长值。拒绝错误来源、非递增序号和未来时间戳。诊断样本时限 50 ms，帧首样本时限 300 ms。仅允许板级 ADC 格式。CRC 只检查传输错误，无法验证来源。
- **故障** RT 停止后不伪造数据。GP 仍可返回 HELLO，故 HELLO 只能验证 GP。锁定离线后仅允许 HELLO 和 FAULT，后者只读出本次启动的首个致命故障类别，不泄露地址或寄存器。已经开始的响应可能完成。TIMG0 不再喂狗，目标约 1 s 后复位系统。RAM 固件失效后由启动环境决定后续行为。原 Flash 固件不在 SLOS 的信任评估范围内。实验镜像只能在编译期选择，禁止用于日常运行。
- **栈监测** 固定启用 esp-hal 的两个 CPU 栈保护监测，监测字距栈底 128 字节。越过监测字的写入可能不触发。CPU 1 切换时检查栈指针范围和对齐、哨兵及现场存储区。未主动破坏任务栈。
- **硬件权限** 启动时在两个 CPU 注册完中断处理程序后设置共享 SRAM 代码写保护和数据执行限制。GP 在喂狗前回读权限与违规记录。组帧和自检分别有专用栈区，切换时硬件撤销对非活动栈区的读写。配置未锁定，两个 CPU 共享同一掩码，公共数据、保存的上下文和 DMA 未隔离。
- **DMA** GP 独占 GDMA 0 输出暂存。仅 capture-lab 的 CPU 1 采集服务持有 GDMA 1 输入令牌，在关闭两个任务栈区时读取已完成的缓冲。设备端只能使用板级代码选定的缓冲区和固定长度。提交前检查对齐、加法溢出和静态公共 RAM 边界。输入按描述符所有权交接。输出在硬件停止且交接完成前禁止复用。比对原始帧和两个副本，失败则进入离线并停喂。公开接口不接受物理地址或传输配置。权限检查由软件执行，不阻止恶意驱动重编程总线主设备。
- **互斥与回收** 实时域支持 8 把不可递归的锁。检测到循环等待时拒绝本次请求，超时撤销等待，两者均不隐式释放已持有的锁。驱动启动或停止失败时仍保留资源，代际号仅在同一张表中有效。持锁退出、递归获取和非持有者释放导致调度失败。自检仅能在无资源时主动退出。内存池不跨执行域共享，丢失租约将损失容量。
- **局部恢复** 仅允许没有外设、锁和共享借用的固定自检任务主动报告错误。隔离后仅可重启一次。栈检查失败、关键调度错误或 panic 不尝试在原栈展开，依赖停止喂狗和硬件复位。若异常损坏执行环境，不能保证记录或输出故障。参阅[乐鑫内存保护](https://docs.espressif.com/projects/esp-idf/en/stable/esp32s3/security/security.html#memory-protection)和[看门狗说明](https://docs.espressif.com/projects/esp-idf/en/stable/esp32s3/api-reference/system/wdts.html)。
- **局限** 两域同权限、共享地址空间。Rust 所有权和类型限制约束正常代码的调用路径，无法防御恶意固件、越权 DMA、硬件调试器、损坏的 HAL 或直接访问寄存器的特权代码。禁止加载不受信任的应用。时延实测不能替代最坏情况分析。

## 有线回放实验

只有 iq-lab 编译启用 IQTEST。该命令只允许一个固定长度的 IQS1 帧，不接受地址、寄存器、调谐、发射或可执行内容。500 ms 内未收到完整帧和响应、格式或校验失败、监督离线都会关闭本次回放。重新载入 RAM 镜像才可开启新会话。不得将其用于公开端口。外部采集记录可能暴露周边活动，禁止上传原始 IQ、时刻及设备标识。

## External IQ instrument

[slos-iq](probe/IQ.md) is a separate opt-in host program. Only replay-test addresses the dedicated SLOS lab image. Instrument configuration and capture commands belong to a separate receiver. They are unavailable on SLOS. No firmware, PHY library, flashing operation or raw recording is bundled. The receiver's self-reported counters cannot independently establish absence of emissions, including calibration. Use trusted equipment and authorized signals only. Treat local recordings, absolute timestamps and spectra as private. The CRC detects transport errors and is not source authentication.

## Modem bootstrap

The `phy-lab` build and its `dump-lab` extension power and reset the modem wrapper on a dedicated board. Its initial state must indicate isolation and power-down. A reset destroys internal modem state. Only the trusted CPU 0 startup path can run the trial. The console reports cached results and accepts no addresses, calibration data, tuning or replay in this build. Failed restoration stops watchdog feeding. Serial reports are unauthenticated. The counter is independent of the RF path and cannot establish RF readiness.

The S3 dump interface is empirical. Its register behavior and SRAM mapping may differ across chips or revisions. The lab uses a dedicated linker layout, with CPU 0 controlling the engine before regular CPU 1 jobs and DMA start. Only ring-lab and its delivery-lab and rate-lab variants start a trusted consumer early on CPU 1. Snapshot size, source, rates and destinations are fixed at build time. Neither raw memory nor a trigger is exposed to the console. A 16-word guard detects local overruns. It cannot contain arbitrary hardware writes. Failed restoration or guard checks stop the board through the existing fault path. A clean halt or watchdog reset cannot guarantee erasure on every failure.

## Change review

The portable crates use no external production dependencies and forbid unsafe Rust. The host forbids unsafe code. Board code denies it outside the [Xtensa port](boards/xiao-s3/PORT.md). Review each unsafe operation there against the pinned HAL, chip registers and final linker map. No C sources are required in the SLOS tree. Toolchain, HAL, ROM and third-party internals are outside this assertion. Dependency checks cover Cargo's declared normal and build graph. They complement source review and do not sandbox build tools.

Review each new command, endpoint, interrupt and DMA buffer for ownership, bounds, failure mode and denial of service. Add rejection and recovery tests. Any bidirectional control requires a separate policy and an explicit authorization design. Keep device identities, raw flash backups and credentials out of this repository. Report vulnerabilities privately to the maintainers. Do not attach secrets to public issues.

## S3 RX experiment

Only `rx-lab`, `ring-lab`, `delivery-lab` and `rate-lab` issue fixed receive-side PBUS commands. Their empirical register assumptions are specific to the tested S3. Never run it alongside a modem stack. Keep the board isolated. Firmware checks selected TX controls and never requests transmission. These checks cannot establish RF silence or analog restoration. If interrupted, retained analog control bits may block a later trial. Disconnect power and recheck the intended board before retrying. No console override is available.

Cached counters, extrema and moments can reveal information about local activity. Use only in a controlled environment. The cached statistics API exposes neither raw windows nor a reconfiguration path. The dedicated live delivery exception is described below.

In 0.0.12 the RX startup path also probes four bounded offset controls. Only the predetermined sweep and two corrections inside the tested range are permitted. A second modem power/reset trial checks digital baseline recovery. No received message controls the sweep, resets the modem or persists calibration values. Offset observations are unauthenticated and cannot qualify a station as RF ready.

The 0.0.13 experiment permits two fixed receive gain words in addition to the bounded offset sweep. It does not accept serial arguments or direct MMIO requests. Both snapshot sizes retain 16 guard words. A guard detects some overruns after the transfer and cannot contain a faulty device. The offline LO estimator trusts user-provided reference frequencies. Consistency does not authenticate recordings or identify a transmitter.

The ring-lab image reserves two fixed 64 KiB banks during trusted startup. Only CPU 0 selects a hardware bank. CPU 1 consumes only a detached bank. The controls clear each bank before reporting. The bounded reuse trials overwrite consumed words with the sentinel and CPU 0 checks and clears both banks after draining. A failed scan may leave partially changed data and must prevent reuse. The 4,096-word profiling copy uses the idle snapshot window and is cleared and checked separately. A busy bank cannot be reserved again. The intentional delay is fixed in firmware. Neither timing nor the number of segments can be set by USB. No console request can start a trial, choose an address or read bank contents. CPU synchronization does not prove device quiescence. The readback and 3 µs settling interval are experimental. A fatal reset can interrupt clearing, so do not assume erasure on faults or use sensitive inputs.

During ring-lab, delivery-lab or rate-lab startup only, the CPU 0 supervisor may service the existing one-second watchdog at up to seven progress checkpoints in a 4,096-segment trial or 31 in the 16,384-segment rate-lab trial. A checkpoint requires a validated multiple of 512 segments with corresponding handoffs and no recorded failure. The supervisor checks its authority and the system fault latch before feeding. The steady-state task watchdog policy is unchanged. USB can neither enable these checkpoints nor set the injected delay.

The experiment's first-failure record is local to one run. An expected busy-reader refusal must stop acquisition and pass cleanup before a fresh recovery run is allowed. It never clears a fatal system latch. Incomplete runs, a corrupted report or a mismatch in the delayed segment cannot qualify as a successful experiment. Aggregate timing and index checks do not authenticate physical data.

## Live digital samples on USB

Only the dedicated delivery-lab RAM image can send raw IQ windows. The rate-lab variant sends filtered samples with the same subscription restrictions. Anyone with access to that USB port during startup can subscribe. Use an isolated, trusted host and authorized inputs. The HELLO exchange checks compatibility only. Credits limit traffic and CRC detects errors. Neither authenticates a peer. Do not forward this port or collect USB traces containing samples.

The trial starts independently of USB. A single early IQOPEN enables a fixed selection. IQMORE can replenish a bounded allowance. Invalid commands during the trial stop further sample transmission for that boot. An already submitted packet may still arrive. There is no remote address, tuning, restart or arbitrary read operation. After the trial, the ordinary console rejects both commands. The default image and ring-lab do not compile the delivery session.

The probe only logs counters. Raw values may remain in CPU registers, stacks, USB buffers or host memory. Clearing the staging slots and queue on normal completion does not guarantee erasure, especially on faults. Missing or invalid end records invalidate the entire trial.

## Dual-core filter and local tools

In rate-lab the detached bank has two trusted owners of disjoint subranges. CPU 0 checks the boundaries, releases the partition, computes the middle and publishes partial sums. CPU 1 reads the other ranges and accepts the sums only for that sequence. The partition constrains software access within a shared address space. A compromised peer could violate the agreement. If either side fails, reject the trial and any provisional observations. Filter history and derived IQ can be sensitive too.

The local slos-mcp binary is a read-only stdio service. Inputs are bounded numeric simulation parameters or empty objects. No network listener, arbitrary file paths, serial commands or subprocess execution are supported. Rebuild from a trusted checkout. A successful log check concerns the aggregates compiled into that binary. It does not authenticate the board or attest to the current state of attached hardware. The companion Skill confers no device privileges.

The standalone vectors example uses deterministic synthetic inputs and no RF or ADC capture. It emits the fixed transcript over local USB. USB does not control its inputs or timing. During the test its watchdog is serviced after each complete tone. After the final record CPU 0 checks CPU 1 liveness before servicing the watchdog. This is a measurement harness with its own startup path. Never use its timing as the end-to-end hardware acquisition budget.


### 0.0.21 laboratory boundaries

The C6 path image controls the XIAO antenna switch and briefly opens the receive-side peripheral bus gate during startup. It requires a dedicated board with GPIO3 and GPIO14 free. No runtime route selection is exposed. An expired S3 subscription fragment closes the session. While failed, at most 32 bytes per segment are discarded until the lab ends. This is framing and flow control, without host authentication.

### 0.0.22

Only the C6 clock image reads the three fixed BBPLL bytes via internal I2C. No analog write commands or bus addresses are accepted from USB. The read selector and gate state are restored before ADC operation. Clock controls do not establish RF readiness. Partial commands expire after 50 ms of board time with an explicit EXPIRED reply. A stalled reader can block its own session but cannot request unbounded queued responses.

### 0.0.23

The C6 sense image tests inferred digital estimator controls before starting the ADC or LP core. A timeout is a negative observation. No library PHY, calibration, gain, tuning or TX is used. The USB image permits one fixed synthetic burst per boot. A connected host can block the console indefinitely by withholding reads. HP acquisition and LP auditing continue, but history can expire. Neither check demonstrates over-the-air reception.

### 0.0.24

The dedicated gate image resets the C6 digital front end during exclusive startup. It cannot preserve a prior radio session. The reset is intentional and limited to this image. No host-selected fields, PHY callbacks, TX or tuning are allowed. Nonzero but unchanging words are a negative result.

S3 stages a single bounded reply, including a validated frame when requested. A stalled host can prevent later console requests and retain that one lease. The endpoint drains before reuse. Keep normal clients at one outstanding request. Driver queues on the host can time out when a writer withholds reads. Do not infer arbitrary backlog tolerance from a finite burst test.

### 0.0.25

The C6 `bus-lab` image owns the modem exclusively during startup. It uses experimental RX fields, fixed commands and local timeouts. The host has no command to choose registers or values. A failed assertion invalidates the run. A watchdog reset may leave modem clocks active. If the ownership check fails, disconnect power and establish a clean baseline before retrying. No claim of RF silence can be established without an independent monitor. Only window aggregates leave the board.

### 0.0.26

The experimental C6 cycle mode drives GPIO3 and GPIO14 on the XIAO board only. Keep these pins dedicated. The external port may be unconnected. The image does not initiate transmission or accept host-selected registers. Its watch timer advances only after a completed window during the sweep. A failure invalidates the whole trial. The S3 ticket is an ordering check within one connection. It does not provide authentication or authorize any additional device access.

### 0.0.27

Only the exclusive C6 handoff experiment alternates SRAM ownership. The two permitted active field values are 2 and 4. All other banks stay outside the consumer. The CPU never borrows an active bank. A malformed word, guard change, bad index or missed time budget invalidates the run. Partial scrubbing on reset or power loss is possible. The completed experiment clears the reserved region with readback. The bounded callback must stay local and nonblocking. Aggregate replay cannot authenticate a device or certify RF origin.

### 0.0.28

The startup relay uses a single HP producer and a single LP consumer in reserved LP RAM. A release store publishes each validated batch, an acquire load precedes consumption and slot reuse requires the corresponding acknowledgement. The payload contains signed sums and no pointers. The LP worker rejects malformed lengths and out-of-range sums. Overflow drops the newest whole batch without overwriting queued data. The rolling digest is for error detection only. Physical isolation, authentication, guaranteed erasure on reset and independent RF attribution remain outside this result.

### 0.0.29

The dedicated C6 handoff image exposes one fixed filtered suffix per profile on local USB. Anyone with port access can request this limited output after two public report reads during the first 20 seconds following the experiment. Use a trusted board and host. Activation consumes the one-shot capability. Expiry discards unstaged rows. An already staged row can still finish transmitting. The normal image rejects the request. Zeroing logical buffers cannot guarantee physical erasure of compiler temporaries, USB buffers, host memory or RAM after an abrupt reset.

The Rust probe checks the final eight pairs per profile against an LP-provided prefix and the terminal digest. It prints aggregate status only. Do not publish the private rows. A consistent digest does not authenticate the sender. MCP has no port access and cannot reconstruct the private receipts.

### 0.0.30

The C6 handoff image now permits **64 private batches per boot**. Each of 14 profiles contributes its last four acknowledged batches. Two additional windows cover two batches before and two after the intentional gaps. Use only a dedicated board and trusted local USB host. The existing one-shot, two-read and 20-second bounds still apply. The public reports include sequence ranges and intermediate error-detection states, which can leak information about low-entropy inputs. Keep sensitive signals disconnected. No raw words or private batch rows belong in version control. Normal firmware rejects the window request.

The estimator experiment applies one fixed RX latch pulse on profiles that already own the forced RX bus. It does not select a channel, run PHY initialization or start a transmitter. Register semantics are experimental. Do not run alongside another radio client.

### 0.0.31

Use domain-lab only on an isolated XIAO C6 with both antenna control pins free and no sensitive inputs. The external port is selected during two phases. Do not drive it with an unknown source. The added bit gates an FE clock. No vendor PHY routine, transmit command, RF calibration sequence or frequency selection is included. No RF emissions measurement was made.

Reports expose aggregates, including signed sums and energies. Keep USB trusted. Raw banks are cleared on the normal return path. A reset or panic is outside the restoration guarantee. The rolling search runs only after hardware releases the bank. A publicly consistent report cannot authenticate the device, establish sample identity or authorize a radio operation.

### 0.0.32

Only the dedicated mac-lab image accepts SLOSM on trusted USB. Use synthetic payloads and one outstanding request. A framing error ends the request, callers must stop writing and resynchronize before trying again. The station filters data frames and detects CRC errors. CRC provides no authentication. The single previous sequence check only suppresses an immediate retry. No protected data, association, key handling, RF configuration or over-the-air transmission is provided.

### 0.0.33

wifi-lab 仅用于独占的 XIAO C6。接收描述符是实验布局，保护字只能事后检测保留区内的越界写入，不提供 DMA 硬件隔离。USB 不提供任意地址、寄存器、帧内容或射频控制。接收区仅在 MAC 复位且停收后检查，再清零。若复位、保护区或恢复检查失败则禁止进入正常业务，断电后重新确认设备。只使用受控信号环境。

### 0.0.34

phy-lab 专用于 XIAO C6，要求 GPIO3、GPIO14 由板载天线开关独占。启动会复位 FE、MAC 并改变接收总线控制，不与其他无线用户共享。只读冻结记录，不输出帧或站点信息。读取到的 TX 总线门控为零不能替代频谱测量。异常停止后不要假定已恢复模拟状态，重新上电并确认板卡。

### 0.0.35

synth-lab 在启动时主动设置一个接收频点，限获授权的独占 XIAO C6 实验。只允许 0x63 的 4、5 两个分频字节及固定的原值和目标值。进入前检查已知状态、TX 总线门控及 MAC 停收。USB 不能拼接命令、指定频点或重复触发。异常中断或断电时不可保证软件恢复，重新上电并核实板卡状态。门控读回不能证明不存在射频辐射。未启动发射、环回、增益校准或频率搜索。

### 0.0.36

仅限授权的独占 XIAO C6 RAM 实验。gain-lab 固定遍历接收索引，gain6-lab 还包含 synth-lab 的单频设置。操作在启动时自动执行，须在加载前获得授权。禁止外部选择索引、写增益表、射频校准和发射。USB 可读取本次实验的前端字段，仅连接可信主机。主机丢弃完整映射。信标只报告计数和信道匹配位，无需网络凭据。实验中断后重载普通镜像并复核。

### 0.0.37

table6-lab 在加载时启动固定接收和增益实验。仅限明确授权的 XIAO C6。禁止触发表项写入、改变频段、发送无线帧或运行射频校准。暂存值、字段掩码及索引范围在编译期固定。普通固件拒绝实验读取命令。

comparisons/c6-vendor 为单独构建的第三方二进制依赖对照。厂商初始化可能产生校准信号。本轮仅构建，禁止加载该 ELF。USB 请求是本地操作接口，不提供身份验证。不得将其当成实机运行授权。

### 0.0.38

本轮单独授权了在同一块 C6 上调用官方库、执行其启动校准、临时写入和恢复 Flash。官方初始化可能产生校准信号。下次实验需重新确认范围。仅用固定单频被动扫描，不提供接入网络、主动探测或发送数据的操作。USB 等待与握手用于同步，不提供认证。

备份仅保存在仓库外。写入前核对设备、Flash 容量、安全启动和加密状态，至少两份完整镜像逐字节一致后才进入临时对照。退出时恢复原有扇区，重新读回并比对整片 Flash，最后恢复普通 RAM 固件。恢复非易失存储不会清除所有易失寄存器与接收表状态。涉及冷启动的实验须单独断电复核。

### 0.0.39

cold6-lab、clock6-lab 和 agc6-lab 在 USB 握手前即启动实验。必须在加载前确认板卡身份及单频只收、时钟和增益权限。只允许专用板、固定配置和 RAM 加载。未授权发射、校准、Flash 操作、增益表写入或厂商 PHY。时钟读回为零无法证明物理断电。失败记录与完整实验分开保存。

### 0.0.40

meter6-lab 与 span6-lab 在 USB 枚举完成前就可能开始测试。加载前确认专用板身份及单频只收、增益、时钟和计数权限。计数周期固定，禁止主机输入地址或寄存器数据。接收策略和统计仅读取。增益响应不能用作表项备份。任何中断或不完整报告作废，重新确认设备后恢复普通 RAM 镜像。

### 0.0.41

The DSSS lab accepts no USB sample input. Only the built-in synthetic results and elapsed time are exposed. It cannot enable the radio lab. A valid CRC or advertised channel does not authenticate a sender. The meter exposes six-bit activity masks without addresses, decoded payloads or station identity. Sampled silence cannot establish physical inactivity. The gain table remains outside the write boundary.

### 0.0.42

Only the dedicated tap6 image can combine the receiver setup and digital survey. The writer and MAC descriptors use the same reserved SRAM at different times. The HP checks ownership, canaries and erasure before publishing descriptors. No samples or network identifiers are exported. Clock hypotheses in the separate drift lab are synthetic. Neither lab establishes the identity of an RF source.

### 0.0.43

The dedicated split6 RAM image uses the untuned test selector only while the TX power bus is off and the MAC queue is absent. It clears the selector and checks restoration before tuning. READY alone does not authorize shared SRAM use. The capture phase must finish before descriptors are initialized. Only summary statistics leave the board. Ranked acquisition may miss a burst outside the three selected timing candidates.

### 0.0.44

The untuned selector and baseband sweeps run separately before the RX queue is published. Fixed USB commands expose frozen statistics only. The 64-word reference stays on the board. Readback and a matching offset cannot establish an antenna path. The compact search checks the last chip only after header validation and retains all frame checks. The normal RAM image was restored. No Flash, vendor PHY, RF calibration, gain table writes or transmissions were authorized for this run.

### 0.0.45

Only one of the two previously verified SRAM destinations is lent to the writer at a time. The HP checks ownership, untouched guard regions and erasure before publishing RX descriptors. A change in end fields is a polled observation. Classify wireless reception separately from the USB and synthetic fixtures. The cache stores only integer sample offsets, with independent bounds, status, length and FCS checks. Hardware permission expires with this version.

### 0.0.46

Both split6 and quiet6 start automatically on RAM load. Obtain version-specific permission before channel 6, gain, clock or MAC work, including the separate untuned front-end and SRAM tests in split6. A deferred sweep still forces indices after reception. Keep unknown test controls separate. Never infer writable gain entries from snapshots or copy the vendor TX power settings. Restore ordinary SLOS. The MCP tool only replays aggregate logs.

### 0.0.47

The direct6 and preset6 RAM images start on boot. Confirm RX-only channel 6, clocks, gain handover and MAC observation permission for each release. No latch pulse, index sweep, gain memory write, TX, calibration or vendor PHY. Omission of the initial pair still leaves the manual gate sequence and the final clear. Only register observations occur while DMA owns memory. Verify the ordinary image after testing.

### 0.0.48

The [station comparison](comparisons/c6-station/README.md) transmits and may calibrate. Its temporary flash install requires specific consent, two matching off-repository backups and a complete verified restore even after failure. Check board identity and the image before sending credentials. The USB handshake is plaintext and cannot authenticate a device. Disable capture, use a private stdin pipe, never include credentials in command lines or logs, and reset the device afterwards. Only the anonymous receipt belongs in version control. Neither the MCP nor ordinary SLOS can initiate the comparison.

The auto6 and swap6 SLOS RAM builds require separate channel 6 RX, clock, gain and MAC observation approval. They do not authorize association or transmission.

### 0.0.49

Use the beacon6 RAM build only after channel 6 RX, clock, gain and MAC approval. Verify the board and image before supplying the target network name through a private pipe. No password is required. A matching SSID does not authenticate the source. Do not retain raw frames. The [standalone passive comparator](comparisons/c6-beacon/README.md) requires separate authorization for vendor PHY initialization, possible calibration emissions and temporary flash replacement. Always restore and verify all bytes and ordinary SLOS.

### 0.0.50

The queue6 RAM image requires approval for channel 6 RX, clocks, gain, queue and receive filter tests. Publish a fixed local queue only with RX stopped. Restore the saved filter before reset and verify quiescence before examining retired memory. Use a trusted local USB connection and private network name input only. The isolated vendor run requires separate calibration and flash authorization with full backup and readback checks. Neither path exports raw wireless frames.

### 0.0.51

The ready6 and buf6 RAM labs require explicit receiver and buffer approval. Both sample global control and interrupt fields without writing them. Only buf6 in window 2 clears the observed RX buffer byte after checking the stopped, empty queue and the reset byte 12. Restore that byte with RX stopped and verify it again after reset. Do not enable automatic replies, association, transmission, radio calibration or binary wireless libraries. The private USB input contains only the network name. The aggregate logs do not certify silence or authenticate an AP.

### 0.0.52

The sync6 experiment pulses only the digital Wi-Fi baseband reset, with RF power off and no queue published. Require explicit authorization for live tests. Never write statistics controls or infer reception from them. A corrupt descriptor pointer prevents parsing that slot. The new offline MCP tool accepts only typed aggregate rows and cannot touch the board or certify a physical signal.

### 0.0.53

The stopped queue comparison never reads memory through a device-provided address. Inconsistent samples, damaged guards, mixed event causes and invalid returns suppress classification. A consistent snapshot alone cannot establish DMA quiescence. Keep the post-reset ownership check before accessing the reserved buffers.

### 0.0.54

The digital link accepts only the bounded plain data subset. The caller is responsible for BSS and address checks before delivery to an application. FCS does not authenticate a sender. The receiver lends a complete checked frame locally. Do not forward payloads to MCP or diagnostic logs. The C6 digital test uses fixed inputs, has no RF backend and takes no commands to transmit.

### 0.0.55

The new sync6 mode writes one fixed divider byte and reads two additional coarse control bytes only with RX stopped. No address or value comes from the host. Unstable controls invalidate the trial. Calibration, oscillator search and TX remain outside the experiment. A version-specific approval for an earlier image does not apply to this one.
