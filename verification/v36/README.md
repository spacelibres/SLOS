# 0.0.36 · C6 接收增益控制与信标对照

2027-01-01 · Seeed XIAO ESP32-C6 rev 0.2 · 纯 Rust · 两次独立加载[同一 RAM 镜像](images.txt) · 标称 2437 MHz，信道 6。

**结论**　手动路径下，改变索引没有改变前端读数。交出手动控制后，79 个索引对应 73 种可重复的读数。只清除强制位会留下最后一次选择的读数。显式切回同一参考后，两种顺序的接收窗口具有相同的起始值。尚无板端接收成功的证据。

## 现场结果

| RAM 启动 | 关 / 开累计 μs | 索引数 / 不同值 | 回程差异 | 分频字恢复 | 描述符交还 | 信标 / 数据帧 |
| --- | --- | --- | --- | --- | --- | --- |
| [首次](c6-gain6.txt) | 500003 / 500003 | 79 / 73 | 0 | 2/2 | 0 | 0 / 0 |
| [重载](c6-repeat.txt) | 500003 / 500003 | 79 / 73 | 0 | 2/2 | 0 | 0 / 0 |

| 每次启动的开启窗口 | 手动读数 | 释放后 | 再等 1 ms | 显式选 0 再释放 | 250 次观察的变化数 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0 → 78 → 0 | 201472 | 201367 | 201367 | 201367 | 0 |
| 78 → 0 → 78 | 201472 | 201558 | 201558 | 201367 | 0 |

每条路径每个窗口共 158 次选择，每次两次读数一致。主机在每次启动内逐项比对两个方向的映射。两次启动的等值关系和端点相同。数字码没有标定单位。稳定响应不足以证明表的来源、正确初始化或自动增益跟随输入。

四个开启窗口各 10 次比较器采样，位 3:2 均为 1，读取错误为零。未运行搜索、校准或发射。没有独立频率参考，本振实际频率和锁定状态未知。[字段、时序和资料依据](../../boards/xiao-c6/PORT.md)

电脑网卡在实验期间可见 2.4 GHz、信道 6、802.11ax 的目标网络。仅用作环境参照，未连接、未使用密码、未切换路由器。网卡的网络列表可能含缓存，不能证明板端在具体窗口内收到该信号。没有可控开关对照。两个开启窗口与两个关闭窗口的接收队列均无描述符交还，无法判断同步、解调或帧交付在哪一步受阻。

## 复验

- 按[板级说明](../../boards/xiao-c6/README.md)在授权范围内加载 gain6-lab，用 `slos-c6 $port --gain6` 核对冻结记录。未写 Flash。最后重载[普通镜像](c6-normal.txt)，核验 32 帧、1,024 个 D0 样本和实验命令拒绝。
- 每次实验通过 64 帧双向 USB 检查和 2,048 帧 D0 检查，二者单独计数。未调用厂商二进制 PHY。S3 仅交叉编译。
- Rust 工作区发布模式 222 项测试通过。原生与 WASM 向量输出一致。另在 WASM 执行[映射、错误输入与恢复测试](../../rt/tests/c6_gain.rs)。[信标测试](../../rt/tests/c6_front.rs)覆盖全部字节值、冲突、重复、截断及 FCS 错误。可移植库在 WASM、Cortex-M、Linux x86-64 和 macOS arm64 目标构建通过。
- C6 gain、gain6、synth、phy、wifi、mac 和普通镜像构建通过。拒绝 gain6 与 usb、stall、domain、handoff 的冲突组合。MCP `slos_c6_verify({}).gain_v36` 复核公开摘要，无设备访问。
- [Lean 4.19.0 与 mathlib4](../../formal/SLOS.lean)新增 8 项，覆盖往返顺序、索引与分块边界、字段编码、采样点和分桶范围。共 348 份公理报告，无 sorryAx。证明限于数学模型，无法确认物理增益和射频锁定。

## English

Two RAM boots gave 73 distinct front-end codes for 79 receiver indices. The last forced code persisted after release. Explicit reference selection removed the order dependence. A host adapter could see a channel 6 network. The C6 returned no descriptors or frames. Gain calibration, tracking and oscillator lock remain unverified. The normal image was restored in RAM.

## 日本語

RAM 起動 2 回で 79 個のインデックスに対して 73 種類の値を確認しました。強制解除後も最後の値が残るため、同じ基準値を明示的に選択しました。PC からチャネル 6 のネットワークを確認しましたが、C6 の受信フレームはゼロです。利得校正、自動追従、発振器のロックは未確認です。通常版を RAM に戻しました。
