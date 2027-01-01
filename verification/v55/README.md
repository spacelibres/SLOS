# 0.0.55 · C6 接收分频与粗调读回

**离线验证。没有加载固件，没有新的无线接收记录。** 此处的赫兹数来自候选模型。没有实测天线频率、振荡器锁定或接收灵敏度。此前的零归还原因仍未确定。

## 为什么重算

[旧模型](../v35/README.md)使用 0x63.4 和 .5 两个字节。[社区实验表 6-37](https://github.com/simantic-dev/esp-open-radio/blob/main/docs/open-phy-register-map.md#L2561-L2584)在经过厂商初始化、发出测试音的条件下测过这两个字节的权重。它没有验证本板纯 Rust 冷启动的接收频率，也没有测定最低三位的精确权重。

只读核对 [Espressif ROM 调试 ELF](https://github.com/espressif/esp-rom-elfs) 中的 rom_rfpll_set_freq、write_rfpll_sdm、read_pll_cap、write_pll_cap、wait_rfpll_cal_end，以及 [C6 参考归档](https://crates.io/crates/esp-wifi-sys-esp32c6/0.4.0) 的 ram_rfpll_set_freq、phy_rfpll_set_freq_offset 和 ram_set_chan_freq_sw_start。文件 SHA-256 分别为 `788e1d38724aeb8fd974fa10c4a7b089c02627d35342ce84b9e0b12b239f3551` 和 `5ebda577864f5e90a34d90317360a5957d6c5ba133446461d697d65297caf04e`。没有调用、链接、复制或发布厂商无线实现。

两套计算都把最低三位单列。ROM 写路径将其放在 0x63.6，0x63.3 至 .5 存放更高的位。用标称 40 MHz 晶振、.3 为 8、无频率修正，令 w 为 .4 与 .5 组成的 16 位字，t 为 .6 的三位值。候选频率为 2400000000 + 60000000 × (8w + t) / 524288 Hz。下列三行使用不同假设。

| 对象 | w | t | 模型频率相对 2437 MHz |
| --- | --- | ---: | ---: |
| 旧日志的两字节近似 | 0x9DDE | 忽略 | +122.07 Hz |
| 同一历史配置的完整字段 | 0x9DDE | 7 | +923.16 Hz |
| 本版 sync6 保留最低三位 | 0x9DDD | 7 | +7.63 Hz |

选择最近的可表示值后，复位字 0xDDDD 只需改变高字节的一位。板级只写 0x63.4，恢复时也只写该字节。没有复制参考实现中的使能切换、振荡器搜索、校准和混合收发操作。实际是否生效待测。其余历史实验继续使用旧分频字，保留旧 DIV 格式。

## 从历史记录中能确认什么

[回归测试](../../rt/tests/c6_divider_history.rs)读取 v35 至 v51 共 39 个包含 SYN 行的文件，审计 78 个开启窗口的 312 个快照。按 0x62.5 加上 0x62.7 位 2 作为第九位，所有读回码都是 172。该数值不能证明搜索成功、锁定或调谐失败。历史记录没有保存 0x62.1 和 .2，无法判定控制码与读回码的关系。MCP 将历史控制值和实测赫兹保留为空。

候选控制码使用 0x62.1 和 0x62.2 位 4。新固件在 RX 停止时只读，不根据读回码修改控制值。0x62.7 位 1 参与参考校准等待，0x600a00cc 位 8 参与另一条硬件设频路径的等待。两者都不能单独判为本振锁定。参考[社区对 0x62.7 与 .12 的观测](https://github.com/simantic-dev/esp-open-radio/blob/main/docs/open-phy-register-map.md#L2454-L2475)。

## 复核与边界

- [运行时模型](../../rt/src/c6_synth/divider.rs)、[独立计算和拒绝测试](../../rt/tests/c6_divider.rs)、[板级流程](../../boards/xiao-c6/PORT.md)。执行 `cargo test --release --locked --offline -p slos-rt --test c6_divider --test c6_divider_history --test c6_synth`。独立 Q20 算法核对全部 524288 种组合，测试单比特读数损坏、全一失败标记、跨阶段变化和新旧报告混用。
- 工作区 302 项测试、Clippy、35 项 WASM 测试通过。97 条原生和 WASM 结果一致。ARM、WASM、Linux、macOS 目标检查及 S3 构建通过。C6 [四种本地构建](builds.txt)通过，12 种冲突组合被拒绝。依赖树和镜像符号检查未发现厂商无线库。七个本地 MCP 工具通过。
- [Lean 4.19.0 和 mathlib4](../../formal/SLOS.lean) 使用 mathlib4 提交 c44e0c8ee63ca166450922a373c7409c5d26b00b。507 项公理依赖检查通过，新增 6 项覆盖最近值、误差、字节、舍入、粗调码与重复读取的数学模型。
- 原 0.0.53 的只收和 0.0.54 的纯数字实验保留各自镜像与授权边界。本版不替换此前待测的镜像，不新增任何实测结论。

**English** · The revised channel 6 model includes the three retained low bits. One byte changes. A sweep and a replay of 39 earlier records passed. No live verification or lock claim.

**日本語** · 下位 3 ビットを残して分周値を再計算し、変更を 1 バイトに限定しました。過去の 39 記録を再検証しました。実機の周波数と受信は未確認です。
