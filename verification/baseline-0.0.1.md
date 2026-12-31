# SLOS 0.0.1 · 实板验证记录

2026-12-31 · Seeed XIAO ESP32-S3 rev 0.2 · native USB · Windows x86-64

[20 轮原始探测输出](xiao-s3.txt) · [主机测试源码](https://github.com/spacelibres/SLOS/blob/2a71ade7f90dd7e9d25153c572f2ab1db2727da0/probe/src/main.rs) · [复现步骤](https://github.com/spacelibres/SLOS/blob/2a71ade7f90dd7e9d25153c572f2ab1db2727da0/boards/xiao-s3/README.md)

| 检查 | 本次观测 |
| --- | --- |
| 运行核心 | HELLO 报告 GP 0，采集记录报告 RT 1，两侧均用实际 Cpu::current() |
| 20 轮串口检查 | 每轮 7 次拒绝，再次查询 HELLO 成功，共 140 次拒绝 |
| 主机暂停读取 150 ms | 每轮进度差 150 至 151 次，过期记录均被拒绝 |
| 恢复后采集 | 每轮检查 200 条递增记录，共 4,000 条，允许序号缺口 |
| 固件统计 | 最后一条记录的峰值调度迟到 1 µs，漏调度周期数 0 |
| 单槽丢弃 | 最后一条序号 43,239，累计丢弃 38,974 次，包括主机空闲时间 |

调度迟到由固件对微秒时钟轮询计算，包含本轮测试前的开机时间。未使用外部逻辑分析仪，不能据此推断中断响应上限或硬实时保证。单槽只供低频抽查。满槽时仍执行 ADC 转换，丢弃新发布的数据并计数。D0 悬空，未验证电压精度、射频或无损传输。20 轮使用同一次 RAM 启动，记录为每轮摘要。

Rust 1.99.1 host, Espressif Rust 1.100.0.0, esp-hal 1.3.0, espflash 4.7.0. The measured RAM ELF had SHA-256 `112b05f8c2bfbe69166955ece066885f1f628c22b976436b507dfc4de32891cc`. Build metadata and paths may change that digest. The binary and device IDs are excluded.

The [Lean model](https://github.com/spacelibres/SLOS/blob/2a71ade7f90dd7e9d25153c572f2ab1db2727da0/formal/SLOS.lean) checks eight properties of scheduling, admission, single-slot publication and freshness over abstract values. It does not establish Rust equivalence, weak-memory correctness, timing or physical isolation. Host tests include a 50,000-record two-thread exercise, fault injection, API compile failures and a Cargo dependency check. Only the XIAO ESP32-S3 was tested on actual target hardware.
