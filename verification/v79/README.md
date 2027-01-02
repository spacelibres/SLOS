# 0.0.79 · SpaceXway 实机注册、上传和断线续传

2027-01-02 · [构建与复测](../../boards/esp-wifi/STATION.md) · [SpaceXway 0.0.17](https://github.com/spacelibres/SpaceXway/commit/f967d8787116b4437128180c85c3b38e42351c70)

## 实测结果

| 证据 | 观测 |
| --- | --- |
| [C6 STA](sta.txt) | 信道 6，首次 −39 dBm，重连 −40 dBm。两次通过 WPA2、DHCP 及 TCP 注册。 |
| [S3 AP 与本机接收站](ap.txt) | 首次从 0 开始，第 64 块确认后续传。主机按序接收 1,024 个唯一块，S3 抑制 4 个重复块。 |
| [本机 HTTP 进度](http.txt) | 546 次核对站点和最新块。启动后 329,493 ms 读到 1,024 块和 2 次注册。 |
| 数据量 | D0 ADC12，配置周期 10 ms。32,768 点，1,024 × 188 = 192,512 字节唯一 UDP 业务载荷，另有 4 次应用重传。 |

实测使用 recovery-test 镜像。C6 在第 64 块得到确认后主动断开，确认离线才进入退避，并自动重新扫描、关联和注册。S3 故意略过第 32 块首次应答。总共观测到 4 次应用重传，无法由这些摘要确定其余重传的原因或空口重试率。两端都核对序列、格式与标记。每个新块均由 SpaceXway 本机程序独立校验，接收确认后 C6 还要比对整块。未报告采样缺口或丢块。没有独立时钟标定。

HTTP 记录每行依次为标识、已提交块数、注册次数、成功核对次数、主机经过毫秒数。每轮核对注册状态、计数单调性、最新块的格式、周期、起始编号下界与 32 点长度。只保留抽样进度。记录 69 表示主机轮询时已到第 69 块，精确续传点由双方的 REGISTER 64 确认。

## 可复核范围

- 使用乐鑫二进制无线库的两个独立板级构建，S3 经 USB 连接 SpaceXway。未修改家庭网络或公网，没有使用家庭网络凭据。实测先后以相同配置启动两个独立主机进程。新增一键启动器另做主机测试。
- [镜像 SHA-256](images.txt) 中 ap、sta 为实测故障注入镜像，复建一致。ap-station、sta-station 为未注入故障的编译检查。普通镜像分别为 s3 和 normal。Xtensa 链接器仍提示 S3 存在可写可执行加载段。
- SLOS 工作区 408 项、独立工具 7 项、SpaceXway 工作区 45 项测试通过。两仓库 Clippy 和 SpaceXway 完整验证脚本通过。启动器实测拒绝不可用的串口，未通过启动器重复刷写第二轮。

- Lean / mathlib4 验证续传游标、序号上界、固定缓存时长与容量算术。SLOS 592 条公理依赖输出，SpaceXway 21 条。四个可移植编译目标与原生 / WASM 97 组既有向量通过。未证明无线栈或物理时钟正确性。
- [恢复摘要](restore.txt)对应两板各两份私有备份和实测后全片读回的逐字节检查。普通 [C6](c6-normal.txt)、[S3](s3-normal.txt) RAM 探针另验。MCP station_v79 只复核脱敏文本，不读设备、备份或原始样本。
- 本次是单站、单会话、约 5 分半的故障恢复试验。未覆盖路由器长时间断电、进程重启、多站并发、长期值守、原始射频 IQ 或云端接入。

**English** · The local SpaceXway receiver accepted 1,024 distinct C6 ADC blocks via S3. The C6 automatically rejoined after 64 blocks. Four repeated datagrams produced no extra commits.

**日本語** · S3 経由で C6 の ADC データを 1,024 ブロック受信しました。64 ブロック後に自動再接続し、再送 4 件の二重登録を防止しました。
