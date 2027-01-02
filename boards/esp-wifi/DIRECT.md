# C6 局域网直连 · Direct LAN · 無線 LAN 直接接続

[实机记录](../../verification/v80/README.md) · [板级准备与恢复](README.md) · [SpaceXway 主机端](https://github.com/spacelibres/SpaceXway/blob/main/app/src/native/station/direct.rs)

0.0.80 用一块 XIAO ESP32-C6、一台受信任的电脑和 2.4 GHz WPA2-Personal 路由器。电脑可经另一频段或网线接入同一 IPv4 子网。需要 DHCP、同网段网关和设备间单播。访客网络隔离会阻断返回数据。无需 S3、中转服务或外网。D0 是 ADC 输入，悬空读数不具有确定的物理意义。

## 构建与运行

分别在两个仓库构建。C6 需要 ESP Rust 工具链与 rust-src。Wi-Fi 初始化和收发依赖乐鑫无线库，运行时会校准和发射。仅在本人有权使用的网络及板上操作。

```sh
# SpaceXway 0.0.18
cargo build --locked --release -p observatory -p obs-listen

# SLOS 0.0.80
cd boards/esp-wifi
cargo +esp build --locked --release --example air --features direct --target riscv32imac-unknown-none-elf -Zbuild-std=core,alloc
```

1. 先确认板型、天线、USB 通道和允许的 Flash 操作。按[板级步骤](README.md)保留并核对两份独立的完整原片备份，妥善保管。仅将 C6 的 air 镜像用于 C6。切勿对 S3 执行此操作。此镜像从 Flash 启动，临时写入和恢复期间保持供电。
2. 在电脑上运行 `obs-listen --lang zh-CN`。打开 [本机查看器](http://127.0.0.1:8081/?lang=zh-CN#pair)。接收端会独占 127.0.0.1 的 8080 端口。
3. 让 `observatory direct C6_PORT` 通过私有标准输入管道收到两行，依次为网络名（UTF-8，1 至 32 字节）和密码（8 至 63 个可打印 ASCII 字符）。使用实际 C6 端口。请勿把凭据放入命令参数、历史记录、文件或日志。下面的 PowerShell 7 示例要求两个程序已经加入 PATH。

```powershell
$port = Read-Host "C6 USB port"
@((Read-Host "Network" -MaskInput), (Read-Host "Passphrase" -MaskInput)) | observatory direct $port
```

4. 保持 USB 连接。启动握手、凭据、配对材料、租约地址与诊断走 USB。采样点只经局域网传送。成功要求主机确认 2,048 个按序块、收到板端计数与结束标记并输出 `END ST80`。终端退出后 8080 关闭，查看器回到离线。失败时保留脱敏错误，不把部分计数当作成功。
5. 临时测试后恢复原 Flash，完整读回并逐字节比较。需要继续运行普通 SLOS 时重新加载普通 RAM 镜像，检查版本和 `rf=0`。退出主机进程本身不会恢复固件。

## 传输和故障边界

- 设备按指定网络名被动查找匹配的 2.4 GHz 接入点，选取信号最强的兼容候选。关联后校验网络、BSSID、信道及 WPA2 模式。首次收到认证响应和以后每次连接代次变化时，主机自动注册同一别名并核对块位置。
- 电脑每次会话生成新的 32 字节随机密钥。UDP 7980 上的请求与回复用 ChaCha20-Poly1305 保护，使用不同方向前缀和单调计数。旧回复只在当前等待期限内丢弃，主机不会为每个迟到包再发新请求。会话内每次有效回包刷新心跳，3 秒未更新显示离线。
- 用户目录的 `.spacexway/station-salt-v1` 持久保存 16 字节随机盐。Windows 优先使用 LOCALAPPDATA，其他系统使用 HOME。板上按域名常量、盐和硬件地址生成 128 位别名。主机按完整别名核对，短显示值可能碰撞。更换盐或硬件地址会改变别名。别名本身不能证明身份，每次启动仍需可信 USB 配对。
- 每 10 ms 采样一次，每块 32 点。已发未确认块最多 1 个，另有 32 块 FIFO。实际余量取决于当前占用和块内进度。未确认时重发原块，只在认证请求确认相邻序号时释放。重关联复用内存状态，最多 5 次连接尝试。缓存耗尽、进程退出或板卡断电都不保证续传。接收端仅保留最新块。
- 临时故障实测使用 `direct-test` 替代 `direct` 并在主机命令末尾添加 `--trial`。第 64 块暂停轮询 6 秒，第 128 块推迟读取回复 360 ms，第 256 块由 C6 主动断开再关联。不会修改路由器。普通镜像和普通命令均不注入这些故障。
- 8080 的 `/api/stations` 及 `/api/stations/slos-c6/latest` 面向本机可信进程。8081 的 `/api/slos` 仅投影运行状态和计数，网页不含网络、别名和采样值。公网实例必须启用 `SPACEXWAY_PUBLIC` 并阻止该路径。

## 现场诊断

- `LIVE` 依次给出主机接收块数、有效回包总数、积压峰值和主机经过的毫秒数。最后一个数据块与最终确认可能分别产生一行同块号的进度。
- `POLL` 记录丢弃的无效或迟到包和等待失败次数。无法从这里推断空口误码率。两项计数都包括人为故障的影响。
- `EDGES` 依次记录相邻采样中断间隔最小值、最大值及首尾跨度，单位为微秒。65,536 点对应 65,535 个间隔。按本版工程范围，间隔需在 9,500 至 10,500 微秒，首尾跨度与 655,350,000 微秒之差不超过 66,035 微秒。每一次采样也检查截至当前的累计误差。
- `TIMER` 记录采样点数、入口到调度器返回的最大耗时和耗时至少 500 微秒的次数。它不包含之后的组帧。直连 ADC 轮询预算为 2 ms。不可用的转换会报错，不会在下一个时间槽补值。
- `FAIL 89` 包含时钟或计数器错误。90 至 93 分别指向 FIFO 丢块、采样缺口、首点序号和格式或周期错误。任一错误均不能计作完整交付。

**English** · Pair the C6 over trusted USB on each boot. Only authenticated LAN replies carry ADC samples. The bounded FIFO survives short link outages while powered. Use the test feature and trial flag together only for fault injection.

**日本語** · 起動ごとに信頼できる USB で設定します。ADC データは無線 LAN で転送します。短時間の切断には RAM の待ち行列を使い、電源断後の再開には対応しません。
