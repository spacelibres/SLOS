# SLOS 0.0.27 · 2027-01-01

**rf=0。** Seeed XIAO ESP32-C6 在独占启动实验中边采集边交接两块 SRAM，逐字验证并求和。交接期间没有把 IQ 流交给另一个核或主机。数据的物理来源、模拟带宽与真实采样率仍未校验。两块板使用 ROM 加载的 Rust RAM 镜像，无 Flash 写入、调谐、发射、厂商 PHY 库或射频校准命令。

## C6 实验

依据[操作流程](../../boards/xiao-c6/README.md)与[寄存器和报告格式](../../boards/xiao-c6/PORT.md)，独立加载相同的 [handoff 镜像](images.txt) 两次。每次启动执行 6 组独立的采集，组间停机复位，读取两遍冻结报告，随后执行 D0 审计。各组时长之和不能当作单个连续窗口。

| 读回 | 段数 | 总字数 | 交接计时合计 µs | 处理峰值 µs | 最小余量（字） |
| --- | ---: | ---: | ---: | ---: | ---: |
| [首次合格](c6-handoff.txt) | 2,304 | 30,697,116 | 1,918,577 | 778 | 846 |
| [再次合格](c6-repeat.txt) | 2,304 | 30,697,334 | 1,918,592 | 778 | 847 |

- 每轮有 2,298 次运行中切换和 6 次末段停机。每段 13,316 至 13,335 字。按约 16 字/µs 的数字游标斜率，最小剩余 52.875 µs。耗时峰值与余量取自不同测点。此值只反映两次试验，没有最坏执行时间保证。
- 两轮中 70、85 两组均为全零，77、83 两组均为固定非零。79 和 80 各自连续 1,024 段，约 853 ms，均有两路变化，分别跨过 832 圈。每组完整输出 13,323 对 1,024 点和，末尾保留不足一组的计数后丢弃。两次启动的 79、80 相邻和分别变化 13,322、13,321 次及 13,322、13,322 次。不能凭变化量或地址连续性归因于天线。
- 两轮共 24 次估计器操作均在 2 ms 附近超时，包括 4 组长时间活动之后。结果表明仅延长数字采集再触发估计器不足以使其完成。尚未确定原因。[独立总线对照](c6-bus.txt) 32 窗共 81,920 字，其中 8 窗有双路变化，估计器同样未完成。
- 每轮之后分别收到 65,536 个 D0 样本，无序号缺口，主机独立复算后 65,504 个样本的 LP 摘要。此路径与前面的 1,024 点和互相独立。[看门狗复位](c6-stall.txt) 968 ms。[普通模式长测](c6-soak.txt) 和 [最终检查](c6-final.txt) 通过。

## 开发中未通过的试验

1. 先试字段 4 切至 8，指针推进但在预留范围内只找到第一块的写入。未知第二次选择是否写到了预留区外，未对该范围外内存做验证。另一轮按相邻 64 KiB 区推断未取得有效报告。改为停机后扫查全部预留字，字段 2 和 4 对应起址实际相隔 128 KiB。最终镜像禁止选择 8。仅作开发记录，早期探索不计入通过轮次。
2. 目标 10,240 字时，仅检查并回填标记的峰值曾为 610 µs。显式八字写回降至 418 µs。加入连续求和后约 675 µs，首段就触发时限错误。改用 13,312 字并重新验证处理及交接时限，未放宽逐字检查。
3. [一次 C6 拒收记录](c6-rejected.txt)的 2,048 帧对应 2,049 个排空块，发生在交接实验后的 D0 读出。未确定具体竞态，判据仍要求相等。另有 S3 压力测试报 `excess loss intervals`，一次合成测试收到版本行后报 `unexpected tone`，均未取得可验收的完整记录。独立重载复测通过。不能据此推断长时间运行的失败率为零。

## S3 回归

[普通交付](rate.txt) 35,328 对全部到达。[六次暂停](rate-pressure.txt) 收到 34,272 对，1,056 对丢失，六段缺口可核算。关闭、超时、提前、重复与迟到请求的拒绝检查分别见 [closed](rate-closed.txt)、[timeout](rate-timeout.txt)、[early](rate-early.txt)、[duplicate](rate-duplicate.txt)、[late](rate-late.txt)。[长测](s3-long.txt) 34,816 个编号逐条确认。[恢复普通镜像](s3-final.txt)。

## 软件与形式验证

- Windows 原生工作区 release 测试 184 项通过。另测 GP 三种特性组合、两板镜像重建哈希、严格 Clippy 和互斥配置。裸机 ARM、Linux x86_64 和 macOS arm64 仅交叉构建。S3 [97 个合成用例](vectors.txt) 共 1,552 段，峰值 602 µs。板端、Windows、Node/WASM 的 VECTOR 行 SHA-256 均为 `c3077ef0c128f433d997e9ac738e13afa559adab7298bc29554595f68a665360`。
- [Lean 4.19.0](../../formal/SLOS.lean) 使用 mathlib4 `c44e0c8ee63ca166450922a373c7409c5d26b00b`，253 项公理报告，无 sorryAx。新增 11 项涵盖地址区间、回绕计算、预算假设、累加与暂存界限。未证明实际硬件行为、射频来源或 Rust 到机器码的等价性。
- [MCP](../../mcp/README.md) 的 `slos_c6_verify({}).handoff_v27` 复算两份聚合记录。验证记录不含原始采样、硬件身份或固件。不能独立重放当时的物理输入。
- C6 的 [Rust 测试](../../rt/tests/handoff.rs) 与两次交接汇总还在 WASM 中单独执行。以下为仓库根目录的 PowerShell 复现步骤，需安装 WASM 目标和 Node。预期得到 61394450。

```powershell
cargo build -p slos-rt --locked --release --target wasm32-unknown-unknown --target-dir target/v27/host
$out="target/v27"
$lib="$out/host/wasm32-unknown-unknown/release"
$source=(Get-Content rt/tests/handoff.rs -Raw).Replace('#[test]','')
$entry=@'
#[unsafe(no_mangle)]
pub extern "C" fn check() -> u32 {
    damaged_banks_never_emit();
    scalar_reference_across_seams();
    let mut total=0;
    for log in [include_str!("../../verification/v27/c6-handoff.txt"),include_str!("../../verification/v27/c6-repeat.txt")] {
        let r=slos_rt::handoff::verify(log.lines().skip(1).take(6)).unwrap();
        assert_eq!(r[0],2304);
        total+=r[1];
    }
    total
}
'@
[IO.File]::WriteAllText((Join-Path (Get-Location) "$out/check.rs"),$source+[char]10+$entry)
rustc --edition=2024 --target wasm32-unknown-unknown --crate-type cdylib -O -C panic=abort --extern "slos_rt=$lib/libslos_rt.rlib" -L "dependency=$lib/deps" "$out/check.rs" -o "$out/check.wasm"
node -e "const w=new WebAssembly.Instance(new WebAssembly.Module(require('fs').readFileSync('target/v27/check.wasm')));const n=w.exports.check();console.log(n);if(n!==61394450)process.exit(1)"
```
