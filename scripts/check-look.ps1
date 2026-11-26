# 主题文件的"看起来"检查（docs/design/visual-language.md「打磨检查清单」V1–V8、V11–V14；V10 纸纹亮度随纸纹一起删了，restyle-v3.md 1.2）。V9 要截图，在 check-shots.ps1。
# 用法：powershell -File scripts\check-look.ps1            红项有新增就以 1 退出，黄项只列出
#       powershell -File scripts\check-look.ps1 -Baseline  把当前命中写进 scripts\baseline-look.txt（冻结老账）
# 范围：assets/theme/default.toml 和 assets/theme/styles/*.toml（风格只该改 token，同样受约束）。
# 基线：scripts\baseline-look.txt，只减不增。一行 = 规则号 TAB 文件 TAB 段名 TAB 键=值，不记行号，并行包挪动行不会误报。
#       和 check-rules 的 baseline.txt 分开：两个脚本各冻各的，互不覆盖。
# 级别：红 = 新命中挡合入；黄 = 只提醒。
# 规则号就是 V 号，和打磨检查清单一一对应。

param([switch]$Baseline)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$utf8 = New-Object System.Text.UTF8Encoding($false)
$baselineFile = Join-Path $PSScriptRoot 'baseline-look.txt'
function Rel([string]$p) { $p.Substring($root.Length + 1).Replace([char]92, '/') }

# ---- 读主题：每个 键=值 一条 (段, 外层内联表名, 键, 值)。内联表 { ... } 里的键也展开，Parent 是它所在的表名。
# 多行数组 / 表（一行里括号没配平）整段跳过，主题里没有这种写法。
$pairRe = [regex]'([\w-]+)\s*=\s*("[^"]*"|\[[^\]]*\]|\{|[^,}\s]+)|\}'
function Get-Pairs([string]$path) {
    $section = ''; $depth = 0
    foreach ($l in [IO.File]::ReadAllLines($path, $utf8)) {
        # 去行尾 # 注释（引号里的 # 不算：十六进制颜色在引号里）
        $t = ($l -replace '^((?:[^"#]|"[^"]*")*)#.*$', '$1').Trim()
        if (-not $t) { continue }
        if ($depth -gt 0) { $depth += ([regex]::Matches($t, '[\[{]').Count - [regex]::Matches($t, '[\]}]').Count); continue }
        if ($t -match '^\[\[?([^\]]+)\]\]?\s*$') { $section = $Matches[1].Trim(); continue }
        $bare = $t -replace '"[^"]*"', '""'
        $d = [regex]::Matches($bare, '[\[{]').Count - [regex]::Matches($bare, '[\]}]').Count
        if ($d -gt 0) { $depth = $d; continue }
        $stack = New-Object System.Collections.Stack
        foreach ($m in $pairRe.Matches($t)) {
            if ($m.Value -eq '}') { if ($stack.Count) { [void]$stack.Pop() }; continue }
            $parent = if ($stack.Count) { $stack.Peek() } else { '' }
            if ($m.Groups[2].Value -eq '{') { $stack.Push($m.Groups[1].Value) }
            [pscustomobject]@{ Section = $section; Parent = $parent; Key = $m.Groups[1].Value; Value = $m.Groups[2].Value }
        }
    }
}

$themeFiles = @(Join-Path $root 'assets/theme/default.toml')
$styleDir = Join-Path $root 'assets/theme/styles'
if (Test-Path $styleDir) { $themeFiles += (Get-ChildItem $styleDir -Filter *.toml | ForEach-Object FullName) }

$textStyles = 'title', 'body', 'tag', 'label', 'entry', 'more'
$isTok = { param($v, $re) $v -match "^`"\`$($re)`"$" }   # 值是 "$前缀…" 的 token 引用
function Hit($file, $pair, $rule) {
    [pscustomobject]@{ Rule = $rule; File = $file; Section = $pair.Section; Text = "$(if ($pair.Parent) { $pair.Parent + '.' })$($pair.Key)=$($pair.Value)" }
}

# 每条规则：Id、级别、Test(pair) → $true 表示违例。"查什么 / 防什么"写在每条上面。
$rules = @(
    # V1 红（查：文字样式表 title/body/tag/label/entry/more 的 size 和 note_size 不是 "$t_*"（白板段）/"$t_*" 或旧的 "$u_*"（[ui.*] 段，j 的控件字阶是 $t_btn 等，restyle-v3.md 1.4）；防：散数字号让一张卡里出现第四种字号）
    @{ Id = 'V1'; Level = '红'; Test = { param($p)
        $ui = $p.Section -like 'ui*'; $want = if ($ui) { '$[tu]_\w+' } else { '$t_\w+' }
        $isStyle = ($p.Key -eq 'size' -and (($textStyles -contains $p.Parent) -or ($textStyles | Where-Object { $p.Section -like "*.$_" }))) -or $p.Key -eq 'note_size'
        $isStyle -and $p.Value -notmatch "^`"\$want`"$" } }
    # V2 红（查：padding/gap/pad/rule_gap 的值（数组里每项同样）不是间距令牌 "$s<n>" 或 0；防：同类处的空白差 1–2 像素，对不齐）
    @{ Id = 'V2'; Level = '红'; Test = { param($p)
        if ($p.Key -notin 'padding', 'gap', 'pad', 'rule_gap') { return $false }
        $items = $p.Value.Trim('[', ']') -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ -ne '' }
        [bool]($items | Where-Object { $_ -notmatch '^("\$s\d+"|0)$' }) } }
    # V3 红（查：# 开头的十六进制颜色出现在 [tokens]、[palette.*] 以外的段；防：颜色散在各皮肤里，改色要翻全文件）
    @{ Id = 'V3'; Level = '红'; Test = { param($p)
        $p.Value -match '#[0-9A-Fa-f]{3,8}' -and $p.Section -ne 'tokens' -and $p.Section -notlike 'palette.*' } }
    # V4 红（查：opacity/alpha/ghost_alpha 的值不是 0、1 或 "$o_*"；防：透明度散数让字出现中灰、线深浅有三四种。
    #       [brush.*] [stroke.*] 是用户画笔的笔性，[region] 是区域色配方（荧光笔的颜色本身），都不在纸面的阶上，不查）
    @{ Id = 'V4'; Level = '红'; Test = { param($p)
        $p.Section -notmatch '^(brush|stroke|region)(\.|$)' -and $p.Key -in 'opacity', 'alpha', 'ghost_alpha' -and $p.Value -notmatch '^(0|1|"\$o_\w+")$' } }
    # V5 红（查：shadow/shadow2/thick 的值不是 "$sh_*"（[tokens] 里定义 thick 颜色的那一条除外）；防：影子各卡各写一套，纸的材质不统一）
    @{ Id = 'V5'; Level = '红'; Test = { param($p)
        $p.Key -in 'shadow', 'shadow2', 'thick' -and $p.Section -ne 'tokens' -and $p.Value -notmatch '^"\$sh_\w+"$' } }
    # V6 红（查：width 不是 0 或 "$w_*"、radius 不是 0 或 "$r_*"；防：线宽圆角散数，纸、线、控件的手感各不相同。
    #       [brush.*] [stroke.*] 的笔宽是画笔笔性，不查）
    @{ Id = 'V6'; Level = '红'; Test = { param($p)
        $p.Section -notmatch '^(brush|stroke)(\.|$)' -and (($p.Key -eq 'width' -and $p.Value -notmatch '^(0|"\$w_\w+")$') -or ($p.Key -eq 'radius' -and $p.Value -notmatch '^(0|"\$r_\w+")$') ) } }
    # V7 黄（查：[ui.*] 里数组形式的 size 有不是 4 的倍数且不是 0 的项；防：控件尺寸脱离 4 网格，并排时差半格）
    @{ Id = 'V7'; Level = '黄'; Test = { param($p)
        if ($p.Section -notlike 'ui*' -or $p.Key -ne 'size' -or $p.Value -notlike '[[]*') { return $false }
        [bool]($p.Value.Trim('[', ']') -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ -match '^[0-9.]+$' -and $_ -ne '0' -and ([double]$_ % 4) -ne 0 }) } }
    # V11 红（查：[ui.*] 段里的尺寸 size/padding/gap/pad/rule_gap/height（数组里每项同样）不是 "$s<n>"、别的 "$令牌"或偶数；
    #       防：控件尺寸脱离 2 一格的偶数网格，并排时差 1 像素）
    @{ Id = 'V11'; Level = '红'; Test = { param($p)
        if ($p.Section -notlike 'ui*' -or $p.Key -notin 'size', 'padding', 'gap', 'pad', 'rule_gap', 'height') { return $false }
        $items = $p.Value.Trim('[', ']') -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ -ne '' }
        [bool]($items | Where-Object { $_ -notmatch '^"\$\w+"$' -and -not ($_ -match '^-?\d+(\.0+)?$' -and ([double]$_ % 2) -eq 0) }) } }
    # V12 红（查：[tokens]、[elev.*] 以外的段引 "$sh_e…"；防：屏里直接用单层影，凸起的面少了棱或另一层影，成了"塑料片"）
    @{ Id = 'V12'; Level = '红'; Test = { param($p) $p.Value -match '\$sh_e' -and $p.Section -ne 'tokens' -and $p.Section -notlike 'elev.*' } }
    # V13 红（查：字重 weight（≥ 100 的，画笔笔重是小数不算）不是 400、500、"$w_regular"、"$w_medium"；防：字重出现第三档，标题靠加粗不靠字号）
    @{ Id = 'V13'; Level = '红'; Test = { param($p)
        $p.Key -eq 'weight' -and $p.Value -notmatch '^("\$w_(regular|medium)"|400(\.0+)?|500(\.0+)?)$' -and -not ($p.Value -match '^[\d.]+$' -and [double]$p.Value -lt 100) } }
    # V14 红（查：oklch( 出现在 [palette.*] 以外的段；防：区域色在别处另写一份，不再是一个色源推出来的一家）
    @{ Id = 'V14'; Level = '红'; Test = { param($p) $p.Value -match 'oklch\(' -and $p.Section -notlike 'palette.*' } }
    # V8 黄（查：line_height 不是 "$lh_*"；防：行高散数，同层文字行距不一致）
    @{ Id = 'V8'; Level = '黄'; Test = { param($p) $p.Key -eq 'line_height' -and $p.Value -notmatch '^"\$lh_\w+"$' } }
)

$hits = @()
foreach ($f in $themeFiles) {
    $rel = Rel $f
    foreach ($p in Get-Pairs $f) { foreach ($r in $rules) { if (& $r.Test $p) { $hits += [pscustomobject]@{ Level = $r.Level; H = (Hit $rel $p $r.Id) } } } }
}

# ---- 运行（和 check-rules.ps1 同一套：基线只减不增）----
function Key($x) { "$($x.H.Rule)`t$($x.H.File)`t$($x.H.Section)`t$($x.H.Text)" }
if (Test-Path $baselineFile) { $base = [IO.File]::ReadAllLines($baselineFile, $utf8) | Where-Object { $_ } } else { $base = @() }
$keys = $hits | Where-Object { $_.Level -eq '红' } | ForEach-Object { Key $_ }   # 基线只冻红项，黄项每次都列出
if ($Baseline) { [IO.File]::WriteAllLines($baselineFile, [string[]]($keys | Sort-Object -Unique), $utf8); Write-Output "基线已写入 $baselineFile（$(@($keys | Sort-Object -Unique).Count) 条）"; exit 0 }
foreach ($b in $base | Where-Object { $keys -notcontains $_ }) { Write-Output "i 基线里这条已经没命中，可以删：$($b -replace '\t', ' ')" }
$fail = 0
foreach ($x in $hits | Where-Object { $_.Level -ne '红' -or $base -notcontains (Key $_) } | Sort-Object { Key $_ } -Unique) {
    Write-Output "$(if ($x.Level -eq '红') { 'X' } else { '!' }) [$($x.H.Rule)] $($x.H.File) [$($x.H.Section)] $($x.H.Text)"
    if ($x.Level -eq '红') { $fail = 1 }
}
if ($fail) { exit 1 }
Write-Output '外观检查通过（黄项见上）'
