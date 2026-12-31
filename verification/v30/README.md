# SLOS 0.0.30 · 2027-01-01

**rf=0。** 在 XIAO ESP32-C6 上，同一数字采集配置下，滤波器全阻带网格峰值由 8.47% 降至 4.05%。实机完成了四批连续读回与缺口两侧的核验。独立接收触发对照仍没有观察到估计器完成。没有独立可控射频源及外部时频参考，不能把来源 15 的变化归因到天线。

C6 与 S3 只通过 ROM 加载 Rust RAM 镜像。未写 Flash，未设定射频频道、发射、校准或调用二进制 PHY。C6 实验在独占启动阶段使用固定接收配置。每次按[板级规程](../../boards/xiao-c6/README.md)重新装载，并按[协议](../../boards/xiao-c6/PORT.md)核验。[镜像摘要](images.txt)记录参与验收的 ELF。两个独立启动使用相同的交接镜像。

## 双核交付与时限

沿用 [0.0.29](../v29/README.md) 的来源 15、分频 3、64 KiB 双区、保护标记、1,024 字输出步长、四槽队列、八组配置和 832 µs 预算。每组内部连续，组间停机复位。表中为八组相加，两次读取冻结报告仅计一次，不含另行运行的合成对照。

| 启动 | 段数 | 数字字数 | 合计 µs | 生成对数 | LP 确认 | 丢弃 | 峰值 µs | 最小余量（字） |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [第一次](c6-handoff.txt) | 4,352 | 58,005,667 | 3,625,364 | 56,640 | 56,432 | 208 | 785 | 732 |
| [第二次](c6-repeat.txt) | 4,352 | 58,005,552 | 3,625,358 | 56,640 | 56,432 | 208 | 785 | 732 |

- 共 116,011,219 字，双核确认 112,864 对。每次前六组无丢弃。末两个压力组各暂停一次，每次丢弃组内序号 3,385 至 3,488 的 104 对，从 3,489 恢复。两次启动共四处缺口，合计丢弃 416 对。批次入队峰值 12 µs。
- 初版 128 字路径在四个变化组的首段均用时 840 µs，错误 5 中止。随后只在两路变化已确认、分组完整时展开逐字路径，保留格式检查、累加、回填和保护区核对。原型失败结果未计入上表。最终峰值比上版多 2 µs，余量按数字写入速率 16 字/µs 折合约 45.75 µs。实测不等于最坏情况证明。
- 每轮主机在 20 秒窗口中一次性核对 64 批。8 个数字组的末四批共 416 对，6 个合成组末四批共 312 对，另有两次缺口前后各两批合计 104 对。每次共 832 对，其中 520 对来自数字采集。所有窗口均是对应交付量的子集。合成对照每轮共生成并交付 624 对。
- HP 为每批登记序号和起止摘要，LP 逐批重算，出现错误中止。压力窗口由 LP 在确认前归档，主机核对跳号位置和恢复后首批。提前与重放均被拒绝。[另一次启动](c6-expiry.txt)读完两份 48 行报告后等待 21 秒，过期请求被拒绝。只限可信本地 USB。仅能一次性回读固定窗口，尚未验证持续向外流送。
- 公开检查点包含压力窗口的序号、长度和摘要。离线可核对相邻批次衔接、缺口范围、两核终值、数字对照和后续 D0 记录。检查点首尾状态没有外部见证。私有 C6F 数据与原始采集均未入库。主机基于给定批前状态核对内容，公开日志无法独立还原有效载荷或证明物理来源。

## 频率响应

[独立设计程序](design.rs)拟合连续矩形窗近似，按直流约束量化。[离散测试](../../rt/tests/prefilter.rs)直接代入量化系数，包含每 128 字的积分。49 个抽头每 8 组输出一对，单次舍入，平局远离零。等效长度 6,272，群时延 3,135.5 个输入位置。首组延拓影响前六对。频率按输出率归一化，幅度按直流归一化。

| 范围 | 指标 | 0.0.29 | 0.0.30 | 新峰值位置 | 新限值 |
| --- | --- | ---: | ---: | ---: | ---: |
| 0–0.2 | 通带最大绝对幅度误差 | 0.000776415 | 0.000685735 | 0.2 | 0.0015 |
| 0.8–3.2 | 近端阻带最大幅度 | 0.000462272 | 0.000548249 | 2.225 | 0.001 |
| 0.8–512 | 全阻带最大幅度 | 0.084674468 | 0.040533470 | 7.6255 | 0.042 |

步长 1/2,000，跳过过渡带。去除线性相位后实响应的二阶导数上界取 (2π × 3135.5 / 1024)² × 21396 / 16384。线性插值余项不超过该上界乘步长平方再除 8，约 0.000015106。三个峰值加此余项均通过。通带残余相位实测小于 10⁻⁹ rad。未对浮点误差做形式化区间验证。全带最坏残留幅度相对下降约 52.1%，近端峰值有所增加，128 字分组产生的镜像仍然存在。

以下为每组 400 码幅度、64 级相位表数字输入的第 96 项（从零开始），含量化及舍入。主机按[连续索引](../../rt/src/prefilter.rs)做标量卷积。每个频点比对全部 104 对的摘要和末四批的实际结果。特定频点退步仍需保留，不能将全带峰值的改善外推到所有频率。

| 相对频率 | 0.0.29 幅度 | 0.0.30 幅度 | 新版合成参考坐标 |
| ---: | ---: | ---: | ---: |
| 0 | 1 | 1 | (409600, 0) |
| 0.25 | 0.987506 | 0.987939 | (−400280, 59375) |
| 0.5 | 0.438778 | 0.448419 | (178167, −44632) |
| 1 | 0.000440787 | 0.000167107 | (−62, 29) |
| 1.5 | 0.000203048 | 0.000111050 | (38, −25) |
| 2.25 | 0.000097289 | 0.000517129 | (125, −171) |

## 接收触发结果

原有每次启动 40 次估计超时，采集期间每组四次交接观察也未见完成。新加 8 次 C6T，在原有测量结束后执行，不计入处理峰值。每次启动 6 次强制接收模式下的固定脉冲均有置位和清零回读，另有 2 次不写脉冲的对照。两次启动共 16 个窗口，每窗 2,001–2,002 µs、轮询 1,663–1,666 次。完成位始终未见置位，监视值 127，七个结果字段无活动，恢复核对通过。[独立总线实验](c6-bus.txt) 32 窗中 8 窗有变化，32 次估计超时。

现有证据支持把该位作为参考实现的轮询退出条件。寄存器使能回读、复位掩码为零及数字写指针前进，均不能证明估计器时钟实际到达、输入有效或短脉冲未被遗漏。固定脉冲在这些条件下不足以使其完成。尚缺少独立物理输入和可验证的有效信号。

## 回归与复算

- [C6 D0 长测](c6-soak.txt) 2,048 帧、65,536 样本，首帧建立基线后 LP 复算 65,504 个，零缺口。[看门狗](c6-stall.txt)约 969 ms 后复位。[C6](c6-final.txt) 和 [S3](s3-final.txt) 最后均通过普通 RAM 镜像复测。
- S3 [常规](rate.txt)交付 35,328 对，零丢弃。[过载](rate-pressure.txt)六处缺口，交付 34,264 对，丢弃 1,064 对。五种关闭对照无非请求输出。[长测](s3-long.txt) 34,816 个编号请求全部确认，另有[五轮复测](s3-rounds.txt)与[突发压力](s3-burst.txt)。
- S3 首轮合成测试在版本行后收到意外记录，原因未确定。保持 ELF 哈希相同，将装载后等待时间从 120 ms 改为 40 ms 后[重测](vectors.txt)通过 97 组，峰值 602 µs，零超期。板端、原生和 WASM 规范文本 SHA-256 均为 `c3077ef0c128f433d997e9ac738e13afa559adab7298bc29554595f68a665360`。
- 工作区 release 195 项测试，另测 GP 三种特性组合。格式、Clippy、两板镜像重建与实验模式冲突拒绝。默认可移植成员交叉构建 wasm32、Thumb、Linux x86_64 和 macOS AArch64。六项 MCP 工具通过 stdio 验证，Skill 通过本地校验。
- [Lean 4.19.0](../../formal/SLOS.lean) 与 mathlib4 `c44e0c8ee63ca166450922a373c7409c5d26b00b`，290 项公理报告，无 sorryAx。新增 15 项覆盖系数、界限、相位、预热、索引、偏置、布局、窗口和恢复范围。证明不涉及编译结果、硬件时序、浮点扫描或射频归因。

在仓库根目录用 PowerShell 7、Rust、wasm32-unknown-unknown 和 Node 复算。最后应打印 112864。WASM 重放公开汇总与人工构造的批次测试。

```powershell
cargo test --locked --workspace --release
cargo test -p slos-rt --locked --release --test prefilter --test relay -- --nocapture
rustc --edition=2024 -O verification/v30/design.rs -o target/design30.exe
./target/design30.exe
cargo build -p slos-rt --locked --release --target wasm32-unknown-unknown --target-dir target/v30/host
$out="target/v30"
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
    for log in [include_str!("../../verification/v30/c6-handoff.txt"),include_str!("../../verification/v30/c6-repeat.txt")] {
        let r=slos_rt::relay::multi(log.lines().skip(1).take(48)).unwrap();
        assert_eq!(r.synthetic,624);
        total+=r.received;
    }
    total
}
'@
[IO.File]::WriteAllText((Join-Path (Get-Location) "$out/check.rs"),$source+[char]10+$entry)
rustc -A dead_code --edition=2024 --target wasm32-unknown-unknown --crate-type cdylib -O -C panic=abort --extern "slos_rt=$lib/libslos_rt.rlib" -L "dependency=$lib/deps" "$out/check.rs" -o "$out/check.wasm"
node -e "const w=new WebAssembly.Instance(new WebAssembly.Module(require('fs').readFileSync('target/v30/check.wasm')));const n=w.exports.check();console.log(n);if(n!==112864)process.exit(1)"
```
