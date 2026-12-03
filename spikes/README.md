# P0 实验（结果和结论见 docs/design/spikes.md）

三个独立的小程序，不进主代码，三个都已验收。`bin\` 里是编好的程序；`out\` 是它们自己生成的对比图，已不进库（需要时按下面「开发者用」重新生成）。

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
