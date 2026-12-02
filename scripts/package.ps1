# 便携版打包：release 编译三个程序，连同 pdfium.dll、assets/、第三方声明和使用说明收进 dist/Sprout-<版本>/，再打成 zip。
# 用法：scripts/package.ps1   （环境变量照 CLAUDE.md：RUSTUP_HOME、CARGO_HOME、CARGO_TARGET_DIR）
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# 版本只在根 Cargo.toml 的 [workspace.package] 里写一次
$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$name = "Sprout-$version"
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

# 试用说明只在 docs/tester-guide.md 写一份；UTF-8 带 BOM，记事本才不会乱码
$guide = [IO.File]::ReadAllText((Join-Path $root 'docs/tester-guide.md'), [Text.Encoding]::UTF8)
[IO.File]::WriteAllText((Join-Path $out '使用说明.txt'), $guide, (New-Object System.Text.UTF8Encoding $true))

$zip = Join-Path $root "dist\$name.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path $out -DestinationPath $zip
Write-Host ("{0}  {1:N1} MB" -f $zip, ((Get-Item $zip).Length / 1MB))
