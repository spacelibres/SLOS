# 0.0.52 · C6 数字基带与接收交付

**离线验证。没有加载本版到板卡，没有本版射频接收结果。** 目前最后一份完整板测是 [0.0.51](../v51/README.md)，当时 DMA 零归还。本版的合成数据只用于验证解析和拒绝条件。没有把历史读数或推算值填入新字段。

## 接收链修正

- 新增 [sync6](../../boards/xiao-c6/src/port/wifi/sync.rs)，在 READY、队列挂接和前端上电前加入可单独对照的数字 Wi-Fi 基带复位。窗口 1 不脉冲，窗口 2 脉冲，使用相同配置和过滤。参考[乐鑫 HAL 的独立复位接口](https://github.com/espressif/esp-idf/blob/v5.5.1/components/hal/esp32c6/include/hal/modem_syscon_ll.h#L170-L174)。它说明如何控制该复位线，不能证明一次复位足以启动解调器。测试步骤和电源约束见[板级说明](../../boards/xiao-c6/PORT.md)。
- [板级接收](../../boards/xiao-c6/src/port/wifi/rx.rs)检查本地地址链和保护区。指针不符时不解析。固定数组交给[安全 Rust 接收函数](../../rt/src/c6_wifi.rs)，按同一描述符记录归还、长度、原始 FCS、帧种类、宣告信道和目标匹配。错误 FCS 仍保留已知长度，禁止分类或计为匹配。候选描述符与封装格式尚缺真实归还验证。
- 主机先保存冻结的统计投影，再做队列和帧审计。前段日志便于定位失败，缺失结尾时整轮不通过。仅目标网络名通过本机 USB 输入，禁止传密码。统计结果不带网络名或原始帧。

## 统计字段的依据与限制

本地静态核对 [esp-wifi-sys-esp32c6 0.4.0](https://crates.io/crates/esp-wifi-sys-esp32c6/0.4.0) 的 libpp.a，SHA-256 为 `4be44aeb1df591f15ca711fa09ffb9c39cb3f46b139545c9043bbc40fa31f0d6`。交叉核对 hal_debug.o 中 dbg_read_rx_count 两次打印的参数顺序和 esp_test_get_hw_rx_statistics 的字段宽度。下列对应关系为候选解释，未得到独立芯片规范或受控信号源确认。没有运行、链接或提交该库。

| 顺序 | MAC 偏移 | 取值位数 | 候选含义 |
| --- | --- | --- | --- |
| 0 | 0x310 | 低 10 | BRX 增益错误 |
| 1 | 0x314 | 低 10 | BRX 错误 |
| 2 | 0x318 | 低 10 | NRX 错误，另读位 16 观察错误选择控制 |
| 3 | 0x31c | 低 10 | NRX 中止 |
| 4 | 0x324 | 低 10 | NRX 基带关闭 |
| 5 | 0x30c | 低 16 | MPDU。历史 PATH 读的是高半字，对应频偏相关量 |
| 6 | 0x380 | 低 16 | 接收结束 |
| 7 | 0x358 | 低 16 | FCS 错误 |
| 8 | 0x360 | 低 16 | 缓冲区已满 |
| 9 | 0x35c | 低 16 | FIFO 溢出 |

参考初始化对 MAC 0x308 位 1 有写入，统计清除路径涉及同一字的位 0 和 0xc00 位 16。尚未证实位 1 的独立语义、计数默认使能或读取副作用。本版仅记录控制投影，不写这些位。两次读数不一致或控制变化时标为 ambiguous。重复读数一致且前后不同只标为 changed。相同端点不能排除回绕、停计、读取清零或漏采。计数变化不能证明物理同步、确定丢帧原因或归属目标路由器。

## 可重现实验

1. 工作区执行 `cargo test --workspace --locked --offline --release` 和 `cargo clippy --workspace --all-targets --release --locked --offline -- -D warnings`。290 项测试通过，包括截断、损坏、错误所有权和重复读数不一致。原生与 WASM 的 97 条输出相同，另执行 26 项 WASM 测试。ARM、WASM、Linux、macOS 目标交叉检查通过。
2. 使用板级工具链构建普通版、sync6-lab 和 S3。C6 拒绝 12 种冲突组合。核对 C6 依赖树及 ELF，未见厂商无线库。这里的 [SHA-256](builds.txt) 仅标识本地构建。
3. [Lean 4.19.0](../../formal/SLOS.lean) 配合 mathlib4 提交 c44e0c8ee63ca166450922a373c7409c5d26b00b，490 项公理依赖检查通过。新增八项涉及双读编码、记录范围及唯一性、重复读数、供电投影、回绕反例、描述符与帧边界。证明只覆盖模型。
4. [MCP](../../mcp/README.md) 新工具 `slos_c6_boundary` 仅处理四组三行汇总。用合成行验证不确定标志和变化标志。未提供 `rx_v52` 实测记录。

**English** · Offline only. The new C6 path checks one retired descriptor and distinguishes PHY and MAC counter projections. No live result or synchronization claim.

**日本語** · オフライン検証のみです。返却された記述子の検査と受信統計の分類を追加しました。実機での同期や受信は未確認です。
