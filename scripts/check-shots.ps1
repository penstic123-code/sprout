# 截图检查（docs/design/visual-language.md「打磨检查清单」V9 及其延伸）。要先出截图，所以不接进 check.ps1。
# 用法：powershell -File scripts\check-shots.ps1 <截图目录>     例：scripts\check-shots.ps1 shots\restyle-r2
#       目录下所有 .png（含子目录）各算一次；有黄项就以 1 退出（黄只提醒，调用方自己决定挡不挡）。
# 级别：全是黄——都是看图的启发式，不是确定性错误。
# 查什么 / 防什么：
#   V9b 黄（桌面角 = desk ± 2；防：桌面色漂了。只在四角都是平色的截图上判，聊天栏等整屏别的底色的截图跳过）
#   V9c 黄（纸面比桌面亮至少 2；防：纸只剩边和影子托着。纸面 = 非平色（有纸纹）且亮度 ≥ 240 的像素的平均；
#          平色像素（周围 3×3 全相同）是桌面，不算。截图里没有这样的像素就跳过）
#   墨像素（亮度 < 100）占比：只报，给人看趋势。
# 桌面色读 assets/theme/default.toml 的 desk；读不到就用 #F8F7F4。

param([Parameter(Mandatory)][string]$Dir)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$utf8 = New-Object System.Text.UTF8Encoding($false)
$deskHex = 'F8F7F4'
$m = Select-String -Path (Join-Path $root 'assets/theme/default.toml') -Pattern '^desk\s*=\s*"#([0-9A-Fa-f]{6})"' | Select-Object -First 1
if ($m) { $deskHex = $m.Matches[0].Groups[1].Value }
$deskL = 0.2126 * [Convert]::ToInt32($deskHex.Substring(0, 2), 16) + 0.7152 * [Convert]::ToInt32($deskHex.Substring(2, 2), 16) + 0.0722 * [Convert]::ToInt32($deskHex.Substring(4, 2), 16)

Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
public static class ShotStats {
    // 返回 {墨占比, 四角是否平色(0=是 −1=否), 角亮度, 纸面平均亮度(−1=没有)}
    public static double[] Measure(string path) {
        using (var bmp = new Bitmap(path)) {
            int w = bmp.Width, h = bmp.Height;
            var data = bmp.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            var buf = new byte[data.Stride * h]; int st = data.Stride;
            System.Runtime.InteropServices.Marshal.Copy(data.Scan0, buf, 0, buf.Length);
            bmp.UnlockBits(data);
            Func<int, int, double> L = (x, y) => { int i = y * st + x * 4; return 0.2126 * buf[i + 2] + 0.7152 * buf[i + 1] + 0.0722 * buf[i]; };
            long ink = 0, paperN = 0; double paperSum = 0;
            for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) {
                int i = y * st + x * 4; int b = buf[i], g = buf[i + 1], r = buf[i + 2];
                double l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                if (l < 100) ink++;
                if (l >= 240 && x > 0 && y > 0 && x < w - 1 && y < h - 1) {
                    bool flat = true;
                    for (int dy = -1; dy <= 1 && flat; dy++) for (int dx = -1; dx <= 1; dx++) {
                        int j = (y + dy) * st + (x + dx) * 4;
                        if (buf[j] != b || buf[j + 1] != g || buf[j + 2] != r) { flat = false; break; }
                    }
                    if (!flat) { paperN++; paperSum += l; }
                }
            }
            // 四角 8×8 平均；四角块内部亮度起伏 > 1 就算不是平色
            double cornerL = 0; bool flatCorners = true;
            int[][] cs = { new[] { 0, 0 }, new[] { w - 8, 0 }, new[] { 0, h - 8 }, new[] { w - 8, h - 8 } };
            foreach (var c in cs) {
                double mn = 999, mx = -1, sum = 0;
                for (int y = 0; y < 8; y++) for (int x = 0; x < 8; x++) { double l = L(c[0] + x, c[1] + y); mn = Math.Min(mn, l); mx = Math.Max(mx, l); sum += l; }
                if (mx - mn > 1) flatCorners = false;
                cornerL += sum / 64 / 4;
            }
            return new double[] { ink / (double)(w * h), flatCorners ? 0 : -1, cornerL, paperN > 200 ? paperSum / paperN : -1 };
        }
    }
}
'@ -ReferencedAssemblies System.Drawing

$dir = (Resolve-Path $Dir).Path
$files = Get-ChildItem $dir -Recurse -Filter *.png | Sort-Object FullName
if (-not $files) { Write-Output "目录里没有 png：$dir"; exit 1 }
$warn = 0
foreach ($f in $files) {
    $s = [ShotStats]::Measure($f.FullName)
    $name = $f.FullName.Substring($dir.Length + 1).Replace([char]92, '/')
    $line = '{0}  墨 {1:P1}' -f $name, $s[0]
    $notes = @()
    if ($s[1] -eq 0) {
        if ([math]::Abs($s[2] - $deskL) -le 2) {
            if ($s[3] -ge 0 -and $s[3] -lt $s[2] + 2) { $notes += ('V9c 纸面 {0:F1} 比桌面 {1:F1} 亮不到 2' -f $s[3], $s[2]) }
        } else { $notes += ('V9b 桌面角亮度 {0:F1}，应为 {1:F1} ± 2' -f $s[2], $deskL) }
    }
    if ($notes) { $warn = 1; Write-Output "! $line  $($notes -join '；')" } else { Write-Output "  $line" }
}
if ($warn) { Write-Output '有黄项（见 !）'; exit 1 }
Write-Output "全部通过（$($files.Count) 张）"
