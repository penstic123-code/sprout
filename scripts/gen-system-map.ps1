# 生成 docs/system-map.md：自上而下看各部分怎么配合——crate 依赖、Change 由谁构造、命令注册表、SQLite 表谁读谁写、
# 主题段谁读、线程和通道、各注册表的条目。归属和裁决（谁是唯一主人）是手写的，在 docs/ownership.md。
# 用法：powershell -File scripts\gen-system-map.ps1           重新生成
#       powershell -File scripts\gen-system-map.ps1 -Check    和现有文件比对，不同就以 1 退出（--check 也认）
# 查什么：生成结果与 docs/system-map.md 逐字是否一致（-Check）。check.ps1 把它当黄项跑：过期只提醒，不挡提交。
# 防什么：并行开发时看不清"谁产出、谁消费、谁在哪条线程上"，两个包碰同一份数据而不自知；系统图过期、有人手改。
# 做法：只用简单 grep 和逐行解析，宁可少列也不列错；每段开头写一行"怎么生成的"，认不出的情况在那一行里说明。
# 只扫 crates/*/src，不扫 tests、examples、*_tests.rs（测试里的写法不代表程序的结构）。
param([switch]$Check, [Parameter(ValueFromRemainingArguments = $true)]$Rest)
if ($Rest -contains '--check') { $Check = $true }

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$crates = Join-Path $root 'crates'
$out = Join-Path $root 'docs\system-map.md'
$utf8 = New-Object System.Text.UTF8Encoding($false)

function Rel([string]$p) { $p.Substring($root.Length + 1).Replace([char]92, '/') }
# 短路径：去掉 crates/ 前缀和 /src，表里好读（kb-store/persist.rs）。
function Short([string]$rel) { ($rel -replace '^crates/', '') -replace '/src/', '/' }
function Join-Cn($items) { $a = @($items | Where-Object { $_ } | Sort-Object -Unique -CaseSensitive); if ($a.Count) { $a -join '、' } else { '—' } }

# 源码：只要 src 下的程序文件，读一次；每行去掉行尾 // 注释（含 /// 和 //!），规则看代码不看注释。
$src = foreach ($f in Get-ChildItem $crates -Recurse -Filter *.rs -File) {
    $rel = Rel $f.FullName
    if ($rel -notmatch '^crates/[\w-]+/src/' -or $rel -match '_tests\.rs$') { continue }
    $raw = [IO.File]::ReadAllLines($f.FullName, $utf8)
    [pscustomobject]@{ Path = $rel; Short = (Short $rel); Raw = $raw; Code = @($raw | ForEach-Object { $_ -replace '//.*$', '' }) }
}
$src = @($src | Sort-Object Path -CaseSensitive)
function Files-Matching([string]$pattern, [scriptblock]$where = { $true }) {
    $re = [regex]$pattern
    foreach ($f in $src | Where-Object { & $where $_.Path }) { if ($re.IsMatch(($f.Code -join "`n"))) { $f.Short } }
}

$sb = New-Object System.Text.StringBuilder
function W([string]$s = '') { [void]$sb.Append("$s`n") }
W '自动生成，勿手改（scripts/gen-system-map.ps1）。谁是唯一主人、怎么裁决，见手写的 docs/ownership.md。'
W
W '# 系统图'

# ---- 1. crate 依赖 ----
W; W '## 1. crate 依赖'; W
W '怎么生成的：读每个 `crates/*/Cargo.toml` 的 `[dependencies]` 段里以 `kb-` 开头的行；dev-dependencies 不算。'
W
$deps = [ordered]@{}
foreach ($dir in Get-ChildItem $crates -Directory | Sort-Object Name -CaseSensitive) {
    $toml = [IO.File]::ReadAllText((Join-Path $dir.FullName 'Cargo.toml'), $utf8)
    $d = @()
    if ($toml -match '(?ms)^\[dependencies\]\s*\r?\n(.*?)(?=^\[|\z)') {
        $d = @([regex]::Matches($Matches[1], '(?m)^(kb-[\w-]+)') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique -CaseSensitive)
    }
    $deps[$dir.Name] = $d
}
W '| crate | 依赖 | 被谁依赖 |'; W '|---|---|---|'
foreach ($c in $deps.Keys) {
    $users = $deps.Keys | Where-Object { $deps[$_] -contains $c }
    W "| ``$c`` | $(Join-Cn $deps[$c]) | $(Join-Cn $users) |"
}
W; W '```mermaid'; W 'graph BT'
foreach ($c in $deps.Keys) { foreach ($d in $deps[$c]) { W "  $($c -replace '-', '_')[$c] --> $($d -replace '-', '_')[$d]" } }
W '```'

# ---- 2. Change 变体 → 谁构造 ----
W; W '## 2. Change 变体 → 谁构造'; W
W '怎么生成的：变体取 `kb-domain/src/change.rs` 的 `pub enum Change`。在 `kb-command/src` 里找 `Change::<变体> {` 出现在构造位置的行：'
W '排除模式匹配（`let` / `if let` 紧跟、`matches!(` 里、同一行 `=>` 左边、行首 `|` 的分支）。`commands/` 下的文件换成命令名；'
W '辅助文件（如 `notes.rs`、`nest.rs`）单列，后面括号里是引用它（`<文件名>::`）的文件。其他 crate 不扫：那里只读 Change，写入一律经命令层（check-rules R4）。'
W
$enum = [IO.File]::ReadAllText((Join-Path $crates 'kb-domain\src\change.rs'), $utf8)
$variants = @()
if ($enum -match '(?ms)pub enum Change \{(.*?)^\}') {
    $variants = @([regex]::Matches($Matches[1], '(?m)^\s{4}(\w+)\s*\{') | ForEach-Object { $_.Groups[1].Value })
}
$cmdSrc = @($src | Where-Object { $_.Path -like 'crates/kb-command/src/*' })
# 命令文件 → 命令名（fn name 里返回的字符串）
$cmdName = @{}
foreach ($f in $cmdSrc | Where-Object { $_.Path -like '*/commands/*' }) {
    $text = $f.Code -join "`n"
    if ($text -match 'fn name\(&self\)[^{]*\{\s*"([^"]+)"') { $cmdName[$f.Path] = $Matches[1] }
}
$built = @{}   # 变体 → 构造它的文件（相对路径）列表
$ctor = [regex]'Change::(\w+)\s*\{'
foreach ($f in $cmdSrc) {
    for ($i = 0; $i -lt $f.Code.Count; $i++) {
        $line = $f.Code[$i]
        foreach ($m in $ctor.Matches($line)) {
            $v = $m.Groups[1].Value
            if ($variants -notcontains $v) { continue }
            $pre = $line.Substring(0, $m.Index)
            $arrow = $line.IndexOf('=>')
            $prev = ''
            for ($j = $i - 1; $j -ge 0; $j--) { if ($f.Code[$j].Trim()) { $prev = $f.Code[$j].Trim(); break } }
            $isPattern = ($pre -match '\blet\s*\(?\s*$') -or ($pre -match 'matches!\([^,]*,\s*$') -or
                ($arrow -ge 0 -and $m.Index -lt $arrow) -or ($pre.Trim() -eq '|') -or
                ($pre.Trim() -eq '' -and $prev -match 'matches!\([^,]*,$')
            if (-not $isPattern) { $built[$v] = @($built[$v]) + $f.Path }
        }
    }
}
function Referrers([string]$path) {
    $stem = [IO.Path]::GetFileNameWithoutExtension($path)
    $re = "\b$([regex]::Escape($stem))::"
    foreach ($f in $cmdSrc | Where-Object { $_.Path -ne $path }) {
        if (($f.Code -join "`n") -match $re) { if ($cmdName[$f.Path]) { $cmdName[$f.Path] } else { $f.Short -replace '^kb-command/', '' } }
    }
}
W '| 变体 | 命令（直接构造） | 辅助文件（括号里是引用它的文件，未必都走到构造那一支） |'; W '|---|---|---|'
$changesOf = @{}   # 命令名 → 变体（给第 3 段用）
foreach ($v in $variants) {
    $files = @($built[$v] | Where-Object { $_ } | Sort-Object -Unique -CaseSensitive)
    $cmds = foreach ($p in $files) { if ($cmdName[$p]) { $cmdName[$p]; $changesOf[$cmdName[$p]] = @($changesOf[$cmdName[$p]]) + $v } }
    $helpers = foreach ($p in $files | Where-Object { -not $cmdName[$_] }) { "``$((Short $p) -replace '^kb-command/', '')``（$(Join-Cn (Referrers $p))）" }
    W "| ``$v`` | $(Join-Cn $cmds) | $(Join-Cn $helpers) |"
}

# ---- 3. 命令注册表 ----
W; W '## 3. 命令注册表'; W
W '怎么生成的：`kb-command/src/commands/mod.rs` 的 `ALL` 表逐项取 `&模块::类型`，到 `commands/<模块>.rs` 读 `fn name` 返回的字符串和 `fn traits` 里写成 `true` 的标记（没写 `fn traits` 就是全空）。最后一列来自第 2 段，只算直接构造。'
W
$modText = ([IO.File]::ReadAllLines((Join-Path $crates 'kb-command\src\commands\mod.rs'), $utf8) | ForEach-Object { $_ -replace '//.*$', '' }) -join "`n"
W '| 命令 | 文件 | raw | reads_store | user_only | compound | 直接构造的 Change |'; W '|---|---|---|---|---|---|---|'
if ($modText -match '(?s)pub const ALL[^=]*=\s*&\[(.*?)\];') {
    foreach ($m in [regex]::Matches($Matches[1], '&(\w+)::\w+')) {
        $rel = "crates/kb-command/src/commands/$($m.Groups[1].Value).rs"
        $f = $src | Where-Object { $_.Path -eq $rel }
        if (-not $f) { W "| ? | ``$(Short $rel)``（找不到文件） | | | | | |"; continue }
        $text = $f.Code -join "`n"
        $tr = ''
        if ($text -match '(?s)fn traits\(&self\)[^{]*\{(.*?)\n\s*\}') { $tr = $Matches[1] }
        $flag = { param($k) if ($tr -match "\b$k\s*:\s*true") { '是' } else { '' } }
        $n = $cmdName[$rel]
        W "| ``$n`` | ``$($f.Short)`` | $(& $flag 'raw') | $(& $flag 'reads_store') | $(& $flag 'user_only') | $(& $flag 'compound') | $(Join-Cn $changesOf[$n]) |"
    }
}

# ---- 4. SQLite 表 ----
W; W '## 4. SQLite 表 → 谁写、谁读'; W
W '怎么生成的：表名取 `kb-store/src` 里的 `CREATE [VIRTUAL] TABLE`。写 = 大写的 `INSERT … INTO` / `REPLACE INTO` / `UPDATE` / `DELETE FROM` / `DROP TABLE` 后跟表名；读 = `FROM` / `JOIN` 后跟表名（`DELETE FROM` 不算读）。'
W '扫全部 crate 的 src，只认已知表名。拼出来的表名（`format!` 里的 `{…}`）认不出，列在表后。哪条线程执行这些语句见 docs/ownership.md。'
W
$all = ($src | ForEach-Object { $_.Code -join "`n" }) -join "`n"
$tables = @([regex]::Matches($all, 'CREATE (?:VIRTUAL )?TABLE (?:IF NOT EXISTS )?(\w+)') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique -CaseSensitive)
$wr = @{}; $rd = @{}; $dyn = @()
$wre = [regex]'\b(?:INSERT(?: OR \w+)? INTO|REPLACE INTO|UPDATE|DELETE FROM|DROP TABLE(?: IF EXISTS)?)\s+(\w+)'
$rre = [regex]'(?<!DELETE )\b(?:FROM|JOIN)\s+(\w+)'
foreach ($f in $src) {
    for ($i = 0; $i -lt $f.Code.Count; $i++) {
        $l = $f.Code[$i]
        foreach ($m in $wre.Matches($l)) { $t = $m.Groups[1].Value; if ($tables -ccontains $t) { $wr[$t] = @($wr[$t]) + $f.Short } }
        foreach ($m in $rre.Matches($l)) { $t = $m.Groups[1].Value; if ($tables -ccontains $t) { $rd[$t] = @($rd[$t]) + $f.Short } }
        if ($l -cmatch '\b(INSERT|REPLACE|UPDATE|DELETE FROM|FROM)\b[^"]*\{\w+\}') { $dyn += "``$($f.Short):$($i + 1)``" }
    }
}
W '| 表 | 写 | 读 |'; W '|---|---|---|'
foreach ($t in $tables) { W "| ``$t`` | $(Join-Cn $wr[$t]) | $(Join-Cn $rd[$t]) |" }
W; W "拼出来的表名：$(Join-Cn $dyn)。"

# ---- 5. 主题段 ----
W; W '## 5. 主题段 → 谁读'; W
W '怎么生成的：段取 `assets/theme/default.toml` 的 `[段]`，按顶层名归组（`[ui.button]` 归 `ui`）。读者 = src 里出现 `<名字含 theme 的变量>.<段>` 的文件，'
W '加上方法：`ui_style` → ui，`component_style` → component，`transition` → motion，`kind_name` → kind，`look` → node、kind、skin、state、status。'
W '变量不叫 theme 的（如 `t.look(`）认不出；主题文件之间的 `$token` 引用不算。'
W
$sections = [ordered]@{}
foreach ($l in [IO.File]::ReadAllLines((Join-Path $root 'assets\theme\default.toml'), $utf8)) {
    if ($l -match '^\[\[?([\w.-]+)\]\]?') { $top = $Matches[1].Split('.')[0]; $sections[$top] = 1 + [int]$sections[$top] }
}
$method = @{ ui = 'ui_style'; component = 'component_style'; motion = 'transition'; kind = 'kind_name|look'; node = 'look'; skin = 'look'; state = 'look'; status = 'look' }
W '| 段 | `[段]` 个数 | 读的文件 |'; W '|---|---|---|'
foreach ($s in $sections.Keys) {
    $pat = "\b\w*theme\w*(\(\))?\.$([regex]::Escape($s))\b"
    if ($method[$s]) { $pat = "$pat|\b\w*theme\w*(\(\))?\.($($method[$s]))\(" }
    $who = Join-Cn (Files-Matching $pat); if ($who -eq '—') { $who = '（没认出）' }   # 认不出不等于没人读，别写成"无"
    W "| ``$s`` | $($sections[$s]) | $who |"
}

# ---- 6. 线程和通道 ----
W; W '## 6. 线程、后台任务和通道'; W
W '怎么生成的：src 里 `thread::spawn`、`thread::Builder`（带 `.name("…")` 的写出名字）、`spawn_blocking`、`tokio::spawn`、`rayon::spawn` 是起线程的地方；'
W '`mpsc::channel` / `sync_channel` 是建通道的地方，按文件和起线程的地方放在一起（同一文件里建的通道多半就是这条线程的收发口）。'
W '另列：ArcSwap（不等锁的交接点）、`send_event(`（回界面线程的事件）、`notify` 文件监听、用 rayon 并行的文件。各线程许做什么、不许做什么见 architecture.md 第 3 节。'
W
$spawnRe = [regex]'thread::spawn|thread::Builder|spawn_blocking|tokio::spawn|rayon::spawn'
$chanRe = [regex]'mpsc::(?:sync_)?channel|sync_channel'
W '| 文件 | 起线程（行：方式） | 建通道（行） |'; W '|---|---|---|'
foreach ($f in $src) {
    $sp = @(); $ch = @()
    for ($i = 0; $i -lt $f.Code.Count; $i++) {
        $l = $f.Code[$i]
        $m = $spawnRe.Match($l)
        if ($m.Success) {
            $how = $m.Value
            $near = ($f.Code[$i..([Math]::Min($i + 2, $f.Code.Count - 1))]) -join ' '
            if ($near -match '\.name\("([^"]+)"') { $how = "$how ``$($Matches[1])``" }
            $sp += "$($i + 1)：$how"
        }
        if ($chanRe.IsMatch($l)) { $ch += "$($i + 1)" }
    }
    if ($sp.Count) { W "| ``$($f.Short)`` | $($sp -join '；') | $(if ($ch.Count) { $ch -join '、' } else { '—' }) |" }
}
$chOnly = foreach ($f in $src) { if (-not $spawnRe.IsMatch(($f.Code -join "`n")) -and $chanRe.IsMatch(($f.Code -join "`n"))) { $f.Short } }
W
W "- 只建通道、不在本文件起线程：$(Join-Cn $chOnly)"
W "- ArcSwap：$(Join-Cn (Files-Matching '\bArcSwap\b'))"
$events = Join-Cn (Files-Matching '\.send_event\(')   # 先算好：可展开字符串里 $( ) 中不成对的括号会让 PowerShell 5.1 认错字符串边界
W "- 回界面线程的事件（``send_event``）：$events"
W "- 文件监听（``notify::``）：$(Join-Cn (Files-Matching '\bnotify::'))"
W "- rayon 并行：$(Join-Cn (Files-Matching '\b(par_iter|into_par_iter|par_iter_mut|rayon::)'))"

# ---- 7. 注册表 ----
W; W '## 7. 注册表'; W
W '怎么生成的：src 里形如 `const|static 名字: &[&dyn 特征] = &[…]` 的表，逐项取 `&模块::类型`；到同目录的 `<模块>.rs`（或 `<模块>/mod.rs`）读 `fn name` / `fn kind` 返回的字符串；返回的是常量（如 `progress::KIND`）就写类型名。'
W '模型接入不是表而是 `kb-ai/src/providers/mod.rs` 里 `fn make` 的 `"名字" =>` 分支，单独读。没有这种写法的（例如页面）就不出现在这里。'
W
W '| 注册表 | 特征 | 条目 |'; W '|---|---|---|'
$regRe = [regex]'(?s)(?:const|static)\s+(\w+)\s*:\s*&\[&(?:''static\s+)?dyn\s+(\w+)\]\s*=\s*&\[(.*?)\];'
foreach ($f in $src) {
    $text = $f.Code -join "`n"
    foreach ($m in $regRe.Matches($text)) {
        $dir = Split-Path (Join-Path $root $f.Path) -Parent
        $names = foreach ($e in [regex]::Matches($m.Groups[3].Value, '&(\w+)::(\w+)')) {
            $mod = $e.Groups[1].Value
            $file = @((Join-Path $dir "$mod.rs"), (Join-Path $dir "$mod\mod.rs")) | Where-Object { Test-Path $_ } | Select-Object -First 1
            $label = $e.Groups[2].Value
            if ($file) {
                $t = ([IO.File]::ReadAllLines($file, $utf8) | ForEach-Object { $_ -replace '//.*$', '' }) -join "`n"
                $pat = '(?s)impl\s+(?:\w+::)*' + $m.Groups[2].Value + '\s+for\s+' + $e.Groups[2].Value + '\b.*?fn (?:name|kind)\(&self\)[^{]*\{\s*"([^"]+)"'
                $mm = [regex]::Match($t, $pat)
                if ($mm.Success) { $label = $mm.Groups[1].Value }
            }
            "``$label``"
        }
        W "| ``$($f.Short)`` ``$($m.Groups[1].Value)`` | ``$($m.Groups[2].Value)`` | $($names -join '、') |"
    }
}
$prov = $src | Where-Object { $_.Path -eq 'crates/kb-ai/src/providers/mod.rs' }
if ($prov -and (($prov.Code -join "`n") -match '(?s)fn make\b.*?match\s+\w+\s*\{(.*?)\n\s*\}\)')) {
    $names = [regex]::Matches($Matches[1], '"([^"]+)"\s*=>') | ForEach-Object { "``$($_.Groups[1].Value)``" }
    W "| ``kb-ai/providers/mod.rs`` ``make`` | ``ModelProvider`` | $($names -join '、') |"
}

$text = $sb.ToString()
if ($Check) {
    $old = if (Test-Path $out) { [IO.File]::ReadAllText($out, $utf8).Replace("`r`n", "`n") } else { '' }
    if ($old -ne $text) { Write-Host 'docs/system-map.md 已过期：运行 scripts\gen-system-map.ps1 重新生成'; exit 1 }
    Write-Host 'system-map 最新'
} else {
    [IO.File]::WriteAllText($out, $text, $utf8)
    Write-Host '已写入 docs/system-map.md'
}
