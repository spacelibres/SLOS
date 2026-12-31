# 0.0.25 · 合成定点向量

前 64 例使用复数单音，频率依次为输出速率的 1/16、2/16 至 64/16。相位取 16 位整周，每个输入位置推进 tick。查表采用四分之一周期 257 个数，表值为 `round(480 × sin(kπ/512))`，按最近的 1,024 相位点量化。每例 16 段，共 163,840 对。前 78 例每段 10,240 对。丢弃预热阶段后保留 37 对，以八位小写十六进制表示打包的 Q5 结果。所有公开 VECTOR 行都是合成数据。

第 65–69 例对应 tick 126–130，第 70–73 例分别为零、固定反向满量程、仅 I 变化、仅 Q 变化。后三类非零对照与零输入都只核对整数结果与时限。第 74–78 例覆盖 tick 254–258。第 79–82 例按不同切段重复 tick 1，包含长度 9,600 和 11,000 的边界。第 83–87 例覆盖 tick 510–514。第 88–92 例覆盖 tick 1022–1026。第 93–97 例重复最后五个频点，在相邻相位间用低 6 位线性插值，取最近整数，半码远离零。每个平台产生 97 × 37 对输出。

[分解试验](tests/errors.rs)单独展开 15,328 点卷积核。逐端点比较浮点正弦、直接取整、查表和插值，再测两种 Q5 舍入误差。各项是复数差的 RMS 除以 480，彼此相关，不能直接相加。

[测试](tests/direct.rs)使用直接 i64 卷积核对每个结果，并检查与理想幅频响应之间的绝对偏差低于 0.001。取 x = π × f / Fout，幅度响应是下式的绝对值。

```text
sin(x/8) / (512 sin(x/4096)) × (sin(x) / (8 sin(x/8)))^4 × cos(x/16) × cos(x/32) × cos(x/64) × cos(x/128)
```

低频样点定义为 tick 1、2，幅度比至少 0.90。折叠区样点选取 16、32、48、64、128、256、512、1024 各自 ±2 tick 内的已测点，幅度比低于 0.001。该局部指标不覆盖更高折叠带。表格量化、输出量化和有限样本都会影响结果。

## Reproduce on Windows

Use the locked workspace, wasm32-unknown-unknown, wasm-bindgen CLI 0.2.129 and Node. Run from the repository root.

```powershell
cargo test --release --locked -p slos-vectors -- --nocapture
cargo build --release --locked -p slos-vectors -p slos-probe
cargo build --release --locked -p slos-vectors-wasm --target wasm32-unknown-unknown
wasm-bindgen --target nodejs --out-dir target/vector-js target/wasm32-unknown-unknown/release/slos_vectors_wasm.wasm
$native = & ./target/release/slos-vectors.exe
$wasm = node -e "process.stdout.write(require('./target/vector-js/slos_vectors_wasm.js').transcript())"
if ($native.Count -ne 97 -or ($native -join '`n') -cne ($wasm -join '`n')) { throw 'vector mismatch' }
```

The [board example](../boards/xiao-s3/examples/vectors.rs) uses two cores and separate static storage for the chronological ranges. Cases 79–82 include irregular segments and unaligned boundaries. Timing starts after both input slices are prepared and stops on the peer's DONE. It covers coordination, filter work, guard checks and posting the output. It excludes waveform generation, live acquisition, hardware switching and USB output. The probe checks each packed result and rejects any measured interval at or above 640 µs.

Use the [RAM-only procedure](../boards/xiao-s3/README.md) after confirming board identity and authorization. Build the host tools first. Substitute the verified port. The controller emits once, so run load and probe together.

```powershell
$port = 'COM5'
Push-Location boards/xiao-s3
try {
    cargo +esp build --release --locked --example vectors
    if ($LASTEXITCODE) { throw 'build' }
    espflash flash --ram --no-stub --port $port --chip esp32s3 target/xtensa-esp32s3-none-elf/release/examples/vectors
    if ($LASTEXITCODE) { throw 'RAM load' }
    Start-Sleep -Milliseconds 120
    ../../target/release/slos-vector-check.exe $port
    if ($LASTEXITCODE) { throw 'synthetic check' }
} finally { Pop-Location }
```

Restore the ordinary RAM image after testing. The [record](../verification/v25/README.md) uses LF and a final newline to compare the 97 VECTOR lines. No live IQ is written by this example.
