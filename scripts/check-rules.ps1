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
# 2026-11-26 老账清零（.gitattributes 同时管着行尾）：一条都不许有）。
$rules += @{ Id = 'R2'; Level = '红'; Find = {
    & git -C $root ls-files --eol | Where-Object { $_ -match '^i/crlf' } | ForEach-Object { Hit ($_ -replace '^.*\t', '') 'CRLF 入库' }
} }

# R3 红（查：代码里照字面写的部件名——.look("x") / ui_style("x") / .size("x")——在主题 default.toml 里有没有 [ui.x] 段；
# 防：名字写错取到默认样子，聊天滚动条就是这么悄悄离开面板边的。Theme::ui_style 的断言只在调试版走到那一行时才响）。
$rules += @{ Id = 'R3'; Level = '红'; Find = {
    $toml = [IO.File]::ReadAllText((Join-Path $root 'assets/theme/default.toml'), $utf8)
    $parts = @{}
    foreach ($m in [regex]::Matches($toml, '(?m)^\[ui\.([A-Za-z0-9_]+)\]')) { $parts[$m.Groups[1].Value] = $true }
    foreach ($h in Grep '(\.look|\bui_style|\bui\.size)\(\s*"[A-Za-z0-9_]+"' { param($p) $p -match '^crates/(kb-ui|kb-app)/src/' }) {
        foreach ($m in [regex]::Matches($h.Text, '(\.look|\bui_style|\bui\.size)\(\s*"([A-Za-z0-9_]+)"')) {
            if (-not $parts.ContainsKey($m.Groups[2].Value)) { $h }
        }
    }
} }

# R4 红·基线（查：kb-command、kb-store、tests、examples 以外出现 .store().apply( 或构造 Operation {；
# 防：绕过 Engine::exec 的第二条写入路径，撤销、权限、快照发布全被跳过。老账：kb-cli synth.rs 直接写库）。
# 第二半：设计内的旁路写（不进操作日志、不可撤销的单条写：set_reading、set_map_view、import_file、add_usage、put_gists）
# 只许出现在 $sideWrite 列的文件里；新增调用点要先把文件名加进这张表，让评审看见）。
$sideWrite = @(
    'crates/kb-ai/src/organize_ask.rs', 'crates/kb-ai/src/organize_concepts.rs', 'crates/kb-ai/src/session.rs',   # 用量、概念摘要
    'crates/kb-app/src/ops/mod.rs', 'crates/kb-app/src/ops/read.rs', 'crates/kb-app/src/ops/board.rs',            # 地图镜头、读到哪、导入文件
    'crates/kb-app/src/attach_files.rs', 'crates/kb-app/src/paste.rs',                                           # 附件、粘贴截图放进 files/
    'crates/kb-import/src/pipeline.rs'                                                                          # 导入管线放文件
)
$rules += @{ Id = 'R4'; Level = '红'; Baseline = $true; Find = {
    Grep '\.store\(\)\.apply\(|(?<!struct )Operation \{' { param($p) $p -notmatch '^crates/(kb-command|kb-store)/' -and $p -notmatch '/(tests|examples)/' }
    Grep 'store(\(\))?\.(set_reading|set_map_view|import_file|add_usage|put_gists)\(' { param($p) $p -notmatch '^crates/(kb-command|kb-store|kb-domain)/' -and $p -notmatch '/(tests|examples)/' -and $sideWrite -notcontains $p }
} }

# R5 红（查：kb-command 里 matches!(… "undo"/"redo"/"batch"/"settle"/"review" …)；
# 防：命令能力又写回名字名单，而不是读 Command 上的标记）。
$rules += @{ Id = 'R5'; Level = '红'; Find = {
    Grep 'matches!\(.*"(undo|redo|batch|settle|review)"' { param($p) $p -like 'crates/kb-command/*' }
} }

# R8b 红（查：[tokens] 里没人用 $名字 引用的键，范围是主题文件和 crates 里的 .rs；防：死 token 越攒越多。2026-11-26 清零后由黄转红）。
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
$rules += @{ Id = 'R8b'; Level = '红'; Find = {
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
# 只能在这里的白名单里逐条写理由。测试模块（#[cfg(test)] 起到文件末尾）不查。
# 2026-11-26 由黄转红：它原来就抓得到 capsule.rs 的 0.62 和 proposals.rs 的勾叉坐标，但黄项只列出、基线又没冻，
# 52 条老账混在输出里没人看。红 + 冻结之后，新增的一条都会挡合入）。
# R9 白名单：整份文件只有数学常数或数据表，数字不是版面尺寸，不进主题。
$r9Keep = @{
    'crates/kb-scene/src/noise.rs'     = 'smoothstep 3 - 2f'
    'crates/kb-scene/src/ink/fit.rs'   = 'Catmull-Rom 样条系数'
    'crates/kb-scene/src/draw.rs'      = '透明度按 2^(-1/n) 衰减的式子'
    'crates/kb-scene/src/path.rs'      = '圆弧角（TAU 的四分之三）和 0.9 的夹角门槛，几何'
    'crates/kb-scene/src/measure.rs'   = '字宽估算表（字形类 -> 字宽 / 字号），一份数据表'
}
$num = [regex]'(?<![\w.])\d+\.\d+(?:e-?\d+)?(?:f32|f64)?\b'
function Float-Literals([object[]]$set) {
    foreach ($f in $set) {
        # 测试模块照惯例在文件末尾：从 #[cfg(test)] 起整段不查（测试里的字面量是造数据，不是版面尺寸）。
        $cut = [array]::FindIndex([string[]]$f.Lines, [Predicate[string]]{ param($l) $l -match '^#\[cfg\(test\)\]' })
        $body = if ($cut -ge 0) { $f.Lines[0..($cut - 1)] } else { $f.Lines }
        foreach ($t in $body | Where-Object { $_ -match '\d\.\d' }) {
            $code = ($t -replace '//.*$', '') -replace '"[^"]*"', '""'
            foreach ($m in $num.Matches($code)) {
                if ($m.Value -notmatch '^(0\.0|0\.5|1\.0|2\.0)(f32|f64)?$') { Hit $f.Path $t; break }
            }
        }
    }
}
$rules += @{ Id = 'R9'; Level = '红'; Baseline = $true; Find = {
    Float-Literals ($files | Where-Object { $_.Path -match '^crates/(kb-scene|kb-ui)/src/|^crates/kb-command/src/commands/' -and -not $r9Keep.ContainsKey($_.Path) })
} }

# R15 黄·基线（查：kb-app 的版面和外壳文件里的浮点字面量（同 R9 的放行）、十六进制色 0x…、Rgba(/rgb( 构造——
# 文件名单按模式取：layers / board_status / crumbs / toolbar / board_menu / me_layout / me_page / tray / tree_popup / board_picker /
# ink_pop / room_button / progress_row / panel_rows / float_window / *place.rs，
# 加 float_bar、float_window、board_list、user_page、plan_page、read_page、recall_page、inbox_page、settings_page 整个目录；截图、测试文件不算；
# 防：版面的尺寸、间距、颜色写死在代码里，以后改版面要翻代码。数字归 theme / settings，代码只算位置。
# 老账冻在 baseline.txt 只减不增；清完一个文件的老账后，这条改红）。
$shell = '^crates/kb-app/src/((float_bar|float_window|board_list|user_page|plan_page|read_page|recall_page|inbox_page|settings_page)/|(layers|board_status|crumbs|toolbar|board_menu|me_layout|me_page|tray|tree_popup|board_picker|ink_pop|room_button|progress_row|panel_rows|float_window|\w*place)\.rs$)'
$rules += @{ Id = 'R15'; Level = '黄'; Baseline = $true; Find = {
    $set = $files | Where-Object { $_.Path -match $shell -and $_.Path -notmatch '/tests/|_tests\.rs$|shots\.rs$' }
    Float-Literals $set
    foreach ($f in $set) {
        foreach ($t in $f.Lines) {
            if (($t -replace '//.*$', '') -match '\b0x[0-9a-fA-F]{6,8}\b|\b(Rgba|rgb|rgba)\(') { Hit $f.Path $t }
        }
    }
} }

# R10 红（2026-11-26 清零后由黄转红；查：space::Item {、Spaces::new(、0..DEPTH 祖先循环出现在 kb-layout 以外；
# 防：各处自己建空间几何。白名单：kb-command 的 nest.rs 建子树）。
$rules += @{ Id = 'R10'; Level = '红'; Find = {
    Grep 'space::Item \{|(geo|kb_layout::space)::Spaces::new\(|0\.\.DEPTH' { param($p) $p -notlike 'crates/kb-layout/*' -and $p -ne 'crates/kb-command/src/nest.rs' }
} }

# R16 红（查：kb-scene 里 component_style( 的状态参数以 "view_ 开头；防：`component_style` 自己拼 `<kind>_` 前缀，
# 写全名会拼成 view_view_…，取不到主题里的那份、悄悄退回光秃秃的底样式——时间线条的 C1 就是这么来的）。
$rules += @{ Id = 'R16'; Level = '红'; Find = {
    Grep 'component_style\([^)]*"view_' { param($p) $p -like 'crates/kb-scene/*' }
} }

# R11 黄·包 19 合入后转红（查：kb-app 界面线程文件里的 std::fs、Settings::load、default_space(；防：界面线程读盘，掉帧）。
# 不在界面线程上的文件豁免：截图和基准（*shots.rs、bench.rs）、开窗口前的 demo.rs、restore.rs、vault.rs，
# 命令线程 ops.rs，后台线程 background.rs、ai.rs，假模型 fake.rs。
$rules += @{ Id = 'R11'; Level = '黄'; Find = {
    Grep 'std::fs|Settings::load|default_space\(' { param($p) $p -like 'crates/kb-app/src/*' -and $p -notmatch '/(\w*shots|bench|demo|restore|vault|ops|background|ai|fake)\.rs$' }
} }

# R12 红（2026-11-26 清零后由黄转红；查：kb-app 非截图文件里 Ui::new( 出现次数；防：又长出一份独立的 kb-ui 状态。只许一处）。
$rules += @{ Id = 'R12'; Level = '红'; Find = {
    $all = @(Grep '\bUi::new\(' { param($p) $p -like 'crates/kb-app/src/*' -and $p -notmatch '/(\w*shots|bench)\.rs$' })
    if ($all.Count -gt 1) { $all }
} }

# R13 红（查：SQL 写语句——INSERT/REPLACE/UPDATE/DELETE/CREATE/DROP/ALTER/VACUUM——出现在下面名单以外的 .rs 里，不含 tests、examples、*_tests.rs；
# 防：第二个写者。SQLite 只有一条写连接：打开时建表、恢复（schema.rs、recover.rs），之后归 kb-store 写入线程（core.rs 调 persist、index、op_log、embedding、concept、
# external、maintain、usage、extract、attach_index）。读的文件（*_state.rs、vault.rs 的只读连接）和别的 crate 一律不许写；要加写的文件，先在 docs/ownership.md 写清它在写入线程上，再加进名单）。
$sqlWriters = 'attach_index.rs', 'concept.rs', 'core.rs', 'core/external.rs', 'embedding.rs', 'excerpt_index.rs', 'extract.rs', 'gist.rs', 'index.rs', 'maintain.rs', 'map_state.rs', 'op_log.rs', 'persist.rs', 'reading.rs', 'recover.rs', 'schema.rs', 'short_id.rs', 'updated_index.rs', 'usage.rs' | ForEach-Object { "crates/kb-store/src/$_" }
$rules += @{ Id = 'R13'; Level = '红'; Find = {
    Grep '\b(INSERT( OR \w+)? INTO|REPLACE INTO|UPDATE \w+ SET|DELETE FROM|CREATE (VIRTUAL |UNIQUE )?(TABLE|INDEX)|DROP (TABLE|INDEX)|ALTER TABLE|VACUUM)\b' { param($p) $p -notmatch '/(tests|examples)/|_tests\.rs$' -and $sqlWriters -notcontains $p }
} }

# R14 红（2026-11-26 登记齐全后由黄转红；查：thread::spawn、thread::Builder、spawn_blocking、tokio::spawn、rayon::spawn 出现在下面名单以外的 .rs 里，不含 tests、examples、*_tests.rs；
# 防：悄悄多出一条线程，没人知道它碰哪份数据、在哪个时点跑。新线程先登记到 docs/architecture.md 第 3 节和 docs/ownership.md，再加进名单；
# 起线程的地方由 scripts/gen-system-map.ps1 列在 docs/system-map.md 第 6 段。organize_timer.rs：每日整理线程，命令线程起、命令线程收；player.rs：放声音的线程，界面第一次放录音时起，界面发命令、读进度；kb-reader thread.rs：文档线程，唯一持有 PDFium，阅读页和导入管线往它的优先队列交活；kb-import run.rs：一次导入一条，读库外文件、复制附件、拼批次，建卡交给调用方；kb-import drop_box.rs：投递口线程，收 inbox/ 和 drop_dirs 里的文件；kb-bridge pipe.rs：主人进程的管道线程，一问一答，调用交给命令线程或本进程命令层；
# 短命小线程（architecture.md 第 3 节「小线程」一行）：books.rs 书页位图转发、vault.rs 打开后补取字扫描、image_pick.rs 文件框、page_text.rs 量字器预建、themes.rs 主题后台加载、transfer.rs 开文件夹（opener 会等子进程）、settings_page/mod.rs 桌面色预算；ops/backup_job.rs 备份 / 恢复线程；kb-import export/mod.rs 导出线程；kb-render source.rs 位图解码线程；kb-render crew.rs 排字线程（rayon 线程池，全程序一组，一帧开画前帮界面线程排新字）；kb-cli here.rs 等软件回话、超时就退出；kb-ai local/process.rs 写、读本机 CLI 的三条短线程；kb-ai local/process/group.rs（macOS）读登录 shell 的 PATH 一次的短线程；kb-app ai.rs 问本机 CLI 登没登录的短线程）。
$threadOwners = 'kb-ai/src/session.rs', 'kb-ai/src/local/process.rs', 'kb-ai/src/local/process/group.rs', 'kb-app/src/ai.rs', 'kb-app/src/background.rs', 'kb-app/src/ops/mod.rs', 'kb-app/src/ops/transfer.rs', 'kb-app/src/ops/backup_job.rs', 'kb-app/src/organize_timer.rs', 'kb-app/src/player.rs',
    'kb-app/src/books.rs', 'kb-app/src/vault.rs', 'kb-app/src/image_pick.rs', 'kb-app/src/page_text.rs', 'kb-app/src/themes.rs', 'kb-app/src/transfer.rs', 'kb-app/src/transfer.rs', 'kb-app/src/settings_page/mod.rs', 'kb-import/src/export/mod.rs', 'kb-render/src/source.rs', 'kb-bridge/src/pipe.rs', 'kb-mcp/src/server.rs', 'kb-cli/src/here.rs',
    'kb-import/src/drop_box.rs', 'kb-import/src/run.rs', 'kb-reader/src/thread.rs', 'kb-render/src/images.rs', 'kb-render/src/crew.rs', 'kb-retrieval/src/worker.rs', 'kb-store/src/vault.rs', 'kb-theme/src/watch.rs' | ForEach-Object { "crates/$_" }
$rules += @{ Id = 'R14'; Level = '红'; Find = {
    Grep 'thread::spawn|thread::Builder|spawn_blocking|tokio::spawn|rayon::spawn' { param($p) $p -notmatch '/(tests|examples)/|_tests\.rs$|/\w*shots\.rs$|/bench\.rs$' -and $threadOwners -notcontains $p }
} }

# R17 红（查：kb-command commands/ 里出现删笔记、删区域（`Change::Note|Region … after: None`）或调 `notes::remove` 的文件，没有 `user_only: true`；
# 防：AI、MCP 能删用户的原始材料（commands.md 4.3）。undo、redo、settle 是回放 / 整理，不在此列；
# delete 是主人 2026-11-27 放给聊天 AI 的（一轮一撤销、能整轮撤回），整理和 MCP 由各自的禁用名单挡，也不在此列）。
$rules += @{ Id = 'R17'; Level = '红'; Find = {
    $safe = @(Grep 'user_only: true' { param($p) $p -like 'crates/kb-command/src/commands/*' } | ForEach-Object { $_.Path })
    Grep 'Change::(Note|Region) \{[^}]*after: None|remove\(cx\.snap' { param($p) $p -like 'crates/kb-command/src/commands/*' -and $p -notmatch '/(undo|redo|settle|delete)\.rs$' -and $safe -notcontains $p }
} }

# R18 红（查：`.removal(` 出现在 kb-store 以外；防：命令层绕开 `notes::remove` 另起一套删除规则；`Snapshot::removal` 只给软件外删文件用，不换算坐标，详见 D1）。
$rules += @{ Id = 'R18'; Level = '红'; Find = {
    Grep '\.removal\(' { param($p) $p -notlike 'crates/kb-store/*' -and $p -notmatch '/tests/' }
} }

# R19 红（查：nav.current = 和 rows.iter().position( 出现在 kb-app page.rs 以外；防：导航亮哪一行又多出一个写者，
# 页面亮的和画面对不上（审查 2026-11-26-topdown2-A A3/A4）。亮哪一行只由外壳 route 调 Nav::mark，截图也用 Nav::mark）。
$rules += @{ Id = 'R19'; Level = '红'; Find = {
    Grep 'nav\.current\s*=[^=]|rows\.iter\(\)\.position\(' { param($p) $p -like 'crates/kb-app/src/*' -and $p -ne 'crates/kb-app/src/page.rs' }
} }

# R20 红（查：board_page.rs 里的 _page::In { 和 .open || 串起几页开没开；防：盖层页又绕开 overlays.rs 的表，
# 每加一页要改白板页面好几处，漏一处就是 A1 那种键盘落到被盖住的白板上）。
$rules += @{ Id = 'R20'; Level = '红'; Find = {
    Grep '_page::In \{|\.open \|\|' { param($p) $p -eq 'crates/kb-app/src/board_page.rs' }
} }

# R21 红（查：kb-app layers.rs 里两个 pub const 取同一个 Layer(n)；防：同一档写成几个别名，读的人以为有好几档。
# 同一档就用同一个名字，注释写清哪些东西在这一档）。
$rules += @{ Id = 'R21'; Level = '红'; Find = {
    $seen = @{}
    foreach ($h in Grep '^pub const \w+: Layer = Layer\(\d+\)' { param($p) $p -eq 'crates/kb-app/src/layers.rs' }) {
        $n = [regex]::Match($h.Text, 'Layer\((\d+)\)').Groups[1].Value
        if ($seen.ContainsKey($n)) { $h } else { $seen[$n] = 1 }
    }
} }

# R22 黄（查：`.iter().find(|(k, _)| k ==` 出现在 kb-domain prop.rs 以外；防：属性按键找原文又写回各处，读法分叉（D8）。
# 老账：kb-scene 视图画法按行里认好的值找、kb-domain view.rs 的字段名对照、kb-app 画笔名表，各自的数据形状不同，逐个收掉后转红）。
$rules += @{ Id = 'R22'; Level = '黄'; Find = {
    Grep '\.iter\(\)\.find\(\|\(k, _\)\| k ==' { param($p) $p -ne 'crates/kb-domain/src/prop.rs' }
} }

# R23 红（查：`>> 80` 出现在 kb-domain id.rs 以外；防：从 ULID 取创建时间又各写一遍，统一走 `Id::millis()`）。
$rules += @{ Id = 'R23'; Level = '红'; Find = {
    Grep '>> 80' { param($p) $p -ne 'crates/kb-domain/src/id.rs' }
} }

# R24 红（查：kb-command 里出现 `"main"` 或 `kind: "note"` 字面量；防：默认白板名、新建卡的种类散在命令里。
# 前者是命令层设置 `[space] default_board`，后者是常量 `kb_domain::node::NOTE`）。
$rules += @{ Id = 'R24'; Level = '红'; Find = {
    Grep '"main"|kind: "note"' { param($p) $p -like 'crates/kb-command/*' }
} }

# R25 红·基线（查：`Painter {` 出现在 kb-scene painter.rs 以外；防：画笔又被手抄字段构造，加一个字段要改多处。只许 Painter::new。
# 老账：components/view/mod.rs（chipview / viewfix 包改完删）。
$rules += @{ Id = 'R25'; Level = '红'; Baseline = $true; Find = {
    Grep '\bPainter \{' { param($p) $p -ne 'crates/kb-scene/src/painter.rs' }
} }

# R26 红·基线（查：`fn fade` / `fn line_h` / `fn overlaps` 在同一个 crate 里定义了不止一次；防："颜色乘透明度"、"一行多高"、"矩形相交"各写一份。
# 它们的唯一一份是 Rgba::alpha、TextStyle::line（kb-theme）和 draw::overlaps（kb-scene），crate 里不该再有同名的函数。老账：components/view/ 的 line_h 两处）。
$rules += @{ Id = 'R26'; Level = '红'; Baseline = $true; Find = {
    $all = @(Grep '\bfn (fade|line_h|overlaps)\b' { param($p) $true })
    $all | Group-Object { ($_.Path -split '/')[1] + ' ' + ($_.Text -replace '^\d+:\s*(pub(\([a-z]+\))?\s+)?fn (\w+).*$', '$3') } | Where-Object { $_.Count -gt 1 } | ForEach-Object { $_.Group }
} }

# R27 红（查：kb-command 里 `toml::from_str` 不在 LazyLock 初始化里；防：每次调用（甚至每帧）重新解析编进程序的 TOML，
# 见审查 2026-11-26-topdown2-B B13。解析写在 `LazyLock::new(...)` 同一行）。
$rules += @{ Id = 'R27'; Level = '红'; Find = {
    Grep 'toml::from_str' { param($p) $p -like 'crates/kb-command/src/*' } | Where-Object { $_.Text -notmatch 'LazyLock' }
} }

# R28 红（查：kb-app ops.rs 里出现 "name": "place" / "name": "move" 这种步骤 JSON；防：白板操作的步骤拼装又长回命令线程的文件，
# 界面线程要用的规则（lifted）住进命令线程。步骤一律在 board_steps.rs 拼，ops.rs 只 `batch` 发出去。审查 2026-11-26-topdown2-A S3）。
$rules += @{ Id = 'R28'; Level = '红'; Find = {
    Grep '"name":\s*"(place|move)"' { param($p) $p -like 'crates/kb-app/src/ops/*' }
} }

# R29 黄（查：kb-app 里 `.request_focus()` 出现在 egui_layer.rs、page_keys.rs 以外；防：单行框的焦点和键规则又各抄一份。
# 单行框一律走 egui_layer 的 focus_once / grab / ending。审查 2026-11-26-topdown2-B B10）。
$rules += @{ Id = 'R29'; Level = '红'; Find = {
    Grep '\.request_focus\(\)' { param($p) $p -like 'crates/kb-app/src/*' -and $p -notmatch '/(egui_layer|page_keys)\.rs$' }
} }

# R30 红（查：kb-scene components/ 下同一个文件里 `serde_json::from_str` 不止一处；防：组件数据又在画、报点、量大小里各解析一遍。
# 每种组件只有一个 `parse`（快照换了才在后台跑），画法和点按处出自同一次 `paint`，见 components/mod.rs）。
$rules += @{ Id = 'R30'; Level = '红'; Find = {
    @(Grep 'serde_json::from_str' { param($p) $p -like 'crates/kb-scene/src/components/*' }) | Group-Object Path | Where-Object { $_.Count -gt 1 } | ForEach-Object { $_.Group }
} }

# R31 红（查：kb-app 里自己定义"点在矩形里"的函数（`fn inside(` / `fn contains(`，参数是矩形和点）；防：点在矩形里又抄一份、边界各不同——只用 `kb_ui::geom::contains`。审查 2026-11-26-topdown2-B B8）。
$rules += @{ Id = 'R31'; Level = '红'; Find = {
    Grep 'fn (inside|contains)\(\w+: Rect' { param($p) $p -like 'crates/kb-app/src/*' }
} }

# R32 红（查：kb-app 里 `Prim::Text(Text {` 出现在 paint.rs、page_*.rs、chat/ 以外；防：第四份"画一段字"函数，各页画字走 `paint::text`。审查 B9）。
$rules += @{ Id = 'R32'; Level = '红'; Find = {
    Grep 'Prim::Text\(Text \{' { param($p) $p -like 'crates/kb-app/src/*' -and $p -notmatch '/(paint\.rs|page_[^/]*\.rs)$' -and $p -notlike 'crates/kb-app/src/chat/*' }
} }

# R33 红（查：kb-app 的 `*_shots.rs` 里直接用 `std::env::temp_dir()`；防：两组截图共用一个临时目录、互相覆盖素材（edit 和 paper 撞过）。
# 临时目录一律走 `shots::scratch(组名)` / `shots::demo_root(组名)`，每组一个、每次先清空，见审查 2026-11-26-topdown2-B B17）。
$rules += @{ Id = 'R33'; Level = '红'; Find = {
    Grep 'temp_dir\(\)' { param($p) $p -like 'crates/kb-app/src/*_shots.rs' }
} }

# R34 黄（查：kb-app 里单行写满字段的 `Ui { ... }`（kb_scene 的界面状态）字面量，没有 `..`；防：kb_scene::Ui 每加一个字段要改好几处。
# 一律 `Ui { 要改的字段, ..Default::default() }`（或 shots 里的 `..plain(None)`）。多行的是 board_page.rs 窗口里那一处真构造。审查 B17）。
$rules += @{ Id = 'R34'; Level = '红'; Find = {
    Grep '\bUi \{ ' { param($p) $p -like 'crates/kb-app/src/*' -and $p -ne 'crates/kb-app/src/shots.rs' } | Where-Object { $_.Text -notmatch '\.\.' }
} }

# ---- 运行 ----
if (Test-Path $baselineFile) { $base = [IO.File]::ReadAllLines($baselineFile, $utf8) | Where-Object { $_ } } else { $base = @() }
$fail = 0; $freeze = @()
# 规则编号查重（查：两条规则用了同一个 Id；防：并行包各自往这张表加规则时撞号，基线按 Id 认，撞号会冻错条目——2026-11-26 撞过四次）。
foreach ($d in $rules | Group-Object { $_.Id } | Where-Object { $_.Count -gt 1 }) { Write-Output "X [ID] 规则编号重复：$($d.Name)（新规则取下一个空号）"; $fail = 1 }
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
