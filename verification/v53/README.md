# 0.0.53 · C6 末描述符与停收边界

**本版为离线验证。没有上板、发射、关联或新接收结果。** [0.0.51](../v51/README.md) 的两次最终实测仍是零归还。[0.0.52](../v52/README.md) 新增的数字基带对照随本次修正保留，尚待同一份修正版固件实测。

## 复现与修正

旧版要求区域寄存器同时包含完整的末描述符偏移。先将 [split_last_pointer](../../rt/tests/c6_wifi.rs) 放到旧逻辑上，第一槽与两槽归还的组合被拒绝。以第一组为例，LAST 为 0x20100，区域为 0x40800000，合成地址为 0x40820100。旧检查还要求区域本身等于 0x40820100。

本地只读核对 [0.0.52 所列同一份参考归档](../v52/README.md) 的 hal_mac_rx_get_last_dscr。它使用 MAC 偏移 0x08c 低 20 位和 0xc70 高 12 位。另见[社区 C6 寄存器表](https://github.com/mikroverk/esp32sim/blob/main/docs/wifi-c6-plan.md#L24-L55)。这是软件使用方式的证据，未验证具体芯片修订的全部硬件语义。没有运行、链接或提交该归档。本次修正能排除一种误拒，无法解释历史上 NEXT 没有移动的现象。

[运行时](../../rt/src/c6_queue.rs)与[板级代码](../../boards/xiao-c6/src/port/wifi.rs)按下表核对有限链。H 为所在组的首槽偏移 0x20100 或 0x40100。区域投影必须为 0x40800000。

| 归还数 | NEXT | LAST 低 20 位 | 事件并集 | 描述符及内容变化 |
| --- | --- | --- | --- | --- |
| 0 | H | 0 | 0 | 0 |
| 1 | H + 32 | H | 0x4000 | 0x11 |
| 2 | 0 | H + 32 | 0x4000 | 0x33 |

接收期间的离散队列投影 13、29、21 分别对应未见归还、部分推进、耗尽。允许跳过状态和最后一次轮询后的归还。回退或超过最终数量会使审计失败。只接受单独的成功事件是保守规则，事件合并或停收时清除指针仍可能造成漏计。停收后双读一致也无法单独证明 DMA 已经静止。见[板级时序](../../boards/xiao-c6/PORT.md)。

## 复核

1. `cargo test --workspace --release --locked --offline` 通过 294 项。`cargo clippy --workspace --all-targets --release --locked --offline -- -D warnings` 通过。对每个地址位、两组槽、非接收事件、错误归还、队列回退和损坏的 FCS 做回归。合成目标信标覆盖第一槽和第二槽。MCP 的测试仅在测试进程内构造末桶归还，未改动历史记录。
2. 28 项 WASM 测试通过，97 条原生和 WASM 输出一致。ARM、WASM、Linux、macOS 四目标交叉检查通过。S3、C6 普通和 sync6 固件构建通过，12 种冲突组合被拒绝。核验 C6 依赖和符号，未发现厂商无线库。[固件摘要](builds.txt)只标识本次本地构建。
3. [Lean 4.19.0 与 mathlib4](../../formal/SLOS.lean) 使用提交 c44e0c8ee63ca166450922a373c7409c5d26b00b。495 项公理依赖检查通过。新增 5 项自然数模型证明覆盖分段提取、等价条件、固定区域、槽位唯一性和非零偏移。实际 Rust 位运算由独立测试核对。证明不覆盖硬件时序或无线接收。
4. 本地 MCP 版本 0.0.53 的七个工具验证通过。`slos_c6_verify` 新增每窗 queue_completions，复核历史零归还。未生成本版射频报告。

**English** · Offline regression only. Reconstruct the last address from two fields and sample the queue after stopping RX. No live beacon or TX validation.

**日本語** · オフライン検証のみです。二つのフィールドから末尾アドレスを復元し、受信停止後にキューを再確認します。実機でのビーコン受信と送信は未確認です。
