# Changelog

## 0.0.2 · 2026-12-31

- 中文 · 系统定时器中断抢占组帧任务。新增硬件看门狗、短暂故障重试、离线锁定、协议 v2 数据帧及实板故障注入测试。当前只接收 D0 ADC，IQ 使用合成数据验证。
- English · Separate interrupt-driven sampling from frame assembly. Add watchdog gating, bounded retry, ABI 2 framed reads and isolated fault builds. I/Q tests use synthetic data.
- 日本語 · 割り込み取得とフレーム化を分離し、ウォッチドッグ、再試行制限、通信仕様 v2、障害試験を追加。実機は ADC、IQ は合成データです。

## 0.0.1 · 2026-12-31

- 中文 · 从 0.0.0 起建立独立工程。新增实时周期调度、通用服务监督、单向通信库、XIAO ESP32-S3 双核心 RAM 示例、主机验证工具与 Lean 4 规约。实测仅限 ADC 诊断。尚无射频接收或硬件权限隔离。
- English · Initial portable Rust executives, bounded one-way IPC, XIAO ESP32-S3 dual-core RAM example, native probe and Lean 4 contracts. ADC diagnostics only. No RF or hardware-enforced isolation.
- 日本語 · 周期実行、進行監視、単方向 IPC、XIAO ESP32-S3 用 RAM 実行例、検証ツール、Lean 4 仕様を追加。実測は ADC 診断のみ。無線受信とハードウェア分離は未実装です。
