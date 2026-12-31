# SLOS 0.0.29 · 2027-01-01

**rf=0。** Seeed XIAO ESP32-C6 上验证了数字采集、抽取前滤波、双核交付与限时读取。来源 15 的变化还不能归因到天线。两块板均通过 ROM 只加载 Rust RAM 镜像，未写 Flash，无二进制 PHY、发射、调谐或校准。未使用独立受控射频源或外部时频参考。

## C6 双核实测

依照[板级步骤](../../boards/xiao-c6/README.md)两次独立加载[同一镜像](images.txt)。每次启动都对 8 组数字采集分别复位，按 70、77、79、80、83、85、79、80 的顺序运行。时间和字数为各组之和，中间有停机，不能视为一段连续流。每组内跨区段保持滤波状态。冻结报告各读两遍，重复读取不增加样本量。[字段与流程](../../boards/xiao-c6/PORT.md)给出协议和单位。

| 启动 | 段数 | 数字字数 | 合计 µs | 生成对数 | LP 确认对数 | 主动过载丢弃 | 峰值 µs | 最小余量（字） |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [第一次](c6-handoff.txt) | 4,352 | 57,999,323 | 3,624,968 | 56,634 | 56,426 | 208 | 782 | 777 |
| [第二次](c6-repeat.txt) | 4,352 | 58,000,068 | 3,625,015 | 56,636 | 56,428 | 208 | 783 | 774 |

- 共 115,999,391 字，LP 确认 112,854 对，不含合成对照。每轮前六组无丢弃。末两组分别让 LP 暂停，每组四槽填满后各丢 104 对，组内序号 3,384 至 3,487，均从 3,488 恢复。两轮共丢 416 对。摘要只覆盖已交付的序号和值。入队耗时最大 11 µs。
- 首版 FIR 首段用时约 846–847 µs，超过 832 µs 预算，触发错误 5，中止。该失败镜像未纳入统计。优化为常量对照逐字验证后乘长度求和，变化组找到两路变化见证后省去多余位运算，保留每字格式、标记还原、累加及保护区检查。[对照测试](../../rt/tests/prefilter.rs)验证变化见证、跨边界及后续坏字拒绝。最终最小余量按实测约 16 字/µs 折算为 48.375 µs。峰值和余量仅覆盖本次负载，不能证明最坏执行时间。
- 原有前后基线及三项对照每次启动共 40 次超时。新增 C6K 在数字写入已启动时触发估计器，16 组各观察四次，跨度 3,330–3,332 µs。写入与触发保持，完成位均为零，七个结果字段无变化，恢复回读通过。离散观察可能漏掉短脉冲，时钟寄存器回读不能确认内部时钟实际到达。独立 [bus-lab](c6-bus.txt) 32 个窗口中有 8 个变化，32 次估计均超时。

## 抽取前的响应

[设计程序](design.rs)以连续矩形窗近似值拟合权重。[离散验收](../../rt/tests/prefilter.rs)直接使用量化系数，包含 256 字积分。25 组对称权重总和 8,192，绝对值和 10,692，每 1,024 字输出一对。使用[整型实现](../../rt/src/prefilter.rs)进行一次舍入。等效长度 6,400，稳态群时延 3,199.5 个输入位置。仅按数字写入速率 16 字/µs 换算约 199.97 µs，不含传输。前六对含首组复制的历史。

下表的频率是相对输出率的倍数。幅度按直流归一化。网格步长 1/2,000，按输入奈奎斯特上限扫到 512。去除延迟后实响应的线性插值余项以二阶导数上界乘步长平方再除 8 估计，最多 0.00001572。三项网格峰值加此余项均低于阈值。浮点扫描未做区间算术证明，响应不包含最后的非线性舍入。

| 区间 | 指标 | 限值 | 网格峰值 | 出现位置 |
| --- | --- | ---: | ---: | ---: |
| 0–0.2 | 通带绝对幅度误差 | 0.0015 | 0.000776415 | 0.1675 |
| 0.8–3.2 | 近端阻带幅度 | 0.001 | 0.000462272 | 1.017 |
| 0.8–512 | 全阻带幅度 | 0.10 | 0.084674468 | 3.6235 |

通带去除群时延后网格残余相位小于 10⁻⁹ rad。0.2–0.8 是过渡带。256 字分组后发生的折叠无法靠后级权重撤销，最坏泄漏仍约 8.47%。

### 数字对照

每次停采后以 64 级相位表和幅度 400 码生成六组输入，每组 104 对，合计 624 对，与采集统计分开。主机按原始索引独立卷积，与板内双核终值和私有尾段比对。下表取[标量参考](../../rt/tests/relay.rs)从零计数的第 96 项，即末八对的首项。幅度按模长除以 409,600。旧版为矩形窗，取相同周期相位。

| 相对频率 | 0.0.28 | 0.0.29 | 新版参考坐标 |
| ---: | ---: | ---: | ---: |
| 0 | 1 | 1 | (409600, 0) |
| 0.25 | 0.900878 | 0.987506 | (−392359, 98288) |
| 0.5 | 0.637017 | 0.438778 | (162468, −76842) |
| 1 | 0 | 0.000440787 | (−121, 134) |
| 1.5 | 0.212349 | 0.000203048 | (−26, 79) |
| 2.25 | 0.100025 | 0.000097289 | (12, 38) |

1.5 倍点约 −73.85 dB。1 倍点已不再为零，整型功率 ppm 向下取整会掩盖小量。表中结果含波形表和整型量化，不能换算为实测射频选择性。

## 可复核范围

- 两次启动各有 38 行公开记录。[探针](../../probe/src/bin/slos-c6.rs)现场另核对一次 14 行私有尾段，数字采集 64 对，合成 48 对。提前与重复请求均被拒绝。[单独过期试验](c6-expiry.txt)在两次读取后等待 21 秒，同样被拒绝。恢复时因误选实验 ELF 被普通探针拒绝，核对普通 ELF 哈希后重新加载，最终两板正常。
- 公开文件只含统计和终值。离线可以检查结构、序号缺口、两核一致性、零值对照及合成重算。现场主机从 LP 提供的前缀状态重算末八步。没有公开私有尾段或原始流，无法由这些文件独立还原整段，亦不能验证物理来源或连续 USB 输出。
- [D0 长测](c6-soak.txt) 2,048 帧共 65,536 样本，首帧建立基线，LP 复算 65,504 个，未报缺口。[看门狗](c6-stall.txt)约 968 ms 复位。[C6 普通模式](c6-final.txt)与 [S3 普通模式](s3-final.txt)均已重测。
- S3 [常规](rate.txt)交付 35,328 对，无丢弃。[六次压力间断](rate-pressure.txt)交付 34,264 对，丢弃 1,064 对。五种关闭对照未见非请求输出。[长测](s3-long.txt) 34,816 个编号请求全部确认。另有[五轮复测](s3-rounds.txt)和[突发测试](s3-burst.txt)。[97 组合成向量](vectors.txt)峰值 601 µs，无超期。板端、原生和 WASM 的规范文本 SHA-256 同为 `c3077ef0c128f433d997e9ac738e13afa559adab7298bc29554595f68a665360`。
- 工作区 release 共 193 项测试通过，另测 GP 三种特性组合。格式、Clippy、两板镜像重建与混用实验模式拒绝检查通过。可移植默认成员在 wasm32、Thumb、Linux x86_64 和 macOS AArch64 交叉构建。MCP 六项只读工具通过 stdio，Skill 通过本地校验。
- [Lean 4.19.0](../../formal/SLOS.lean) 使用 mathlib4 `c44e0c8ee63ca166450922a373c7409c5d26b00b`。275 项公理报告，无 sorryAx。新增 12 项覆盖系数与界限、舍入、相位与对称、预热、镜像索引、偏置和尾段边界。抽象证明不涵盖 Rust 编译结果、硬件时序、模拟响应或射频来源。

## 本地复算

在仓库根目录使用 PowerShell 7，已安装 Rust、wasm32-unknown-unknown 和 Node。下列检查只使用合成输入与公开数据，最后应打印 112854。

```powershell
cargo test --locked --workspace --release
cargo test -p slos-rt --locked --release --test prefilter -- --nocapture
rustc --edition=2024 -O verification/v29/design.rs -o target/design29.exe
./target/design29.exe
cargo build -p slos-rt --locked --release --target wasm32-unknown-unknown --target-dir target/v29/host
$out="target/v29"
$lib="$out/host/wasm32-unknown-unknown/release"
$source=(Get-Content rt/tests/relay.rs -Raw).Replace('#[test]','')
$entry=@'
#[unsafe(no_mangle)]
pub extern "C" fn check() -> u32 {
    replay_blank_and_sequence_error();
    replay_stepped_tones();
    let mut total=0;
    for log in [include_str!("../../verification/v29/c6-handoff.txt"),include_str!("../../verification/v29/c6-repeat.txt")] {
        let r=slos_rt::relay::filtered(log.lines().skip(1).take(38)).unwrap();
        assert_eq!(r.synthetic,624);
        total+=r.received;
    }
    total
}
'@
[IO.File]::WriteAllText((Join-Path (Get-Location) "$out/check.rs"),$source+[char]10+$entry)
rustc --edition=2024 --target wasm32-unknown-unknown --crate-type cdylib -O -C panic=abort --extern "slos_rt=$lib/libslos_rt.rlib" -L "dependency=$lib/deps" "$out/check.rs" -o "$out/check.wasm"
node -e "const w=new WebAssembly.Instance(new WebAssembly.Module(require('fs').readFileSync('target/v29/check.wasm')));const n=w.exports.check();console.log(n);if(n!==112854)process.exit(1)"
```
