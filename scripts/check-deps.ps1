# 依赖方向检查（docs/architecture.md 第 2 节）。规则写成下面的表；违反任何一条就列出来并以 1 退出。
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
    'kb-ui'      = @('kb-theme', 'kb-motion', 'kb-scene', 'kb-text')
    'kb-render'  = @('kb-scene', 'kb-text')
    'kb-text'    = @()
    'kb-layout'  = @('kb-domain')
    'kb-graph'   = @('kb-domain')
    'kb-store'   = @('kb-domain', 'kb-settings')
    'kb-retrieval' = @('kb-domain', 'kb-settings')
    'kb-reader'  = @('kb-domain', 'kb-settings')
    'kb-import'  = @('kb-domain', 'kb-settings', 'kb-layout')
    'kb-command' = @('kb-domain', 'kb-settings', 'kb-layout')
    'kb-ai'      = @('kb-domain', 'kb-command', 'kb-settings', 'kb-graph')
    'kb-bridge'  = @('kb-domain', 'kb-command', 'kb-store')
    'kb-mcp'     = @('kb-domain', 'kb-command', 'kb-store', 'kb-retrieval', 'kb-bridge')
    'kb-tutorial' = @('kb-domain', 'kb-command')
    'kb-cli'     = @('kb-domain', 'kb-command', 'kb-store', 'kb-retrieval', 'kb-ai', 'kb-graph', 'kb-import', 'kb-bridge', 'kb-tutorial')
}
# 规则二（查：kb-command 的依赖里有没有 kb-store；防：命令层绕过 kb_domain::Store 接口直接写库，
# 那样 CLI、AI、界面就会各有一条写入路径）。规则一的表已经不允许，这里单独写出来，挡住"顺手加进白名单"。
$forbidden = @(@('kb-command', 'kb-store'))
# 规则三（查：纯逻辑 crate 的外部依赖；防：类型、规则、绘制清单这些层里混进 GPU、窗口、数据库、异步）。
$pure = @('kb-domain', 'kb-settings', 'kb-theme', 'kb-motion', 'kb-scene', 'kb-ui', 'kb-layout', 'kb-graph', 'kb-command')
$heavy = @('wgpu', 'vello', 'parley', 'egui', 'egui-wgpu', 'egui-winit', 'winit', 'rusqlite', 'tokio',
          'candle-core', 'candle-nn', 'candle-transformers', 'reqwest', 'notify', 'rmcp')
# 规则三的补充（查：kb-domain 的外部依赖；防：类型层悄悄拉进新库。要加就先在决定记录里写理由，再加进这张表）。
$domainExternal = @('serde', 'serde_json', 'aho-corasick', 'pulldown-cmark')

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
    if ($pkg.name -eq 'kb-domain') {
        foreach ($d in $deps | Where-Object { $_ -notlike 'kb-*' -and $domainExternal -notcontains $_ }) { $bad += "kb-domain 不该依赖 $d（白名单见本脚本规则三）" }
    }
    if ($pure -contains $pkg.name) {
        foreach ($d in $deps | Where-Object { $heavy -contains $_ }) { $bad += "$($pkg.name) 不该依赖 $d" }
    }
}
# 规则四（查：kb-render 源码里用到的 kb_scene 路径，包括 use kb_scene::{a::b, c::d} 这样的分组导入；
# 防：渲染器认识节点、主题，画法和规则缠在一起。只许 draw 和 DrawList）。
function Get-GroupItems([string]$text, [int]$open) {
    # 返回 text[open] 这个 { 里顶层逗号分隔的各项（嵌套的 {} 算在项里）。
    $depth = 0; $start = $open + 1; $items = @()
    for ($i = $open; $i -lt $text.Length; $i++) {
        $ch = $text[$i]
        if ($ch -eq '{') { $depth++ }
        elseif ($ch -eq '}') { $depth--; if ($depth -eq 0) { $items += $text.Substring($start, $i - $start).Trim(); break } }
        elseif ($ch -eq ',' -and $depth -eq 1) { $items += $text.Substring($start, $i - $start).Trim(); $start = $i + 1 }
    }
    $items | Where-Object { $_ }
}
$render = Get-ChildItem "$root\crates\kb-render\src" -Recurse -Filter *.rs -ErrorAction SilentlyContinue
foreach ($m in $render | Select-String -Pattern 'kb_scene::(?!draw\b|DrawList\b)\w+') { $bad += "kb-render 只能用 kb_scene::draw：$($m.Filename):$($m.LineNumber)" }
foreach ($f in $render) {
    $text = [IO.File]::ReadAllText($f.FullName)
    foreach ($m in [regex]::Matches($text, 'kb_scene::\{')) {
        foreach ($item in Get-GroupItems $text ($m.Index + $m.Length - 1)) {
            if ($item -notmatch '^(draw\b|DrawList\b)') {
                $line = ($text.Substring(0, $m.Index) -split "`n").Count
                $bad += "kb-render 只能用 kb_scene::draw（分组导入里有 $item）：$($f.Name):$line"
            }
        }
    }
}
# 规则五（查：kb-scene / kb-ui 源码里的颜色和时长字面量——"#rrggbb" 字符串、四个小数的 [r, g, b, a] 数组、
# Duration 构造、from_rgb；防：外观写死在代码里，改主题文件不生效）。
# 规则六（查：kb-scene / kb-ui 里读系统时钟；防：画面自己偷偷计时做动画。时间由调用方传进来，过渡只归 kb-motion）。
$literal = '"#[0-9a-fA-F]{6}|\[\s*\d*\.\d+\s*,\s*\d*\.\d+\s*,\s*\d*\.\d+\s*,\s*\d*\.\d+\s*\]|Duration::from|from_rgb'
foreach ($c in 'kb-scene', 'kb-ui') {
    $files = Get-ChildItem "$root\crates\$c\src" -Recurse -Filter *.rs -ErrorAction SilentlyContinue
    foreach ($m in $files | Select-String -Pattern $literal) { $bad += "$c 有字面量：$($m.Filename):$($m.LineNumber)" }
    foreach ($m in $files | Select-String -Pattern 'Instant::now|SystemTime::now') { $bad += "$c 自己读时钟：$($m.Filename):$($m.LineNumber)" }
}

# 规则七（查：kb-app 里调用命令层 exec 的地方；防：界面线程直接写库、等写入。写入只经 ops/ 的命令线程；
# demo.rs、restore.rs 是开窗口之前往库里写演示笔记、重建后的白板，shot_seed.rs 是离屏截图造素材，都不在界面线程上）。
$app = Get-ChildItem "$root\crates\kb-app\src" -Recurse -Filter *.rs -ErrorAction SilentlyContinue | Where-Object { 'demo.rs', 'restore.rs', 'shot_seed.rs' -notcontains $_.Name -and (Split-Path $_.DirectoryName -Leaf) -ne 'ops' }
foreach ($m in $app | Select-String -Pattern '\.exec\(') { $bad += "kb-app 只有 ops.rs 能执行命令：$($m.Filename):$($m.LineNumber)" }
# 规则八（查：标准描边图元 Prim::Stroke 的出处；防：卡片、控件、框选各写一套边框，铅笔笔触对不齐。边框唯一入口是 Pen::border）。
# 按完整路径豁免，不按文件名（同名的 commands/draw.rs 不该被放过）：kb-scene 的 pencil.rs 是边框入口，draw.rs 定义图元，
# kb-render 的 encode.rs 把图元编码成 vello 命令，kb-ui 的 geom.rs 只把已经画好的图元整体平移（嵌入的白板预览），都不产生新边框。
$strokeOk = 'crates/kb-scene/src/pencil.rs', 'crates/kb-scene/src/draw.rs', 'crates/kb-render/src/encode.rs', 'crates/kb-ui/src/geom.rs'
$scene = Get-ChildItem "$root\crates" -Recurse -Filter *.rs -ErrorAction SilentlyContinue | Where-Object { $strokeOk -notcontains $_.FullName.Substring($root.Length + 1).Replace([char]92, '/') }
foreach ($m in $scene | Select-String -Pattern 'Prim::Stroke') { $bad += "边框要经 Pen::border：$($m.Path.Substring($root.Length + 1)):$($m.LineNumber)" }

# 规则九（查：docs/architecture.md 2.1 依赖表里每个 crate 的内部依赖列，和 cargo metadata 是否一致；
# 防：改了依赖忘了改文档，读的人按过期的表做设计。kb-app 写"全部"，不比）。
$arch = [IO.File]::ReadAllText((Join-Path $root "docs/architecture.md"), [Text.Encoding]::UTF8)
$names = 'domain|settings|theme|store|command|layout|graph|scene|ui|motion|render|ai|retrieval|text|import|bridge|tutorial'
foreach ($row in [regex]::Matches($arch, '(?m)^\| `(kb-[a-z]+)`(?:（bin）)? \|.*\| ([^|]*) \|\s*$')) {
    $crate = $row.Groups[1].Value; $cell = $row.Groups[2].Value
    if ($cell -match '全部') { continue }
    $pkg = $meta.packages | Where-Object { $_.name -eq $crate }
    if (-not $pkg) { $bad += "architecture.md 2.1 列了不存在的 crate $crate"; continue }
    $doc = [regex]::Matches($cell, "\b($names)\b") | ForEach-Object { "kb-$($_.Value)" } | Sort-Object -Unique
    $real = $pkg.dependencies | Where-Object { $_.kind -eq $null -and $_.name -like 'kb-*' } | ForEach-Object { $_.name } | Sort-Object -Unique
    if (($doc -join ',') -ne ($real -join ',')) { $bad += "architecture.md 2.1 里 $crate 的依赖是 [$($doc -join ' ')]，cargo metadata 是 [$($real -join ' ')]" }
}

# 规则十（查：读书用的外部库出现在哪些 crate、kb-reader 有没有拉进重依赖；防：PDFium 被第二处加载——它不能并发，
# 全程序只有 kb-reader 的文档线程持有它（docs/design/reading.md 第 1、7 节）；文档线程碰 GPU、窗口、数据库）。
# windows（Windows.Media.Ocr）也只在这里：OCR 和 PDFium 排在同一条文档线程的队列里（design/inbox.md 5.5），别处要 Windows API 先在决定记录里写理由。
$readerOnly = @('pdfium-render', 'rbook', 'quick-xml', 'windows')
foreach ($pkg in $meta.packages) {
    $deps = $pkg.dependencies | Where-Object { $_.kind -eq $null } | ForEach-Object { $_.name }
    if ($pkg.name -ne 'kb-reader') {
        foreach ($d in $deps | Where-Object { $readerOnly -contains $_ }) { $bad += "$d 只许 kb-reader 依赖，$($pkg.name) 经 kb-reader 的文档线程" }
    } else {
        foreach ($d in $deps | Where-Object { $heavy -contains $_ }) { $bad += "kb-reader 不该依赖 $d" }
    }
}

# 规则十一（查：哪些 crate 依赖 parley、哪些源文件写 parley::；防：排版和编辑状态出现第二份——量的、点的、画的对不上。
# 只有 kb-text 依赖 parley；kb-render 逐个字形画要认识排版结果的类型，经 kb_text::parley 的转出；别的 crate 一律不写。architecture.md 第 6 节）。
foreach ($pkg in $meta.packages | Where-Object { $_.name -ne 'kb-text' }) {
    if ($pkg.dependencies | Where-Object { $_.kind -eq $null -and $_.name -eq 'parley' }) { $bad += "parley 只许 kb-text 依赖，$($pkg.name) 经 kb-text" }
}
$typeOk = 'crates/kb-text/', 'crates/kb-render/'
$typed = Get-ChildItem "$root\crates" -Recurse -Filter *.rs -ErrorAction SilentlyContinue | Where-Object { $p = $_.FullName.Substring($root.Length + 1).Replace([char]92, '/'); -not ($typeOk | Where-Object { $p.StartsWith($_) }) }
foreach ($m in $typed | Select-String -Pattern '\bparley::') { $bad += "parley 只在 kb-text（kb-render 经 kb_text::parley）：$($m.Path.Substring($root.Length + 1)):$($m.LineNumber)" }

if ($bad.Count) { $bad | ForEach-Object { Write-Output "X $_" }; exit 1 }
Write-Output '依赖方向检查通过'
