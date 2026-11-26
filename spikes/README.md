# P0 实验（plan.md 第 8 节）

三个独立的小程序，不进主代码。`bin\` 里是编好的程序，`out\` 里是自动生成的截图。

## 8.2 中文输入法（请你测）

双击 `bin\ime.exe`（或在这个文件夹里运行 `.\bin\ime.exe`）。左下是聊天输入框，白板上有一张蓝框卡片也能打字。用微软拼音、搜狗、微信输入法各试一遍：

- 候选窗贴着光标（两个框都看；滚轮缩放白板后再看卡片上的框）
- 打拼音时，拼音下面有下划线
- 不丢字、不重字
- 输入中按 Shift 切中英、按 Esc 取消、按退格删拼音，都正常
- 切到别的窗口再切回来，还能接着打
- 如果方便，把系统缩放改成 125% 和 150% 各试一次

## 8.3 文字清晰度（请你看）

打开 `out\8.3-100.png`、`8.3-125.png`、`8.3-150.png`、`8.3-200.png`（用照片查看器看原大小，不要缩放）。每张从上到下：vello、vello 加微调、glyphon、系统自带的文字渲染。

- 第一块（vello）的 12、13 号中文是否发虚、笔画是否糊
- 和最下面的系统字比，能不能接受
- `out\8.3-zoom.png` 是缩放过程中的几帧，字形有没有忽粗忽细
- 双击 `bin\combo.exe`，用滚轮缩放白板，看字有没有抖

## 8.1 版本组合（已自动测完）

`out\8.1-dx12.png`、`out\8.1-vulkan.png` 是自动跑完留下的截图。你可以双击 `bin\combo.exe` 拖动、缩放、拉窗口边看看会不会闪。

## RD1 PDFium 中文（已自动测完，2026-11-25）

`pdf\`：pdfium-render 0.9.6 + pdfium-binaries chromium/8125（`scripts\fetch-pdfium.ps1` 下到 `third_party\pdfium\`）。
三份样本由 `pdf\samples\` 生成，不进库：`embedded.html` 用 Edge 无头打印（内嵌微软雅黑子集）、`nonembed.py` 手写 STSong-Light + UniGB-UCS2-H 不内嵌、`scan.py` 用 PIL 画成 200dpi 纯图片。

| 样本 | 渲染 | 取字 | 逐字框 |
|---|---|---|---|
| 内嵌字体 | 对 | 全对，含标点、数字、英文 | 有，行高一致 |
| 不内嵌 | 对（系统宋体顶上） | 全对 | 有 |
| 扫描版 | 对 | 空（要 OCR，导入管线的活） | 无 |

绑定 dll 约 0.5 秒（冷），开书 1–3 ms，2 倍渲染一页 7–33 ms（debug）。

## 开发者用

```
cargo build --release                         # 需先设 RUSTUP_HOME / CARGO_HOME，CARGO_TARGET_DIR=C:\rust\target\spikes
set WGPU_BACKEND=vulkan & combo --auto 600 --novsync   # 自动跑：打印帧率和校验错误数，存截图后退出
powershell -File text\system_ref.ps1 ; text            # 重新生成 8.3 对比图
spike-pdf <pdfium.dll 所在目录> <输出目录> a.pdf b.pdf  # RD1：打印页尺寸、取字、字框，存第一页 PNG
```
