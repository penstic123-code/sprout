# 依赖方向检查（plan.md 2.2）。规则写成下面的表；违反任何一条就列出来并以 1 退出。
# 用法：powershell -File scripts\check-deps.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

# 规则一（查：每个内部 crate 的 [dependencies] 里出现的 kb-*；防：依赖方向倒过来、层次缠在一起）。
# 每个内部 crate 允许依赖的内部 crate。表里没有的 crate（kb-app 等 bin）不限制。
$allowed = @{
    'kb-domain'  = @()
    'kb-settings' = @()
    'kb-theme'   = @('kb-settings')
    'kb-motion'  = @('kb-theme')
    'kb-scene'   = @('kb-domain', 'kb-theme', 'kb-motion', 'kb-layout')
    'kb-ui'      = @('kb-theme', 'kb-motion', 'kb-scene')
    'kb-render'  = @('kb-scene')
    'kb-layout'  = @('kb-domain')
    'kb-graph'   = @('kb-domain')
    'kb-store'   = @('kb-domain', 'kb-settings')
    'kb-retrieval' = @('kb-domain', 'kb-settings')
    'kb-command' = @('kb-domain', 'kb-settings', 'kb-layout')
    'kb-ai'      = @('kb-domain', 'kb-command', 'kb-settings', 'kb-graph')
    'kb-mcp'     = @('kb-domain', 'kb-command', 'kb-store', 'kb-retrieval')
}
# 规则二（查：kb-command 的依赖里有没有 kb-store；防：命令层绕过 kb_domain::Store 接口直接写库，
# 那样 CLI、AI、界面就会各有一条写入路径）。规则一的表已经不允许，这里单独写出来，挡住"顺手加进白名单"。
$forbidden = @(@('kb-command', 'kb-store'))
# 规则三（查：纯逻辑 crate 的外部依赖；防：类型、规则、绘制清单这些层里混进 GPU、窗口、数据库、异步）。
$pure = @('kb-domain', 'kb-settings', 'kb-theme', 'kb-motion', 'kb-scene', 'kb-ui', 'kb-layout', 'kb-graph', 'kb-command')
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
    foreach ($f in $forbidden) {
        if ($pkg.name -eq $f[0] -and $deps -contains $f[1]) { $bad += "$($f[0]) 不能依赖 $($f[1])（经 kb_domain::Store 接口，由 kb-app / kb-cli 接线）" }
    }
    if ($pure -contains $pkg.name) {
        foreach ($d in $deps | Where-Object { $heavy -contains $_ }) { $bad += "$($pkg.name) 不该依赖 $d" }
    }
}

# 规则四（查：kb-render 源码里用到的 kb_scene 路径；防：渲染器认识节点、主题，画法和规则缠在一起）。
$render = Get-ChildItem "$root\crates\kb-render\src" -Recurse -Filter *.rs -ErrorAction SilentlyContinue
foreach ($m in $render | Select-String -Pattern 'kb_scene::(?!draw\b|DrawList\b)\w+') { $bad += "kb-render 只能用 kb_scene::draw：$($m.Filename):$($m.LineNumber)" }
# 规则五（查：kb-scene / kb-ui 源码里的颜色和时长字面量——"#rrggbb" 字符串、四个小数的 [r, g, b, a] 数组、
# Duration 构造、from_rgb；防：外观写死在代码里，改主题文件不生效）。
# 规则六（查：kb-scene / kb-ui 里读系统时钟；防：画面自己偷偷计时做动画。时间由调用方传进来，过渡只归 kb-motion）。
$literal = '"#[0-9a-fA-F]{6}|\[\s*\d*\.\d+\s*,\s*\d*\.\d+\s*,\s*\d*\.\d+\s*,\s*\d*\.\d+\s*\]|Duration::from|from_rgb'
foreach ($c in 'kb-scene', 'kb-ui') {
    $files = Get-ChildItem "$root\crates\$c\src" -Recurse -Filter *.rs -ErrorAction SilentlyContinue
    foreach ($m in $files | Select-String -Pattern $literal) { $bad += "$c 有字面量：$($m.Filename):$($m.LineNumber)" }
    foreach ($m in $files | Select-String -Pattern 'Instant::now|SystemTime::now') { $bad += "$c 自己读时钟：$($m.Filename):$($m.LineNumber)" }
}

# 规则七（查：kb-app 里调用命令层 exec 的地方；防：界面线程直接写库、等写入。写入只经 ops.rs 的命令线程；
# demo.rs、restore.rs、vault.rs 是开窗口之前往库里写演示笔记、重建后的白板、第一次打开时收拾空间，不在界面线程上）。
$app = Get-ChildItem "$root\crates\kb-app\src" -Recurse -Filter *.rs -ErrorAction SilentlyContinue | Where-Object { 'ops.rs', 'demo.rs', 'restore.rs', 'vault.rs' -notcontains $_.Name }
foreach ($m in $app | Select-String -Pattern '\.exec\(') { $bad += "kb-app 只有 ops.rs 能执行命令：$($m.Filename):$($m.LineNumber)" }
# 规则八（查：标准描边图元 Prim::Stroke 的出处；防：卡片、控件、框选各写一套边框，铅笔笔触对不齐。边框唯一入口是 Pen::border）。
# kb-ui 的 geom.rs 只把已经画好的图元整体平移（嵌入的白板预览），kb-scene 的 turn.rs 只把已经画好的图元整体转个角度（歪着贴的便签），都不产生新边框，所以不算。
$scene = Get-ChildItem "$root\crates" -Recurse -Filter *.rs -ErrorAction SilentlyContinue | Where-Object { $_.Name -ne 'pencil.rs' -and $_.Name -ne 'encode.rs' -and $_.Name -ne 'draw.rs' -and $_.Name -ne 'turn.rs' -and $_.FullName -notlike '*\kb-ui\src\geom.rs' }
foreach ($m in $scene | Select-String -Pattern 'Prim::Stroke') { $bad += "边框要经 Pen::border：$($m.Filename):$($m.LineNumber)" }

if ($bad.Count) { $bad | ForEach-Object { Write-Output "X $_" }; exit 1 }
Write-Output '依赖方向检查通过'
