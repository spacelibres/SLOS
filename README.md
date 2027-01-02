# SLOS · SpaceLibre Operating System

[长期目标与发布约束 · Project charter](MISSION.md)

[中文](#中文) · [English](#english) · [日本語](#日本語) · [Security](SECURITY.md) · [Architecture](ARCHITECTURE.md) · [Hardware test](verification/README.md)

## 中文

**[0.0.80 C6 直连](boards/esp-wifi/DIRECT.md)** · SpaceXway 0.0.18 直接从家庭局域网接收 C6 的 D0 数据。USB 用于每次启动配对。可在本机地球页面查看心跳、断线和补传进度。无线构建使用乐鑫库。[故障实测与限制](verification/v80/README.md)

**[0.0.79 接收站接入](boards/esp-wifi/STATION.md)** · 通过 SpaceXway 0.0.17 接收真实 D0 采样。C6 在信道 6 重新关联 S3，续传后 32,768 个样本全部交付。[实机记录](verification/v79/README.md)包含 TCP 注册、UDP 重试与本机 HTTP 进度。

**[0.0.78 Wi-Fi 收发驱动](boards/esp-wifi/README.md)** · [双板实测](verification/v78/README.md)通过。C6 接入 S3 的 WPA2 热点并取得租约，1,024 个真实 D0 采样分 32 块发送，回包逐块一致。无线构建在板级使用乐鑫二进制库。普通 RAM 镜像仍关闭无线。下文的双核设计说明针对普通镜像。

SLOS 面向 SpaceLibre 全系列硬件，SpaceXway 是首个射频应用验收平台。0.0.80 是独立的 Rust 双核原型。设计借鉴[北邮 RROS](https://github.com/BUPT-OS/RROS) 分离实时任务和通用任务的思想。第一块实测板是 Seeed XIAO ESP32-S3。CPU 0 运行协作式通用服务与进度监督，CPU 1 以 1 kHz 系统定时器中断采集 D0，由固定优先级调度器在独立栈上运行组帧和自检任务。两核共用 RAM 镜像，各有独立栈。诊断与数据分别走单向通道。硬件看门狗在持续失去进度时复位芯片。

SRAM 硬件权限保护代码区，自检任务可在主动报告故障后限次重启。切换任务时只开放当前实时任务的栈区。致命故障会锁定首个原因并停止喂狗。两个 CPU 仍共享权限配置和公共数据区，尚无不可信应用沙箱、任意异常的局部恢复、Linux 兼容层或最坏时延保证。D0 是原始 ADC 值。正常 RAM 镜像保持 rf=0。

组帧与自检通过有界消息队列传递进度。调度器支持 8 把互斥锁、传递优先级继承、循环等待检测和限时获取。CPU 0 使用静态内存池和 GDMA 搬运待发送的 ADC 帧，逐字节比对成功后才允许输出。

**[0.0.77 C6 前端 ADC 切换](verification/v77/README.md)** · 分频固定，交换控制组与切换组的顺序。控制字恢复成功，两个候选分量仍为 −63，无无线帧交付。

**[0.0.76 C6 分频与增益对照](verification/v76/README.md)** · 两档 ADC 设置、自动与手动接收共四个开窗，候选分量均固定为 −63。尚未确认射频 IQ 或无线帧。

**[0.0.75 C6 同窗采样](verification/v75/README.md)** · MAC 队列挂接期间四次写满独立采样区。开收时两个候选分量固定为 −63，只有位 28 至 30 随 64 字的周期变化。未确认射频 IQ，队列归还 0 帧。

**[0.0.74 C6 接收噪声观测](verification/v74/README.md)** · 两个控制位已开启，低 12 位在四个窗口均为 2560。未确认 ADC 送样，无无线帧交付。

**[0.0.73 C6 分频控制](verification/v73/README.md)** · 确认切换控制位后、写入目标分频前即可出现状态 04。已恢复两组设置，未收到无线帧。

**[0.0.72 C6 增益控制对照](verification/v72/README.md)** · 接收选择保持一致，增益禁止位切换成功。四窗状态码均为 127，仍未收到可校验的无线帧。

**[0.0.71 C6 接收开关](verification/v71/README.md)** · 在原板逐步加入辅助选择和射频参数，核实了开关、保持与撤回。MAC 尚未归还无线帧。

**[0.0.70 C6 射频选择](verification/v70/README.md)** · 已实测接收选择的写入、保持与撤回，两个字段共同匹配主表索引 10。MAC 尚未交付有效帧。

**[0.0.69 C6 接收端口实测](verification/v69/README.md)** · 电脑两次观测到信道 6 目标。C6 基带选择读回正确，射频和辅助端口均读零，MAC 归还 0 帧。[增益表模型](verification/v68/README.md)尚未验证实际放大效果。

**[0.0.67 C6 接收 IQ 对照](verification/v67/README.md)** · 四个窗口共 1,000 次读回符合预期，控制位和单步系数均已恢复。电脑四次看到测试热点，C6 队列归还 0 帧。

**[0.0.66 C6 运行中输入对照](verification/v66/README.md)** · 自主驱动归还 0 帧，独立乐鑫库对照在 15 次目标信标回调内记录了同一组控制字。已区分接收校正系数和共用寄存器中的发射字段。

**[0.0.65 C6 基带使能顺序](verification/v65/README.md)** · 在信道 6 交叉比较持续使能和开收前重新使能。两组各两次开收，MAC 归还 0 帧。已定位 8 处与对照初始化写入不同的数字配置，仍需在成功接收时核对。

**[0.0.64 C6 模拟接收路径](verification/v64/README.md)** · 纯 Rust 归还 0 帧，同板独立乐鑫库对照收到 15 次信标回调。[固件与 ROM 分析](verification/v64/firmware.md)区分关机值、滤波校准值和基带使能顺序。

**[0.0.63 C6 基带 ADC](verification/v63/README.md)** · 纯 Rust 单独验证了 ADC 分频和数字选择的切换与恢复。电脑四次确认信道 6 热点，C6 四个接收窗口均未归还无线帧。实际采样率和射频锁定仍待测量。

**[0.0.62 C6 接收增益索引](verification/v62/README.md)** · 纯 Rust 正反两序切换 48 和 50，1,000 次运行中检查及四次恢复通过。前端选择值始终为零，未归还无线帧。另一字段与第二组表范围有关，未写入。

**[0.0.61 C6 同板接收对照](verification/v61/README.md)** · S3 热点保持开启。C6 纯 Rust 未收回帧，随后独立乐鑫库收到 14 次目标信标回调。两条路径的频率控制、ADC 速率选择和增益配置存在差异。两板原片均已恢复并核验。

**[0.0.60 C6 数字时钟对照](verification/v60/README.md)** · 分两步对齐上次成功被动接收的两组时钟字段。12 次接收计时请求均有响应，四个接收窗口未归还帧。射频本振及物理层同步仍待验证。

**[0.0.59 C6 运行中接收统计](verification/v59/README.md)** · 两个接收窗口内共 10 组基带读数均为零，MAC 队列未推进。电脑两次确认 S3 热点。已定位与历史被动对照的时钟配置差异，实际原因仍待验证。

**[0.0.58 C6 接收选择与被动对照](verification/v58/README.md)** · 电脑两次看到 S3 测试热点。纯 Rust 保持接收选择值，队列归还 0 帧。同板独立乐鑫库对照收到 15 个目标信标，未提供原始 FCS。两板已恢复并核验。

**[0.0.57 C6 接收时钟供电对照](verification/v57/README.md)** · 两个 RX 窗口分别保持 CKGEN 控制总线关闭和开启。供电读回与恢复通过。未归还帧，电脑也未独立确认 S3 热点信号。

**[0.0.56 S3 热点与 C6 客户端](verification/v56/README.md)** · 独立乐鑫库对照完成 WPA2、DHCP 和 16 轮 UDP 往返。纯 Rust C6 在热点开关两轮都没有收到帧。新增单客户端 AP 数据帧处理，通过主机合成 DSSS 往返。

**[0.0.55 C6 接收分频](verification/v55/README.md)** · 计入保留的低三位，sync6 改为单字节设置。新增粗调控制复读。离线验证通过，频率和空口接收尚未实测。

**[0.0.54 流式 DSSS 数据收发](verification/v54/README.md)** · 纯 Rust 站点 MAC 与 1 Mbit/s 数字基带完成 8 组合成往返。尚未验证真实无线收发。

**[0.0.53 C6 接收队列](verification/v53/README.md)** · 修复末地址误拒，停收后复读并检查归还顺序。离线验证通过，纯 Rust 实机接收仍待验证。

**[0.0.52 C6 数字基带与接收交付](verification/v52/README.md)** · 离线验证。增加数字基带复位对照、十项接收统计复读和固定缓冲区的同槽帧校验。实机待验证。

**[0.0.51 C6 接收就绪与缓冲区](verification/v51/README.md)** · 纯 Rust 在相同过滤条件下对比 READY 顺序和接收缓冲区低字节。接收控制、队首及恢复均通过，仍无描述符归还，未取得有效 FCS。

**[0.0.50 C6 接收队列与接口 3](verification/v50/README.md)** · 四个窗口均完成提前挂接和恢复。独立乐鑫库对照的 29 帧目标信标都只标记接口 3。纯 Rust 被动过滤读数与对照一致，仍无描述符归还。

**[0.0.49 C6 目标信标](verification/v49/README.md)** · 同一份 Rust 解析器在独立乐鑫库对照中识别 29 帧目标信标。回调已去掉 FCS。纯 Rust MAC 未归还描述符。原 Flash 与普通 SLOS 已恢复。

**[0.0.48 C6 首次完成路由器联网对照](verification/v48/README.md)** · 独立乐鑫库对照收到信道 6 信号，完成 WPA2 关联和 DHCPv4，随后断开并恢复原 Flash 和普通 SLOS。纯 Rust 接收路径仍无有效无线帧。

**[0.0.47 自动增益交接与初值对照](verification/v47/README.md)** · 取消增益索引扫描并反转预写顺序。省去预写时前端读数保持为 0，预写时保持为 201472。尚未观察到队列归还和有效无线 FCS。

**[0.0.46 接收初始化与增益对照](verification/v46/README.md)** · 复现了最后一次强制索引对接收读数的影响。延后扫描后读数保持初始化值，六个窗口均未收到有效无线帧。合成批次耗时降低 6.2%。

**[0.0.45 写入路径与接收分层验证](verification/v45/README.md)** · 分开检查 SRAM 写入位置、分频后的内容、队列归还和 FCS。C6 合成损坏帧处理耗时下降 45.9%。空口接收仍未验证。

**[0.0.44 路由与解码实测](verification/v44/README.md)** · 基带选通时，16 个来源都能按起点对齐为同组的 64 字序列。合成截断帧的拒绝耗时降低 58%。真实无线帧仍为零。

**[0.0.43 前端对照与解码计时](verification/v43/README.md)** · 在调谐前复现了双路变化，并观察到基带配置位切换时 64 字周期消失、恢复。板上合成解码对照耗时从 275 ms 降至 61 ms，仍未收到真实无线帧。

**[0.0.42 数字采样与时钟偏差](verification/v42/README.md)** · C6 的 16 个来源在当前接收配置下都呈现短周期重复。输入来源尚未确认。独立合成波形 180 组解码成功，空口有效帧仍为零。

**[0.0.41 数字接收与冷启动](verification/v41/README.md)** · XIAO C6 在 RAM 中通过全部 22 项合成 DSSS 解码测试。两次断电后，79 个增益索引中有 39 个响应变化。空口仍未收到 FCS 有效的帧。

**[0.0.40 信道检测计时与增益](verification/v40/README.md)** · 纯 Rust 核验了 C6 的四种计数周期和 79 个增益索引。接收关闭时计时器仍在运行。没有接收描述符归还或 FCS 帧。

**[0.0.39 断电后接收实验](verification/v39/README.md)** · 纯 Rust 已能从两个时钟寄存器均为零的初态启动。六组对照中，最后一组的接收时钟和增益配置读回与上版官方记录相符。未观察到描述符归还，物理层同步和无线收发仍未验证。

**[0.0.38 同板对照](verification/v38/README.md)** · 官方驱动在信道 6 的两次被动扫描各返回 2 条 AP 记录。纯 Rust 在对照前后均未收到有效帧。完整 Flash 已恢复。发现部分接收状态在复位后保留。

**[0.0.37 实测](verification/v37/README.md)** · C6 增益暂存端口与四个接收控制字段通过读回和恢复检查。未提交增益表，未收到无线帧。[官方库对照](comparisons/c6-vendor/README.md)独立编译，未上板。

**[0.0.36 实测](verification/v36/README.md)** · C6 的 79 个接收索引返回 73 种前端读数。消除了切换顺序对起始读数的影响。电脑可见信道 6 网络，C6 收到的信标与数据帧均为零。

**[0.0.35 实测](verification/v35/README.md)** · XIAO C6 纯 Rust 单频只收试验。信道 6 的合成器分频字和接收基带参数在四个窗口均写入、读回并恢复。实际频率及锁定状态未知，未收到帧。

**[0.0.34 实测](verification/v34/README.md)** · XIAO C6 的板载天线控制、接收前端和 MAC 队列已在同一固件中运行。2,000 次定时状态读回通过。没有收到信标或数据帧，接收 PHY 仍未完整初始化。

**[0.0.33 实测](verification/v33/README.md)** · XIAO C6 已完成数字 MAC 时钟、复位与接收队列配置。两次启动共四个窗口，未收到无线帧。下一步是纯 Rust 接收 PHY。

**[0.0.32 实测](verification/v32/README.md)** · 优先对齐 802.11 数据帧。XIAO C6 通过 USB 接收并返回各 64 帧，独立校验每一字节。尚未实现 Wi-Fi 6 空口收发。

**[0.0.31 实测](verification/v31/README.md)** · XIAO C6 两次启动共测 384 个窗口。FE 估计器时钟关闭时 0/96 完成，启用时 288/288 完成。96 个变化窗口中双路和及能量同时吻合 0 个，仍为 rf=0。

**[0.0.30 实测](verification/v30/README.md)** · C6 每 128 字分组。全阻带扫描最大残留幅度由 8.47% 降至 4.05%。主机逐批验证固定窗口及缺口恢复。接收触发对照未观察到估计器完成。仍为 rf=0。

**[0.0.29 实测](verification/v29/README.md)** · C6 在每 1,024 字抽取之前应用对称 FIR。主机限时复核每组末尾 8 对滤波结果。采集进行时触发估计器，仍未观察到完成信号，射频来源未验证。

**[0.0.28 实测](verification/v28/README.md)** · XIAO ESP32-C6 启动实验已把分组和交给低功耗核，验证四槽队列、主动暂停和恢复。六组数字对照揭示阻带混叠。尚无天线来源证据。

**[0.0.27 实测](verification/v27/README.md)** · XIAO ESP32-C6 在两个内存区之间实时交接。每次启动检查 2,304 段，在板内按每 1,024 字求 I、Q 两路和。只送出汇总，尚无独立受控输入证明这些变化来自天线。

**[0.0.26 实测](verification/v26/README.md)** · C6 已能核对两个接收字段的实际回读，并比较板载天线与外接口设置下三档环形写入速率。S3 增加逐条编号与六次暂停恢复核验。仍缺少能识别输入来源的独立射频证据。

**[0.0.25 实测](verification/v25/README.md)** · C6 在两种窗口长度下复现两路小幅变化，已保留固定值和复位对照。S3 以有限在途请求完成 34,816 条控制台回复，并分离测试波形误差。两板均保持 `rf=0`。

**[0.0.24 实测](verification/v24/README.md)** · C6 确认接收时钟开启后窗口可从零变为固定非零，关时钟后保留，复位数字前端后清除。S3 改用可续传的控制台发送，验证 92 组合成向量。两块板均未通过天线射频归因。

**[0.0.23 实测](verification/v23/README.md)** · C6 在 USB 阻塞期间保留 HP 采样和 LP 回执。独立估计器 8 次超时，数字窗口全零。S3 八窗滤波已验证 87 组向量，仍缺少天线归因与独立时频证据。

**[0.0.22 实测](verification/v22/README.md)** · C6 切换时钟并读回基带 ADC 配置，确认写满窗口仍可能全零。S3 扩展为四个交错窗口，覆盖 82 组跨平台向量。两板仍保持 rf=0。

**[0.0.21 实测](verification/v21/README.md)** · C6 的 16 路对照仅来源 15 写满，内容全零。S3 新滤波器通过 73 组跨平台向量与实机时限测试。射频来源仍待独立验证。

**0.0.20 新增 [XIAO ESP32-C6](boards/xiao-c6/README.md)** · HP 核定时采集 D0，LP 核逐笔核验。常规与实验模式各交付 65,536 个 ADC 样本。[实机记录](verification/v20/README.md)中的五个数字采样窗口均为零，天线信号待验证。可用本地 `slos_c6_verify` 复核汇总。

**0.0.19 长测与多次恢复** · [实测](verification/v19/README.md)将单次 RUN 延长到 16,384 段，正常订阅覆盖约 9.04 秒、35,328 对滤波 IQ。压力组每轮独立暂停三次，逐段核对缺口与恢复。[定点向量](vectors/README.md)覆盖 64 个频点，[MCP](mcp/README.md) 新增 `slos_sweep`。数字索引、主机时间和射频验证分别记录。

**0.0.18 双核滤波与降采样** · [实机验证](verification/v18/README.md)中，两个核分担已归还采样块的计算，保留跨段滤波状态。每 4,096 个输入位置输出一对，正常订阅收齐 6,912 对。数字索引等间隔，尚未独立确认物理采样连续性。新增本地 [MCP 工具](mcp/README.md)与 [SLOS Skill](skills/slos/SKILL.md)，用于复算实测记录、测试合成信号和模拟背压。

**0.0.17 数字 IQ 交付** · [实机记录](verification/v17/README.md)显示，Rust 主机在一次订阅中收到 1,536 帧、12,288 对 IQ。暂停补充发送额度后，板上保留最早的 8 帧，主机可核对后续丢弃区间和恢复序号。只有[专用实验镜像](boards/xiao-s3/README.md)允许启动期订阅。窗口之间不连续，天线输入仍待验证。

**0.0.16 秒级采集与过载恢复** · [六次 RAM 启动](verification/v16/README.md)各完成单次 4,096 段、约 2.624 秒的片内数字 IQ 处理。每轮复用 4,094 次，最小归还余量 188 微秒。每段延迟 175 微秒时最小余量降至 12 微秒。另在第 33 段注入 245 微秒延迟，六次都拒绝覆盖，清理后重新完成 128 段。原始 IQ 未导出，天线接收及物理采样连续性仍未确认。

**0.0.15 多轮复用** · [六次 RAM 启动](verification/v15/README.md)各完成一次约 10.25 毫秒的 16 段试验，合计复用 84 次，逐段索引均相接。CPU 1 检查整块占用、检测 I 和 Q 是否变化并恢复哨兵，单段最长 434 微秒，最小归还余量 195 微秒。注入 1 毫秒延迟后全部拒绝覆盖。完整统计保留作对照。快速路径没有输出原始 IQ，长期无丢样和天线接收仍未验证。

**0.0.14 双核缓冲交接** · [六次 RAM 启动](verification/v14/README.md)中，CPU 0 切换采样块，CPU 1 同时处理上一块。12 轮共记录 246,307 对片内数字 IQ。完整处理每块需约 10.45 毫秒，下一次切换只相隔约 0.64 毫秒。12 次均拒绝复用忙块并停止采样。尚未实现持续无丢样运行，射频输入未确认。

**0.0.13 启动历史与增益对照** · [六次板测](verification/v13/README.md)中，接收开启后重写偏置中点，两种历史造成的均值差从约 48 至 51 码降至 0.48 码以内。单次硬件触发扩展到 4,096 对。两个接收控制字产生可重复的基带方差差异。新增[离线三频点检查](probe/IQ.md)。未验证实际射频增益、本振锁定或连续流，保持 `rf=0`。

**0.0.12 接收直流偏置** · [六次 RAM 启动](verification/v12/README.md)分别测量四个偏置控制量，用两步整数校正调整 I、Q。固定设置后另取独立窗口，两路均值的绝对值均小于 0.46 码。重新上电和复位后数字基线回到全零。结果仅限本板，天线信号和接收增益仍待验证，保持 `rf=0`。

**0.0.11 接收通路实验** · XIAO ESP32-S3 在五次 RAM 启动中首次通过纯 Rust 的双路变化对照。七个接收控制值清零时恢复常量，重新写入后再次变化。30 个活动窗口共 30,720 对，存在明显直流偏置。未确认天线输入、本振锁定或射频校准，保持 `rf=0`。见[实测记录](verification/v11/README.md)。

**0.0.10 数字快照** · XIAO ESP32-S3 的 Rust 实验镜像独立驱动数字采样引擎。五次启动、三种速率档共写入 25,600 个字，所有 I、Q 分量均为零。模拟接收链尚未打通，`rf=0`。见[分组实测与 ESP-SDR 依赖对照](verification/v10/README.md)。

**0.0.9 射频上电实验** · [五次 RAM 启动](verification/v9/README.md)验证了 S3 调制解调器电源、时钟、复位、隔离和故障恢复。板内慢时钟仅相对标称晶振测量。主机新增数字 IQ 校正试验。模拟校准、独立调谐和原生 IQ 仍未通过，所有镜像保持 `rf=0`。

**0.0.8 连续 IQ** · 外部固件实测 8 位 250 kS/s 连续 60 秒，16 位 125 kS/s 连续 30 秒。SLOS 内置无堆 [IQS1 解析](ipc/src/iq.rs)及[连续性检查](rt/src/iq.rs)。CPU 1 已通过有线实录回放和坏帧测试。SLOS 未调用厂商 PHY，尚不能独立启动片内射频。请区分[连续采集与回放实测](verification/v8/README.md)。

**射频 IQ 对照实验** · 0.0.7 新增独立的 [Rust 采集工具](probe/IQ.md)。外部只收固件在 XIAO ESP32-S3 上提供了 256 个真实快照，SpaceXway 可以读入这 6 份记录。采集时未运行 SLOS 内核。正常版只提供 ADC 数据，未实现原生射频驱动。详见[实验记录及局限](verification/v7/README.md)。

0.0.6 新增驱动注册与资源仲裁、单次及周期定时器和负载观测。两个独立的实验镜像分别验证定时唤醒和 D0 连续采样。连续模式按 50 kS/s 配置双缓冲输入，USB 仍以 1 kHz 提取最近完成块的末值。见[实测与局限](verification/README.md)。

新平台从三个独立的 `no_std` 库开始。业务代码只依赖所需的库，通过自己的板级工程提供时钟、采集、启动和输入输出。内核不依赖特定开发板。参阅[架构与移植约定](ARCHITECTURE.md)、[安全边界](SECURITY.md)和[上板步骤](boards/xiao-s3/README.md)。

## English

**[0.0.80 Direct C6 receiver](boards/esp-wifi/DIRECT.md)** · SpaceXway 0.0.18 reads D0 samples over the LAN without an S3 gateway. The optional radio build uses Espressif libraries and trusted USB pairing at boot. See the [fault trials](verification/v80/README.md).

**[0.0.79 Native SpaceXway receiver](boards/esp-wifi/STATION.md)** · A controlled disconnect after 64 blocks was followed by automatic re-association and registration. The local receiver accepted [1,024 distinct ADC blocks](verification/v79/README.md).

**[0.0.78 Wi-Fi RX/TX](boards/esp-wifi/README.md)** · The vendor-backed C6 station joined the S3 AP via WPA2, obtained a lease and verified [32 round trips carrying 1,024 ADC samples](verification/v78/README.md). The ordinary RAM build keeps Wi-Fi off.

SLOS is an experimental Rust dual-core executive for time-sensitive applications. On the XIAO ESP32-S3, a timer interrupt captures ADC samples. A fixed-priority packetizer can preempt a restartable self-test on a separate stack. SRAM code is write-protected. The port revokes access to the inactive task bank on each switch. Both CPUs share the policy and common RAM. Fatal faults latch the first reported cause. The scheduler supports transitive priority inheritance across eight mutexes, cycle detection and timed waits. A driver registry arbitrates resource masks. Separate labs exercise timer-driven wakeups and 50 kS/s double-buffered input. USB telemetry remains at 1 kHz. See the [measurements](verification/README.md) for load, stack and latency limits. The other CPU supervises both and validates each GDMA-staged frame before sending it over USB. The one-slot diagnostic mailbox and eight-block data FIFO report drops separately. The RAM image has no hardware sandbox, guaranteed real-time bounds or native RF support.

[Version 0.0.77](verification/v77/README.md) tested a front-end ADC pulse in both window orders with the divider unchanged. The register recovered. Both fields remained at −63 and the MAC returned no frames.

[Version 0.0.76](verification/v76/README.md) compared two ADC settings under automatic and manual receiver control. Both candidate fields remained at −63. No radio frame returned.

[Version 0.0.75](verification/v75/README.md) captured four complete C6 buffers while the MAC queue was armed. The candidate fields stayed at −63 during reception. Only bits 28–30 varied, repeating every 64 words. No frame returned.

[Version 0.0.74](verification/v74/README.md) measured the C6 noise field alongside the estimator. Both controls were already on and the noise field stayed at 2560. No frame returned.

[Version 0.0.73](verification/v73/README.md) observed status 04 before the divider changed. Both paths restored their settings. No frame returned.

[Version 0.0.72](verification/v72/README.md) verified a change in AGC inhibition with fixed C6 receiver selectors. No frame returned.

[Version 0.0.71](verification/v71/README.md) verified the auxiliary and parameter selections on the C6. Neither trial returned a frame.

[Version 0.0.70](verification/v70/README.md) verified selection and removal of an RF receive code with fixed baseband settings. Both fields matched row 10, with no frame delivery.

[Version 0.0.69](verification/v69/README.md) verified two baseband selections on the C6. The host observed a channel 6 target twice. RF and auxiliary selectors read zero and the C6 MAC returned no frames.

[Version 0.0.67](verification/v67/README.md) isolated and restored RX IQ controls and a one-step correction on C6. All 1,000 polls matched. The host saw the AP four times. C6 returned zero frames.

[Version 0.0.66](verification/v66/README.md) captured the same nine digital controls in pure Rust and inside 15 matching callbacks on the separate vendor receiver. SLOS returned no frames. The Rust field model isolates RX correction codes from TX fields.

[Version 0.0.65](verification/v65/README.md) crossed two baseband enable sequences on channel 6. All four pure Rust windows returned zero frames. Eight input words differ from selected initialization writes. Their values during successful reception remain unmeasured.

[Version 0.0.64](verification/v64/README.md) compared C6 analog controls across two receive windows and software resets. Rust returned no frames. The separate vendor reference reported 15 beacon callbacks. [Firmware analysis](verification/v64/firmware.md) separates shutdown values from receiver settings.

[Version 0.0.63](verification/v63/README.md) verified a reversible C6 baseband ADC divider and digital selection change in Rust. The host saw the test AP four times. No wireless frames returned across four windows. Sample rate and RF lock remain unverified.

[Version 0.0.62](verification/v62/README.md) tested receive indices 48 and 50 in both orders. All 1,000 live checks and four restores passed. The selector stayed at zero and no frames returned. The secondary table boundary was left untouched.

[Version 0.0.61](verification/v61/README.md) compared two runs on the same C6 with the S3 AP active. Pure Rust returned no frames. The independent vendor reference reported 14 target callbacks. Frequency control, ADC selection and gain fields differed. Both original flash images were restored and verified.

[Version 0.0.60](verification/v60/README.md) matched two clock projections from a successful passive reference in stages. All 12 active timer requests completed. Four RX windows returned no frames. Local oscillator lock and PHY synchronization remain unverified.

[Version 0.0.59](verification/v59/README.md) measured ten sets of counters while C6 RX was active. All were zero and the queue did not advance. Windows observed the S3 AP twice. The clock settings differ from a prior successful passive reference.

[Version 0.0.58](verification/v58/README.md) compares automatic and fixed C6 receive selectors. Windows observed the S3 AP twice. Pure Rust returned no frames. A separate vendor reference matched 15 beacons without raw FCS. Both boards were restored.

[Version 0.0.57](verification/v57/README.md) checks the C6 CKGEN I²C supply and restoration in two RX windows. No frames were returned. The host did not independently confirm the S3 signal.

[Version 0.0.56](verification/v56/README.md) verifies an isolated S3 AP and C6 station with the vendor radio stack. WPA2, DHCP and 16 UDP round trips passed. The Rust-only C6 received zero frames. The new Rust AP data path passed synthetic DSSS tests.

[Version 0.0.55](verification/v55/README.md) revises the C6 frequency model and checks coarse controls separately. Offline only.

[Version 0.0.54](verification/v54/README.md) connects the station MAC to a streaming DSSS modulator and decoder. Eight synthetic host exchanges passed. No air link has been established.

[Version 0.0.53](verification/v53/README.md) fixes split RX addresses and checks progress at shutdown. Offline tests only.

[Version 0.0.52](verification/v52/README.md) adds a digital BB reset trial, paired counter reads and single-slot FCS validation. Offline checks only.

[Version 0.0.51](verification/v51/README.md) tests C6 READY order and the RX buffer byte under identical passive filtering. RX controls and restoration passed. DMA returned no frame.

[Version 0.0.50](verification/v50/README.md) verified early queue publication and filter restoration. All 29 target beacon callbacks in the vendor reference reported interface 3 alone. Pure Rust still returned no frame.

[Version 0.0.49](verification/v49/README.md) matched 29 beacons with the shared Rust parser through a separate vendor callback without FCS. The pure Rust receiver returned no descriptor.

[Version 0.0.48](verification/v48/README.md) joined a WPA2 network and obtained an IPv4 lease using an isolated C6 vendor reference. The pure Rust path still returned no valid frame. Original flash and ordinary SLOS were restored.

[Version 0.0.47](verification/v47/README.md) reverses the receiver preset order across RAM loads with index sweeps disabled. The selector retained its initial value. No wireless frame passed FCS.

[Version 0.0.46](verification/v46/README.md) separates forced gain history from passive observations. No RX descriptor returned. The synthetic batch took 6.2% less time.

[Version 0.0.45](verification/v45/README.md) verifies two SRAM destinations and exact decimation of the repeating pattern. Reusing chip offsets reduced damaged-frame time by 45.9% on the C6 synthetic test. No RF frame returned.

[Version 0.0.44](verification/v44/README.md) compares all 16 selectors in both directions, checks exact cyclic shifts and times three synthetic burst searches. No over-the-air FCS was verified.

[Version 0.0.43](verification/v43/README.md) reproduces variable lanes before tuning and isolates a reversible 64-word pattern. Ranked search ran 4.49 times as fast on one synthetic C6 batch. RF reception remains unverified.

[Version 0.0.42](verification/v42/README.md) found short exact repeats on all 16 digital routes under the tested RX settings. All 180 independent synthetic bursts decoded. No over-the-air frame was received.

[Version 0.0.41](verification/v41/README.md) passes 22 synthetic DSSS cases on C6. Across two cold starts 39 of 79 gain responses changed. No over-the-air frame passed FCS.

[Version 0.0.40](verification/v40/README.md) measures four CCA timer periods and 79 selector responses on the C6. The timer also runs with the receiver off. No RX descriptor was returned.

[Version 0.0.39](verification/v39/README.md) starts six passive receiver profiles from zero modem clock registers. Matching selected vendor clock and gain fields did not produce a returned RX descriptor.

[Version 0.0.38](verification/v38/README.md) compares two vendor scans with SLOS on the same C6. Each scan returned two channel 6 AP records. SLOS returned no frames before or after the comparison. Flash was restored and verified.

[Version 0.0.37](verification/v37/README.md) checks staging ports and four receiver limit fields on the C6. No table commit or wireless frames. The separate [vendor comparison](comparisons/c6-vendor/README.md) was built only.

[Version 0.0.36](verification/v36/README.md) verifies C6 receiver index response and restores one reference after both sweep orders. No wireless frames were received.

[Version 0.0.35](verification/v35/README.md) sets and restores the C6 fractional divider and RX baseband ratio for a nominal channel 6 target. The actual frequency and lock are unknown. No frames were received.

[Version 0.0.34](verification/v34/README.md) exercises C6 receive controls with live MAC queues. All 2,000 scheduled register checks passed. No descriptor returned. RF reception remains unverified.

[Version 0.0.33](verification/v33/README.md) initializes the C6 digital MAC and loads two RX queues per boot. Four windows returned no frames. RF reception remains unverified.

[Version 0.0.32](verification/v32/README.md) adds pure Rust non-QoS 802.11 station data frame RX and TX. The C6 exchanged 64 frames each way over USB. Over-the-air Wi-Fi remains unavailable.

[Version 0.0.31](verification/v31/README.md) isolates an FE clock dependency on the XIAO C6. All 288 clocked trials completed. None of the 96 changing windows matched both sums and energy together. RF provenance remains open.

[Version 0.0.30](verification/v30/README.md) halves the C6 input group to 128 words. The host checks 64 batches per boot including both sides of two intentional gaps. RX latch tests did not show estimator completion. RF origin remains open.

[Version 0.0.29](verification/v29/README.md) filters C6 digital words before final decimation. A single local read checks the last eight filtered pairs per run. Concurrent estimator completion and RF origin remain unverified.

[Version 0.0.28](verification/v28/README.md) delivers C6 block sums to the LP core through a four-slot queue. Two deliberate pauses per boot expose the exact missing intervals. Six synthetic tones show aliasing. RF origin remains unverified.

[Version 0.0.27](verification/v27/README.md) checks 2,304 C6 bank visits per boot and combines signed I/Q words into sums of 1,024 across boundaries. Only summaries leave the board. RF origin is unverified.

[Version 0.0.26](verification/v26/README.md) verifies C6 selector readbacks and circular cursor timing at three dividers across two switch settings. S3 adds numbered console responses and six pressure intervals. RF origin remains unverified.

[Version 0.0.25](verification/v25/README.md) reproduces small changes on both C6 digital lanes against fixed and reset controls. The S3 console passed a 34,816-reply trial. Neither board has independent evidence of antenna reception.

[Version 0.0.24](verification/v24/README.md) distinguishes a persistent C6 digital value from varying samples. S3 adds resumable replies and 64th-band checks. RF remains unverified.

[Version 0.0.23](verification/v23/README.md) measures C6 progress under USB backpressure. Eight estimator trials timed out. S3 tests now cover the 32nd folding band. RF remains unverified.

[Version 0.0.22](verification/v22/README.md) checks C6 clock dependencies and read-only baseband ADC configuration, and tests four staggered windows on S3. RF origin remains unverified.

[Version 0.0.21](verification/v21/README.md) tests 16 C6 routes and 73 S3 filter cases. Only C6 route 15 completed, with zero words throughout the window. RF reception remains unverified.

Version 0.0.20 adds a [XIAO ESP32-C6 RAM port](boards/xiao-c6/README.md) with HP interrupt sampling and LP checks. Both long runs passed. The digital capture engine completed five windows with zero I and Q. [Results](verification/v20/README.md) do not establish RF reception.

Version 0.0.19 extends a single run to 16,384 segments and checks three pauses per pressure trial. A normal subscription delivered 35,328 filtered pairs over about 9.04 seconds. See [board results](verification/v19/README.md), [fixed vectors](vectors/README.md) and the new [MCP sweep](mcp/README.md). RF reception remains unverified.

In 0.0.18 the two cores process disjoint regions of a detached bank. The filter maintains state across segments and produces one pair per 4,096 input positions. A normal subscription delivered all 6,912 selected pairs in [board tests](verification/v18/README.md). Physical continuity and antenna reception remain unverified. The local [MCP server](mcp/README.md) and [Skill](skills/slos/SKILL.md) check recorded trials and simulate filter and queue behavior.

In 0.0.17 the Rust host received 1,536 frames containing 12,288 digital IQ pairs in a normal subscription. [Board trials](verification/v17/README.md) measured overflow and recovery when credits ran out. Only the dedicated RAM image allows early opt-in. These are separated windows. Antenna reception remains unverified.

Version 0.0.16 completed one 4,096-segment run per boot in [six RAM trials](verification/v16/README.md). Each run lasted about 2.624 s and reused banks 4,094 times. Minimum observed return margin fell from 188 µs to 12 µs with 175 µs of extra work per segment. A separate 245 µs delay on segment 33 blocked reuse every time. Each cleanup was followed by a fresh 128-segment run. Raw IQ export, physical continuity and antenna reception remain unverified.

Version 0.0.15 reuses both buffers within a bounded run. Each of [six boots](verification/v15/README.md) completed 16 segments in about 10.25 ms. Across 84 reuses all segment boundaries matched. Checking occupancy, detecting I/Q changes and restoring markers took at most 434 µs per segment. Minimum observed return margin was 195 µs. Injecting a 1 ms delay blocked reuse on every boot. The fast path does not export samples or compute the full control statistics. Sustained sampling and RF reception remain unverified.

Version 0.0.14 adds a finite two-bank handoff. Across [six RAM boots](verification/v14/README.md), CPU 1 processed the first bank while CPU 0 supervised the second. Twelve trials produced 246,307 digital IQ pairs. A full bank check took about 10.45 ms against a 0.64 ms switch interval. All twelve attempts to reuse a busy bank were denied and capture stopped. Sustained sampling and RF reception remain unverified.

Version 0.0.13 reapplies offsets after RX activation. Across [six boots](verification/v13/README.md), the separation between opposite histories fell below 0.48 codes. Single triggers cover 4,096 pairs. Two gain settings produced distinct baseband variances. The [three-reference check](probe/IQ.md) is offline. Absolute RF gain, LO lock and uninterrupted streaming remain unverified.

Version 0.0.12 measures four DC controls and uses two bounded integer corrections. Across [six RAM boots](verification/v12/README.md), both held-out component means were within 0.46 codes of zero. A modem power/reset cycle restored the zero digital baseline. This single-board test leaves RF gain and antenna reception unverified. All builds retain `rf=0`.

Version 0.0.11 adds a Rust-only S3 RX control experiment. Across [five RAM boots](verification/v11/README.md), both components varied in 30 windows and became constant when the seven controls were cleared. The samples have large DC offsets. Antenna origin, tuning and calibration remain unverified, so `rf=0`.

Version 0.0.10 adds a Rust S3 digital dump experiment. The hardware wrote all 25,600 words across five boots. Both IQ components were zero throughout. See [timing, ESP-SDR dependencies and limits](verification/v10/README.md). Native reception remains unverified.

Version 0.0.9 verifies S3 modem power sequencing, register restoration and a relative RC clock measurement over [five RAM boots](verification/v9/README.md). A host experiment checks digital IQ correction on held-out samples. Analog RF calibration, tuning and native IQ capture remain open.

Version 0.0.8 checks continuous decimated IQ from an external instrument. The RAM-only iq-lab build checks a bounded wired replay on CPU 1. See [results and open items](verification/v8/README.md). Native RF initialization is still pending.

Version 0.0.7 adds the [Rust host IQ recorder](probe/IQ.md). A separate receive-only instrument image supplied 256 real RF snapshots on the same S3. SpaceXway read all six files. This [comparison](verification/v7/README.md) does not qualify the SLOS kernel as an RF receiver.

| Package | Responsibility | Production dependencies |
| --- | --- | --- |
| [slos-ipc](ipc/src/lib.rs) | Directional endpoints, bounded stream, ADC and I/Q codecs | core |
| [slos-rt](rt/src/lib.rs) | [Scheduler](rt/src/scheduler.rs), [objects](rt/src/objects.rs), [timers](rt/src/timer.rs), [drivers](rt/src/device.rs), [pool](rt/src/pool.rs), [HAL contracts](rt/src/hal.rs), [permissions](rt/src/protection.rs) | slos-ipc |
| [slos-gp](gp/src/lib.rs) | Supervision, watchdog gate, freshness, command admission | slos-ipc |
| [slos-probe](probe/src/main.rs) | Native serial acceptance and IQ analysis | slos-ipc, slos-rt, serialport |
| [XIAO C6](boards/xiao-c6/README.md) | RISC-V HP and LP, ADC, USB and digital capture experiment | Separate Cargo workspace |
| [XIAO S3](boards/xiao-s3) | Boot, [SRAM permissions and context switching](boards/xiao-s3/PORT.md), USB | Separate Cargo workspace |

### Verification

Use stable Rust with the 2024 edition. The default workspace members are the portable libraries. Add `--workspace` for the native verifier and architectural tests. No test opens a serial port automatically.

```sh
cargo fmt --all --check
cargo test --workspace --locked --release
cargo test -p slos-gp --all-features --locked --release
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
rustup target add wasm32-unknown-unknown thumbv7em-none-eabi
cargo build --release --locked --target wasm32-unknown-unknown
cargo build --release --locked --target thumbv7em-none-eabi
```

Use Lean 4.19 and [pinned mathlib4](formal/lakefile.toml) for the abstract contracts.

```sh
cd formal
lake update
lake exe cache get
lake env lean -DwarningAsError=true SLOS.lean
```

### License

[Apache-2.0](LICENSE) covers the portable workspace, MCP server, Skill, verifier, model and root documentation. [XIAO S3](boards/xiao-s3/LICENSE) and [XIAO C6](boards/xiao-c6/LICENSE) are separate GPL-3.0-only examples. Third-party components retain their licenses. See [NOTICE](NOTICE).

## 日本語

**[0.0.80 C6 直接接続](boards/esp-wifi/DIRECT.md)** · SpaceXway 0.0.18 が無線 LAN 経由で D0 データを受信します。無線機能は Espressif のライブラリを使用し、起動時に USB から設定します。[切断試験と制限](verification/v80/README.md)

**[0.0.79 ローカル受信局](boards/esp-wifi/STATION.md)** · 64 ブロック受信後に切断し、再接続と再登録を確認しました。[実機記録](verification/v79/README.md)では 1,024 ブロックを受信しました。

**[0.0.78 Wi-Fi 送受信](boards/esp-wifi/README.md)** · ベンダー製ライブラリを利用し、C6 が S3 に WPA2 で接続して DHCP でアドレスを取得しました。[ADC 1,024 点、32 ブロックの往復](verification/v78/README.md)を確認しました。通常の RAM 版では無線は無効です。

[0.0.77](verification/v77/README.md) では分周を固定して前段 ADC 制御の順序を比較しました。制御値は復元され、両候補値は −63 のままでした。無線フレームは 0 件です。

[0.0.76](verification/v76/README.md) では ADC の分周と受信制御の 4 通りを比較しました。両候補値は −63 に固定され、無線フレームは 0 件でした。

[0.0.75](verification/v75/README.md) では MAC と並行して別の SRAM 領域に記録しました。受信中の両候補値は −63 のままで、変化したのは 64 語ごとに反復するビット 28〜30 だけでした。無線フレームは 0 件です。

[0.0.74](verification/v74/README.md) では雑音観測の両制御ビットが既に有効でした。観測値は 2560 のままで、受信は 0 件でした。

[0.0.73](verification/v73/README.md) は分周設定の変更前に状態 04 を確認しました。両区間とも復元に成功し、受信は 0 件でした。

[0.0.72](verification/v72/README.md) は受信設定を固定して AGC 抑止ビットの切り替えを確認しました。受信は 0 件でした。

[0.0.71](verification/v71/README.md) は C6 の受信補助選択とパラメータの設定と解除を検証しました。両試験とも受信フレームは 0 件でした。

[0.0.70](verification/v70/README.md) は RF 受信選択の設定と解除を実機で検証しました。主表の索引 10 と一致し、フレームの返却は 0 件でした。

[0.0.69](verification/v69/README.md) は C6 実機で 2 種類のベースバンド設定を確認しました。ホストはチャネル 6 の対象を 2 回観測しました。RF と補助選択値はゼロで、C6 の MAC からのフレーム返却はありませんでした。

[0.0.67](verification/v67/README.md) では C6 の受信 IQ 制御と係数の 1 段階の変更を個別に検証し、復元しました。1,000 回の読み出しはすべて一致しました。PC は AP を 4 回確認し、C6 の返却は 0 件でした。

[0.0.66](verification/v66/README.md) では純 Rust と独立したメーカー実装で同じ 9 か所の制御値を測定しました。対象ビーコンの通知は独立対照で 15 件、純 Rust の返却フレームは 0 件でした。受信補正係数と送信フィールドを分離しました。

[0.0.65](verification/v65/README.md) ではチャネル 6 でベースバンドの有効化順序を入れ替えて比較しました。純 Rust の 4 区間で返却されたフレームは 0 件です。初期化時の書き込みと異なる 8 か所については、受信成功時の値をまだ確認していません。

[0.0.64](verification/v64/README.md) では C6 の受信前後とソフトウェアリセット後のアナログ設定を比較しました。純 Rust の受信は 0 件、独立したメーカーライブラリの対照試験ではビーコンの通知が 15 件でした。[ファームウェア解析](verification/v64/firmware.md)で停止時の値と受信設定を区別しました。

[0.0.63](verification/v63/README.md) では純 Rust で C6 のベースバンド ADC 分周設定とデジタル選択の切り替え・復元を確認しました。PC はテスト AP を 4 回確認しましたが、C6 の 4 区間で受信フレームは 0 件でした。実サンプルレートと RF ロックは未確認です。

[0.0.62](verification/v62/README.md) では受信インデックス 48 と 50 を両順序で検証しました。動作中の確認 1,000 回と復元 4 回が成功しました。選択値は 0 のままで、フレームの返却はありません。第 2 テーブルの境界は変更していません。

[0.0.61](verification/v61/README.md) では S3 の AP を使い、同じ C6 で受信を比較しました。純 Rust の受信は 0 件で、独立したベンダー比較系は対象ビーコンを 14 回報告しました。周波数制御、ADC の設定、利得の設定に差があります。両基板のフラッシュを復元し、全体を照合しました。

[0.0.60](verification/v60/README.md) で受信実績のある比較系とクロック設定の 2 項目を段階的に合わせました。12 回の計時は完了しましたが、4 区間でフレームの返却はありません。局部発振器のロックと物理層同期は未確認です。

[0.0.59](verification/v59/README.md) では C6 の受信中に 10 回観測し、すべての統計値が 0 でした。キューの進行はありません。PC は S3 の AP を 2 回確認しました。過去に受信できた比較系とのクロック設定の差を記録しました。

[0.0.58](verification/v58/README.md) で C6 の自動選択と固定選択を比較しました。PC は S3 の AP を 2 回確認しました。純 Rust の受信は 0 件、独立したベンダー経路では対象ビーコン 15 件を確認しました。両基板を復元しました。

[0.0.57](verification/v57/README.md) では C6 の CKGEN 制御電源の切り替えと復元を確認しました。受信は 0 件で、S3 の電波は独立に確認できませんでした。

[0.0.56](verification/v56/README.md) ではベンダー無線ライブラリを使った対照試験で S3 と C6 が WPA2 接続と DHCP、UDP 16 往復に成功しました。純 Rust 版 C6 の実機受信は 0 件です。AP のデータ処理は合成 DSSS で検証しました。

[0.0.55](verification/v55/README.md) では分周値と粗調整の確認方法を修正しました。オフライン検証のみです。

[0.0.54](verification/v54/README.md) では MAC と DSSS を接続し、合成データで 8 往復を確認しました。無線での送受信は未検証です。

[0.0.53](verification/v53/README.md) では末尾アドレスの検査を修正し、停止後のキューを再確認します。オフライン検証のみです。

[0.0.52](verification/v52/README.md) ではデジタルベースバンドのリセット比較、統計の再読と記述子単位の検査を追加しました。オフライン検証のみです。

[0.0.51](verification/v51/README.md) では同じ受信フィルターで READY の順序と受信バッファの設定を比較しました。復元を確認しましたが、フレームの返却はありません。

[0.0.50](verification/v50/README.md) では受信キューの事前設定と復元を確認しました。ベンダー経路の対象ビーコン 29 件はすべてインターフェース 3 のみを示しました。純 Rust は未受信です。

[0.0.49](verification/v49/README.md) では共通 Rust 解析器がベンダー経路で対象ビーコン 29 件を確認しました。純 Rust の記述子返却は 0 件です。

[0.0.48](verification/v48/README.md) では独立したベンダーライブラリの比較試験で WPA2 接続と DHCPv4 取得に成功しました。純 Rust の受信は未確認です。試験後に復元しました。

[0.0.47](verification/v47/README.md) では利得走査を止めて初期値の書き込み順を反転しました。観測値は初期値のままで、無線フレームの受信は未確認です。

[0.0.46](verification/v46/README.md) では強制した利得設定が観測値に残ることを確認しました。無線フレームは未受信です。合成データの一括処理時間は 6.2% 短縮しました。

[0.0.45](verification/v45/README.md) では書き込み先と分周による系列の変化を確認しました。合成破損フレームの処理時間を 45.9% 短縮しました。無線受信は未確認です。

[0.0.44](verification/v44/README.md) では 16 通りの選択を往復で比較し、64 語の循環シフトと 3 種類の探索時間を検証しました。無線フレームの受信は未確認です。

[0.0.43](verification/v43/README.md) では同調前の二系統の変化と 64 語の反復を切り分けました。合成入力で探索を高速化しました。無線受信は未確認です。

[0.0.42](verification/v42/README.md) では受信設定時に全 16 経路で周期的な反復を観測しました。合成波形 180 件を復号し、実際の無線フレームは未受信です。

[0.0.41](verification/v41/README.md) は C6 上の合成 DSSS 試験 22 件に合格しました。電源再投入で 79 項目中 39 項目が変化し、実際の無線フレームは未受信です。

[0.0.40](verification/v40/README.md) では C6 の CCA 計時と 79 個の利得インデックスを検証しました。受信記述子の返却はありませんでした。

[0.0.39](verification/v39/README.md) では電源再投入後のクロック初期値に対応しました。受信設定 6 通りを比較し、記述子の返却は 0 件でした。

[0.0.38 の同一基板比較](verification/v38/README.md)では、公式ドライバの受動スキャン 2 回で各 2 件の AP を確認しました。純 Rust 版は比較前後とも受信 0 フレームです。Flash は復元して照合しました。

[0.0.37 の実測](verification/v37/README.md)で C6 の一時レジスタと受信制御値の復元を確認しました。利得テーブルは更新せず、無線フレームは未受信です。公式ライブラリの比較版はビルドのみです。

[0.0.36 の実測](verification/v36/README.md)では 79 個の受信インデックスと 73 種類の読出し値を確認しました。どちらの走査順でも同じ基準値に戻りました。無線フレームは未受信です。

[0.0.35 の実測](verification/v35/README.md)では C6 のチャネル 6 用分周値と受信ベースバンド設定の書き込み、読出し、復元を確認しました。実周波数とロックは未確認で、受信フレームはゼロです。

[0.0.34 の実測](verification/v34/README.md)では C6 の受信制御と MAC キューを同時に検証しました。2,000 回の状態確認に成功しましたが、無線フレームは受信していません。

[0.0.33 の実測](verification/v33/README.md)では C6 のデジタル MAC と受信キューの初期化を確認しました。4 回の観測で無線フレームは受信していません。

[0.0.32 の実測](verification/v32/README.md)では C6 の 802.11 データフレームを USB 経由で送受信し、各方向 64 件を検証しました。Wi-Fi 6 の無線送受信は未実装です。

[0.0.31 の実測](verification/v31/README.md)では C6 の FE クロック有効時に 288 回すべてで完了を確認しました。変動した 96 区間で両レーンの和と電力が同時に一致した例はなく、RF の由来は未確認です。

[0.0.30 の実測](verification/v30/README.md)では C6 の入力を 128 語に分け、意図的な欠落前後を含む 64 バッチをホストで検証しました。推定器の完了と RF 由来は未確認です。

[0.0.29 の実測](verification/v29/README.md)では C6 の間引き前に対称 FIR を適用し、各試験の末尾 8 組をホスト側で検査しました。RF 由来かは未確認です。

[0.0.28 の実測](verification/v28/README.md)では C6 の LP コアに集計値を渡し、4 スロットの待ち行列、欠落と復帰を検証しました。合成入力で折り返しを確認しました。RF 由来かは未確認です。

[0.0.27 の実測](verification/v27/README.md)では C6 の 2 領域を交互に使用し、起動ごとに 2,304 区間を検査しました。区間をまたいで 1,024 語ごとに I/Q を集計します。RF 由来かは未確認です。

[0.0.26 の実測](verification/v26/README.md)では C6 の受信設定の読み戻しと 3 段階の循環書き込み速度を検証しました。S3 で応答番号と 6 回の中断後の復帰を確認しました。RF の起源は未確認です。

[0.0.25 の実測](verification/v25/README.md)では C6 の 2 系統で小さな変化を再現し、S3 は 34,816 件の応答を確認しました。アンテナ由来の信号かどうかは未確認です。

[0.0.24 の実測](verification/v24/README.md)では C6 の固定値が受信クロックを止めても残り、デジタルフロントエンドのリセットで消えることを確認しました。S3 は 92 ケースを検証しました。RF 受信は未確認です。

[0.0.23 の実測](verification/v23/README.md)では C6 の USB 停止中も LP の応答を確認しました。推定器は全 8 回でタイムアウトしました。S3 は 87 ケースを検証しました。RF 受信は未確認です。

[0.0.22 の実測](verification/v22/README.md)では C6 のクロック依存性と ADC 設定を確認し、S3 は四つの窓で 82 ケースを検証しました。RF 信号の由来は未確認です。

[0.0.21 の実測](verification/v21/README.md)では C6 の 16 経路中、経路 15 だけが完了し、値はすべてゼロでした。S3 のフィルターは 73 ケースを検証しました。RF 受信は未確認です。

0.0.20 で [XIAO ESP32-C6](boards/xiao-c6/README.md) に対応しました。HP コアで D0 を取得し、LP コアで毎回検査します。二つの長時間試験で各 65,536 サンプルを受信しました。デジタル取得の 5 区間はすべてゼロでした。[実測記録](verification/v20/README.md)では RF 受信は未確認です。

0.0.19 では 1 回の処理を 16,384 区間に延ばし、通常購読で約 9.04 秒間に 35,328 組を受信しました。1 回に 3 度の停止と復帰を[実機で検証](verification/v19/README.md)しました。[固定ベクトル](vectors/README.md)と [MCP](mcp/README.md) で 64 周波数の確認ができます。RF 受信は未確認です。

0.0.18 では両コアで処理を分担し、区間をまたいでフィルターの状態を維持します。入力 4,096 組ごとに 1 組を出力し、[実機試験](verification/v18/README.md)の通常購読で 6,912 組を受信しました。物理的な連続性とアンテナ入力は未確認です。[MCP](mcp/README.md) と [Skill](skills/slos/SKILL.md) で記録の再検算とシミュレーションができます。

0.0.17 では通常の購読で Rust ホストが 1,536 フレーム、12,288 組のデジタル IQ を受信しました。[実機試験](verification/v17/README.md)で送信枠が尽きた場合の破棄と復帰を確認しました。起動時に購読できるのは専用 RAM 版だけです。区間の間には空白があり、アンテナ受信は未確認です。

0.0.16 では [RAM 起動 6 回](verification/v16/README.md)の各回で 4,096 区間を約 2.624 秒で処理し、バッファを 4,094 回再利用しました。各区間に 175 µs の待機を加えると返却の最小余裕は 188 µs から 12 µs に低下しました。別の試験で第 33 区間に 245 µs の待機を加えると毎回上書きを拒否し、消去後に 128 区間を再取得しました。生の IQ は出力せず、物理的な連続性とアンテナ受信は未確認です。

0.0.15 では [RAM 起動 6 回](verification/v15/README.md)で各 16 区間を約 10.25 ms ずつ測定し、合計 84 回バッファを再利用しました。全領域の使用状況と I/Q の変化を確認し、目印を再設定する処理は最長 434 µs、返却の余裕は最小 195 µs でした。1 ms の遅延試験では毎回上書きを拒否しました。高速処理では生データを出力しません。長時間の連続取得と RF 入力は未確認です。

0.0.14 では、CPU 0 が取得先を切り替え、CPU 1 が直前のバッファを処理します。[RAM 起動 6 回](verification/v14/README.md)で 12 回の試験を行い、計 246,307 組のチップ内デジタル IQ を記録しました。処理に約 10.45 ms かかり、約 0.64 ms の切り替え間隔を超えました。全試験で使用中のバッファの再利用を拒否して取得を停止しました。連続取得と RF 入力は未確認です。

0.0.13 では受信開始後に中点を再設定します。[起動 6 回](verification/v13/README.md)で、異なる初期条件による平均値の差が 0.48 コード未満になりました。単発で 4,096 組を取得し、受信設定に伴う分散の変化を観測しました。3 周波数での検算はオフラインです。実際の RF 利得、局部発振器のロック、連続受信は未確認です。

0.0.12 では直流偏りを 4 系統で測定し、整数演算で 2 回補正します。[RAM 起動 6 回](verification/v12/README.md)で、補正に使用しなかった区間の I、Q の平均値はいずれも絶対値 0.46 コード未満でした。モデムの再給電とリセット後にデジタル出力がゼロに戻りました。アンテナ入力と受信利得は未検証のため、全構成で `rf=0` を維持します。

0.0.11 では S3 の受信制御を Rust で実装しました。[RAM 起動 5 回](verification/v11/README.md)で、30 区間の I と Q が両方とも変化し、制御値をゼロに戻すと一定になりました。直流オフセットが大きく、アンテナ入力、同調、校正は未確認です。全構成で `rf=0` を維持します。

0.0.10 では Rust で S3 のデジタル記録回路を駆動し、5 回の起動で計 25,600 ワードの書き込みを確認しました。I と Q は全てゼロで、無線受信は未確認です。[実測結果](verification/v10/README.md)。

0.0.9 では S3 の電源、共有クロック、リセット、絶縁と異常時の復旧を [RAM 起動 5 回](verification/v9/README.md)で確認しました。内部 RC クロックの測定は相対値です。ホストでデジタル IQ 補正を検証しました。アナログ校正、選局と自前の IQ 受信は未達です。

0.0.8 は外部受信機の連続 IQ と CPU 1 での有線再生を検証しました。[測定結果](verification/v8/README.md)を参照してください。SLOS による無線回路の初期化は未実装です。

SLOS は Rust で実装したデュアルコアの試作システムです。XIAO ESP32-S3 の CPU 0 が USB と進行監視を担当し、CPU 1 が D0 の ADC を周期的に読み取ります。0.0.19 では独立したスタックでフレーム化と自己診断を実行し、固定優先度でタスクを切り替えます。SRAM のコード領域を保護し、異常を自己申告した診断タスクを一度だけ再起動できます。8 個のミューテックスに対する推移的な優先度継承、循環待ちの検出、タイムアウトとドライバー資源の管理に対応します。タイマー起床と 50 kS/s の連続入力を別々の実験用イメージで検証します。USB は 1 kHz のままです。負荷、スタック使用量、遅延の[測定結果](verification/README.md)を公開します。固定長プールを使用し、GDMA 転送結果を送信前に照合します。診断スロットとフレームキューの破棄数を別々に記録します。実行中のタスクだけに対応するスタック領域を開放します。両 CPU で権限設定と共通データを共有します。致命的な異常では最初の原因を記録します。完全なメモリ分離、ハードリアルタイム保証、SLOS 固有の無線 IQ 受信は未実装です。0.0.7 の [Rust ホストツール](probe/IQ.md) と別の受信専用ファームウェアで 256 回の実測を行い、6 件の記録を SpaceXway で確認しました。共通ライブラリは Apache-2.0、ボード例は GPL-3.0-only です。
