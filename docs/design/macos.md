# macOS 版

主人没有 Mac，所以 macOS 版在 GitHub 的 macOS 机器上编、打包（私有仓库，工作流 `.github/workflows/mac.yml`，`mac` 分支每次推送或手动触发）。产物是 Actions 里的 `Knowledge-Engine-macos-arm64`（里面是 `Sprout-<版本>-macos-arm64.dmg`：`Sprout.app` 加一个指向"应用程序"的链接，拖过去即装；ad-hoc 签名，没有付费开发者账号：第一次要右键 → 打开，提示"已损坏"时在终端跑 `xattr -dr com.apple.quarantine /Applications/Sprout.app`）。

## 各处怎么分平台（一处一个文件，别处不写 if）

| 事 | Windows | macOS | 在哪 |
|---|---|---|---|
| 主进程和命令行、kb-mcp 之间的连接 | 命名管道 | Unix 套接字（用户临时目录，0600） | `kb-bridge/src/pipe/` |
| 起本机 Claude Code、结束整棵进程树 | Job | 新进程组 + SIGKILL（软件崩了不会替我们收，kb-mcp 读到 EOF 自己退） | `kb-ai/src/claude_code/process/` |
| 扫描页和图片 OCR | Windows.Media.Ocr | 暂无（桩，取不到字，其余照常；以后接 Apple Vision 只换 `ocr_none.rs`） | `kb-reader/src/extract/` |
| 系统"减少动态效果" | 读系统设置 | 暂时恒为否 | `kb-app/src/os_motion.rs` |
| 数据目录（默认库、模型、崩溃日志） | `%APPDATA%` | `~/Library/Application Support` | `kb_domain::paths` |
| 快捷键主修饰键 | Ctrl | Command | `kb-app/src/window.rs` `primary_modifier` |
| 触控板 | 滚轮整格 = 缩放 | 双指滑动（像素）= 平移，捏合 = 绕光标缩放 | `kb-app/src/board_page.rs` |
| 显卡后端 | Vulkan 优先、DX12 备用 | Metal | `kb-render/src/device.rs` |
| PDFium | `pdfium.dll`（程序旁） | `libpdfium.dylib`（`Contents/Frameworks`） | `kb-app/src/books.rs` |
| 密钥 | 凭据管理器 | 钥匙串（keyring 自带） | `kb-ai/src/secret.rs` |

kb-mcp 和 kb 放在 `.app` 的 `Contents/MacOS/` 里和主程序同目录（kb-ai 靠"程序旁边"找 kb-mcp）。主题等 assets 已编进程序，`.app` 里不再放一份。

## 打包

`scripts/fetch-pdfium-mac.sh`（下和 Windows 同一版 bblanchon/pdfium-binaries）→ `cargo build --release -p kb-app -p kb-cli -p kb-mcp` → `scripts/package-mac.sh`（Info.plist、复制、ad-hoc 签名、hdiutil 打 .dmg）。

## 只能在真 Mac 上看的

触控板手感（平移速度、捏合灵敏度）、Retina 清晰度、Command 快捷键和输入法、Metal 下的帧率、从 Finder 双击启动时找 Claude Code（PATH 很短，已补 Homebrew 和 `~/.local/bin`）。
