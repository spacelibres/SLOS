# SpaceXway 本地接收站 · 0.0.79

[实测](../../verification/v79/README.md) · [无线驱动与板级安全步骤](README.md) · [SpaceXway 原生接收端](https://github.com/spacelibres/SpaceXway/blob/main/app/src/native/station.rs)

本地应用由 C6 采集、S3 接入、电脑端 SpaceXway 接收。两板间为真实 Wi-Fi，S3 到电脑为 USB。无需家庭路由器、互联网或云账户。每次运行一个约 5 分半的有界会话，服务随会话退出。D0 未接传感器时读数没有确定的物理含义。

## 构建

使用 SpaceXway 0.0.17 与 SLOS 0.0.79，先在各自的根目录运行对应命令。板级命令需要 Espressif Rust 工具链、rust-src 与 Xtensa 链接器。

```sh
# SpaceXway
cargo build --locked --release -p observatory

# SLOS
cargo build --locked --release -p slos-probe --bin slos-pair
cd boards/esp-wifi
cargo +esp build --locked --release --example air --features sta,station --target riscv32imac-unknown-none-elf -Zbuild-std=core,alloc
cargo +esp build --locked --release --example air --features ap,station --target xtensa-esp32s3-none-elf -Zbuild-std=core,alloc
```

普通接收站使用 station。复现本版故障测试时，两条板级命令中都将 station 替换为 recovery-test。后者会刻意丢弃第 32 块的第一次回复，并在第 64 块获确认后断开 C6。省略这两个特性保留 0.0.78 的 32 块回显协议。不要混搭角色或协议。

## 开始一次会话

1. 按[双板步骤](README.md#双板复测)确认设备、S3 天线和写入范围，两板各自核对两份完整 Flash 备份。按角色将对应目标目录下的 release/examples/air 写入各板。无线库会执行初始化和校准。S3 建立热点并发射。使用有权限的测试环境，勿接敏感信号。
2. 使用可信的本机可执行文件。运行 `slos-pair station OBSERVATORY_EXE S3_PORT C6_PORT 8082`，将前三个大写参数换成 SpaceXway 原生程序路径和实际串口。若端口号选 0，读取控制台打印的本机地址。启动器只运行主机程序，不能备份、写入或恢复开发板。
3. 运行期间访问 `http://127.0.0.1:8082/api/stations` 查看注册次数与样本数，访问 `/api/stations/slos-c6/latest` 查看最新 32 点。仅支持 GET。本机其他程序也能读取这些数据。接收端只保留最新块和累计状态，不写样本文件。成功需同时出现 END ST79、STORED 1024 和 END AP79。
4. 测试完成或任何一端失败后，逐板核对身份、恢复原 Flash、重新读回做全片比较，再运行普通 RAM 固件。启动器退出不意味着开发板已经恢复。

启动器生成临时网络名与随机密钥，通过私有标准输入分别提供给 `observatory station S3_PORT --port 8082` 和 `slos-pair C6_PORT sta79`。手工集成时两行分别为 18 和 32 个 ASCII 字母数字，先等 AP UP 6 再启动 STA。不得使用家庭密码或将密钥写入命令行。只向可信的本地程序与受控开发板提供凭据。

## 协议与故障边界

- S3 单客户 WPA2 AP，信道 6，DHCP 服务器 192.168.56.1，客户端 .2。只处理本地链路，无转发。GP 上的 smoltcp 通过 SLOS Ethernet 接口交换帧。
- TCP 7979 使用 12 字节登记记录。前四字节 SX79，随后是小端 u32 临时会话号和首个未确认的块序号。S3 获得 SpaceXway 确认后回送记录。重连游标允许为当前已提交总数或前一块。会话号只区分运行，不是持久身份或认证凭据。
- UDP 7980 复用 188 字节 SLW1。C6 每次仅保留一个未确认包，120 ms 超时重发。新块经 S3 转到主机，主机以独立实现检查两层 CRC、方向、格式、ADC 范围、时间单调性、序号和缺口后应答。S3 对完全相同的上一块仅补发回复，C6 比对完整内容。应用确认表示主机进程接纳，未承诺持久落盘。
- C6 自动重新扫描、关联、获取租约和注册。最多 5 次尝试，退避从 200 ms 倍增，数据阶段 3 秒无进度触发重试。只有首次注册后启动定时采样。无线构建专用 32 块 FIFO 在空队列时可容纳约 10.24 秒的采样。超过缓冲能力或时序出现缺口时拒绝成功。普通镜像仍为 8 块。
- 射频 IQ、长期无人值守、服务端重启后续传、多设备、生产认证和公网传输不在本次验收范围。

**English** · Use station for a bounded telemetry session, recovery-test for the controlled disconnect and missing reply. Read progress from the native SpaceXway loopback API. Restore each board from its own verified full backup.

**日本語** · 通常の計測は station、切断試験は recovery-test を使います。進捗はローカル API から取得します。終了時に各基板のフラッシュを復元し、全体を照合してください。
