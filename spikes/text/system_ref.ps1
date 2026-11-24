# 8.3 系统参考图：用 GDI+（ClearType 网格对齐）画和样张相同的字，作为"记事本等原生程序"的对照。
# 不开窗口，直接画到位图存 PNG，由 text 程序拼进对比图。位置、字号和 samples.rs 一致。
Add-Type -AssemblyName System.Drawing
$out = Join-Path $PSScriptRoot '..\out'
$sizes = 12, 13, 15
$lines = '中文小字清晰度：永和九年，岁在癸丑，暮春之初。', 'The quick brown fox jumps over the lazy dog 0123456789'
$pad = 10; $labelH = 24; $blockW = 460
foreach ($dpr in 1.0, 1.25, 1.5, 2.0) {
    $pct = [int]($dpr * 100)
    $rows = @(); $y = $pad
    foreach ($s in $sizes) { foreach ($l in $lines) { $rows += , @($s, $l, $y); $y += $s * 1.7 } }
    $w = [int][math]::Ceiling($blockW * $dpr); $h = [int][math]::Ceiling(($y + $pad + $labelH) * $dpr)
    $bmp = New-Object System.Drawing.Bitmap $w, $h, ([System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.Clear([System.Drawing.Color]::White)
    # GDI 的 TextRenderer 画到内存位图会发粗发黑，所以用 GDI+ 的 ClearType 模式。
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::ClearTypeGridFit
    $fmt = [System.Drawing.StringFormat]::GenericTypographic
    $lab = New-Object System.Drawing.Font 'Microsoft YaHei UI', (12 * $dpr), ([System.Drawing.FontStyle]::Bold), ([System.Drawing.GraphicsUnit]::Pixel)
    $blue = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(0x3b, 0x6c, 0xf6))
    $ink = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(0x1b, 0x1b, 0x1f))
    $g.DrawString("系统 ClearType  $pct%", $lab, $blue, [single]($pad * $dpr), [single](6 * $dpr), $fmt)
    foreach ($r in $rows) {
        $f = New-Object System.Drawing.Font 'Microsoft YaHei UI', ($r[0] * $dpr), ([System.Drawing.FontStyle]::Regular), ([System.Drawing.GraphicsUnit]::Pixel)
        $g.DrawString($r[1], $f, $ink, [single]($pad * $dpr), [single](($r[2] + $labelH) * $dpr), $fmt)
    }
    $g.Dispose()
    $bmp.Save((Join-Path $out "sys-$pct.png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}
