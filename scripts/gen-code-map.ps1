# 生成 docs/code-map.md：每个 crate 一节，列内部依赖、每个 .rs 文件的行数和一句话说明。
# 用法：powershell -File scripts\gen-code-map.ps1          重新生成
#       powershell -File scripts\gen-code-map.ps1 -Check   和现有文件比对，不同就以 1 退出
# 查什么：生成结果与 docs/code-map.md 逐字是否一致（-Check）。
# 防什么：代码地图过期、有人手改；文件没有开头说明时在地图里标"（缺说明）"，逼着补，但脚本不改代码。
# 一句话说明 = 文件里第一条 //! 行；没有就取第一行 // 注释；都没有就是缺说明。
param([switch]$Check)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$out = Join-Path $root 'docs\code-map.md'
$utf8 = New-Object System.Text.UTF8Encoding($false)

function Read-Summary($file) {
    foreach ($line in [IO.File]::ReadAllLines($file, $utf8)) {
        $t = $line.Trim()
        if ($t -eq '') { continue }
        if ($t.StartsWith('//!')) { return $t.Substring(3).Trim() }
        if ($t.StartsWith('//'))  { return $t.TrimStart('/').Trim() }
        break
    }
    return '（缺说明）'
}

$sb = New-Object System.Text.StringBuilder
[void]$sb.Append("自动生成，勿手改（scripts/gen-code-map.ps1）。`n`n# 代码地图`n")
$missing = 0
foreach ($dir in (Get-ChildItem (Join-Path $root 'crates') -Directory | Sort-Object Name -CaseSensitive)) {
    $name = $dir.Name
    $toml = [IO.File]::ReadAllText((Join-Path $dir.FullName 'Cargo.toml'), $utf8)
    $desc = ''
    if ($toml -match '(?m)^description\s*=\s*"([^"]*)"') { $desc = $Matches[1] }
    # 内部依赖：只看 [dependencies] 段里的 kb-* 行
    $deps = @()
    if ($toml -match '(?ms)^\[dependencies\]\s*\r?\n(.*?)(?=^\[|\z)') {
        $deps = [regex]::Matches($Matches[1], '(?m)^(kb-[\w-]+)') | ForEach-Object { $_.Groups[1].Value }
    }
    [void]$sb.Append("`n## $name`n`n")
    $entry = @('src\lib.rs', 'src\main.rs') | Where-Object { Test-Path (Join-Path $dir.FullName $_) } | Select-Object -First 1
    if ($desc -eq '' -and $entry) { $desc = Read-Summary (Join-Path $dir.FullName $entry) }
    [void]$sb.Append("$desc`n`n")
    $d = if ($deps.Count) { $deps -join '、' } else { '无' }
    [void]$sb.Append("内部依赖：$d`n`n| 文件 | 行数 | 说明 |`n|---|---|---|`n")
    $files = Get-ChildItem $dir.FullName -Recurse -Filter *.rs -File | ForEach-Object {
        $_.FullName.Substring($dir.FullName.Length + 1).Replace('\', '/')
    } | Sort-Object { $_ } -CaseSensitive
    foreach ($rel in $files) {
        $full = Join-Path $dir.FullName $rel
        $lines = [IO.File]::ReadAllLines($full, $utf8).Count
        $sum = Read-Summary $full
        if ($sum -eq '（缺说明）') { $missing++ }
        $sum = $sum.Replace('|', '\|')
        [void]$sb.Append("| ``$rel`` | $lines | $sum |`n")
    }
}
$text = $sb.ToString()

if ($Check) {
    $old = if (Test-Path $out) { [IO.File]::ReadAllText($out, $utf8).Replace("`r`n", "`n") } else { '' }
    if ($old -ne $text) { Write-Host 'docs/code-map.md 已过期：运行 scripts\gen-code-map.ps1 重新生成'; exit 1 }
    Write-Host "code-map 最新（缺说明 $missing 个文件）"
} else {
    [IO.File]::WriteAllText($out, $text, $utf8)
    Write-Host "已写入 docs/code-map.md（缺说明 $missing 个文件）"
}
