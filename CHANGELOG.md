# Changelog

## 0.0.80 · 2027-01-02

- 中文 · C6 直接接入家庭 WPA2 网络，配合 SpaceXway 0.0.18 完成自动注册、认证轮询、心跳和有限缓存续传。修正独立定时器相位误报。[第五轮实测](verification/v80/README.md)按序交付 65,536 个 ADC 点，保留前四轮失败记录。板级 Wi-Fi 使用乐鑫库，MCP 增加 direct_v80 离线核验。
- English · Added direct C6 LAN registration, authenticated telemetry and bounded recovery in SpaceXway. Fixed false missing ticks when reading an auto-reload timer against another clock. The fifth trial delivered 2,048 ADC blocks. The vendor radio dependency and four failed trials are documented.
- 日本語 · C6 の無線 LAN 直接接続、自動登録、認証付き通信と RAM からの再送に対応しました。タイマーの位相差による欠落誤判定を修正し、5 回目の試験で ADC 65,536 点を受信しました。先行 4 回の失敗も記録しました。

## 0.0.79 · 2027-01-02

- 中文 · [SpaceXway 本地接收站](boards/esp-wifi/STATION.md)支持 TCP 注册、UDP 上传、自动重连与重复包处理。实测断开后从第 64 块恢复，1,024 块全部交付。新增双端启动器、MCP 复核和恢复记录。
- English · Added TCP registration, UDP telemetry, bounded reconnect and a launcher for the native SpaceXway receiver. The [fault trial](verification/v79/README.md) delivered 32,768 D0 samples across a disconnect and suppressed four duplicates.
- 日本語 · SpaceXway の実機受信局に TCP 登録、UDP 転送、自動再接続を追加しました。切断後の再開を確認し、重複 4 件を除いて ADC 32,768 点を受信しました。

## 0.0.78 · 2027-01-02

- 中文 · 新增[乐鑫 Wi-Fi 板级驱动](boards/esp-wifi/README.md)和通用收发接口。C6 经 WPA2 与 DHCP 接入 S3，32 个 D0 采样块全部回传一致。[双板实测与恢复](verification/v78/README.md)可由 MCP 离线复核。
- English · Added the vendor-backed GP Wi-Fi port and verified 32 ADC block round trips between C6 and S3. Both boards were restored. The default RAM targets remain radio-free.
- 日本語 · GP に無線送受信インターフェースを追加しました。C6 と S3 の間で ADC データ 32 ブロックの往復を確認し、両基板を復元しました。

## 0.0.77 · 2027-01-02

- 中文 · [前端 ADC 切换顺序对照](verification/v77/README.md)在分频固定时比较两种先后顺序。控制字按预期恢复，两个候选分量始终为 −63，未收到可校验的无线帧。
- English · Compared a front-end ADC control pulse with timed reads in both orders. The control word returned to its baseline. Both fields stayed at −63 and no radio frame returned.
- 日本語 · 前段 ADC 制御の切り替えと読み取りのみの条件を順序を入れ替えて検証しました。制御値は復元され、両候補値は −63 のままでした。無線フレームは 0 件です。

## 0.0.76 · 2027-01-02

- 中文 · [C6 分频与增益交叉验证](verification/v76/README.md)同时检查采样结果和 ADC 控制。改为在调用方直接填写 Wi-Fi 报告，消除大型返回值造成的栈副本。未取得有效无线帧。
- English · Captured C6 snapshots under two ADC settings with automatic and manual receiver controls. Building reports in place removed a large stack copy. No radio frame returned.
- 日本語 · 自動と手動の受信設定で ADC の分周を比較しました。記録先に直接書き込むことでスタック上の複製を解消しました。無線フレームは 0 件です。

## 0.0.75 · 2027-01-02

- 中文 · [C6 同窗采样](verification/v75/README.md)将数据采集和 MAC 队列放到互不重叠的 SRAM 区间。开收时两个候选分量恒为 −63，仅位 28 至 30 变化，每隔 64 字重复。未收到无线帧。
- English · C6 now captures a bounded snapshot while the MAC queue is armed. Separate SRAM banks, guard checks and lag counts distinguish periodic upper bits from the two constant fields. No radio frame returned.
- 日本語 · C6 の MAC と同時に別の SRAM 領域へ記録しました。受信中の両候補値は −63 で固定され、上位ビットは 64 語ごとに反復しました。無線フレームは 0 件です。

## 0.0.74 · 2027-01-02

- 中文 · [C6 接收噪声观测](verification/v74/README.md)增加低 12 位统计与控制位检查。两个控制位本来已置位，自动跳过写入。状态值恒定，未收到无线帧。
- English · Added simultaneous C6 noise and estimator observations. Both control bits were already set. No control write was needed and no frame returned.
- 日本語 · C6 の雑音観測と制御確認を追加しました。両ビットは既に有効で書き込みを省略しました。受信は 0 件でした。

## 0.0.73 · 2027-01-02

- 中文 · [C6 分频控制](verification/v73/README.md)实现停收时的单频分频切换、回读与异常恢复。在写目标值前已观察到状态 04，两组均未交付无线帧。
- English · Added a bounded C6 divider transaction with rollback. Status 04 appeared before the target write. Neither trial delivered a wireless frame.
- 日本語 · C6 の停止中の分周設定と復元を実装しました。目標値の書き込み前に状態 04 を確認しました。両区間とも受信は 0 件でした。

## 0.0.72 · 2027-01-02

- 中文 · [C6 增益控制对照](verification/v72/README.md)固定接收选择，单独切换增益禁止位，增加逐窗统计与 MCP 回放。四窗状态码均为 127，MAC 未归还帧。
- English · Held the C6 receiver selectors fixed while changing AGC inhibition. Added per-window statistics and MCP replay. The observed code stayed at 127 and no frame returned.
- 日本語 · C6 の受信設定を固定して AGC 抑止ビットを切り替え、区間別集計と MCP 再検証を追加しました。観測値は 127 のままで受信は 0 件でした。

## 0.0.71 · 2027-01-02

- 中文 · [C6 接收开关](verification/v71/README.md)增加 4.2、0.2 的只收控制和有界撤回。实机分别验证两步并恢复，两次均未归还无线帧。
- English · Verified the C6 receiver's auxiliary and parameter selections in separate trials with bounded rollback. No wireless frame reached the MAC queue.
- 日本語 · C6 の受信補助選択とパラメータを個別に検証し、元の状態に戻しました。無線フレームの返却はありませんでした。

## 0.0.70 · 2027-01-02

- 中文 · [C6 单独启用射频接收选择](verification/v70/README.md)。修复手动切换时基带残值，加入停止条件、读回与恢复检查。射频和基带字段共同匹配主表索引 10，仍未收到有效帧。
- English · Added an isolated RX selector trial and cleared the baseband pair before switching. Both fields match primary row 10. No valid frame was received.
- 日本語 · 受信選択の切替前にベースバンドの残留値を消去しました。RF とベースバンドの値は主表の索引 10 と一致しました。有効なフレームは未受信です。

## 0.0.69 · 2027-01-02

- 中文 · [C6 接收端口实测](verification/v69/README.md)确认两个基带码可保持，射频和辅助选择读数为零，MAC 归还 0 帧。新增时序范围解码、离线回退测试、主机信号核对、MCP 重放和四项 Lean 证明。
- English · The C6 retained both baseband codes. RF and auxiliary selectors read zero and the MAC returned no frames. Added range decoding, offline rollback tests, a private host witness, MCP replay and four Lean proofs.
- 日本語 · C6 実機で両方のベースバンド設定を確認しました。RF と補助選択値はゼロで、MAC からのフレーム返却はありませんでした。範囲の復号、復元試験、ホスト側の照合、MCP 再検証と Lean 証明 4 件を追加しました。

## 0.0.68 · 2027-01-02

- 中文 · [C6 接收增益表](verification/v68/README.md)新增纯 Rust 双表生成、三字编码和两端口联合判断。MCP 重放历史记录。新增五项 Lean 证明。固定选择固件完成构建，待上板。
- English · Added two C6 RX gain schedules, checked packing, joint RF and baseband observations, historical MCP replay and five Lean proofs. The fixed-selection firmware awaits hardware testing.
- 日本語 · C6 受信ゲイン表の生成、符号化、RF とベースバンドの同時照合、MCP の履歴検証と Lean 証明 5 件を追加しました。新しいファームウェアは実機検証待ちです。

## 0.0.67 · 2027-01-02

- 中文 · [C6 接收 IQ 实测](verification/v67/README.md)将接收控制和系数单步分开验证。加入停收写入保护、恢复失败测试、Lean 位域证明和 MCP 离线重放。四窗均已恢复，归还 0 帧。
- English · Tested C6 RX IQ controls and a single coefficient step separately. Added stopped-state guards, rollback tests, Lean proofs and offline MCP replay. All four windows restored their starting values. No frames returned.
- 日本語 · C6 の受信 IQ 制御と係数の 1 段階の変更を分けて検証しました。停止確認、復元テスト、Lean 証明、MCP のオフライン検証を追加しました。4 区間とも復元済みで、フレーム返却は 0 件です。

## 0.0.66 · 2027-01-02

- 中文 · C6 纯 Rust 与独立对照共用 9 个只读观测点。自主驱动归还 0 帧，独立对照收到 15 次目标信标通知。新增接收校正字段编解码、MCP 逐位差异核对、Skill 和 Lean 证明。两板全片恢复核对通过。[实测与字段分析](verification/v66/README.md)
- English · Compared nine C6 control words during RX and in 15 matching callbacks from the independent reference. Pure Rust returned no frames. Added a signed RX correction model and offline replay. Verified recovery of both boards.
- 日本語 · C6 の制御語 9 個を受信中と独立対照の通知 15 件で比較しました。純 Rust の返却は 0 件でした。符号付き受信補正モデルと記録の検証を追加し、両基板の復元を確認しました。

## 0.0.65 · 2027-01-02

- 中文 · 新增 C6 纯 Rust 基带使能顺序交叉试验、完整控制字核验、8 个只读输入观测点和 MCP 离线复核。结合反编译和指令检查拆分 IQ 校正相关字段。四次开收共归还 0 帧。保留电脑一次刷新失败记录。两板恢复验证通过。[实测与限制](verification/v65/README.md)
- English · Crossed the two C6 enable orders and audited the full baseband control word. Offline replay compares eight observed inputs with selected initialization fields. No frames returned. One host refresh failed. Both boards passed recovery checks.
- 日本語 · C6 の有効化順序を入れ替え、制御語全体を検証しました。入力 8 か所と初期化時の設定をオフラインで比較しました。受信フレームは 0 件、PC の更新失敗は 1 回でした。両基板の復元を確認しました。

## 0.0.64 · 2027-01-02

- 中文 · 增加 [C6 模拟接收路径只读核验](verification/v64/README.md)、复位保留值对照、MCP 回放和 Lean 证明。反编译独立对照固件与 ROM，区分滤波参数和关机值。纯 Rust 归还 0 帧，乐鑫库对照收到 15 次目标信标回调。
- English · Added read-only C6 analog snapshots, post-reset controls, MCP replay and Lean proofs. Firmware and ROM analysis separated filter parameters from shutdown values. Rust returned no frames. The separate vendor reference reported 15 beacon callbacks.
- 日本語 · C6 のアナログ設定の読み出し、リセット後の比較、MCP 検証と Lean 証明を追加しました。ファームウェアと ROM の解析でフィルター設定と停止時の値を区別しました。純 Rust の受信は 0 件、独立対照のビーコン通知は 15 件でした。

## 0.0.63 · 2027-01-01

- 中文 · 新增 [C6 基带 ADC 对照](verification/v63/README.md)、停收时成对切换与恢复、故障注入、探针和 MCP 离线复核、Lean 位域证明。1,000 次数字读回通过，MAC 归还 0 帧。
- English · Added C6 baseband ADC snapshots, a paired divider trial with RX stopped, recovery tests, probe and MCP checks, and Lean bitfield proofs. All 1,000 digital checks passed. No wireless frames returned.
- 日本語 · C6 のベースバンド ADC 状態記録、受信停止中の分周設定と復元、障害試験、プローブ・MCP 検証、Lean 証明を追加しました。デジタル確認は 1,000 回成功し、受信は 0 件でした。

## 0.0.62 · 2027-01-01

- 中文 · 增加 [C6 增益索引交叉验证](verification/v62/README.md)、独立边界检查、MCP 回放与 Lean 证明。索引 48 和 50 均能设置和恢复，未收到无线帧。电脑热点核对遇到资源忙时增加有限重试。
- English · Added C6 receive index crossover tests, secondary boundary checks, MCP replay and Lean proofs. Both indices were restored. No wireless frames returned. The Windows AP witness now bounds retries on busy requests.
- 日本語 · C6 の受信インデックスの交差試験、第 2 領域の境界確認、MCP 再検証と Lean 証明を追加しました。復元は成功しましたが、受信フレームは 0 件でした。Windows の AP 確認では使用中の再試行回数を制限しました。

## 0.0.61 · 2027-01-01

- 中文 · 增加 [C6 只读接收状态对照](verification/v61/README.md)、启动与监听阶段分离的 MCP 回放和 Lean 记录边界证明。纯 Rust 队列归还 0 帧，独立被动对照报告 14 次目标回调。两板全片恢复一致。
- English · Added paired C6 receiver observations, separate pre-listener and live MCP ranges, and Lean layout checks. Pure Rust returned zero frames. The independent reference reported 14 target callbacks. Both flash restores matched byte for byte.
- 日本語 · C6 受信状態の連続読取り、受信開始前と受信中を分けた MCP 検証、Lean による記録範囲の証明を追加しました。純 Rust の返却は 0 件、独立比較系の対象通知は 14 件でした。両基板とも復元後の全バイトが一致しました。

## 0.0.60 · 2027-01-01

- 中文 · [C6 数字时钟对照](verification/v60/README.md)增加强制时钟释放与前端使能两组纯 Rust 模式、分阶段恢复核验和 MCP 回放。四个接收窗口共 12 次计时均有响应，队列归还 0 帧。
- English · Added two pure Rust C6 trials for clock overrides and front-end enables, staged restoration checks and MCP replay. Twelve timer requests completed in four active RX windows. No frames returned.
- 日本語 · C6 の強制クロック解除とフロントエンドの有効化設定を純 Rust で検証し、段階的な復元確認と MCP 再検証を追加しました。受信 4 区間で計時 12 回が完了しました。フレームの返却は 0 件です。

## 0.0.59 · 2027-01-01

- 中文 · [C6 接收期间实测](verification/v59/README.md)增加定时统计、队列与事件前后读回、MCP 被动时钟比较。电脑两次看到 S3。纯 Rust 活动窗口 10 组读数全零，归还 0 帧。两板已恢复。
- English · Added in-window C6 counter reads bracketed by queue and event samples, with MCP comparison against a prior passive reference. The PC saw S3 twice. All ten active snapshots had zero counts. No frames returned. Both boards were restored.
- 日本語 · [C6 受信中の観測](verification/v59/README.md)にキューとイベントの前後確認、MCP のクロック比較を追加しました。PC は S3 を 2 回確認しました。受信中の統計は 10 回ともゼロでした。両基板を復元しました。

## 0.0.58 · 2027-01-01

- 中文 · [C6 接收实测](verification/v58/README.md)新增自动与固定选择对照，修正逐窗口控制校验。新增 Windows 热点核对、共享统计读取和 MCP 离线回放。纯 Rust 归还 0 帧，同板独立乐鑫库对照匹配 15 个信标。两板恢复后全片核验一致。
- English · Compared automatic and fixed C6 RX selectors and corrected per-window control checks. Added Windows AP observations, shared counter reads and MCP replay. Pure Rust returned no frames. A separate vendor receiver matched 15 beacons. Verified full flash recovery on both boards.
- 日本語 · C6 の自動選択と固定選択を比較し、区間別の制御値検証を修正しました。Windows の AP 確認、統計の共通読み出し、MCP 再検証を追加しました。純 Rust の受信は 0 件、独立したベンダー経路では対象ビーコン 15 件でした。両基板の復元を確認しました。

## 0.0.57 · 2027-01-01

- 中文 · [C6 CKGEN 实测](verification/v57/README.md)仅在第二个接收窗口打开 CKGEN 控制总线电源。增加供电复核、故障拒绝和 MCP 回放。S3 报告 AP 启动，电脑未确认目标，C6 归还 0 帧。
- English · Isolated CKGEN I²C power in the second C6 receive window. Added power checks, rejection tests and MCP replay. S3 reported AP startup. The host did not confirm the target. No C6 frames returned.
- 日本語 · C6 の第 2 受信区間で CKGEN 制御電源だけを切り替え、電源検証、異常系テスト、MCP 再検証を追加しました。S3 は AP 起動を報告しましたが、PC での確認はなく、C6 の受信は 0 件でした。

## 0.0.56 · 2027-01-01

- 中文 · [S3 与 C6 实机互通](verification/v56/README.md)。独立乐鑫库对照完成 WPA2、DHCP 和 16 轮 UDP 往返，恢复两板原 Flash。纯 Rust C6 在热点开关两轮均归还 0 帧。新增单客户端 AP 数据帧、合成 DSSS 双向测试、USB 探针和 MCP 复核。
- English · Verified S3 AP and C6 station with the vendor stack, including DHCP and 16 UDP round trips. Restored both boards. Pure Rust RX returned zero frames. Added a single-peer AP data path, synthetic DSSS tests, serial probes and MCP evidence checks.
- 日本語 · ベンダーライブラリで S3 と C6 の WPA2 接続、DHCP、UDP 16 往復を確認し、両基板の Flash を復元しました。純 Rust 版の受信は 0 件です。単一端末用 AP データ処理、合成 DSSS 試験、USB と MCP による検証を追加しました。

## 0.0.55 · 2027-01-01

- 中文 · [C6 分频](verification/v55/README.md)补入保留的最低三位。sync6 只改一个字节，分开记录粗调控制和读回。复核 39 份历史日志。未上板。
- English · Included the three retained divider bits, limited sync6 to a one-byte update and separated coarse control from readback. Replayed 39 logs. No hardware run.
- 日本語 · 分周値の下位 3 ビットを考慮し、sync6 の変更を 1 バイトに限定しました。粗調整の設定と読み戻しを区別し、過去の 39 記録を再検証しました。実機試験は未実施です。

## 0.0.54 · 2027-01-01

- 中文 · [纯 Rust DSSS 数据链路](verification/v54/README.md)接通 Station、流式调制和接收。主机完成 8 组数字往返。新增独立逐码片回归、C6 数字自测和 MCP 汇总。尚未验证空口收发。
- English · Added a streaming Rust DSSS data path, chip-by-chip reference tests, a C6 digital test and host MCP totals. Eight host loopbacks passed. Radio RX/TX remains unverified.
- 日本語 · Rust で DSSS のストリーム送受信とチップ単位の比較、C6 のデジタル試験、MCP 集計を追加しました。ホストで 8 往復が成功し、無線送受信は未検証です。

## 0.0.53 · 2027-01-01

- 中文 · [C6 接收队列](verification/v53/README.md)修复末描述符地址误拒，停收后复读队尾，检查双槽推进顺序。仅离线验证。
- English · Fixed split RX descriptor address validation, sampled the stopped queue twice and rejected backwards progress. Offline only.
- 日本語 · 末尾記述子のアドレス検査を修正し、受信停止後の再読とキューの逆行検査を追加しました。オフライン検証のみです。

## 0.0.52 · 2027-01-01

- 中文 · [C6 离线验证](verification/v52/README.md)新增独立数字基带复位实验、十项接收统计双读和同一描述符的长度与 FCS 校验。MCP 新增 slos_c6_boundary。实机待验证。
- English · Added a C6 digital baseband reset comparison, ten paired RX projections, a checked retired-slot parser and offline MCP analysis. No live trial.
- 日本語 · デジタルベースバンドのリセット比較、10 項目の受信統計の再読、記述子単位の検査と MCP ツールを追加しました。実機検証は未実施です。

## 0.0.51 · 2027-01-01

- 中文 · [C6 只收实测](verification/v51/README.md)分别验证 READY 顺序和接收缓冲区低字节清零及恢复。新增四阶段读回、主机拒绝错误顺序、MCP 离线核验和八项 Lean 引理。没有收到原始帧。
- English · Tested C6 READY order and isolated RX buffer initialization in pure Rust. Added four-stage readbacks, replay checks and eight Lean lemmas. No DMA completion.
- 日本語 · 純 Rust で READY の順序と受信バッファの初期化を個別に検証しました。4 段階の記録と復元を確認しました。DMA からのフレーム返却はありません。

## 0.0.50 · 2027-01-01

- 中文 · [C6 实测](verification/v50/README.md)验证队列提前挂接和接收过滤恢复。独立对照的 29 帧目标信标均只标记接口 3。纯 Rust 尚未收到有效帧。MCP 和 Skill 增加分路径复核。
- English · Verified C6 queue publication before frontend startup and restored the passive filter. All 29 matching vendor callbacks reported only interface 3. Pure Rust returned no descriptor.
- 日本語 · 受信開始前のキュー設定とフィルター復元を確認しました。ベンダー経路の対象 29 件はすべてインターフェース 3 のみで、純 Rust は未受信です。

## 0.0.49 · 2027-01-01

- 中文 · [目标信标实测](verification/v49/README.md)新增网络名与信道核验。独立乐鑫库对照识别 29 帧目标信标，回调不含 FCS。纯 Rust MAC 零归还。完成全片恢复、MCP 复核及 Skill 更新。
- English · Added a shared target beacon parser and per-descriptor FCS checks. A separate vendor callback matched 29 beacons without exposing FCS. Pure Rust returned no frames. Restored flash and ordinary SLOS.
- 日本語 · 共通解析器と記述子ごとの照合を追加しました。独立したベンダー経路で対象ビーコン 29 件を確認しました。純 Rust は未受信です。復元を確認しました。

## 0.0.48 · 2027-01-01

- 中文 · [C6 联网实测](verification/v48/README.md)在独立乐鑫库工程中跑通接收、WPA2 和 DHCPv4。恢复全片并重载普通 SLOS。纯 Rust 增加自动控制交叉对照和 DSSS 排序复用，仍未收到有效无线帧。MCP 分开复核两条路径。
- English · Verified a C6 WPA2 connection and IPv4 lease using the isolated vendor reference. Restored flash and SLOS. Added automatic control comparisons and shared DSSS ranking. Pure Rust RF remains unverified.
- 日本語 · 独立したベンダーライブラリで C6 の WPA2 接続と DHCPv4 を確認し、全体を復元しました。純 Rust の自動制御比較と DSSS 順位計算の再利用を追加しました。無線受信は未確認です。

## 0.0.47 · 2027-01-01

- 中文 · C6 接收启动增加两种相反的预写顺序，取消索引扫描并跟踪 MAC 队列首次变化。MCP 复核初值、自动交接及 DSSS 分段计时。未收到有效无线帧。[实测报告](verification/v47/README.md)
- English · Compare opposite C6 preset orders without gain sweeps, timestamp RX queue observations and profile DSSS acquisition and correlation. No over-air FCS passed.
- 日本語 · C6 で利得走査をせず初期値の書き込み順を反転しました。受信キューの観測時刻と DSSS 処理時間を記録しました。無線フレームの FCS 合格は 0 件です。

## 0.0.46 · 2027-01-01

- 中文 · C6 反转增益索引顺序，增加延后扫描的 quiet6 对照。记录来源 4、6 的跳变位置与回落幅度。新增固定码片位置的 DSSS 相关计算和 MCP 复算。六个窗口无线 FCS 为零。[实测报告](verification/v46/README.md)
- English · Reverse the forced index order and defer sweeps in a separate C6 image. Record SRAM outliers, compare archived RX snapshots and replay fixed DSSS layouts via MCP. No over-air FCS passed.
- 日本語 · C6 の利得設定順を反転し、別の構成で走査を受信後に移しました。SRAM の急変位置、過去の観測値、DSSS の固定配置を MCP で検証できます。無線フレームの FCS 合格は 0 件です。

## 0.0.45 · 2027-01-01

- 中文 · 验证两块 SRAM 的写入位置与分频后的周期序列。拆分接收结束字段变化、队列归还、长度与 FCS 证据。加入 16 MS/s DSSS 码片位置缓存和 MCP 复算。真实无线帧仍为零。[实测报告](verification/v45/README.md)
- English · Verified SRAM routing and decimated digital cycles, separated RX evidence by stage and added exact reuse of sample offsets for synthetic DSSS. No verified air link.
- 日本語 · SRAM の書き込み先と分周後の系列を検証しました。受信段階ごとの記録、チップ位置の再利用、MCP による再検証を追加しました。

## 0.0.44 · 2027-01-01

- 中文 · 新增 16 路正反对照、64 字循环匹配、双路方差与协方差。优化 DSSS 采样推进与截断判定，分开测量损坏帧和截断帧。MCP 复核接收实验与恢复记录。未收到有效无线帧。[实测报告](verification/v44/README.md)
- English · Compared all 16 digital routes in both directions, tracked exact cycle offsets and measured three searches on identical synthetic bursts. Added normal-mode replay to the MCP audit.
- 日本語 · 16 経路を順方向と逆方向で測定し、循環シフトと二系列の統計を追加しました。破損と途中切断を別々に計測し、通常版の復元も検証しました。

## 0.0.43 · 2027-01-01

- 中文 · 加入前端选择、基带开关、接收时钟与 MAC 就绪对照。新增限次解码搜索，保留原搜索用于复验。未确认天线 I/Q 或有效无线帧。[实测报告](verification/v43/README.md)
- English · Isolated a repeating pattern in two C6 RAM runs. Added ranked timing candidates, paired positive and negative timings and MCP replay.
- 日本語 · フロントエンド設定と MAC 準備状態を比較し、復号候補の絞り込みと処理時間の測定を追加しました。

## 0.0.42 · 2027-01-01

- 中文 · 增加 16 路数字采样对照、整圈周期检查和带采样偏差的 DSSS 解码。未知来源的采样未接入解码器。[实机报告](verification/v42/README.md)
- English · Measured C6 write cursor rates and exact repeats before MAC queue setup. Added bounded burst acquisition and independent clock and frequency offset tests. No RF frame returned.
- 日本語 · C6 の書き込み位置と反復周期を測定し、開始時刻や周波数にずれのある合成入力を検証しました。無線フレームの受信は未確認です。

## 0.0.41 · 2027-01-01

- 中文 · 新增纯 Rust 长前导码 1 Mbit/s DSSS 解码和板上合成自测，复用 MAC 帧校验。两次冷启动有 39/79 个增益响应变化。提高采样频率观察接收结束字段后仍未观察到变化，真实 FCS 帧为零。[实测与限制](verification/v41/README.md)
- English · Added a bounded DSSS decoder, a separate C6 synthetic test, faster RX status polling and MCP replay. Two cold starts differed at 39 selectors. No radio frame returned.
- 日本語 · 長いプリアンブルの DSSS 復号、実機での合成試験、受信終了状態の観測と MCP 再検証を追加しました。電源再投入で 39 項目の応答が変化しました。無線受信は未確認です。

## 0.0.40 · 2027-01-01

- 中文 · 纯 Rust 实测 CCA 计时、接收状态和全部 79 个增益索引。接收开关均能触发计时，未取得有效空口帧。[验证报告](verification/v40/README.md)
- English · Add C6 short and long timer profiles, two-way gain sweeps, RX policy and end-status sampling, MCP replay, native and WASM validation, and nine Lean proofs.
- 日本語 · C6 の CCA タイマーと利得応答を測定し、受信終了状態と設定の復元を確認しました。MCP と Skill も更新しました。

## 0.0.39 · 2027-01-01

- 中文 · C6 新增零时钟初态启动、六组接收时钟及 AGC 对照、队列轮询和恢复核验。第二次断电后同一固件的两个增益索引响应改变。全部八个开启窗口均未收到有效 FCS 帧。[实测报告](verification/v39/README.md)
- English · Add three pure Rust RAM images with paired receiver settings, sampled CCA and MAC diagnostics, native and WASM checks, MCP replay and eight Lean proofs.
- 日本語 · C6 の電源再投入後に受信クロックと AGC 設定を比較。状態復元と受信キューを検証し、MCP と Skill を更新しました。

## 0.0.38 · 2027-01-01

- 中文 · 建立 C6 官方驱动实机接收基准，加入同板纯 Rust 前后对照、寄存器采样、回放与 8 项 Lean 证明。官方两次扫描各返回两条 AP 记录，SLOS 未收到帧。[实测与限制](verification/v38/README.md)
- English · Compare passive scans with a RAM-only Rust receiver on one C6. Preserve separate observations before and after vendor initialization. Add MCP replay, WASM checks and eight Lean proofs.
- 日本語 · C6 で公式受動スキャンと純 Rust 版を比較。公式初期化後の状態保持を確認し、MCP 再検証、WASM テスト、Lean 証明 8 件を追加しました。

## 0.0.37 · 2027-01-01

- 中文 · C6 增益暂存与控制字段对照、无提交地址限制、Rust/WASM 核验、8 项 Lean 证明、MCP 记录复核和独立官方库对照构建。未写增益表，未收到无线帧。[报告](verification/v37/README.md)
- English · Verify staging and reversible receiver limits on C6. Add a separate build-only vendor reference, portable tests and MCP replay. Table contents, AGC tracking and radio reception remain unverified.
- 日本語 · C6 の一時レジスタ、受信制御値の復元、WASM、Lean 証明 8 件と MCP 検証を追加。公式ライブラリの比較版はビルドのみです。

## 0.0.36 · 2027-01-01

- 中文 · 增加 C6 接收增益索引的双向测试和基准值恢复、信道 6 信标校验、窗口内比较器采样、MCP 复核与 8 项 Lean 证明。两次 RAM 启动均未收到无线帧。[实测报告](verification/v36/README.md)
- English · Compare manual and automatic receiver controls across 79 indices. Restore a common reference, validate beacon channel tags and replay both RAM trials in MCP. Gain calibration and RF reception remain unverified.
- 日本語 · C6 の受信インデックスを往復走査し、基準値を復元。ビーコンのチャネル検証、比較器の観測、MCP 再検証と Lean 証明 8 件を追加しました。無線受信は未確認です。

## 0.0.35 · 2027-01-01

- 中文 · 新增 XIAO C6 单频只收实验、分频字和 NRX 比例的设置与恢复、Rust/WASM 全字域测试、10 项 Lean 证明和 MCP 回放。实测未收到无线帧。[记录与限制](verification/v35/README.md)
- English · Add a C6 receive-only experiment with a fixed channel 6 target. Verify divider and NRX readback and restoration. Test all 65,536 divider values offline. Actual oscillator lock remains unknown.
- 日本語 · C6 のチャネル 6 受信実験、分周値と NRX 設定の復元、MCP 記録検証、Lean 証明 10 件を追加。無線受信は未確認です。

## 0.0.34 · 2027-01-01

- 中文 · XIAO C6 增加纯 Rust 接收前端开关对照、自动增益控制与信标校验。两次 RAM 启动均无描述符交还。补充 7 项 Lean 证明、MCP 和 Skill，修复 cycle-lab 编译错误。[实机记录](verification/v34/README.md)
- English · Exercise C6 receive clocks, receiver bus and gain controls with MAC queues. Add beacon validation and read-only replay. Fix cycle-lab compilation. No wireless frames observed.
- 日本語 · C6 の受信制御とビーコン検証を追加し、cycle-lab のビルドを修正しました。2 回の RAM 起動で無線受信は未確認です。

## 0.0.33 · 2027-01-01

- 中文 · C6 新增纯 Rust 数字 MAC 初始化和双缓冲接收队列。两次 RAM 启动均确认硬件指针及复位，接收完成数为零。新增 8 项 Lean 证明和只读 MCP 回放。[实机记录](verification/v33/README.md)
- English · Initialize the C6 digital MAC, verify RX pointers and restore clocks. No RF frames received. Add Rust and WASM checks, eight Lean proofs and MCP replay.
- 日本語 · C6 のデジタル MAC 初期化、受信キュー、クロック復元を検証しました。無線受信は未確認です。Lean 証明を 8 件追加し、MCP とスキルを更新しました。

## 0.0.32 · 2027-01-01

- 中文 · 先实现 802.11 基础数据帧的纯 Rust 接收与发送接口。C6 通过 USB 完成双向逐字节核验，拒绝损坏、越界及不支持的帧。无线物理层和 802.11ax 连接仍未实现。[验证记录](verification/v32/README.md)
- English · Add a bounded non-QoS station data path and a C6 USB fixture. Validate direction, addresses, FCS, retry handling and sequence wrap. The fixture does not activate the radio.
- 日本語 · 純 Rust の非 QoS データフレーム処理を追加。C6 とホスト間で USB 経由の送受信、破損フレームの拒否、シーケンス番号の周回を確認しました。無線 PHY は未実装です。

## 0.0.31 · 2027-01-01

- 中文 · C6 新增 FE 时钟四组合对照、双长度累加器与同次写入窗口的整数比较。交接实验期间观察到完成标志。增加 17 项 Lean 证明，更新只读 MCP 和 Skill。[实测与限制](verification/v31/README.md)
- English · Compare four C6 clock states, two integration lengths and 1,025 candidate offsets. Check completion during dual-core handoff and retain the older offline verifiers. Sample identity and RF origin remain unverified.
- 日本語 · C6 のクロック 4 条件と積算長 2 種類を比較し、両コアの転送中にも完了を確認しました。サンプルの同一性と RF 由来は未確認です。

## 0.0.30 · 2027-01-01

- 中文 · C6 采用 128 字分组的 49 抽头 FIR，降低全阻带最坏泄漏。新增双核逐批核对、过载缺口两侧的限时读回、接收触发对照与 15 项 Lean 证明。更新 MCP 和 Skill。[实测与限制](verification/v30/README.md)
- English · Reduced the C6 worst stopband leak with 128-word groups. Added per-batch checks, fixed recovery windows, an RX latch comparison, 15 Lean checks and offline MCP and Skill support. RF origin remains open.
- 日本語 · C6 の入力を 128 語に分け、阻止域の最大漏れを低減しました。バッチごとの照合、欠落前後の読出し、受信トリガーの比較と 15 件の Lean 検証を追加し、MCP と Skill を更新しました。

## 0.0.29 · 2027-01-01

- 中文 · C6 加入抽取前的对称 FIR、采集期间估计器检查和限时单次主机核验。保留双核过载测试，更新 MCP、Skill、数字频率扫描和 Lean 证明。[实测和边界](verification/v29/README.md)
- English · Added a symmetric C6 prefilter, concurrent estimator checks and a time-limited read of filtered tails. Updated the response sweep, LP regression, evidence tools and Lean models. RF origin remains open.
- 日本語 · C6 の間引き前の FIR、取得中の推定器検査、時間制限付きのホスト照合を追加しました。周波数応答、過負荷、MCP、Skill と Lean の検証を更新しました。

## 0.0.28 · 2027-01-01

- 中文 · C6 增加 HP 到 LP 的四槽队列、序号与双核摘要核对、过载恢复、六组数字输入和三种估计器对照。调整 D0 审计起始时机。更新 MCP、Skill 和 10 项 Lean 证明。[实测与限制](verification/v28/README.md)
- English · Added a four-slot HP to LP queue, sequence and digest checks, overload recovery, six digital controls, estimator contrasts and phase-aware D0 checks. Updated evidence tools and Lean proofs. RF remains unverified.
- 日本語 · C6 のコア間転送、過負荷時の復帰、6 組の合成入力、推定器の対照試験を追加しました。D0 の検証開始時点、MCP、Skill と Lean 証明を更新しました。

## 0.0.27 · 2027-01-01

- 中文 · C6 增加双区实时轮换、逐字检查和连续 1,024 点求和，MCP 与 Skill 支持复核。新增 11 项 Lean 证明。[实测和未通过的试验](verification/v27/README.md)
- English · Added C6 two-bank validation, continuous block sums, timing and estimator controls, evidence replay and 11 Lean proofs. RF origin remains open.
- 日本語 · C6 の 2 領域の切替、連続した 1,024 点の集計、時間検査と推定器の対照実験を追加しました。MCP、Skill と Lean の検証を更新しました。

## 0.0.26 · 2027-01-01

- 中文 · 修正 C6 接收选择项的回读位置，保留 ROM 位置对照。新增三档环形写入、天线开关 ABBA 对照、方差与相关性核验。S3 使用逐条编号的状态回复，交付压力试验扩至六次暂停。MCP、Skill 与 9 项 Lean 证明同步更新。[实测和失败记录](verification/v26/README.md)
- English · Verified the alternate C6 RX field mapping, circular cursor speeds and an ABBA antenna switch comparison. Added tagged S3 progress replies, six backpressure episodes and updated evidence tools. RF remains unverified.
- 日本語 · C6 の受信設定の読み戻し先を修正し、循環バッファとアンテナ切替を比較しました。S3 の応答に番号を付け、6 回の中断を検証しました。RF 由来かは未確認です。

## 0.0.25 · 2027-01-01

- 中文 · C6 新增 16 组接收对照、两种窗口长度和 MCP 复核。S3 加入控制台限流和长测，补充插值波形与分阶段误差分析。新增 6 项 Lean 证明。[实测与失败记录](verification/v25/README.md)
- English · Compared 16 C6 RX profiles at two lengths. Added host credits, extended S3 pressure tests, five interpolated tones and independent error analysis. RF origin remains unverified.
- 日本語 · C6 の受信設定 16 種類を 2 種類の窓長で比較しました。S3 は要求数の制限、長時間試験と補間誤差の検証を追加しました。RF 受信は未確認です。

## 0.0.24 · 2027-01-01

- 中文 · C6 新增独立接收时钟、前端复位和路径对照。S3 控制台在 USB 忙时保留发送位置和 DMA 租约，主机记录失败阶段。十六窗抽取与 MCP 增加第 64 倍频附近的测试。新增 12 项 Lean 证明。[实测与失败记录](verification/v24/README.md)
- English · Added C6 RX clock and FE reset controls. Staged S3 replies across endpoint stalls and expanded the decimator to sixteen windows. RF remains unverified.
- 日本語 · C6 の受信クロックとデジタルリセットを比較し、S3 の USB 送信を再開可能にしました。16 窓で第 64 高調波付近を検証しました。RF 受信は未確認です。

## 0.0.23 · 2027-01-01

- 中文 · C6 增加有界接收估计器对照与 USB 停读试验。S3 八窗抽取覆盖第 32 倍附近。MCP 和 Skill 区分负结果、合成流量和射频证据。新增 11 条 Lean 证明。[实测](verification/v23/README.md)
- English · Added C6 estimator timeouts, USB endpoint stall accounting and eight shifted S3 windows. Added 32nd-band controls and offline checks. RF remains unverified.
- 日本語 · C6 の推定器と USB 停止を検査しました。S3 の窓を 8 個に増やし、第 32 高調波付近を確認しました。RF 受信は未確認です。

## 0.0.22 · 2027-01-01

- 中文 · C6 增加时钟切换、基带 ADC 配置只读检查和主机分项审计。USB 按包发送，残缺命令主动到期。S3 的四窗抽取在第十六倍频附近降低了残留，实测变长分段和 82 组向量。[验证记录](verification/v22/README.md)保留时限代价与全零结果。
- English · Added 36 C6 clock controls, read-only BBPLL snapshots, bounded USB output, explicit fragment expiry and host timing diagnostics. Tested four staggered S3 windows on 82 cases including unequal cuts. RF origin unverified.
- 日本語 · C6 に 36 区間のクロック試験、BBPLL の読み取り、USB 分割送信、期限切れ通知と時間監査を追加しました。S3 の四つの窓によるフィルターは不等長区間を含む 82 ケースで確認しました。RF 受信は未確認です。

## 0.0.21 · 2027-01-01

- 中文 · 增加 C6 天线选择、时钟、接收控制总线与 16 路对照。S3 交错双窗滤波降低第八倍附近残留，修复过期命令尾部残留，增加 73 组合成向量及 MCP 复核。[实测记录](verification/v21/README.md)保留失败与射频归因限制。
- English · Added C6 path controls, staggered S3 filtering, expired-command handling, 73 vector cases and read-only MCP checks. All completed C6 windows were zero. RF unverified.
- 日本語 · C6 の経路比較、S3 のずらした二つの窓によるフィルター、期限切れの処理、73 ケースと MCP 検証を追加しました。RF 受信は未確認です。

## 0.0.20 · 2027-01-01

- 中文 · 新增 XIAO ESP32-C6 双核 RAM 移植、定时 ADC、LP 回执、看门狗、数字采样实验和 MCP 复核。修正 RAM 启动时的 ADC 复位状态与 USB 诊断造成的采样缺口。[实测](verification/v20/README.md)含高阶折叠频带与 S3 回归，尚无射频归因。
- English · Added XIAO C6 HP/LP ADC acquisition, a Rust host probe, watchdog injection, guarded digital capture and MCP checks. Corrected ADC initialization and moved packetization out of the USB path. Higher alias tests and S3 regression included. RF unverified.
- 日本語 · XIAO C6 の HP/LP による ADC 取得、監視、デジタル取得試験と MCP 検証を追加。起動時の ADC 設定と USB 処理中の欠落を修正し、高次折り返しと S3 の回帰を検証しました。RF 受信は未確認です。

## 0.0.19 · 2027-01-01

- 中文 · 过滤后的交付扩展至单次 16,384 段和三次背压恢复。改用 512 点累加与四级八点滑动和，增加双核合成对照、WASM 固定向量、MCP 扫频及 13 条证明。[实测与局限](verification/v19/README.md)。
- English · Extended filtered delivery to 16,384 segments and three credit stalls. Reworked the fixed-point filter, added a dual-core synthetic harness, WASM vectors, an MCP sweep and thirteen proofs. No RF attribution.
- 日本語 · 16,384 区間の処理と 3 回の送信停止・復帰に対応しました。固定小数点フィルターを更新し、双核での合成試験、WASM 固定ベクトル、MCP 周波数検査、証明 13 件を追加しました。RF 入力は未確認です。

## 0.0.18 · 2027-01-01

- 中文 · 双核分区计算定点滤波与 4,096 倍降采样。增加独立协议、缺口检查、11 条 Lean 证明和只读 [MCP 与 Skill](mcp/README.md)。[实机记录](verification/v18/README.md)区分正常接收、背压和未订阅。射频输入未确认。
- English · Added dual-core fixed-point decimation by 4,096, distinct filtered records, gap checks, eleven proofs, four local MCP tools and a companion Skill. Board trials cover normal, paused and unsubscribed operation. Physical RF input remains unverified.
- 日本語 · 双核での固定小数点フィルターと 4,096 分の 1 への間引き、専用フレーム、欠落検出、証明 11 件、ローカル MCP ツール 4 件と Skill を追加しました。通常、停止、未購読を実機で検証しました。RF 入力は未確認です。

## 0.0.17 · 2027-01-01

- 中文 · 新增显式订阅的数字 IQ 窗口、8 帧有界队列和 Rust 主机接收器。实测暂停补充额度、满队列丢新帧与恢复。增加 9 条形式证明。默认镜像无 IQ 输出。[验证记录](verification/v17/README.md)只确认片内数据交付。
- English · Added opt-in digital IQ windows, an eight-frame queue and a Rust host receiver. Tested credit starvation, drop-new overflow and recovery. Added nine proofs. The default image exports no IQ. RF input remains unverified.
- 日本語 · 明示的な購読によるデジタル IQ 出力、8 フレームのキュー、Rust 受信ツールを追加しました。送信枠の補充停止、満杯時の新規フレーム破棄、復帰を実機で確認し、証明を 9 件追加しました。通常版は IQ を出力しません。RF 入力は未確認です。

## 0.0.16 · 2027-01-01

- 中文 · 双缓冲长测扩展至单次 4,096 段，新增固定空间统计、进度检查点及首次异常定位。第 33 段故意超时，拒绝覆盖后独立复测 128 段。新增 8 条形式证明。[实机记录](verification/v16/README.md)仅确认片内数字处理。
- English · Extended a single run to 4,096 segments. Added fixed-space accounting, progress checkpoints and first-failure reporting. A delayed reader at segment 33 blocked reuse, followed by a fresh 128-segment recovery run. Added eight proofs. RF input remains unverified.
- 日本語 · 1 回の取得を 4,096 区間に拡張し、固定メモリでの集計、進捗確認、最初の異常位置の記録を追加しました。第 33 区間の遅延で上書きを拒否し、再開後に 128 区間を検証しました。証明を 8 件追加しました。RF 入力は未確認です。

## 0.0.15 · 2026-12-31

- 中文 · 在完整统计对照之外新增分项计时、整块检查和多轮复用。[六次实机验证](verification/v15/README.md)共 96 段、84 次复用，最小归还余量 195 µs。固定延迟均触发拒绝。新增 8 条形式证明。尚未验证长时无损采样或射频输入。
- English · Added timing breakdowns, full-bank occupancy checks and bounded reuse alongside the full statistical controls. Across six boots, 96 segments and 84 reuses yielded a minimum return margin of 195 µs. All injected delays blocked reuse. Added eight proofs. Sustained capture and RF input remain unverified.
- 日本語 · 従来の統計処理に加え、処理別の計測、全領域の検査、バッファの反復利用を実装しました。実機で 96 区間、再利用 84 回、返却の余裕は最小 195 µs でした。遅延時は毎回再利用を拒否しました。証明を 8 件追加しました。長時間の連続取得と RF 入力は未確認です。

## 0.0.14 · 2026-12-31

- 中文 · 测得相邻短窗的控制间隔为 2,608 至 2,619 µs。新增纯 Rust 双缓冲交接、忙块保护、主机复算和 8 项形式证明。[12 轮板测](verification/v14/README.md)均在忙块被覆盖前停机。尚未实现持续采集。
- English · Measured gaps between snapshot commands, added a Rust two-bank handoff, busy-bank protection, host checks and eight proofs. All 12 trials stopped before reusing a busy bank. Sustained capture remains open.
- 日本語 · 単発取得の間隔を測定し、Rust による二重バッファの受け渡し、上書き防止、ホスト検証、8 件の証明を追加しました。実機試験 12 回すべてで再利用を拒否して停止しました。連続取得は未達です。

## 0.0.13 · 2026-12-31

- 中文 · 启用接收后重写四个偏置中点，新增双历史与增益对照、单触发 4,096 对采样和三频点离线误差估计。[六次板测](verification/v13/README.md)通过。未验证本振锁定和连续射频接收。
- English · Reapplied midpoint trims after RX activation, added history and gain controls, 4,096-pair single triggers and a three-reference offline estimator. Six board runs passed. LO lock and continuous RF reception remain unverified.
- 日本語 · 受信開始後の中点再設定、履歴と利得の比較、単発 4,096 組の取得、3 周波数によるオフライン推定を追加しました。実機試験 6 回を実施し、局部発振器のロックと連続受信は未確認です。

## 0.0.12 · 2026-12-31

- 中文 · S3 只收实验新增四路直流偏置扫描、两步有界校正、独立窗口及中点回退验证。复测调制解调器重新上电后的数字基线。新增无堆 Rust 模型、主机独立复算和[六次板测记录](verification/v12/README.md)。射频接收仍未确认。
- English · Added four DC sweeps, two bounded trim steps, independent host checks, held-out windows and modem baseline recovery. Six hardware trials passed. RF reception remains unverified.
- 日本語 · 直流偏りの 4 系統の測定、2 段階補正、ホスト側の独立検算、未使用区間での検証、再給電後の基準値確認を追加しました。実機試験 6 回を検証し、無線受信は未確認です。

## 0.0.11 · 2026-12-31

- 中文 · 新增 S3 只收实验、PBUS 回读与恢复检查、分量统计和五次实机记录复核。两路变化可重复，尚有直流偏置，未证实天线接收。[实测](verification/v11/README.md)
- English · Added a receive-only S3 experiment, PBUS readback and restoration checks, bounded statistics and five boot transcripts. Both components vary with substantial DC bias. RF reception remains unverified.
- 日本語 · S3 の受信実験、PBUS の読み戻しと復元確認、統計処理、起動 5 回分の検証を追加しました。両成分の変化と大きな直流偏りを観測し、無線受信は未確認です。

## 0.0.10 · 2026-12-31

- 中文 · 参考 ESP-SDR 的公开接口，以 Rust 实现 S3 固定数字快照、链接期栈区隔离、采样内存归还和清零检查。三档实测均写满，I、Q 全零。原生射频未通过。详见[实测与限制](verification/v10/README.md)。
- English · Add S3 digital snapshots in Rust, isolate the stack at link time and verify bank release and scrubbing. All three divider settings completed. IQ was zero throughout. Native RF remains unverified.
- 日本語 · Rust による S3 デジタル記録、リンク時のスタック分離、メモリ返却と消去の検証を追加。3 段階で書き込みを確認しました。IQ は全てゼロで、無線受信は未確認です。

## 0.0.9 · 2026-12-31

- 中文 · 新增纯 Rust 调制解调器上电、复位、隔离恢复和相对时钟测量。实板验证丢弃计数后的恢复。新增离线数字 IQ 校正和独立窗口复核。尚未完成模拟校准或原生 IQ 采集。见[实测记录](verification/v9/README.md)。
- English · Add a Rust modem power and reset trial, rollback after injected loss, relative clock measurements and offline digital IQ correction with held-out checks. Analog RF calibration and native IQ remain open.
- 日本語 · Rust によるモデムの電源制御、リセット、測定失敗後の復旧、相対クロック測定と別区間でのデジタル IQ 補正検証を追加。アナログ校正と自前の IQ 取得は未完了です。

## 0.0.8 · 2026-12-31

- 中文 · 增加无堆 IQS1 解析、样本连续性检查、外部接收器连续记录和单音分析。独立实验镜像在 CPU 1 校验实录帧并拒绝损坏帧。未实现 SLOS 原生 PHY 启动，未验证卫星接收。见[实测和限制](verification/v8/README.md)。
- English · Add bounded IQS1 parsing, loss detection, continuous external receiver recording, a single-tone check and wired replay on CPU 1. Native radio initialization and satellite qualification remain open.
- 日本語 · IQS1 の解析、欠落検出、外部受信機の連続記録、単一トーンの検査、CPU 1 での有線再生試験を追加。内蔵無線の初期化と衛星受信の検証は未完了です。

## 0.0.7 · 2026-12-31

- 中文 · 新增独立 Rust 主机工具 slos-iq，支持外部接收固件的 4 位和 8 位 FSB1 快照、接收审计、完整性校验及相对频谱。实测 4,193,280 对 IQ 并用 SpaceXway 复核。SLOS 板级镜像仍为 rf=0。详见[对照实验](verification/v7/README.md)。
- English · Add a standalone Rust host recorder for audited 4-bit and 8-bit FSB1 snapshots, integrity checks and relative spectra. Cross-check 4,193,280 IQ pairs with SpaceXway. The external receiver runs separately from the SLOS RAM image, which still reports rf=0.
- 日本語 · 外部受信機用の Rust ホストツールを追加。4 ビットと 8 ビットの FSB1 記録、受信監査、整合性確認、相対スペクトルに対応。実測した 4,193,280 組の IQ を SpaceXway で照合しました。SLOS の RAM 版は引き続き rf=0 です。

## 0.0.6 · 2026-12-31

- 中文 · 支持 8 把锁的传递优先级继承、成环拒绝和等待超时。新增绝对时间定时器、驱动注册与资源仲裁、PROFILE 运行统计。XIAO S3 分别验证单次及周期唤醒、ADC1 连续采样和 GDMA 双缓冲。50 kS/s 输入只在采集实验中启用，USB 保留 1 kHz 遥测。详见[验收记录](verification/README.md)。
- English · Add transitive priority inheritance, cycle rejection and timed waits across eight mutexes. Introduce absolute timers, driver registration, resource arbitration and PROFILE diagnostics. Separate XIAO S3 labs exercise one-shot and periodic wakes and double-buffered 50 kS/s ADC input. USB telemetry stays at 1 kHz.
- 日本語 · 8 個のロック間の優先度継承、循環待ちの拒否、タイムアウト、絶対時刻タイマー、ドライバー登録と資源管理、PROFILE 統計を追加。XIAO S3 では単発・周期起床と 50 kS/s の ADC 二重バッファ入力を別々に検証。USB 出力は 1 kHz です。

## 0.0.5 · 2026-12-31

- 中文 · 新增静态任务查询、事件、计数信号量、消息队列、单锁优先级继承和定长内存池。抽象时钟、ADC 和 DMA 接口。XIAO S3 使用 GDMA 暂存输出帧，新增 USB v2 OBJECTS 和锁竞争、损坏帧实验。尚无 DMA 硬件沙箱或射频采集。
- English · Add task snapshots, events, counting semaphores, queues, single-mutex priority inheritance, a fixed pool and clock, ADC and DMA contracts. Validate GDMA-staged frames before USB delivery. Add OBJECTS telemetry, contention and damaged-frame labs. No DMA sandbox or RF capture.
- 日本語 · タスク参照、イベント、計数セマフォ、キュー、単一ロックの優先度継承、固定長プールとハードウェア抽象化を追加。GDMA 転送後の照合、OBJECTS、競合と破損フレームの試験を導入。DMA のハードウェア分離と無線受信は未実装です。

## 0.0.4 · 2026-12-31

- 中文 · 增加资源所有权表、任务栈硬件访问控制、首个致命故障锁定和切换计时。USB v2 增加 FAULT 和 BENCH。实测跨区读写拒绝、运行中越权、panic 和超时复位。两核共享权限配置及公共 RAM。
- English · Add fixed resource ownership, banked task stacks, first-fault reporting and timing measurements. USB v2 adds FAULT and BENCH. Verify denied reads and writes, live protection faults, panic and timeout resets. Both CPUs share the configuration and common RAM.
- 日本語 · 資源の所有権、タスク別スタック保護、最初の致命的な異常の記録、実行時間計測を追加。USB v2 に FAULT と BENCH を追加。領域外アクセス拒否、実行中の保護違反、panic、停止時のリセットを実機で確認。権限設定と共通 RAM は両 CPU で共有します。

## 0.0.3 · 2026-12-31

- 中文 · 将全系列硬件共用的 Rust 实时系统目标写入[项目约定](MISSION.md)。引入静态优先级调度、独立栈和现场切换。XIAO S3 实测两核 SRAM 代码写保护、抢占恢复及自检任务限次重启。USB v2 新增只读 KERNEL。仍共享可写内存，尚未接入射频。
- English · Record the shared Rust RTOS mission. Add fixed-priority scheduling, independent stacks, context switching and USB v2 KERNEL telemetry. Verify code write protection on both CPUs, preemption and one bounded self-test restart. Writable memory stays shared. ADC only.
- 日本語 · 共通 Rust RTOS の長期目標を明文化。固定優先度、独立スタック、コンテキスト切替、USB v2 KERNEL を追加。両 CPU のコード書き込み保護、プリエンプションからの復帰、自己診断タスクの再起動を実機で検証。書き込み可能なメモリは共有し、受信は ADC のみです。

## 0.0.2 · 2026-12-31

- 中文 · 系统定时器中断抢占组帧任务。新增硬件看门狗、短暂故障重试、离线锁定、协议 v2 数据帧及实板故障注入测试。当前只接收 D0 ADC，IQ 使用合成数据验证。
- English · Separate interrupt-driven sampling from frame assembly. Add watchdog gating, bounded retry, ABI 2 framed reads and isolated fault builds. I/Q tests use synthetic data.
- 日本語 · 割り込み取得とフレーム化を分離し、ウォッチドッグ、再試行制限、通信仕様 v2、障害試験を追加。実機は ADC、IQ は合成データです。

## 0.0.1 · 2026-12-31

- 中文 · 从 0.0.0 起建立独立工程。新增实时周期调度、通用服务监督、单向通信库、XIAO ESP32-S3 双核心 RAM 示例、主机验证工具与 Lean 4 规约。实测仅限 ADC 诊断。尚无射频接收或硬件权限隔离。
- English · Initial portable Rust executives, bounded one-way IPC, XIAO ESP32-S3 dual-core RAM example, native probe and Lean 4 contracts. ADC diagnostics only. No RF or hardware-enforced isolation.
- 日本語 · 周期実行、進行監視、単方向 IPC、XIAO ESP32-S3 用 RAM 実行例、検証ツール、Lean 4 仕様を追加。実測は ADC 診断のみ。無線受信とハードウェア分離は未実装です。
