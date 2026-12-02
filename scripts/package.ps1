# 便携版打包：release 编译三个程序，连同 pdfium.dll、assets/、第三方声明和使用说明收进 dist/knowledge-engine-<版本>/，再打成 zip。
# 用法：scripts/package.ps1   （环境变量照 CLAUDE.md：RUSTUP_HOME、CARGO_HOME、CARGO_TARGET_DIR）
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# 版本只在根 Cargo.toml 的 [workspace.package] 里写一次
$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$name = "knowledge-engine-$version"
$out = Join-Path $root "dist\$name"
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }

cargo build --release -p kb-app -p kb-cli -p kb-mcp
if ($LASTEXITCODE -ne 0) { throw 'cargo build 失败' }

if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force $out | Out-Null
foreach ($exe in 'kb-app.exe', 'kb.exe', 'kb-mcp.exe') { Copy-Item (Join-Path $target "release\$exe") $out }
# kb-reader 的文档线程从程序旁边加载 pdfium.dll（版本钉在 fetch-pdfium.ps1）
& (Join-Path $PSScriptRoot 'fetch-pdfium.ps1')
$pdfium = Join-Path $root 'third_party\pdfium'
Copy-Item (Join-Path $pdfium 'bin\pdfium.dll') $out
# 第三方声明：仓库里的 NOTICE 后面接上 pdfium-binaries 和 PDFium 各组件的许可证原文
$notice = [IO.File]::ReadAllText((Join-Path $root 'NOTICE'), [Text.Encoding]::UTF8)
foreach ($f in @(Get-Item (Join-Path $pdfium 'LICENSE')) + @(Get-ChildItem (Join-Path $pdfium 'licenses') | Sort-Object Name)) {
    $notice += "`r`n`r`n==== pdfium.dll: $($f.Name) ====`r`n`r`n" + [IO.File]::ReadAllText($f.FullName, [Text.Encoding]::UTF8)
}
[IO.File]::WriteAllText((Join-Path $out 'NOTICE.txt'), $notice, (New-Object System.Text.UTF8Encoding $true))
Copy-Item -Recurse (Join-Path $root 'assets') (Join-Path $out 'assets')

# 说明用 UTF-8 带 BOM 写，记事本才不会乱码
$readme = @'
Sprout（便携版）

打开：双击 kb-app.exe。第一次打开会在“文档”文件夹里生成一个“Sprout 教程库”，边做边学；之后每次打开上次用的库。

填密钥：在窗口右侧聊天面板的密钥框里粘贴 Anthropic 密钥；也可以在命令行运行 kb.exe key set。密钥存在 Windows 凭据管理器，不写进文件。没填密钥时用假模型，不联网。

在 Claude Code 里加 MCP（把路径换成你的）：
claude mcp add knowledge-engine -- "C:\路径\kb-mcp.exe" "C:\你的知识库文件夹"

数据存在哪里：知识库是一个文件夹，笔记是里面的 Markdown 文件，布局和历史在文件夹里的数据库。设置页的“知识库”一节可以新建自己的库（文档文件夹里的“Sprout”）、打开别处的文件夹、在最近的库之间切换；也可以 kb-app.exe "文件夹路径" 直接打开某个文件夹。上次用的库记在 %APPDATA%\knowledge-engine\libraries.toml。本地检索模型第一次使用时下载到 %APPDATA%\knowledge-engine\models。
'@
[System.IO.File]::WriteAllText((Join-Path $out '使用说明.txt'), $readme, (New-Object System.Text.UTF8Encoding $true))

$zip = Join-Path $root "dist\$name.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path $out -DestinationPath $zip
Write-Host ("{0}  {1:N1} MB" -f $zip, ((Get-Item $zip).Length / 1MB))
