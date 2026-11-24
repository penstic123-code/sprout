# 依赖方向检查（plan.md 2.2）。规则写成下面的表；违反任何一条就列出来并以 1 退出。
# 用法：powershell -File scripts\check-deps.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

# 每个内部 crate 允许依赖的内部 crate。表里没有的 crate（kb-app 等 bin）不限制。
$allowed = @{
    'kb-domain'  = @()
    'kb-theme'   = @()
    'kb-motion'  = @('kb-theme')
    'kb-scene'   = @('kb-domain', 'kb-theme', 'kb-motion')
    'kb-ui'      = @('kb-theme', 'kb-motion', 'kb-scene')
    'kb-render'  = @('kb-scene')
    'kb-layout'  = @('kb-domain')
    'kb-store'   = @('kb-domain')
    'kb-command' = @('kb-domain')
    'kb-ai'      = @('kb-domain', 'kb-command')
}
# 这些 crate 不许碰 GPU、窗口、数据库、异步。
$pure = @('kb-domain', 'kb-theme', 'kb-motion', 'kb-scene', 'kb-ui', 'kb-layout', 'kb-command')
$heavy = @('wgpu', 'vello', 'parley', 'egui', 'egui-wgpu', 'egui-winit', 'winit', 'rusqlite', 'tokio')

$meta = cargo metadata --format-version 1 --no-deps --manifest-path "$root\Cargo.toml" | ConvertFrom-Json
$bad = @()
foreach ($pkg in $meta.packages) {
    $deps = $pkg.dependencies | Where-Object { $_.kind -eq $null } | ForEach-Object { $_.name }
    if ($allowed.ContainsKey($pkg.name)) {
        foreach ($d in $deps | Where-Object { $_ -like 'kb-*' }) {
            if ($allowed[$pkg.name] -notcontains $d) { $bad += "$($pkg.name) 不该依赖 $d" }
        }
    }
    if ($pure -contains $pkg.name) {
        foreach ($d in $deps | Where-Object { $heavy -contains $_ }) { $bad += "$($pkg.name) 不该依赖 $d" }
    }
}

# 源码规则：kb-render 只认 DrawList；kb-scene / kb-ui 不写颜色字面量（颜色、尺寸、时长都从主题来）。
$render = Get-ChildItem "$root\crates\kb-render\src" -Recurse -Filter *.rs -ErrorAction SilentlyContinue
foreach ($m in $render | Select-String -Pattern 'kb_scene::(?!draw\b|DrawList\b)\w+') { $bad += "kb-render 只能用 kb_scene::draw：$($m.Filename):$($m.LineNumber)" }
foreach ($c in 'kb-scene', 'kb-ui') {
    $files = Get-ChildItem "$root\crates\$c\src" -Recurse -Filter *.rs -ErrorAction SilentlyContinue
    foreach ($m in $files | Select-String -Pattern '"#[0-9a-fA-F]{6}|Duration::from|from_rgb') { $bad += "$c 有字面量：$($m.Filename):$($m.LineNumber)" }
}

if ($bad.Count) { $bad | ForEach-Object { Write-Output "X $_" }; exit 1 }
Write-Output '依赖方向检查通过'
