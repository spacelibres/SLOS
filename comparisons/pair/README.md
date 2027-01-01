# S3 AP 与 C6 客户端独立对照

[双板记录](../../verification/v56/README.md) · [主机 USB 探针](../../probe/src/bin/slos-pair.rs)

Rust 应用采用 GPL-3.0-only。两个目标分别链接 esp-radio 及相应的乐鑫 Wi-Fi 和 PHY 库。独立 Cargo 工作区只在主机测试中引用 slos-rt。普通 SLOS、内核和 MCP 均无需这些无线库。此处不分发固件、备份、厂商二进制或网络凭据。

## 构建与测试

主机用稳定版 Rust 在本目录执行前两条命令。后两条使用安装了 rust-src 和 Xtensa 链接器的 Espressif Rust 工具链。主机串口探针在仓库根目录用 `cargo build --release --locked -p slos-probe --bin slos-pair` 构建。

```powershell
cargo test --locked
cargo clippy --locked --lib --tests -- -D warnings
cargo build --release --locked --features ap --target xtensa-esp32s3-none-elf '-Zbuild-std=core,alloc'
cargo build --release --locked --features sta --target riscv32imac-unknown-none-elf '-Zbuild-std=core,alloc'
```

## 一次会话

1. 仅在获准的独立测试环境使用。核对芯片、端口、供电、启动保护、Flash 容量及 [S3 外接天线](https://wiki.seeedstudio.com/xiao_esp32s3_getting_started/)。确认每板的校准、发射、临时写入和恢复许可。临时写入有断电风险。每板分别将全片读取两次到仓库外，核验长度、摘要和逐字节一致性。备份或恢复条件不明确时停止。
2. 使用密码学随机源，在主机内存中生成 18 个 ASCII 字母数字的独立网络名和 32 个字符的独立密码。两者按行通过本机标准输入管道发送，禁止放入参数、日志、文件或 MCP 请求。主机工具拒绝交互式输入。设备只接受对应角色的握手。
3. S3 运行 ap 镜像并启动 `slos-pair <S3端口> ap`，保持进程和串口打开。看到 `AP UP 6` 后开始测试。AP 仅允许单客户端，最长运行约六分钟。没有家庭网络桥接或外网转发。
4. 需要做纯 Rust 对照时在 C6 运行获准的 RAM 只收程序，仅将网络名送给对应版本的 sync6 探针。该阶段必须先于 C6 厂商初始化。
5. 独立对照阶段在 C6 运行 sta 镜像，向 `slos-pair <C6端口> sta` 输入同一组随机凭据。被动扫描限定在信道 6，关联时绑定目标 BSSID。仅接受本测试子网的指定租约。核对双端结束记录，单侧成功不能判定通过。
6. 测试结束或异常中止时停止会话，按板恢复各自的原始全片，读回所有字节与原件比较，再以 RAM 模式重载普通 SLOS 并运行各自的探针。

## 验证范围

DHCP 仅支持单设备初次分配。数据阶段在双方已知地址之间发送带校验和的 IPv4 UDP 包。每个方向 16 个 256 字节有效载荷，内容包含会话随机数、序号、方向和逐字节测试图样。上行请求可重发，服务器对上一个序号的重复请求重发响应，计数不变。C6 只接受当前请求对应的响应。计数不反映空口重试率。未实现通用 DHCP 服务器、路由、互联网访问或吞吐量测试。

**English** · Isolated Rust reference applications use vendor radio libraries on both boards. Never use a home-network credential. Run the Rust-only trial first and verify full restoration on both boards.

**日本語** · 両基板の対照アプリはベンダーの無線ライブラリを使用します。専用の一時認証情報を使用し、純 Rust 版の試験を先に行います。終了後は両基板の Flash 全体を復元して照合します。
