# SLOS 0.0.28 · 2027-01-01

**rf=0。** XIAO ESP32-C6 在启动实验中把分组和从 HP 交给 LP，能核对交付、主动暂停、丢弃与恢复。LP 在板内检查并汇总，不向 USB 输出实时 IQ。未接入独立受控射频源和时频参考。两块板均通过 ROM 加载 Rust RAM 镜像，未写 Flash，未调谐、发射、执行校准或调用二进制 PHY。

## C6 实际交付

按[板级流程](../../boards/xiao-c6/README.md)分两次加载[同一镜像](images.txt)。[报告格式、时序和寄存器](../../boards/xiao-c6/PORT.md)给出四类记录的解释。每次读取两遍冻结记录，随后独立执行 D0 长测。两次读取不增加样本量。

| 独立启动 | 采集段数 | 总字数 | 合计 µs | 生成对数 | LP 确认对数 | 主动过载丢弃 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [第一次](c6-handoff.txt) | 4,352 | 58,006,976 | 3,625,448 | 56,645 | 56,437 | 208 |
| [第二次](c6-repeat.txt) | 4,352 | 58,006,976 | 3,625,449 | 56,645 | 56,437 | 208 |

- 每次启动的前六组共生成 29,987 对，无丢失，队列峰值一槽。70、85 均为零，77、83 均为固定非零。79、80 各持续约 853 ms，1,024 段均有两路变化。合计时间不代表单次连续运行时长。多组计数相等，变化组的摘要在两次启动间不同。
- 最后两组分别重复 79 和 80。每组 1,024 段中 1,016 段进入 LP。第 257 至 268 段暂停消费，四槽排满后拒收八段。每组生成 13,329 对，交付 13,225 对，丢失本组第 3,385 至 3,488 对，第 3,489 对恢复。两核独立记录了缺口与摘要。序号跳过拒收数据。没有补零或重发。
- 入队耗时峰值 11 µs，整段处理峰值 791 µs，相比 [0.0.27](../v27/README.md) 增加 13 µs。两次构建的峰值差不能完全归因于入队。最小余量 639 字，按观测到的数字游标速率约为 39.94 µs。它不是最坏时限保证。
- 前后两次基线与三项额外对照均未见估计器完成，每次启动共 40 次超时。增加等待时间、延迟触发或改变积分长度均不足以解决。回读仅表明配置字段保持预期，不能据此认定实际时钟已到达估计器。

## 独立数字对照

每次启动在采集停机后生成 6 组数字输入，共 624 对额外输出，不计入上表。板上按实际环尾、分段和队列路径处理。主机用[逐样本参考实现](../../rt/src/relay.rs)重算所有合成输出对的滚动摘要并比较 HP 与 LP。可重算全零组，真实非零组仅能核对两个已报告的摘要和统计量。摘要用于发现错误，不提供身份认证。

| 输入频率 / 输出率 | 首组归一化幅度 | 相对直流 |
| ---: | ---: | ---: |
| 0 | 1.0000 | 0 dB |
| 0.25 | 0.9009 | −0.91 dB |
| 0.50 | 0.6370 | −3.92 dB |
| 1.00 | 0 | 数字零点 |
| 1.50 | 0.2123 | −13.46 dB |
| 2.25 | 0.1000 | −20.00 dB |

幅度为首个 1,024 点复数和的模除以 409,600，采用 64 级相位的离散输入。1.50 和 2.25 倍输出率的分量仍能折叠到输出带内。这是数字混叠证据，不代表模拟通带，也不能用六个离散点界定整个阻带。

## 负例和回归

- [独立总线读回](c6-bus.txt) 的 32 个窗口中 8 个双路变化。[一次被拒收的 D0 记录](c6-rejected.txt)读取 2,048 帧而排空块数增加 2,049。两次合格交接试验使用原 150 ms 暂停，排空数均为 2,048。总线失败后，主机改为根据起始序号暂停 150 至 181 ms，目标在块内第 4 个时钟附近读取状态，并要求首帧与起始排空数严格相邻。未放宽计数条件。更新后的总线、[普通模式](c6-normal.txt)、[长测](c6-soak.txt)与[最终检查](c6-final.txt)通过。单次重测不足以证明此前失败的原因。看门狗[复位](c6-stall.txt) 970 ms。
- S3 [普通交付](rate.txt) 35,328 对无丢失，[六次暂停](rate-pressure.txt) 交付 34,264 对，缺失 1,064 对。另有[关闭](rate-closed.txt)、[超时](rate-timeout.txt)、[提前](rate-early.txt)、[重复](rate-duplicate.txt)和[迟到](rate-late.txt)测试。[编号长测](s3-long.txt)确认 34,816 条回复。[最终状态](s3-final.txt)为普通 RAM 镜像。
- Windows release 工作区 188 项测试。另测 GP 特性组合、严格 Clippy、板级互斥配置与镜像重建。裸机 ARM、Linux x86_64、macOS arm64 仅交叉编译。[S3 合成测试](vectors.txt) 97 个用例、1,552 段，峰值 601 µs。S3、Windows、Node/WASM 的 VECTOR 行 SHA-256 均为 `c3077ef0c128f433d997e9ac738e13afa559adab7298bc29554595f68a665360`。
- [Lean 4.19.0](../../formal/SLOS.lean) 使用 mathlib4 `c44e0c8ee63ca166450922a373c7409c5d26b00b`。263 项公理报告，无 sorryAx。新增 10 项覆盖槽地址、容量、暂停、丢弃边界、恢复、数量与求和范围。条件化算术证明不覆盖实际总线时序、编译器内存序实现或射频来源。
- [MCP](../../mcp/README.md) 的 `slos_c6_verify({}).relay_v28` 复核两次试验。以下复现 C6 的 WASM 验证，预期两次 LP 接收合计 112,874 对。验证器读取脱敏统计，在 Node 中运行相同的 Rust 分段与标量参考测试。

```powershell
cargo build -p slos-rt --locked --release --target wasm32-unknown-unknown --target-dir target/v28/host
$out="target/v28"
$lib="$out/host/wasm32-unknown-unknown/release"
$source=(Get-Content rt/tests/relay.rs -Raw).Replace('#[test]','')
$entry=@'
#[unsafe(no_mangle)]
pub extern "C" fn check() -> u32 {
    replay_blank_and_sequence_error();
    replay_stepped_tones();
    let mut total=0;
    for log in [include_str!("../../verification/v28/c6-handoff.txt"),include_str!("../../verification/v28/c6-repeat.txt")] {
        let r=slos_rt::relay::verify(log.lines().skip(1).take(30)).unwrap();
        assert_eq!(r.synthetic,624);
        total+=r.received;
    }
    total
}
'@
[IO.File]::WriteAllText((Join-Path (Get-Location) "$out/check.rs"),$source+[char]10+$entry)
rustc --edition=2024 --target wasm32-unknown-unknown --crate-type cdylib -O -C panic=abort --extern "slos_rt=$lib/libslos_rt.rlib" -L "dependency=$lib/deps" "$out/check.rs" -o "$out/check.wasm"
node -e "const w=new WebAssembly.Instance(new WebAssembly.Module(require('fs').readFileSync('target/v28/check.wasm')));const n=w.exports.check();console.log(n);if(n!==112874)process.exit(1)"
```
