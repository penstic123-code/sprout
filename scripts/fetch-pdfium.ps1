# 下载 PDFium 预编译库（kb-reader 的文档线程用，docs/design/reading.md 第 1 节）到 third_party/pdfium/（git 不收）。
# 来源只认 bblanchon/pdfium-binaries 的 GitHub 发布页；版本和 SHA256 钉在这里，和 pdfium-render 的 pdfium_<版本> 特性对上。
# 用法：powershell -File scripts\fetch-pdfium.ps1   （已下好且校验一致就什么都不做；package.ps1 和 kb-reader 的测试都靠它）
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # PowerShell 5.1 画进度条会把下载拖慢几十倍
$root = Split-Path -Parent $PSScriptRoot

# 升级时三处一起改：这里的 tag 和 sha256、根 Cargo.toml 里 pdfium-render 的 pdfium_<版本> 特性
$tag = 'chromium/8125'
$asset = 'pdfium-win-x64.tgz'   # 不要 V8 / XFA 版：我们不跑 PDF 里的脚本，也不要 XFA 表单
$sha256 = '9a964261760cff52570aabf038ab346d3a5034dd8b30d0d5fe8861235d356b8b'

$dir = Join-Path $root 'third_party\pdfium'
$stamp = Join-Path $dir 'VERSION.txt'
if ((Test-Path $stamp) -and ((Get-Content $stamp -Raw).Trim() -eq "$tag $sha256")) { Write-Output "pdfium $tag 已就绪：$dir"; exit 0 }

if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
New-Item -ItemType Directory -Force $dir | Out-Null
$tgz = Join-Path $dir $asset
Invoke-WebRequest -UseBasicParsing "https://github.com/bblanchon/pdfium-binaries/releases/download/$tag/$asset" -OutFile $tgz
$got = (Get-FileHash -Algorithm SHA256 $tgz).Hash.ToLower()
if ($got -ne $sha256) { Remove-Item -Recurse -Force $dir; throw "pdfium 校验不符：$got" }
# Windows 10 起自带 bsdtar；写全路径，免得从 Git Bash 里跑时撞上 GNU tar（它把 C: 当远程主机）
& "$env:SystemRoot\System32\tar.exe" -xzf $tgz -C $dir
if ($LASTEXITCODE -ne 0) { throw '解压 pdfium 失败' }
Remove-Item $tgz
Set-Content -Path $stamp -Value "$tag $sha256" -Encoding ascii
Write-Output "pdfium $tag 已下载：$dir"
