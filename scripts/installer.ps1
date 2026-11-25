# Windows 安装包：先跑 package.ps1 得到便携目录，再用 Inno Setup 6 打成 dist/knowledge-engine-<版本>-setup.exe。
# 用法：scripts/installer.ps1   （环境变量同 package.ps1；没装 Inno Setup 时：
#   winget install --id JRSoftware.InnoSetup --source winget --scope user）
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

& (Join-Path $PSScriptRoot 'package.ps1')
$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value

$iscc = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
if (-not $iscc) {
    $iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $iscc) { throw '没找到 Inno Setup 6（ISCC.exe）' }

& $iscc "/DAppVersion=$version" "/DSourceDir=$root\dist\knowledge-engine-$version" "/DOutDir=$root\dist" (Join-Path $PSScriptRoot 'installer.iss')
if ($LASTEXITCODE -ne 0) { throw 'ISCC 失败' }
$setup = Join-Path $root "dist\knowledge-engine-$version-setup.exe"
Write-Host ("{0}  {1:N1} MB" -f $setup, ((Get-Item $setup).Length / 1MB))
