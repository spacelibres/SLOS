# C6 · 被动信标对照

本工程是独立的 GPL-3.0-only Rust 应用。使用 esp-radio 1.0.0-rc.0 和所依赖的乐鑫 Wi-Fi、PHY 库。依赖遵循各自许可。复用 [Rust 信标解析](../../rt/src/beacon.rs) 和 [C6 只读采样](../../boards/xiao-c6/src/port/wifi/snapshot.rs)。普通 SLOS 未链接厂商库。参见[实测](../../verification/v50/README.md)。

## REF66

[0.0.66](../../verification/v66/README.md) 以 `--features digital-lab` 构建，使用 `slos-beacon <port> --digital` 和私有网络名输入管道。每个 COUNT 区间内在 ANALOG 之后读取一行 INPUT。满足信道、接收状态、长度、信标和目标网络名条件后，回调把前 32 次采样存入定长原子数组。停止监听后才输出 CALL，数量为总回调数与 32 中的较小者。没有原始 FCS，不记录帧内容。运行需要独立的厂商库、校准和临时刷写授权，核对两份全片备份并在完成后逐字节恢复验证。

## REF61

[0.0.61](../../verification/v61/README.md) 独立对照在构建时增加 `--features analog-lab`，配合同版主机 `slos-beacon <port> --analog`，仅通过私有输入管道传入目标网络名。沿用 REF58 的四个 COUNT，每行后跟同序号 ANALOG。两组只读状态与计数均在前后两次目标回调总数读取之间采样。首组在开启混杂监听之前，其余三组在监听启用期间。USB 以 END REF61 结束。未读取模拟总线，不导出帧内容。回调只能证明独立对照收到符合条件的目标信标。

## 构建

在本目录使用支持 rust-src 的 Espressif Rust 工具链。在仓库根目录构建主机工具。

```powershell
cargo build --locked --release '-Zbuild-std=core,alloc'
Set-Location ../..
cargo build --locked --release -p slos-probe --bin slos-beacon
```

## 0.0.58 统计对照

在板级构建中加入 `--features counter-lab`，主机使用 `slos-beacon <串口> --counters`，输入只含临时热点名。REF58 在开启监听前以及开启后累计等待约 50、250、1500 ms 时各输出一行 COUNT。字段依次为序号、采样前后目标回调总数、统计控制、供电、队列、选择值和十项[统计投影](../../boards/xiao-c6/src/port/wifi/counters.rs)。每项低半字为第一次读取，高半字为第二次读取。结束行为 END REF58。默认构建保留 REF50 协议。见[实测限制](../../verification/v58/README.md)。

## 实机边界

- 仅在获准的自有网络和 XIAO ESP32-C6 上操作。临时 Flash 写入与初始化校准需要明确授权，可能产生校准信号和断电恢复风险。先确认 USB 身份、芯片、容量和保护状态，并在仓库外保存两份逐字节相同的全片备份及原件摘要。
- 核对已加载镜像和可信 USB。将串口作为 `slos-beacon` 的唯一参数，用匿名标准输入管道提供一行目标网络名。不要提供口令。握手只识别协议，不提供硬件认证。等待 WAIT REF50 后请求 REFB?，确认 READY REF50 才传入长度和补零的 32 字节。每次启动只接收一次。
- 固定信道 6，不主动扫描或关联。仅对目标信标保留计数、最小与最大报告长度、信道估计标志计数、接口标志按位或及 16 种组合计数。忽略其他帧，不保存载荷和身份。CHECK 0–4 顺序为初始化、选频、开启后两次、关闭后。各行与共享采样字段顺序一致，省略时间，追加三组 MAC 策略掩码。每个 CHECK 后跟一行 FILTER，保留偏移 0xe4 的被动接收掩码读数和 0xc40 的位 2。TARGET 后跟 IFACE 0 和 16 个互斥计数，再以 END REF50 结束。主机复核总数与按位或。
- 无论结果如何均恢复完整原片，读回全部字节核验，随后加载普通 SLOS 验证。不得将备份、凭据、固件或厂商库提交到仓库。

**English** · Passive channel 6 reference only. No association or password. Use separate authorization, matching full backups and verified recovery.

**日本語** · チャネル 6 の受信比較専用です。接続やパスワード入力は行いません。個別の許可と全体のバックアップ、復元確認が必要です。
