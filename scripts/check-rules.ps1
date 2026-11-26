# 机械规则检查（审查结论 docs/review/2026-11-25-topdown.md 第六节）。依赖方向在 check-deps.ps1，文档在 check-docs.ps1，这里管代码和主题文件里的 grep 规则。
# 用法：powershell -File scripts\check-rules.ps1            红项有新增就以 1 退出，黄项只列出
#       powershell -File scripts\check-rules.ps1 -Baseline  把带基线的规则当前的命中写进 scripts\baseline.txt（冻结老账）
# 基线只减不增：评审时看 baseline.txt 的 diff，只许删行；命中少了，基线里多出来的行会提示可以删。
# 级别：红 = 新命中挡合入；黄 = 只提醒，对应的修复包合入后改成红（见每条规则下方）。
# 规则编号对应审查结论第六节的表。

param([switch]$Baseline)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$utf8 = New-Object System.Text.UTF8Encoding($false)
$baselineFile = Join-Path $PSScriptRoot 'baseline.txt'

function Rel([string]$p) { $p.Substring($root.Length + 1).Replace([char]92, '/') }
function Hit([string]$path, [string]$text) { [pscustomobject]@{ Path = $path; Text = $text.Trim() } }

# 所有 crates 下的 .rs 文件，读一次。规则查代码不查注释：命中后再去掉行尾 // 注释复核一遍。
$files = foreach ($f in Get-ChildItem (Join-Path $root 'crates') -Recurse -Filter *.rs) {
    [pscustomobject]@{ Path = (Rel $f.FullName); Lines = [IO.File]::ReadAllLines($f.FullName, $utf8) }
}
function Grep([string]$pattern, [scriptblock]$where) {
    $re = [regex]$pattern
    foreach ($f in $files | Where-Object { & $where $_.Path }) {
        for ($i = 0; $i -lt $f.Lines.Count; $i++) {
            $t = $f.Lines[$i]
            if ($re.IsMatch($t) -and $re.IsMatch(($t -replace '//.*$', ''))) { Hit $f.Path "$($i + 1): $t" }
        }
    }
}

$rules = @()

# R2 红·基线（查：git 里有没有以 CRLF 入库的文本文件；防：字符串里的回车变成 \r\n，改一次文件整份 diff。
# 老账 24 个文件冻在 baseline.txt，新增的拦住）。
$rules += @{ Id = 'R2'; Level = '红'; Baseline = $true; Find = {
    & git -C $root ls-files --eol | Where-Object { $_ -match '^i/crlf' } | ForEach-Object { Hit ($_ -replace '^.*\t', '') 'CRLF 入库' }
} }

# R4 红·基线（查：kb-command、kb-store、tests、examples 以外出现 .store().apply( 或构造 Operation {；
# 防：绕过 Engine::exec 的第二条写入路径，撤销、权限、快照发布全被跳过。老账：kb-cli synth.rs 直接写库）。
$rules += @{ Id = 'R4'; Level = '红'; Baseline = $true; Find = {
    Grep '\.store\(\)\.apply\(|(?<!struct )Operation \{' { param($p) $p -notmatch '^crates/(kb-command|kb-store)/' -and $p -notmatch '/(tests|examples)/' }
} }

# R5 红（查：kb-command 里 matches!(… "undo"/"redo"/"batch"/"settle"/"review" …)；
# 防：命令能力又写回名字名单，而不是读 Command 上的标记）。
$rules += @{ Id = 'R5'; Level = '红'; Find = {
    Grep 'matches!\(.*"(undo|redo|batch|settle|review)"' { param($p) $p -like 'crates/kb-command/*' }
} }

# R8b 黄（查：[tokens] 里没人用 $名字 引用的键，范围是主题文件和 crates 里的 .rs；防：死 token 越攒越多）。
function Get-TomlKeys([string]$path) {
    $section = ''; $depth = 0; $keys = @()
    foreach ($l in [IO.File]::ReadAllLines($path, $utf8)) {
        $t = ($l -replace '"[^"]*"|''[^'']*''', '""').Trim()
        if ($depth -gt 0) { $depth += ([regex]::Matches($t, '[\[{]').Count - [regex]::Matches($t, '[\]}]').Count); continue }
        if ($t -match '^\[\[?([^\]]+)\]\]?') { $section = $Matches[1].Trim(); continue }
        if ($t -match '^([\w."-]+)\s*=(.*)$') {
            $keys += $(if ($section) { "$section.$($Matches[1])" } else { $Matches[1] })
            $depth = [regex]::Matches($Matches[2], '[\[{]').Count - [regex]::Matches($Matches[2], '[\]}]').Count
        }
    }
    $keys
}
$themeDir = Join-Path $root 'assets/theme'
$rules += @{ Id = 'R8b'; Level = '黄'; Find = {
    $theme = (Get-ChildItem $themeDir -Recurse -Filter *.toml | Where-Object { $_.FullName -notlike '*\retired\*' } | ForEach-Object { [IO.File]::ReadAllText($_.FullName, $utf8) }) -join "`n"
    $code = ($files | ForEach-Object { $_.Lines -join "`n" }) -join "`n"
    foreach ($f in Get-ChildItem $themeDir -Recurse -Filter *.toml | Where-Object { $_.FullName -notlike '*\retired\*' }) {
        foreach ($k in Get-TomlKeys $f.FullName | Where-Object { $_ -like 'tokens.*' } | ForEach-Object { $_.Substring(7) }) {
            if ($theme -notmatch ('\$' + [regex]::Escape($k) + '\b') -and $code -notmatch ('\$' + [regex]::Escape($k) + '\b')) { Hit (Rel $f.FullName) "token $k 没人引用" }
        }
    }
} }

# R9 红·基线（查：kb-scene、kb-ui、kb-command/commands 里的浮点字面量，放过 0、0.5、1、2；
# 防：尺寸、条数、图标坐标写死在代码里，改设置不生效。老账冻在 baseline.txt；要保留的新字面量（噪声常数、数学常数）
# 只能在这里的白名单里逐条写理由，现在没有。
# 2026-11-26 由黄转红：它原来就抓得到 capsule.rs 的 0.62 和 proposals.rs 的勾叉坐标，但黄项只列出、基线又没冻，
# 52 条老账混在输出里没人看。红 + 冻结之后，新增的一条都会挡合入）。
$num = [regex]'(?<![\w.])\d+\.\d+(?:e-?\d+)?(?:f32|f64)?\b'
function Float-Literals([object[]]$set) {
    foreach ($f in $set) {
        foreach ($t in $f.Lines | Where-Object { $_ -match '\d\.\d' }) {
            $code = ($t -replace '//.*$', '') -replace '"[^"]*"', '""'
            foreach ($m in $num.Matches($code)) {
                if ($m.Value -notmatch '^(0\.0|0\.5|1\.0|2\.0)(f32|f64)?$') { Hit $f.Path $t; break }
            }
        }
    }
}
$rules += @{ Id = 'R9'; Level = '红'; Baseline = $true; Find = {
    Float-Literals ($files | Where-Object { $_.Path -match '^crates/(kb-scene|kb-ui)/src/|^crates/kb-command/src/commands/' })
} }

# R15 黄·基线（查：kb-app 的版面和外壳文件里的浮点字面量（同 R9 的放行）、十六进制色 0x…、Rgba(/rgb( 构造——
# 文件名单按模式取：layers / board_status / crumbs / toolbar / board_menu / me_layout / *place.rs，
# 加 float_bar、user_page、plan_page、read_page、recall_page、inbox_page、settings_page 整个目录；截图、测试文件不算；
# 防：版面的尺寸、间距、颜色写死在代码里，以后改版面要翻代码。数字归 theme / settings，代码只算位置。
# 老账冻在 baseline.txt 只减不增；清完一个文件的老账后，这条改红）。
$shell = '^crates/kb-app/src/((float_bar|user_page|plan_page|read_page|recall_page|inbox_page|settings_page)/|(layers|board_status|crumbs|toolbar|board_menu|me_layout|\w*place)\.rs$)'
$rules += @{ Id = 'R15'; Level = '黄'; Baseline = $true; Find = {
    $set = $files | Where-Object { $_.Path -match $shell -and $_.Path -notmatch '/tests/|_tests\.rs$|shots\.rs$' }
    Float-Literals $set
    foreach ($f in $set) {
        foreach ($t in $f.Lines) {
            if (($t -replace '//.*$', '') -match '\b0x[0-9a-fA-F]{6,8}\b|\b(Rgba|rgb|rgba)\(') { Hit $f.Path $t }
        }
    }
} }

# R10 黄·包 16 合入后转红（查：space::Item {、Spaces::new(、0..DEPTH 祖先循环出现在 kb-layout 以外；
# 防：各处自己建空间几何。白名单：kb-command 的 nest.rs 建子树）。
$rules += @{ Id = 'R10'; Level = '黄'; Find = {
    Grep 'space::Item \{|(geo|kb_layout::space)::Spaces::new\(|0\.\.DEPTH' { param($p) $p -notlike 'crates/kb-layout/*' -and $p -ne 'crates/kb-command/src/nest.rs' }
} }

# R11 黄·包 19 合入后转红（查：kb-app 界面线程文件里的 std::fs、Settings::load、default_space(；防：界面线程读盘，掉帧）。
# 不在界面线程上的文件豁免：截图和基准（*shots.rs、bench.rs）、开窗口前的 demo.rs、restore.rs、vault.rs，
# 命令线程 ops.rs，后台线程 background.rs、ai.rs，假模型 fake.rs。
$rules += @{ Id = 'R11'; Level = '黄'; Find = {
    Grep 'std::fs|Settings::load|default_space\(' { param($p) $p -like 'crates/kb-app/src/*' -and $p -notmatch '/(\w*shots|bench|demo|restore|vault|ops|background|ai|fake)\.rs$' }
} }

# R12 黄·包 17 合入后转红（查：kb-app 非截图文件里 Ui::new( 出现次数；防：又长出一份独立的 kb-ui 状态。只许一处）。
$rules += @{ Id = 'R12'; Level = '黄'; Find = {
    $all = @(Grep '\bUi::new\(' { param($p) $p -like 'crates/kb-app/src/*' -and $p -notmatch '/(\w*shots|bench)\.rs$' })
    if ($all.Count -gt 1) { $all }
} }

# R13 红（查：SQL 写语句——INSERT/REPLACE/UPDATE/DELETE/CREATE/DROP/ALTER/VACUUM——出现在下面名单以外的 .rs 里，不含 tests、examples、*_tests.rs；
# 防：第二个写者。SQLite 只有一条写连接：打开时建表、恢复（schema.rs、recover.rs），之后归 kb-store 写入线程（core.rs 调 persist、index、op_log、embedding、concept、
# external、maintain、usage、extract、attach_index）。读的文件（*_state.rs、vault.rs 的只读连接）和别的 crate 一律不许写；要加写的文件，先在 docs/ownership.md 写清它在写入线程上，再加进名单）。
$sqlWriters = 'attach_index.rs', 'concept.rs', 'core.rs', 'core/external.rs', 'embedding.rs', 'excerpt_index.rs', 'extract.rs', 'gist.rs', 'index.rs', 'maintain.rs', 'op_log.rs', 'persist.rs', 'reading.rs', 'recover.rs', 'schema.rs', 'short_id.rs', 'updated_index.rs', 'usage.rs' | ForEach-Object { "crates/kb-store/src/$_" }
$rules += @{ Id = 'R13'; Level = '红'; Find = {
    Grep '\b(INSERT( OR \w+)? INTO|REPLACE INTO|UPDATE \w+ SET|DELETE FROM|CREATE (VIRTUAL |UNIQUE )?(TABLE|INDEX)|DROP (TABLE|INDEX)|ALTER TABLE|VACUUM)\b' { param($p) $p -notmatch '/(tests|examples)/|_tests\.rs$' -and $sqlWriters -notcontains $p }
} }

# R14 黄（查：thread::spawn、thread::Builder、spawn_blocking、tokio::spawn、rayon::spawn 出现在下面名单以外的 .rs 里，不含 tests、examples、*_tests.rs；
# 防：悄悄多出一条线程，没人知道它碰哪份数据、在哪个时点跑。新线程先登记到 docs/architecture.md 第 3 节和 docs/ownership.md，再加进名单；
# 起线程的地方由 scripts/gen-system-map.ps1 列在 docs/system-map.md 第 6 段。organize_timer.rs：每日整理线程，命令线程起、命令线程收；player.rs：放声音的线程，界面第一次放录音时起，界面发命令、读进度；kb-reader thread.rs：文档线程，唯一持有 PDFium，阅读页和导入管线往它的优先队列交活；kb-import run.rs：一次导入一条，读库外文件、复制附件、拼批次，建卡交给调用方；kb-import drop_box.rs：投递口线程，收 inbox/ 和 drop_dirs 里的文件；kb-bridge pipe.rs：主人进程的管道线程，一问一答，调用交给命令线程或本进程命令层）。
$threadOwners = 'kb-ai/src/session.rs', 'kb-app/src/background.rs', 'kb-app/src/ops.rs', 'kb-app/src/organize_timer.rs', 'kb-app/src/player.rs', 'kb-bridge/src/pipe.rs', 'kb-mcp/src/server.rs',
    'kb-import/src/drop_box.rs', 'kb-import/src/run.rs', 'kb-reader/src/thread.rs', 'kb-render/src/images.rs', 'kb-retrieval/src/worker.rs', 'kb-store/src/vault.rs', 'kb-theme/src/watch.rs' | ForEach-Object { "crates/$_" }
$rules += @{ Id = 'R14'; Level = '黄'; Find = {
    Grep 'thread::spawn|thread::Builder|spawn_blocking|tokio::spawn|rayon::spawn' { param($p) $p -notmatch '/(tests|examples)/|_tests\.rs$|/\w*shots\.rs$|/bench\.rs$' -and $threadOwners -notcontains $p }
} }

# R17 红（查：kb-command commands/ 里出现删笔记、删区域（`Change::Note|Region … after: None`）或调 `notes::remove` 的文件，没有 `user_only: true`；
# 防：AI、MCP 能删用户的原始材料（commands.md 4.3）。undo、redo、settle 是回放 / 整理，不在此列）。
$rules += @{ Id = 'R17'; Level = '红'; Find = {
    $safe = @(Grep 'user_only: true' { param($p) $p -like 'crates/kb-command/src/commands/*' } | ForEach-Object { $_.Path })
    Grep 'Change::(Note|Region) \{[^}]*after: None|remove\(cx\.snap' { param($p) $p -like 'crates/kb-command/src/commands/*' -and $p -notmatch '/(undo|redo|settle)\.rs$' -and $safe -notcontains $p }
} }

# R18 红（查：`.removal(` 出现在 kb-store 以外；防：命令层绕开 `notes::remove` 另起一套删除规则；`Snapshot::removal` 只给软件外删文件用，不换算坐标，详见 D1）。
$rules += @{ Id = 'R18'; Level = '红'; Find = {
    Grep '\.removal\(' { param($p) $p -notlike 'crates/kb-store/*' -and $p -notmatch '/tests/' }
} }

# R19 红·基线（查：`Painter {` 出现在 kb-scene painter.rs 以外；防：画笔又被手抄字段构造，加一个字段要改多处。只许 Painter::new。
# 老账：components/view/mod.rs（chipview / viewfix 包改完删）。
$rules += @{ Id = 'R19'; Level = '红'; Baseline = $true; Find = {
    Grep '\bPainter \{' { param($p) $p -ne 'crates/kb-scene/src/painter.rs' }
} }

# R20 红·基线（查：`fn fade` / `fn line_h` / `fn overlaps` 在同一个 crate 里定义了不止一次；防："颜色乘透明度"、"一行多高"、"矩形相交"各写一份。
# 它们的唯一一份是 Rgba::alpha、TextStyle::line（kb-theme）和 draw::overlaps（kb-scene），crate 里不该再有同名的函数。老账：components/view/ 的 line_h 两处）。
$rules += @{ Id = 'R20'; Level = '红'; Baseline = $true; Find = {
    $all = @(Grep '\bfn (fade|line_h|overlaps)\b' { param($p) $true })
    $all | Group-Object { ($_.Path -split '/')[1] + ' ' + ($_.Text -replace '^\d+:\s*(pub(\([a-z]+\))?\s+)?fn (\w+).*$', '$3') } | Where-Object { $_.Count -gt 1 } | ForEach-Object { $_.Group }
} }

# ---- 运行 ----
if (Test-Path $baselineFile) { $base = [IO.File]::ReadAllLines($baselineFile, $utf8) | Where-Object { $_ } } else { $base = @() }
$fail = 0; $freeze = @()
foreach ($r in $rules) {
    $hits = @(& $r.Find)
    $keys = $hits | ForEach-Object { "$($r.Id)`t$($_.Path)`t$($_.Text)" }
    if ($r.Baseline) {
        $freeze += $keys
        $new = $hits | Where-Object { $base -notcontains "$($r.Id)`t$($_.Path)`t$($_.Text)" }
        foreach ($b in $base | Where-Object { $_ -like "$($r.Id)`t*" -and $keys -notcontains $_ }) { Write-Output "i [$($r.Id)] 基线里这条已经没命中，可以删：$($b -replace '\t', ' ')" }
    } else { $new = $hits }
    foreach ($h in $new) { Write-Output "$(if ($r.Level -eq '红') { 'X' } else { '!' }) [$($r.Id)] $($h.Path) $($h.Text)" }
    if ($r.Level -eq '红' -and @($new).Count) { $fail = 1 }
}
if ($Baseline) { [IO.File]::WriteAllLines($baselineFile, [string[]]($freeze | Sort-Object -Unique), $utf8); Write-Output "基线已写入 $baselineFile"; exit 0 }
if ($fail) { exit 1 }
Write-Output '规则检查通过（黄项见上）'
