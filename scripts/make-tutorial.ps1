# 生成教程库并在桌面放快捷方式「Sprout 教程」（design/tutorial.md）。
# 用法：powershell -File scripts\make-tutorial.ps1 [-Kb <kb.exe>] [-App <kb-app.exe>] [-Vault <新文件夹>]
# 文件夹已有东西时 kb 会拒绝，不会碰任何已有的库。快捷方式用程序加文件夹参数打开教程库。
param(
    [string]$Kb = 'Z:\rust\target\main\release\kb.exe',
    [string]$App = 'Z:\rust\target\main\release\kb-app.exe',
    [string]$Vault = (Join-Path ([Environment]::GetFolderPath('UserProfile')) 'Sprout 教程库')
)
$ErrorActionPreference = 'Stop'
& $Kb $Vault tutorial
if ($LASTEXITCODE -ne 0) { throw "教程库没建成" }
$lnk = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Sprout 教程.lnk'
$s = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk)
$s.TargetPath = $App
$s.Arguments = '"' + $Vault + '"'
$s.WorkingDirectory = Split-Path $App
$s.Save()
Write-Host "已建：$Vault 和 $lnk"
