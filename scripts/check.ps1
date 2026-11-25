# 提交前总入口：依赖方向、文档（含代码地图是否最新）、机械规则，一次跑完，哪一步红就以 1 退出。
# 用法：powershell -File scripts\check.ps1
# 查什么：check-deps.ps1、check-docs.ps1、check-rules.ps1、check-look.ps1（主题外观）各自的规则，见各脚本开头的说明。
# 防什么：提交前的几步漏跑。cargo build 不在这里（耗时长，由提交前自己跑）。

$bad = @()
foreach ($s in 'check-deps.ps1', 'check-docs.ps1', 'check-rules.ps1', 'check-look.ps1') {
    Write-Output "== $s"
    & powershell -NoProfile -File (Join-Path $PSScriptRoot $s)
    if ($LASTEXITCODE -ne 0) { $bad += $s }
}
Write-Output '== gen-system-map.ps1 -Check（黄）'; & powershell -NoProfile -File (Join-Path $PSScriptRoot 'gen-system-map.ps1') -Check; if ($LASTEXITCODE -ne 0) { Write-Output '! 黄：docs/system-map.md 过期，不挡提交' }
if ($bad.Count) { Write-Output "红：$($bad -join '、')"; exit 1 }
Write-Output '全部通过'
