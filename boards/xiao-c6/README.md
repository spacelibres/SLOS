# Seeed Studio XIAO ESP32-C6 · SLOS 0.0.55

[验证与边界](../../verification/v55/README.md) · [寄存器和所有权](PORT.md) · [GPL-3.0-only](LICENSE)

dsss-lab 独立运行合成数据的流式调制和接收测试。该镜像不启动无线电。The digital test uses generated packets only. 合成データを使う独立したデジタル試験です。

0.0.55 的 sync6-lab 仅改一个分频字节。实测须获本版单独许可。The revised frequency is a model prediction. 実際の周波数は未測定です。

sync6-lab 使用同版主机程序。停收后双读队尾，将末描述符地址拆成区域和偏移校验。仅允许经确认的 RAM 被动实验。Use a matching probe and check the stopped queue before counting frames. 同じ版のプローブで停止後のキューを確認してください。

高性能核负责 1 kHz D0 ADC、定时中断和 USB。低功耗核独立核对每笔序号及数据，两个核在同一时刻运行。默认模式不启动数字窗口采样。五个分频窗口和路径实验中完成的七个窗口均为零，保持 `rf=0`。S3 的权限和任务切换机制尚未移植到 C6。

gate-lab、bus-lab、cycle-lab 和 handoff-lab 仅限独占开发板，会复位数字前端。后者还会操作实验性接收字段。来源 15 的两路变化很小，尚未确定其物理来源。

cycle-lab 仅限 XIAO ESP32-C6，GPIO3 和 GPIO14 必须留给板载开关。先板载、再外接口两次、最后板载。仅核对 GPIO 输出锁存。没有外部受控源时不能据此认定天线接收。

For the two-bank test, build with `--features handoff-lab`, wait 8.5 seconds after the RAM load and run `slos-c6 $port --handoff`. Read [the handoff contract](PORT.md) first. Use a new boot per trial. Require the final 2,048-frame audit too. The dedicated image permits one local read of four batches per profile and two recovery windows after two public report reads. Only use a trusted USB connection. The probe prints aggregates and leaves the antenna switch alone.

0.0.28 的 handoff-lab 启动 LP 后运行 8 组数字采集和 6 组合成对照。只发送核对报告。D0 启动前结束队列试验。压力测试会刻意停读并丢弃新批次。

sync6-lab 对照射频供电前的数字基带复位，分别复读基带错误和 MAC 统计。实验需要本轮只收许可，使用 RAM 并恢复普通版。计数本身不能证明同步。

ready6-lab 比较 READY 与队列发布的先后。buf6-lab 固定先 READY，测试接收缓冲低字节并恢复。需明确批准单频只收、时钟、增益、队列、缓冲区和过滤操作。仅限 RAM，禁用自动应答，结束重载普通 SLOS。

queue6-lab 在启动前端前挂接接收队列，用相同的接收配置比较默认和被动过滤。须事先确认信道 6 只收、时钟、增益、队列及接收过滤权限。仅通过可信 USB 传入目标网络名，结束后恢复普通 SLOS。

beacon6-lab 用运行时目标网络名核验单频信标。须先确认只收、接收时钟、增益和 MAC 许可。仅用 RAM，结束恢复普通 SLOS。[被动对照](../../comparisons/c6-beacon/README.md)使用独立授权和独立镜像。

auto6-lab 和 swap6-lab 在 RAM 上反转自动控制和手动门控顺序。须单独确认信道 6 单频只收、时钟、增益和 MAC 观测权限。实验后恢复普通 SLOS。[独立 WPA2 对照](../../comparisons/c6-station/README.md)使用乐鑫库和临时 Flash，不属于这些功能开关。

direct6-lab 和 preset6-lab 在独立 RAM 加载时反转两个接收窗口的预写顺序。两者均不开启增益索引扫描。须事先确认信道 6 单频只收、接收时钟、增益交接和 MAC 状态观测权限。保留 GPIO3 和 GPIO14。等待 4.5 秒后用对应探针核验，完成后恢复普通 SLOS。drift-lab 只做合成计时。[实验说明](../../verification/v47/README.md)

split6-lab 仅限明确授权的来源 4、6 定点 SRAM 写入、基带与前端分离测试、信道 6 单频只收、时钟、增益及数字缓冲区实验。保留 GPIO3 和 GPIO14。只加载 RAM，等待 4.5 秒后运行匹配探针，首次握手允许等待 10 秒。结束后恢复普通 SLOS。quiet6-lab 需要独立确认接收、时钟、增益和 MAC 操作，将强制扫描延至各接收窗口之后。drift-lab 在相同合成输入上分别测试五种搜索。[实测](../../verification/v46/README.md)

tap6-lab 仅在获准进行信道 6 单频只收、增益、时钟和数字采样实验后加载到 RAM。保留 GPIO3 和 GPIO14，等待约 3.4 秒后运行匹配探针。drift-lab 只使用合成波形，等待约 3 秒。结束后恢复普通 SLOS。详见[测量记录](../../verification/v42/README.md)。

dsss-lab 在 RAM 中自动运行固定的合成码片自测，不调谐。加载后等待约两秒，再运行匹配的探针。22 项全通过时只说明数字测试覆盖的帧可以解码。它与 Wi-Fi 硬件实验互斥。

0.0.42 的 meter6-lab 与 span6-lab 在启动后自动执行 79 个增益索引的往返读取和 CCA 计数。仅限已明确授权信道 6、接收时钟、增益及计数实验的专用 C6。保留 GPIO3、GPIO14。按下方 RAM 流程加载后等 2.1 秒再运行匹配的探针，完成后恢复普通镜像。[计数记录](../../verification/v41/README.md)

0.0.39 的 cold6-lab、clock6-lab、agc6-lab 面向完全断电后两组时钟均未开启的专用 C6。仅在获得本次信道 6 单频只收、时钟与增益授权后按 RAM 流程实验。保留 GPIO3 和 GPIO14，等 2.1 秒再读报告。每个镜像独立加载，最后恢复普通镜像。[六组对照](../../verification/v39/README.md)

0.0.38 的 ref6-lab 固定信道 6，仅在已获单频与增益授权的专用 XIAO C6 上使用。保留 GPIO3 和 GPIO14。按下方 RAM 流程加载，等待 2.1 秒，再运行 `slos-c6 $port --ref6`，结束后恢复普通 RAM 固件。官方对照为单独授权的独立程序。见[同板报告](../../verification/v38/README.md)。

0.0.37 的 table6-lab 继承 gain6-lab，检查暂存寄存器与接收控制字段。仅限明确授权的专用板。按下方 RAM 流程运行，保留 GPIO3 与 GPIO14，结束后恢复普通镜像。不要加载独立的官方对照程序。

0.0.36 的 gain-lab 仅试验接收索引。gain6-lab 还设置固定接收频点。只在明确授权的专用板上按下方 RAM 流程加载，保留 GPIO3 和 GPIO14，等待 2.1 秒，再使用表内对应参数。实验后恢复普通 RAM 镜像。详见[实测与边界](../../verification/v36/README.md)。

0.0.35 的 synth-lab 在启动时临时设置接收分频字和 NRX 比例，固定目标为信道 6。仅在已授权的独占 XIAO C6 上按下方 RAM 流程添加 `--features synth-lab`，GPIO3、GPIO14 留给天线开关。加载后等待 1.85 秒，运行 `slos-c6 $port --synth`，最后重新加载普通 RAM 镜像。无控制权时不要加载实验镜像。

0.0.34 的 phy-lab 在 MAC 接收窗口内核验前端字段。只在独占 XIAO C6 上运行，GPIO3、GPIO14 留给板载天线开关。按下方 RAM 流程添加 `--features phy-lab`，加载后等待 1.85 秒，运行 `slos-c6 $port --phy`。每轮重新加载，最后恢复普通 RAM 镜像。禁止接入敏感信号。

0.0.33 的 wifi-lab 仅验证数字 MAC。按下方 RAM 流程构建时添加 `--features wifi-lab`，保留 `--ram --no-stub`，加载后等待 1.2 秒，运行 `slos-c6 $port --wifi`。每轮重新加载，结束后恢复普通 RAM 镜像。没有无线 PHY 校准、调谐或发射。

0.0.32 的 mac-lab 通过 USB 验证基础 802.11 数据帧的 RX/TX。按下方 RAM 流程构建时添加 `--features mac-lab`，加载后等待 500 ms，再运行 `slos-c6 $port --mac`。完成后重载普通镜像。全程不启动无线 PHY。

0.0.31 新增 domain-lab。仅在独占的 XIAO C6 上运行，GPIO3、GPIO14 必须空闲，两个天线端均不得接入敏感信号。按下表独立构建，使用 RAM 加载，等待 5.2 秒后运行 `slos-c6 $port --domain`。重复时重新加载。handoff-lab 改为在写入时使能估计器时钟。完成标志不能作为射频来源判据。

0.0.30 的 handoff-lab 在接收总线已处于强制模式时增加固定接收锁存脉冲。仅限独占测试板，不要接入敏感信号。主机在有效期内核验末四批及两次恢复窗口，正常模式不会输出这些数据。

0.0.29 的 handoff-lab 在双核交接前完成滤波，USB 仅一次返回固定尾段，20 秒后拒绝新请求。主机不打印输出值。常规镜像拒绝此命令。

## RAM-only procedure

Use a dedicated XIAO C6 with D0 free of sensitive signals. Use native USB. Check the device identity, board label and port before every reset. Never infer the model from VID/PID. A ROM reset stops the running application. Keep both `--ram` and `--no-stub` on every firmware load. No Flash erase or write, vendor PHY initialization or transmit command is part of this procedure. The synth-lab feature, also enabled by gain6-lab, temporarily changes the receive frequency settings at boot. It requires authorization for that experiment.

Build the host binary at the repository root. Set the port to the one actually confirmed on this machine. The commands use a nightly Rust toolchain with rust-src, the RISC-V target and espflash 4.7.0. A preinstalled riscv32imac-unknown-none-elf standard library also permits building without -Zbuild-std=core. The LP section uses a physical load address in HP RAM. Use a loader that honors the ELF physical addresses.

```powershell
$port = 'COM6'
cargo build --release --locked -p slos-probe --bin slos-c6
espflash board-info --no-stub --after no-reset --port $port
```

Require ESP32-C6, a matching USB identity and an unlocked development board. Review the [memory map](PORT.md) before loading. In the board directory, choose exactly one configuration. Use the ordinary image last. The stall image intentionally resets the chip, so an existing Flash application may boot depending on the reset environment.

```powershell
Push-Location boards/xiao-c6
try {
    cargo +nightly build -Zbuild-std=core --release --locked
    if ($LASTEXITCODE) { throw 'C6 build failed' }
    $elf = 'target/riscv32imac-unknown-none-elf/release/slos-xiao-c6'
    espflash flash --chip esp32c6 --port $port --ram --no-stub $elf
    if ($LASTEXITCODE) { throw 'C6 load failed' }
    # For cycle-lab allow 16.5 s for the startup sweep before using --cycle.
    Start-Sleep -Milliseconds 350
    ../../target/release/slos-c6.exe $port
    if ($LASTEXITCODE) { throw 'probe failed' }
} finally { Pop-Location }
```

| Board build option | Probe argument | Acceptance |
| --- | --- | --- |
| default | none or `--soak` | 32 or 2,048 ADC frames, HP/LP progress, host interval and CRC checks |
| `--features sync6-lab` | `--sync6` | Confirm channel 6 RX, BB reset while RF is off, clocks, gain, queue and filter permission. RAM only. Private SSID stdin only. Reload ordinary SLOS. |
| `--features ready6-lab` | `--ready6` | Compare READY order. Obtain channel 6 receiver, clocks, gain, queue, buffer and filter approval. Private SSID stdin only. RAM only. Restore ordinary SLOS. |
| `--features buf6-lab` | `--buf6` | Same authorization and safeguards. Compare RX buffer byte initialization and recovery. |
| `--features queue6-lab` | `--queue6` | Confirm RX, clock, gain, queue and filter approval. Use RAM and private SSID stdin within 60 s. Restore ordinary SLOS. |
| `--features beacon6-lab` | `--beacon6` | Pass one private SSID line through stdin within 60 s of RAM load. No password. Verify the target and obtain RX approval first. |
| `--features auto6-lab` | `--auto6` | Preserve automatic control first. Obtain channel 6 RX, clock, gain and MAC approval. |
| `--features swap6-lab` | `--swap6` | Reverse the order on another RAM load under the same approval. Restore ordinary SLOS. |
| `--features direct6-lab` | `--direct6` | Skip the preset in the first active window. Require channel 6 RX, clock, gain and MAC approval. RAM only. |
| `--features preset6-lab` | `--preset6` | Reverse the two conditions on a fresh RAM load under the same approval. Restore normal SLOS. |
| `--features quiet6-lab` | `--quiet6` | Require explicit channel 6 RX, clock, gain and MAC approval. RAM only. Wait 4.5 s before probing. Restore normal SLOS. |
| `--features split6-lab` | `--split6` | Requires explicit permission for untuned front-end tests, channel 6 RX, clock, gain and digital buffer measurements. RAM only. |
| `--features tap6-lab` | `--tap6` | Passive channel 6, gain, clocks, CCA and digital source tests. Confirm authorization before RAM loading. |
| `--features drift-lab` | `--drift` | Synthetic burst clock and offset tests only. |
| `--features dsss-lab` | `--dsss` | Synthetic DSSS only. No RF. Wait two seconds before probing. |
| `--features meter6-lab` | `--meter6` | Passive channel 6, 1/4/1 ms timer targets. Requires receiver, gain and CCA authorization before RAM load. |
| `--features span6-lab` | `--span6` | Same authorization and procedure, 15/60/15 ms timer targets. |
| `--features cold6-lab` | `--cold6` | Profiles 0–1. Zero initial clocks. Receive-only permission required for all three builds. |
| `--features clock6-lab` | `--clock6` | Profiles 2–3. Compare force-on and front-end controls. |
| `--features agc6-lab` | `--agc6` | Profiles 4–5. Compare limits and saturation settings. No table write. |
| `--features ref6-lab` | `--ref6` | Authorized channel 6 and gain observations. Reserve GPIO3 and GPIO14. Wait 2.1 s. No table write, vendor library or TX |
| `--features table6-lab` | `--table6` | Same consent and pins as gain6-lab. Wait 2.1 s. Stage and restore, check four limit fields. No entry commit or TX |
| `--features gain-lab` | `--gain` | Authorized XIAO C6 only. Reserve GPIO3 and GPIO14. Wait 2.1 s. Index and recovery checks without tuning |
| `--features gain6-lab` | `--gain6` | Same setup plus authorized channel 6 receive settings and comparator sampling. No TX |
| `--features synth-lab` | `--synth` | Authorized XIAO C6 only. Reserve GPIO3 and GPIO14. Wait 1.85 s. Fixed receive divider, NRX, restoration, MAC, USB and D0. No TX |
| `--features phy-lab` | `--phy` | Dedicated XIAO C6 only. Reserve GPIO3 and GPIO14. Wait 1.85 s. Four off/on/on/off windows, USB and D0. No tuning or TX |
| `--features wifi-lab` | `--wifi` | Wait 1.2 s. Check two digital MAC queues, then the independent USB and D0 tests. No RF claim |
| `--features mac-lab` | `--mac` | Wait 500 ms. USB transport, 64 station frames each way, 11 rejections, one expiry and 2,048 D0 frames. No radio |
| `--features domain-lab` | `--domain` | Dedicated XIAO C6 only. Reserve GPIO3 and GPIO14. Wait 5.2 s, compare 576 rows twice and audit 2,048 D0 frames. Use a separate boot from handoff-lab or cycle-lab |
| `--features cycle-lab` | `--cycle` | XIAO antenna switch and circular cursor controls, 84 frozen records twice and 2,048 D0 frames. Wait 16.5 seconds after RAM loading before the probe |
| `--features bus-lab` | `--bus` | Exclusive startup RX controls. Read 32 records twice and verify 2,048 D0 frames. No raw window export |
| `--features gate-lab` | `--gate` | Exclusive FE reset, RX clock and sixteen routes. Read all 26 records twice, require a final zero state and 2,048 ADC frames |
| `--features sense-lab` | `--sense` | Eight bounded negative controls read twice, then 2,048 ADC frames |
| `--features usb-lab` | `--usb` | One synthetic burst per boot. Pause reads for 2.2 s, check endpoint blockage, LP and watchdog progress, then 2,048 ADC frames |
| `--features dump-lab` | `--dump` | Five boot-only digital windows, stable double read and 2,048 ADC frames |
| `--features clock-lab` | `--clock` | Nine boot-only profiles. Compare two lengths and three dividers, read BBPLL fields, then verify 2,048 ADC frames |
| `--features path-lab` | `--path` | XIAO only. Reserve GPIO3 and GPIO14 for the onboard antenna switch. Recheck 22 controls twice and 2,048 ADC frames |
| `--features stall-lab` | `--stall` | Invoke immediately after RAM load. LP withholds acknowledgement 4,000. Require OFFLINE and ROM watchdog reset |

Use a fresh boot after a failed trial. Never count a timeout, partial transfer or absent terminal check as a pass. Regular and dump long runs need about 66 seconds each. The [host program](../../probe/src/bin/slos-c6.rs) keeps sample words in memory for verification and emits aggregate metrics.

## Wire format

USB commands are five ASCII bytes without LF. A partial command expires after 50 ms. Send one command and wait for its complete response. Unknown five-byte commands receive DENY. Idle operation sends no sample stream.

| Request | Response |
| --- | --- |
| `SLOS?` | Board, version, mode, period in µs and RF status |
| `SLOS!` | STAT with LP sequence, digest, interrupt peak µs, maximum observed interval error µs, drained blocks and last watchdog-qualified sample index |
| `SLOS+` | Next complete [SLB2](../../ipc/src/stream.rs) ADC block including CRC, followed by a little-endian u32 LP digest for its last sample. 172 bytes in total |
| `SLOSR` | Only in sense-lab (eight C6R rows), gate-lab (26 C6G rows), bus-lab (32 C6B rows) or cycle-lab (84 C6Y rows). Frozen reports, no retrigger |
| `SLOSQ` | Only in usb-lab. 4,096 records of 192 bytes then PAUSE and three counters. Drain the burst before sending another request |
| `SLOSC` | Only in clock-lab. Reads 36 frozen rows. Never changes the running configuration |
| `SLOSP` | Only in path-lab. Frozen negative controls. No host-specified register, route or clock setting |
| `SLOSD` | Only in standalone dump-lab. Five read-only summaries. Never retriggers acquisition |

An incomplete request expires after 50 ms without another byte. Wait for `EXPIRED` before sending a fresh request. Multi-line reports are staged one row at a time.

The next frame can begin before the request. The host uses the first frame's trailing digest as a seed and recomputes subsequent digests from received ADC values. CRC and the running digest detect errors without authenticating the source. The digest does not prove independent analogue conversion.

## 日本語

XIAO ESP32-C6 専用の RAM 試験です。HP が D0 を取得し、LP が各サンプルを検査します。推定器の試験では 8 回とも完了信号を確認できませんでした。受信クロック停止後に残る固定値は、デジタルフロントエンドをリセットすると消えます。通常モードは無線信号を取得しません。16 経路のうち経路 15 だけが完了し、従来の経路試験ではデジタル値はすべてゼロでした。別の bus-lab では 8 窓で両系統が変化しましたが、RF 由来かは未確認です。

cycle-lab はアンテナ切替と循環書き込みを比較します。各窓の最後の 1 周だけを集計し、RF 受信は未確認です。

handoff-lab では HP から LP に集計値を転送し、停止と復帰を検査します。6 組の合成入力は受信データと区別します。

sync6-lab は RF 電源を入れる前のデジタルベースバンドのリセットを比較します。事前許可と通常版の復元が必要です。

ready6-lab と buf6-lab は READY の順序と受信バッファの復元を確認します。許可されたボードで RAM のみを使用し、終了後に通常版を復元します。

queue6-lab は受信前にキューを設定し、フィルターの復元を確認します。事前許可を得て RAM のみで試験します。

beacon6-lab は標準入力からネットワーク名のみ受け取ります。受信許可を確認し、試験後は通常版へ戻します。

auto6-lab と swap6-lab は自動制御と手動制御の順序を入れ替えます。受信許可を確認し、試験後は通常版へ戻します。WPA2 接続は独立した比較用アプリのみです。

direct6-lab と preset6-lab は事前書き込みの順を逆にし、利得の走査は行いません。チャネル 6、クロック、利得、MAC の許可を確認し、RAM のみで実行後に通常版へ戻します。

quiet6-lab は利得走査を受信後に行います。チャネル 6、クロック、利得、MAC の許可を確認し、RAM で実行後に通常版へ戻します。

split6-lab はフロントエンド試験、チャネル 6 受信、クロック、利得、バッファ試験の許可が必要です。RAM のみを使用し、通常版を復元します。

tap6-lab はチャネル 6 受信、利得、クロック、デジタル記録の許可が必要です。drift-lab は合成入力のみを使います。終了後に通常版を復元します。

dsss-lab は固定の合成入力のみを使います。無線受信の証拠にはなりません。

0.0.42 の meter6-lab と span6-lab は受信専用の実験です。チャネル 6、クロック、利得、CCA の許可を確認し、RAM にのみロードしてください。終了後に通常版へ戻します。

0.0.39 では電源再投入後の専用基板で受信設定を比較します。チャネル 6 の受信、クロックと利得の操作には事前の許可が必要です。RAM のみを使い、終了後に通常版へ戻します。

0.0.38 の ref6-lab はチャネル 6 の受信状態を記録します。専用機で許可を得てから RAM にロードし、通常版に戻してください。

0.0.37 の table6-lab は受信制御値を一時変更し、復元します。許可された専用機でのみ実行してください。

0.0.36 の gain-lab は受信インデックスを検証します。gain6-lab はさらにチャネル 6 を設定します。許可された専用機で RAM 実行後、通常版に戻してください。

0.0.35 の synth-lab は起動時に受信用の分周値を一時変更します。許可された専用機でのみ実行してください。

0.0.34 の phy-lab は受信制御を検証します。GPIO3 と GPIO14 はアンテナ切替専用です。

0.0.33 の wifi-lab はデジタル MAC と受信キューを検証します。無線フレームの受信は未確認です。

0.0.32 の mac-lab は USB で 802.11 データフレームを検証します。無線 PHY は起動しません。

0.0.31 では専用の XIAO C6 で GPIO3 と GPIO14 を予約し、クロック条件ごとに推定器と同時に記録したデータを比較します。RF の由来は未確認です。

0.0.30 では各試験の最後の 4 バッチと、過負荷による欠落の前後を検査します。専用の評価ボードと信頼できる USB 接続を使用してください。

0.0.29 の handoff-lab は各試験の最後の 8 組だけを一度読み取れます。信頼できる USB 接続を使用してください。
