# 卡顿门槛（负责人：整体使用时不能有一丝卡顿和停帧）。用法：powershell -File scripts\perf-gate.ps1
# 编 release（带 shots 功能：基准在开发工具里，正式程序不带），跑一万节点的一段使用过程（kb-app --fake --bench，过程和门槛写在 crates/kb-app/src/bench.rs）：
# 界面线程每帧最大 ≤ 16 ms、P99 ≤ 8 ms，不过就以 1 退出。机器上有别的编译在跑时数字会偏高，先看负载。

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$load = (Get-CimInstance Win32_Processor | Measure-Object -Property LoadPercentage -Average).Average
Write-Host "开跑前 CPU 负载 $load%"
cargo build --release -p kb-app --features shots --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE -ne 0) { exit 1 }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$root\target" }
& "$target\release\kb-app.exe" --fake --bench --nodes 10000
if ($LASTEXITCODE -ne 0) { Write-Host '卡顿门槛没过'; exit 1 }
Write-Host '卡顿门槛通过'
