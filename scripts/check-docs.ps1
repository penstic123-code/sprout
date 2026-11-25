# 文档检查。用法：powershell -File scripts\check-docs.ps1 ；有任何问题就列出并以 1 退出。

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$docs = Join-Path $root 'docs'
$utf8 = New-Object System.Text.UTF8Encoding($false)
$bad = @()

# 检查一（查：docs/ 下每个 .md 里 [文字](相对路径) 的目标文件是否存在，忽略 http、mailto 和纯 #锚点；
# 防：文件拆分、改名后链接悬空，读的人和代理找不到那一处唯一的说明）。
$all = Get-ChildItem $docs -Recurse -Filter *.md -File
foreach ($f in $all) {
    $text = [IO.File]::ReadAllText($f.FullName, $utf8)
    foreach ($m in [regex]::Matches($text, '\]\(([^)\s]+)\)')) {
        $t = $m.Groups[1].Value
        if ($t -match '^(https?:|mailto:|#)') { continue }
        $path = ($t -split '#')[0]
        if ($path -eq '') { continue }
        $target = Join-Path $f.DirectoryName ($path -replace '/', '\')
        if (-not (Test-Path $target)) { $bad += "$($f.FullName.Substring($root.Length + 1)): 链接找不到 $t" }
    }
}

# 检查二（查：docs/ 下每个 .md 是否被 docs/README.md 直接链到；
# 防：新文档建了却没进总目录，等于没人知道那一类信息放在哪）。
$readme = [IO.File]::ReadAllText((Join-Path $docs 'README.md'), $utf8)
foreach ($f in $all) {
    $rel = $f.FullName.Substring($docs.Length + 1).Replace('\', '/')
    if ($rel -in @('README.md', 'plan.md')) { continue }
    $dirLink = ($rel -replace '/[^/]+$', '/')
    if ($readme -notmatch [regex]::Escape("]($rel)") -and -not ($rel -like 'review/*' -and $readme.Contains('](review/)'))) {
        $bad += "docs/README.md 没有链到 $rel"
    }
}

# 检查三（查：design/、architecture.md 里有没有 `文件.rs:数字` 这样的行号引用；roadmap.md 里只许出现在「全库审查修复包」一节
# （还没开工的包，简报里的行号读自某个提交）；防：代码一动行号就过期，代理照着改错地方。写函数名，不写行号）。
$lineRef = '[\w-]+\.rs:\d+'
foreach ($f in @((Join-Path $docs 'architecture.md')) + (Get-ChildItem (Join-Path $docs 'design') -Filter *.md -File | ForEach-Object { $_.FullName })) {
    $n = 0
    foreach ($line in [IO.File]::ReadAllLines($f, $utf8)) { $n++; if ($line -match $lineRef) { $bad += "$($f.Substring($root.Length + 1)):$n 有行号引用，改成函数名" } }
}
$n = 0; $inPackages = $false
foreach ($line in [IO.File]::ReadAllLines((Join-Path $docs 'roadmap.md'), $utf8)) {
    $n++
    if ($line -match '^#{2,3} ') { $inPackages = $line -match '^### 全库审查修复包' }
    if (-not $inPackages -and $line -match $lineRef) { $bad += "docs\roadmap.md:$n 有行号引用，只许写在未开工的包里" }
}

# 检查四（查：architecture.md、design/*.md、README.md 里反引号包着的 .rs 路径是否在仓库里存在（带目录就按路径后缀对，
# 只有文件名就对文件名）；防：文档指向已删或改名的文件。roadmap、decisions、review 写的是过程和历史，会提到已删或将建的文件，不查）。
$rsFiles = & git -C $root ls-files '*.rs'
foreach ($f in @((Join-Path $docs 'architecture.md'), (Join-Path $docs 'README.md')) + (Get-ChildItem (Join-Path $docs 'design') -Filter *.md -File | ForEach-Object { $_.FullName })) {
    $n = 0
    foreach ($line in [IO.File]::ReadAllLines($f, $utf8)) {
        $n++
        foreach ($m in [regex]::Matches($line, '`([^`\s*{<>]*[\w-]+\.rs)(?::\d+)?`')) {
            $p = $m.Groups[1].Value -replace '^(\./|crates/)', ''
            if (-not ($rsFiles | Where-Object { $_ -eq $p -or $_.EndsWith("/$p") })) { $bad += "$($f.Substring($root.Length + 1)):$n 路径不存在 $p" }
        }
    }
}

# 检查五（查：docs/code-map.md 是否等于脚本重新生成的结果；防：代码变了地图没更新）。
& powershell -NoProfile -File (Join-Path $PSScriptRoot 'gen-code-map.ps1') -Check
if ($LASTEXITCODE -ne 0) { $bad += 'code-map.md 过期' }

if ($bad.Count) { $bad | ForEach-Object { Write-Host $_ }; exit 1 }
Write-Host 'docs 检查通过'
