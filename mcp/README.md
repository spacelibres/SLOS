# SLOS MCP · 本地工具与 Skill

`slos-mcp` 是独立 Rust 主机程序，使用标准输入输出。七个工具只执行本地计算和记录复核。进程不读串口、不读取用户指定的文件、不连接网络、不执行系统命令。无需开发板或令牌。内核、WASM 和板级构建均不依赖 JSON 库。

## 0.0.80 C6 直连

`slos_c6_verify({}).direct_v80` 复核 [C6 与 SpaceXway](../verification/v80/README.md) 的脱敏记录。区分主机暂停、迟到响应和 C6 断线重连。将板端采样计数与客户端接收进度、原生 API 和网页状态分别对照。恢复项只复核当时的比对摘要。此工具不会连接设备、访问家庭网络、打开本地接口或读取私有备份。

## 0.0.79 SpaceXway 实机接收站

`slos_c6_verify({}).station_v79` 交叉核对 [C6、S3 和本机 HTTP 摘要](../verification/v79/README.md)。读取 tcp_registrations、resumed_at、udp_retries、duplicates_suppressed、committed_blocks 和 checkpoint_ms。离线复核不访问 USB 或本地 HTTP，不能据此判断当前实时在线状态。

## 0.0.78 双板 Wi-Fi

`slos_c6_verify({}).wifi_v78` 核对[实测摘要](../verification/v78/README.md)的扫描、WPA2、DHCP、双端完成标记、驱动统计与恢复记录。wifi_rx_tx_verified 表示厂商库路径通过了应用层往返。rf_iq_verified 和 live_access 均为 false。

## C6 接收开关

`slos_c6_verify({}).adc_edge_v77` 按是否切换分别汇总[两组反向顺序实验](../verification/v77/README.md)。`baseline` 和 `pulsed` 分列两个窗口，原始控制读数在 `late.pure_rust.adc_edges` 与 `early.pure_rust.adc_edges`。

`slos_c6_verify({}).adc_flow_v76` 回放[分频与增益对照](../verification/v76/README.md)。`active_windows` 依次列出自动和手动的两个开收窗口。`same_constant` 只比较低 20 位的两个分量。高位变化及目标匹配独立计数。

`slos_c6_verify({}).stream_v75` 回放[同窗采样](../verification/v75/README.md)。先检查 `pure_rust.flow` 中的覆盖数、保护区和恢复结果。低位恒定时 `constant_signed10` 给出两个有符号值，变化时为 null。高位差异计数按 `upper_lags_words` 排列。未确认采样率或射频 IQ。

`slos_c6_verify({}).noise_v74` 回放[噪声观测](../verification/v74/README.md)。读取 `different_active_controls` 后再比较 `pure_rust.noise` 的逐窗原码、投影、控制变动掩码与漂移。`calibrated_dbm` 为空，不能从固定数值推断实际功率或采样时钟。

`slos_c6_verify({}).sdm_v73` 回放[分频实测](../verification/v73/README.md)。`pure_rust.sdm` 按活动窗口、阶段及字节排列。每次依次为 0x63.0、0x63.4、0x62.7、0x62.12。检查 `status_changed_before_fraction`、`same_endpoints`、`same_active_routes`。实际频率为空，锁定状态未知。

`slos_c6_verify({}).agc_watch_v72` 核验[四窗记录](../verification/v72/README.md)。`pure_rust.agc_watch` 按窗口列出观测数、最小、最大、首值、末值、相邻变化次数、低于 70 的次数和禁止位为 1 的次数。`same_active_routes` 比较两活动窗口的五对 PBUS 记录。主机漏检独立标记为 `observed=false`。

`slos_c6_verify({}).rx_switch_v71` 分别复核[两次 RAM 实测](../verification/v71/README.md)及普通固件恢复记录。`same_intermediate_routes` 比较 aux6 后一活动窗口和 cfg6 前一活动窗口的五组端口快照。参数来自镜像静态字段，未做模拟校准。

## C6 单独启用射频接收选择

`slos_c6_verify({}).rf_select_v70` 检查[接收端口与恢复](../verification/v70/README.md)。`pure_rust.routes` 依次覆盖关闭、仅基带、基带加射频、再次关闭。检查 `earlier_builds` 的端口读数是否与最终版本一致。候选索引来自两个字段的组合，无法验证增益表实际内容。

## C6 接收端口与时序

`slos_c6_verify({}).pbus_v69` 重放[三份实测记录](../verification/v69/README.md)。`pure_rust.routes[].pbus` 包含读范围前后的射频、基带和辅助字段，六位匹配掩码按地址递增排列。范围不连续时 `lengths` 为 null。只有纯 Rust 对应槽的目标帧通过原始 FCS 检查，`target_beacon_verified` 才能为真。主机的 `host` 观测和恢复后的 `c6_normal` 分开报告。

## C6 接收增益表

`slos_c6_verify({}).gain_plan_v68` 返回[两组表的行数、基带码候选和历史记录比较](../verification/v68/gain-plan.json)。`codes_in_schedule` 仅比较码值，`same_index` 还要求主表索引一致。历史官方监听计数与冷启动记录分开报告。MCP 不访问板卡，不生成可写入的校准数据。

## 接收 IQ 控制核验

`slos_c6_verify({}).rx_iq_v67` 从[固定记录](../verification/v67/README.md)复核两次实验。每个 `rx_iq` 窗口包含六个阶段、解码系数和运行中读数匹配次数。相邻组稳定差异 `adjacent_stable_xor` 依次比较基线与控制、跨镜像的两个控制、控制与单步。`historical_v66_callback_xor` 只引用历史回调。电脑看到热点与 C6 的 `target_beacon_verified` 分开报告。MCP 不连接硬件。

## 运行中数字输入

`slos_c6_verify({}).digital_v66` 复核[同板记录](../verification/v66/README.md)。`pure.live_inputs` 按每窗五组排列，索引 5 至 14 属于开收窗口。独立对照在 `separate_reference` 下保存开启监听前、监听中、目标回调内的读数，`interval_bounds` 是相邻两组读取间的回调增量上下界。只比较两侧各自恒定而方向相反的位。对照组存在不稳定的位时，`reference_init_disagreement` 在原掩码内标出这些位。校正码 `rx_iq_codes` 按 6 位、7 位排列，字段不稳定或超出模型范围时返回空值。只有自主驱动的证据影响 `target_beacon_verified`。

## 基带使能顺序

`slos_c6_verify({}).bbseq_v65` 离线复核[两组交叉试验](../verification/v65/README.md)。`bbseq6.gate_sequence` 和 `bbrev6.gate_sequence` 按关、开、开、关排列。用 `edge` 区分开收前有无再次使能。`input_addresses` 给出 `inputs` 和 `tail_inputs` 的地址顺序，`input_xor` 和 `tail_xor` 只对照反编译确认的初始化字段。`input_0450` 将该地址的差异按 `iq_corr_enable` 和 `reg_set_new` 分开，每对数值按切换前、停收后排列。静态比较掩码只用于离线分析。读数相同与否见 `paired_inputs_equal`，只比较顺序交换后的同类开收窗口。此版 `vendor_live_readback=false`。电脑未能刷新的记录保留数字错误码，不能充当未发现热点的证据。

## 模拟接收路径

`slos_c6_verify({}).rfpath_v64` 复核[接收与复位对照](../verification/v64/README.md)。`pure.rf_path` 为五次双读，`order` 标明控制字节顺序。`before`、`after_pure`、`after_reference` 是三次独立启动记录。`xor` 比较首次和末次启动，`filter_model.compatible_rc_if_fresh` 仅列出给定初始化参数且重新校准时的兼容输入，不表示已测量。厂商回调计入 `separate_reference`，不影响纯 Rust 信标判定。

## 基带 ADC 对照

`slos_c6_verify({}).bbadc_v63` 离线核验[两份实测记录](../verification/v63/README.md)。`bbadc6`、`rate6` 的 `adc_windows` 分别报告每窗设置前、就绪、停收、恢复的两次模拟读回和数字选择。运行中只核验数字值。`history.simultaneous=false` 标明历史模拟与数字证据来自不同实验。主机热点观测不计入 `target_beacon_verified`。未测物理采样率和射频本振锁定，分别返回 `null` 和 `unknown`。

## 增益索引交叉验证

[0.0.62 记录](../verification/v62/README.md)通过 `slos_c6_verify({}).index_v62` 离线复核。逐窗报告数字索引、完整读回、恢复结果、运行中状态范围和匹配帧。分别核对两次并行热点观测和两次后续刷新，保留资源忙错误。历史对照的第二组表偏移仅用于分析，未用于板级写入。

## 同板接收状态对照

[0.0.61 记录](../verification/v61/README.md)由 `slos_c6_verify({}).analog_v61` 离线核验。`pure.analog_ranges` 分别报告前端关闭、两个活动窗口合并及再次关闭时每个字段的最小和最大读数。`separate_reference` 分开列出监听开启前、开启后的范围和目标回调上下界。仅纯 Rust 队列及原始 FCS 审计能改变 `target_beacon_verified`。工具不操作硬件。

## 前端与基带数字时钟

[0.0.60 实测](../verification/v60/README.md)通过 `slos_c6_verify({}).clock_v60` 复核。`free6` 和 `fe6` 分别提供 `modem_clocks` 六阶段读回、`running` 运行中统计和 `passive_clock_comparison` 历史被动对照。`active_timer_us` 是四个接收窗口中的十二次计时器响应。时钟配置一致、计时器响应及同槽目标信标通过是三个独立判据。

## 接收期间的基带和队列

[0.0.59 记录](../verification/v59/README.md)由 `slos_c6_verify({}).live_v59` 复核。`pure_rust.running.windows` 分别列出前后四个窗口，窗口 1、2 在接收。每窗含五组成对读数、四段稳定变化及歧义字段。只有 `target_beacon_verified` 表示纯 Rust 同槽有效信标。与被动对照比较时用 `pure_rust.passive_clock_comparison`，其回调数属于上版。`historical` 保留早期主动扫描基准。

## 自动与固定接收选择

[0.0.58 记录](../verification/v58/README.md)由 `slos_c6_verify({}).hold_v58` 离线复核。`pure_rust.tracking` 给出两组选择值及变化次数，`host` 给出电脑的两次独立观测。单独查看 `vendor_reference.intervals` 中相邻读数一致且控制稳定的变化项和回调增长上下界。全局计数不归属于单个 AP。只有纯 Rust 同槽信标校验会计入 `target_beacon_verified`。

## 接收时钟供电

[0.0.57 记录](../verification/v57/README.md)由 `slos_c6_verify({}).ckgen_v57` 离线复核。检查 `pure_rust.clock_supply` 各窗口的供电、停收读回和恢复结果，并比较 `baseband`、`receiver` 和 `layers`。S3 启动、主机看到目标和 C6 收到有效信标是三个独立判据。原 `slos_c6_boundary` 保留基带复位实验的输入要求。

## 双板验证

[0.0.56 双板实测](../verification/v56/README.md)由 `slos_c6_verify({}).pair_v56` 离线复核。分别读取 `pure_rust.ap_off` 和 `pure_rust.ap_on` 的队列归还、原始 FCS 和目标信标。两轮都用 0.0.55 的 sync6 镜像。只有 `vendor_pair` 使用乐鑫无线库，包含 WPA2、DHCP 和双方的 UDP 完成记录。主机合成 DSSS 验证另列。工具不接触凭据、Flash 或实机。

## Setup

From the checkout root build the native server and test the executable.

```sh
cargo build --release --locked -p slos-mcp
cargo test --release --locked -p slos-mcp
```

Register the absolute path of `target/release/slos-mcp` (Windows adds `.exe`) as a local stdio server. To install the companion Skill, copy the complete [slos directory](../skills/slos) into the local skills directory. Check for existing customizations before replacing files. Example for a new Codex installation on Windows:

```powershell
$binary = (Resolve-Path target/release/slos-mcp.exe).Path
codex mcp add slos -- $binary
codex mcp get slos
$root = if ($env:CODEX_HOME) { $env:CODEX_HOME } else { Join-Path $HOME '.codex' }
$dest = Join-Path $root 'skills/slos'
if (!(Test-Path $dest)) { Copy-Item -Recurse skills/slos $dest }
```

Open a new session and ask `$slos` to verify the recorded trials. To remove this registration, use `codex mcp remove slos`. An installed binary embeds its own logs. Rebuild it after an upgrade and compare its version with the checkout.

## Tools

| Tool | Arguments | Interpretation |
| --- | --- | --- |
| `slos_info` | `{}` | Compiled stride, payload, version, access and RF status |
| `slos_filter_response` | `{"ratio":0.0625}` | Synthetic complex tone at a multiple of output frequency in [0, 2048]. Reports quantized gain from the portable Rust filter |
| `slos_queue_trial` | `{"pause_frames":32}` | Stop servicing the actual eight-slot Rust queue for 0–512 candidate arrivals after frame 256. Drain immediately after the pause |
| `slos_sweep` | `{}` | Compute 64 deterministic tones at ticks 1–64 in units of output rate / 16. The folding metric covers only the tested bins within 2 ticks of harmonics 1–4. Separate fields `eighth_gain` and `eighth_peak` cover ticks 126–130. `sixteenth_gain` and `sixteenth_peak` cover ticks 254–258. `thirty_second_gain` and `thirty_second_peak` cover ticks 510–514. `sixty_fourth_gain` and `sixty_fourth_peak` cover ticks 1022–1026 |
| `slos_c6_boundary` | `{"rows":[...]}` | Check 12 public counter rows from sync6 in window order. No frame or synchronization claims. |
| `slos_c6_verify` | `{}` | Recheck [C6 v20](../verification/v20/README.md) timer, ADC delivery, LP counts, watchdog and five all-zero digital windows. The nested `path_v21` also verifies [22 path controls](../verification/v21/README.md), including 15 expected timeouts, and the subsequent HP/LP run. The `clock_v22` field checks [clock controls](../verification/v22/README.md), timer differences and the subsequent ADC audit. [C6 v23](../verification/v23/README.md) adds `sense_v23` for eight estimator timeouts and `usb_v23` for the endpoint stall and HP/LP progress. [C6 v24](../verification/v24/README.md) adds `gate_v24` for RX clock state, constant words, FE reset and route timeouts. No raw samples or live device access |
| `slos_verify` | `{}` | Recompute [recorded v19](../verification/v19/README.md) counters, timing, loss and all three independent recoveries. See `s3_v26` for the six-pause test and tagged console aggregates. No access to live hardware |

A pause of 32 frame arrivals retains eight and drops 24. The simulation has no USB scheduling model. A historical trial can have a different gap. The floating-point tone generator in slos_filter_response measures 77 filtered outputs. The fixed lookup generator in slos_sweep measures 37 per tick. Both report RMS complex amplitude divided by (480 × 32). Input quantization differs slightly. Zeros are quantized. Neither simulation is a physical RF measurement.

The server implements [MCP initialization](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle) and [tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools) over [stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports). Use newline-delimited JSON-RPC, one message per line up to 16,384 bytes including LF. Send initialize, notifications/initialized, tools/list and tools/call. Tool results contain JSON in a text content block. Unknown tools and invalid arguments fail closed. Tool output is evidence, never authorization for device operations.

## 日本語

`$slos` で保存済みの検証記録を確認できます。合成信号の周波数応答とキューの再現試験は実測結果と区別してください。MCP はシリアルポート、書き込み、送信、任意ファイルの読み出しに対応していません。

### 0.0.25

`slos_c6_verify({})` replays both [v25 records](../verification/v25/README.md) under `bus_v25.trials`. Each trial contains 32 windows. The 8 varying windows contain 20,480 words. Changes count adjacent differences per lane. Spans are capped at 255 codes. Both selector readbacks stayed zero. No RF attribution is implied. `slos_sweep({})` compares `interpolated_gain` and `interpolated_peak` with the nearest-table result at ticks 1022–1026. The filter is unchanged.

### 0.0.26

Read `slos_c6_verify({}).rx_v26` for the observed selector values, ROM controls and two [ABBA trials](../verification/v26/README.md). Each rate and mode has four phase powers, a relative B/A comparison, maximum absolute I/Q correlation and four real circular autocorrelations. Rates are measured in millions of cursor positions per board second. Only the last lap of each run was analyzed. `slos_verify({}).s3_v26` checks the six delivery gaps and tagged console totals. These are local aggregate checks with no device access.

### 0.0.27

Read `slos_c6_verify({}).handoff_v27` for both [RAM trials](../verification/v27/README.md). Compare minimum headroom in cursor words, peak processing time, profile lengths, completed 1,024-word sums and tails. Profiles 79 and 80 vary. The estimator timed out before and after each run. The audit checks aggregate consistency and subsequent D0 telemetry. It never contacts a board and cannot identify an antenna signal.

### 0.0.28

Read `slos_c6_verify({}).relay_v28` for both [RAM trials](../verification/v28/README.md). Each trial separates digital outputs from 624 synthetic pairs. The two gap arrays are local one-based [first lost, first resumed] in pressure profiles 79 and 80. The six first-block amplitudes are normalized against a 400-code complex input. Recompute blank and synthetic witnesses directly. For other inputs the tool can only compare HP and LP digests and aggregate counts. The separate D0 audit follows the relay.

### 0.0.32

`slos_c6_verify({}).mac_v32` checks the [C6 USB data frame summary](../verification/v32/README.md) and subsequent D0 timing. It reports host checks on 64 downlink and 64 uplink frames. The embedded log contains counts only. Both `over_air` and `he_verified` remain false.

### 0.0.31

Read `slos_c6_verify({}).domain_v31` for the two [clock trials and two handoffs](../verification/v31/README.md). Each trial checks 192 ordered records of three rows each and the subsequent ADC audit. Each phase reports mean variance in squared codes for the estimator and a fixed anchor, averaged over 12 completed changing windows. Divide the Q12 error fields by 4,096. The live comparison searches raw banks on the board. This offline tool has only aggregates. The 40 timeout controls in each handoff are separate from the eight clocked triggers.

### 0.0.30

Read `slos_c6_verify({}).windows_v30` for the two [four-batch trials](../verification/v30/README.md). The verifier checks public sequence continuity, gap coordinates, cross-core terminal states, latch and clock observations, synthetic controls and the subsequent D0 audit. Only the on-site probe reads private batches. The public checkpoints cannot authenticate a payload or reconstruct all input words. The 312 checked synthetic pairs and the live window counts are subsets, never add them to the acquisition totals. Compare `synthetic_response` at zero-based output 96 with the full response scan.

### 0.0.29

Use `slos_c6_verify({}).fir_v29` for the two [filtered handoff trials](../verification/v29/README.md). Compare the six synthetic amplitudes at zero-based output 96. The LP witness, one-time local suffix check, estimator observations and later D0 readout have distinct roles. The public logs attest to a local check, but cannot reproduce the private suffix values. No device access is required.

### 0.0.33

`slos_c6_verify({}).wifi_v33` verifies [two RAM runs](../verification/v33/README.md) using the shared Rust decoder. Each trial exposes digital readiness latency, observation duration, returned descriptors, FCS counts and a separate USB result. No live hardware access. Both trials have zero returns. PHY and RF remain unverified.

### 0.0.34

`slos_c6_verify({}).front_v34` checks [two recorded C6 boots](../verification/v34/README.md). Array positions represent receiver controls off and on. Each run includes 1,000 timed checks and a separate USB regression. Neither run had a returned descriptor. There was no controlled AP. No device access or RF claim.

### 0.0.35

`slos_c6_verify({}).synth_v35` replays [two C6 RAM boots](../verification/v35/README.md). It verifies divider and NRX settings and restoration, checks the front-end and USB summaries, and reports lock as unknown. The frequency estimate uses a nominal crystal. No instrument frequency is available. The server cannot tune hardware.

### 0.0.36

`slos_c6_verify({}).gain_v36` checks [two RAM boots](../verification/v36/README.md) including 79 index classes, retained endpoints, the common reference, comparator counts, channel 6 beacon masks and nested synthesizer, PHY and USB summaries. The original index values were compared locally. Only their equality pattern and endpoints are available for replay. Lock, gain calibration, automatic tracking and RF reception remain unverified.

### 0.0.37

`slos_c6_verify({}).bank_v37` checks [two table6-lab trials](../verification/v37/README.md). Each includes the staging and limit checks plus nested gain, divider, front end and USB reports. The separate vendor reference was built only. Its AP count is null. The server cannot load either firmware.

### 0.0.38

`slos_c6_verify({}).reference_v38` verifies [the same-board comparison](../verification/v38/README.md). The vendor array counts channel 6 AP records per scan. The Rust array contains one pre-reference run and two retained-state runs. The older `bank_v37.vendor_reference` describes that earlier release only. Neither tool connects to hardware.

### 0.0.39

`slos_c6_verify({}).cold_v39` checks the [C6 clock and gain trials](../verification/v39/README.md). Each trial has two active windows. Array pairs for listen time, descriptor returns and FCS counts are grouped by receiver off/on. CCA codes are signed raw values. The `direct` member repeats profiles 4 and 5 after the second operator-reported power cycle with the same agc6 image. The tool cannot detect present power, synchronization or RF reception.

### 0.0.40

`slos_c6_verify({}).meter_v40` replays [the three timer trials](../verification/v40/README.md). Read the four rows in off/on/on/off order. The count pairs have no assigned busy/idle meaning. The change mask concerns 18-bit selector outputs only. Vendor software statistics, PHY synchronization and frame reception remain unverified.

### 0.0.41

`slos_c6_verify({}).rx_v41` checks [two cold starts and one separate RAM reload](../verification/v41/README.md). Compare `trials` using `changed_indices`, `indices` and `changed_bits`. Compare `reload` to the second trial separately. Each `ends` row holds sample count, maximum interval in microseconds, baseline, nonzero and changed masks. `digital` reruns the fixed DSSS cases locally and checks the independent lab log. Its elapsed time is the board's total for fixture generation and testing. No live access or RF inference.

### 0.0.42

`slos_c6_verify({}).rx_v42` replays [two RAM surveys and one independent synthetic lab](../verification/v42/README.md). Each survey groups write positions and elapsed time by divider 3, 1, 0. Each period row lists source 15 at these three dividers followed by sources 0 to 14 at divider 0. Zero means no exact period up to 256 words. No live samples are available. The digital test replays both successful and deliberately rejected inputs. Its time excludes sample generation.

### 0.0.43

`slos_c6_verify({}).rx_v43` verifies the [paired RAM trials](../verification/v43/README.md). Read `survey.periods` and `survey.high_words` as four rows of 18 stages. `varying` lists changes and spans of the low two lanes. Those rows precede tuning. Use `digital.baseline` and `digital.ranked` for synthetic times in microseconds, including separate totals for positive and negative cases. No live board access.

### 0.0.44

Read `slos_c6_verify({}).rx_v44` for the [paired trials](../verification/v44/README.md). Each `trials[].survey.routes` has four sweeps of 17 rows. `shift` is an exact cyclic offset within a sweep, or null when unavailable. Divide `variance4096` and signed `covariance4096` by 4096. Compare `digital.baseline`, `digital.ranked` and `digital.compact` on synthetic cases only. `normal` validates the final 32-frame ADC check. Replay checks the recorded image identifiers for consistency and has no live board access.

### 0.0.45

Use `slos_c6_verify({}).rx_v45` for [the paired runs](../verification/v45/README.md). In `trials[].survey.routes[].rows`, compare `owner`, `divider`, `period`, `shift` and `jumps` within a group. Null shift means no exact comparison. Read `layers` alongside `ends`. Changes between polls may be missed. Use `digital.damaged_work` for the three candidate symbol counts and the cache hit and rebuild totals. The replay recomputes these counts and the synthetic verdicts, without board access.

### 0.0.46

Use `slos_c6_verify({}).rx_v46` to replay [three RX runs and the synthetic benchmark](../verification/v46/README.md). Compare `trials[].tracking[].setup.index_forced_4us_50us` with `quiet.tracking[].setup`. The latter defers index selection until after each RX window. Compare `historical.fields` and `mismatches` by position against the six archived snapshots, without assuming synchronous clocks. A matching value can follow a forced index. Each `survey.routes.events` entry gives the first two and last jump locations in memory order, the largest step and residual after the second. `digital.shared_taps_histogram[n]` counts symbols with n coincident sample indices. Batch microseconds include eight replays of each fixture. Neither benchmark yields RF evidence. Check `normal` for the final restore.

### 0.0.47

Read `slos_c6_verify({}).rx_v47` for [the crossover experiment](../verification/v47/README.md). Each trial exposes two active windows in `tracking` and all four windows in `layers`. Compare by `preset` and window order. There is no gain sweep, so `steps` and `distinct` are null. Timestamps in `layers[].trace` are microseconds from the start of polling or null when unseen. Ownership, lengths and FCS are checked after reset. In `digital.profile`, `additive_us` counts onset, ranking and decoding once. Independent correlation replay validates the per-case symbol counts and digest. Timings are board measurements and the server only checks their bounds.

### 0.0.48

Read `slos_c6_verify({}).rx_v48` for the [C6 results](../verification/v48/README.md). `vendor_station` checks an anonymous record of an isolated vendor stack scan, matched WPA2 connection, DHCPv4 prefix and disconnect. It cannot perform a live connection or validate the private backup. `trials` checks pure Rust control order, switch checkpoints and frame counts. `digital.ranking` compares two alternative costs. `normal` checks ordinary SLOS after restoration. Pure Rust `rf_verified` remains false.

### 0.0.49

Read `slos_c6_verify({}).rx_v49` for the [beacon comparison](../verification/v49/README.md). `pure_rust` requires same-slot returns, FCS and channel matches. `vendor_passive` reports callback counts without independent FCS. `adjusted_window_differences` compares the second Rust RX window with the two vendor listening snapshots. These differences do not establish causation. No live device, target SSID or credentials are available to MCP.

### 0.0.50

Read `slos_c6_verify({}).rx_v50` for [the queue and filter trial](../verification/v50/README.md). `pure_rust.queues` exposes four publication and restoration checks. `active_filter_agrees` compares the active masked field alone. `vendor_passive.interface_histogram[k]` counts the exact four-bit mask k. Index 8 denotes interface 3 alone. Only pure Rust target frames can set this trial's `rf_verified` flag.

### 0.0.51

Use `slos_c6_verify({}).rx_v51` to replay [READY and RX buffer trials](../verification/v51/README.md). Read `initial_build` separately from `trials` (ready6 and buf6). Within each trial inspect `queues[1..=2].checkpoints` in the order given by the top-level `checkpoints` list. Compare `ready`, `rx_enabled`, `buffer_low` and `disable_mask` with `layers` and `matched_beacons`. Only validated target frames in final builds count for `rf_verified`. The tool has no live board access.

### 0.0.52

Give `slos_c6_boundary` only the 12 lines starting with BBGATE, BBPRE or BBPOST from one sync6 run, three lines per window in that order. The output separates the two reads at each endpoint. Inspect ambiguous fields before changed fields. Neither result establishes counter enablement, source identity, synchronization or reception. Input is limited to aggregate rows, with no paths, credentials or packet bytes. See the [field table](../verification/v52/README.md).

### 0.0.53

In `slos_c6_verify`, each replayed RX layer now includes `queue_completions`. It counts returned slots after cross-checking the event, next pointer, split last address and descriptor changes. Check the FCS and target masks separately. A synthetic last-bucket test exercises the replay code only. The [address model](../verification/v53/README.md) does not turn historical zero returns into new evidence.

### 0.0.54

`slos_c6_verify({}).digital_link_v54` executes the [pure Rust DSSS link test](../verification/v54/README.md) on the host. It requires eight pairs and 456896 chips. The tool accepts no frames and returns only totals and provenance. It does not access the C6 or attest to RF reception.

### 0.0.55

`slos_c6_verify({}).rx_v51.trials[].synthesizer` includes the original two-byte word, frequency recalculated with the three retained bits, and readback codes per active window. Historical trials have no coarse control readings or measured frequency. Those fields remain null. Do not infer lock. See the [divider model](../verification/v55/README.md).
