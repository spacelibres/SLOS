# Windows · S3 测试热点确认

在本目录用 `cargo build --release --locked` 构建独立 Rust 主机程序。只在获准刷新电脑网卡的测试中使用，刷新可能短暂增加延迟。由上层进程将临时热点名写入标准输入，格式为小写 sl 加 16 个大写十六进制字符。避免在命令行、文件和终端中记录实际名称。无需密码，不切换连接。

使用已连接的无线接口请求刷新，仅查询符合临时名称、加密基础设施类型和 2437 MHz 的条目。按 [WLAN_BSS_ENTRY](https://learn.microsoft.com/en-us/windows/win32/api/wlanapi/ns-wlanapi-wlan_bss_entry) 的主机时间戳排除请求之前或未来的缓存条目。输出 `WITNESS 6 <dBm> <记录年龄毫秒>`、`WITNESS MISS` 或 `WITNESS ERROR <系统错误码>`。没有命中不能证明热点未发射。主机接收强度不代表开发板天线处的强度。

0.0.62 增加 [Windows 资源忙 170](https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes--0-499-) 处理。扫描请求仅在返回 170 时等待 250、500 毫秒各重试一次，成功后不重复请求。时间戳下限随请求重置，5 秒轮询预算由首次尝试起算。查询结果时若仍忙，只等待下一次轮询。最后一次查询仍忙则输出错误，不能计为命中。实测记录中保留旧版的一次 170，未用新工具补填。

**English** · Windows only. Observe the authorized temporary S3 network through a private input pipe. No connection or profile changes.

**日本語** · Windows 専用です。許可された一時的な S3 のネットワーク名を標準入力から受け取り、接続やプロファイルを変更せずに確認します。
