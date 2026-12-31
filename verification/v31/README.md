# SLOS 0.0.31 · XIAO ESP32-C6 估计器时钟实测

2027-01-01 · [板级操作](../../boards/xiao-c6/README.md) · [寄存器、字段和判据](../../boards/xiao-c6/PORT.md) · [镜像 SHA-256](images.txt)

**结论**　开启 FE_CAL_160M 时钟后，硬件完成标志可重复出现，连空白配置也会完成。没有一个变化窗口在本次搜索范围内同时匹配两路和与能量。保留 `rf=0`。尚无独立信号源、频率或时间基准，也未测量辐射。不能确定天线来源、真实采样率、两路物理含义或同一样本序列。

## 时钟与数据分开验证

从[乐鑫 C6 HAL](https://github.com/espressif/esp-idf/blob/v5.5.1/components/hal/esp32c6/modem_clock_hal.c#L106-L112)找到两个 FE 时钟的关联。纯 Rust 驱动只改变时钟位。使用两次独立 ROM RAM 加载的相同 domain-lab 镜像，所有实验均未写 Flash、链接二进制 PHY、调谐、调用射频校准或发出发送指令。C6 芯片修订版 0.2。按[开关定义](https://wiki.seeedstudio.com/xiao_esp32c6_getting_started/)交替选择端口，外接口无已知输入。未测量开关隔离度。

每次启动 4 个阶段 × 4 种时钟状态 × 2 个长度 × 6 种配置，共 192 个窗口、1,572,864 个采集字。每个窗口附带关钟基准。冻结 576 行，主机读取两次并核对顺序、掩码、数据约束和恢复。下表只计同次写入观察，不把两次主机读取或额外基准算成独立重复。

| 指标 | [第一次](c6-domain.txt) | [第二次](c6-domain2.txt) |
| --- | ---: | ---: |
| 未使能、未强制 | 0/48 | 0/48 |
| 仅使能 | 48/48 | 48/48 |
| 仅强制 | 48/48 | 48/48 |
| 使能且强制 | 48/48 | 48/48 |
| 1024 字段首次完成，µs | 13–14 | 13–14 |
| 4096 字段首次完成，µs | 51–53 | 51–53 |
| 写入完成，µs | 103–105 | 103–105 |
| 变化窗口中至少一个偏移同时匹配两路和 | 0/48 | 3/48 |
| 再要求能量相符 | 0/48 | 0/48 |
| 只要求能量相符 | 14/48 | 8/48 |
| 固定窗口最坏单路均值误差，码 | 0.14537 | 0.13659 |
| 固定窗口最坏平均能量误差，码² | 17.760 | 22.0264 |

时序来自同一片上时基的软件轮询。写入和估计各自计时，估计计时起点晚 6–8 µs。关钟时估计轮询约 2 ms 超时。开钟后每次 144 个完成中，48 个为空白、48 个为恒定 −63、48 个变化。空白时结果寄存器保持零，非空时末三个寄存器发生变化且非零。撤除触发后完成位清零，两个时钟寄存器恢复原值。

恒定 −63 时，两路和的编码均为 −4,132,800 或 −16,519,104，能量编码分别为 1,017,056 和 4,065,248。符合长度字段加一、和乘 64、平方和除 8 向下取整的模型。这个直流对照排除了少一个样本，但不能区分前后偏移、交换通道或最近舍入。空白甚至不能区分长度。

[板上算法](../../rt/src/c6_domain.rs)逐字滚动搜索 0–1,024 的整数偏移。第二次启动的三个部分匹配均来自短窗口，分别有 1、2、1 个候选。两次实验的变化数据中，改用最近舍入、交换通道或少一个样本均无三量匹配。多候选搜索有碰撞机会，不能将部分吻合解释成同步。固定偏移 320 独立验收，最佳候选不能替代固定窗口。公开记录保留汇总，不能独立复原或重搜原始样本。

### 天线阶段的两路合计方差

单位码²。每格是 12 个完成且变化的窗口按 Q12 截断再平均，依次给出估计器和固定窗口。估计器按编码还原能量，最多缺少 7 个总能量单位。

| 开关位置 | 第一次 | 第二次 |
| --- | ---: | ---: |
| 板载 | 1.567 / 1.550 | 1.634 / 1.613 |
| 外接 | 1.593 / 1.582 | 1.552 / 1.557 |
| 外接 | 1.570 / 1.560 | 1.576 / 1.585 |
| 板载 | 1.565 / 1.588 | 1.591 / 1.611 |

两次切换的内外差异方向相反。单板、短时重复，阶段与时间相关，不能据此检出或排除射频输入。

## 双核与回归

- [交接一](c6-handoff.txt)与[交接二](c6-repeat.txt)分别处理 58,002,988 和 58,003,101 字，各 4,352 段，最慢段 787 和 788 µs，最小余量均为 692 字。每次仅使能时钟的 8 次触发都在四个检查点读到完成。每个检查点读的是同一次触发的状态。另有 40 次独立关钟对照超时。
- 每次产生 56,640 对，LP 收到 56,432 对，主动压力测试丢弃 208 对，合成对照 624 对另计。主机检查 64 批，416 对现场数据、312 对合成数据和 104 对恢复数据。恢复数据取自已交付部分。私有读回只允许一次，[等待 21 秒](c6-expiry.txt)后拒绝。只公开计数和检查点。
- [数字滤波回归](../../rt/tests/prefilter.rs)沿用 128 字分组和 49 抽头滤波器。全阻带扫描最坏幅度 0.04053347，出现在输出率的 7.6255 倍。扫描间隙上界 0.00001511。仍需考虑折叠泄漏。
- [总线旧条件](c6-bus.txt)仍为 32 次估计超时。[看门狗](c6-stall.txt)在 969 ms 后复位。[常规长测](c6-soak.txt)及四次主实验后均通过每次 2,048 帧 D0 核验。D0 与 FE 是两条独立路径。
- S3 的[正常速率](rate.txt)交付 35,328 对，零丢弃。[压力](rate-pressure.txt)记录 6 个缺口，共丢弃 1,056 对，交付 34,272 对。关闭、过早、重复、过晚和超时请求均验证静默。另有[五轮](s3-rounds.txt)、[突发](s3-burst.txt)和[长流控](s3-long.txt)回归，长流控确认 34,816 条。两板均以普通 RAM 镜像结束并[复查 C6](c6-final.txt)和[复查 S3](s3-final.txt)。
- [S3 实机向量](vectors.txt) 97 组，峰值 602 µs，零超期。与原生和 WASM 的规范文本 SHA-256 相同，均为 `c3077ef0c128f433d997e9ac738e13afa559adab7298bc29554595f68a665360`。

## 可复核范围

- [测试](../../rt/tests/c6_domain.rs)覆盖边界、相位、顺序、能量、错误长度、歧义、时钟和汇总篡改。首次篡改测试发现全段能量可通过过宽的上界。现按每个有符号 10 位值 t 满足 t² ≤ 511 × 512 − t 校验，另检验奇偶性及扣除候选后的剩余部分。硬件截断与精确软件统计分开检查。
- [Lean 4.19.0](../../formal/SLOS.lean) 使用 mathlib4 `c44e0c8ee63ca166450922a373c7409c5d26b00b`。307 项公理报告，无 sorryAx。新增 17 项涉及滑动更新、数值范围、能量上界、截断、长度、行布局和时间区间。属于抽象算术证明，不覆盖芯片语义、Rust 编译结果或物理来源。
- 原生工作区 200 项测试，另测 GP 功能组合。便携库交叉构建 wasm32-unknown-unknown、thumbv7em-none-eabi、x86_64-unknown-linux-gnu 和 aarch64-apple-darwin。板级检查包括互斥配置拒绝和 ELF 重建摘要比对。只读 MCP 的 `slos_c6_verify({}).domain_v31` 重放两次时钟和两次交接记录。

从仓库根目录用 PowerShell 7、Rust、Node 和已缓存的锁定依赖重放。最后的 WASM 函数检查时钟试验及交接并返回两次接收总数 112864。

```powershell
cargo test --locked --workspace --release
cargo test -p slos-rt --locked --release --test prefilter --test relay --test c6_domain -- --nocapture
cargo build -p slos-rt --locked --offline --release --target wasm32-unknown-unknown --target-dir target/v31/host
$out="target/v31"
$lib="$out/host/wasm32-unknown-unknown/release"
$source=(Get-Content rt/tests/relay.rs -Raw).Replace('#[test]','')
$source+=[char]10+"mod windows {"+[char]10+(Get-Content rt/tests/prefilter.rs -Raw).Replace('#[test]','').Replace('fn private_batch_replay','pub fn private_batch_replay').Replace('fn recovered_batches_must','pub fn recovered_batches_must')+[char]10+"}"+[char]10
$entry=@'
#[unsafe(no_mangle)]
pub extern "C" fn check() -> u32 {
    windows::private_batch_replay();
    windows::recovered_batches_must_straddle_the_reported_gap();
    replay_blank_and_sequence_error();
    replay_stepped_tones();
    let mut total=0;
    for log in [include_str!("../../verification/v31/c6-handoff.txt"),include_str!("../../verification/v31/c6-repeat.txt")] {
        let r=slos_rt::relay::online(log.lines().skip(1).take(48)).unwrap();
        assert_eq!(r.synthetic,624);
        total+=r.received;
    }
    for log in [include_str!("../../verification/v31/c6-domain.txt"),include_str!("../../verification/v31/c6-domain2.txt")] {
        let r=slos_rt::c6_domain::verify(log.lines().skip(1).take(576)).unwrap();
        assert_eq!(r.completions,[0,48,48,48]);
        assert_eq!(r.varying,48);
        assert_eq!(r.exact,0);
    }
    total
}
'@
[IO.File]::WriteAllText((Join-Path (Get-Location) "$out/check.rs"),$source+[char]10+$entry)
rustc -A dead_code --edition=2024 --target wasm32-unknown-unknown --crate-type cdylib -O -C panic=abort --extern "slos_rt=$lib/libslos_rt.rlib" -L "dependency=$lib/deps" "$out/check.rs" -o "$out/check.wasm"
node -e "const w=new WebAssembly.Instance(new WebAssembly.Module(require('fs').readFileSync('target/v31/check.wasm')));const n=w.exports.check();console.log(n);if(n!==112864)process.exit(1)"
```

**English** · The FE clock controls separated completion from input activity in two independent RAM boots. All 288 clocked trials completed, including 96 blank controls. None of the 96 changing windows reproduced both sums and energy at any tested offset. No calibrated RF or sample identity claim.

**日本語** · 2 回の RAM 起動でクロック有効時の 288 区間すべてが完了し、うち 96 区間は空白でした。変動した 96 区間では、調べた範囲内で両レーンの和と電力が同時に一致した例はありません。サンプルの同一性も RF 由来も未確認です。
