# 截图稳定性检查：同一个 exe 对同一份假数据把一组截图画两遍，逐像素比，超出容差就以 1 退出。
# 用法：powershell -File scripts\check-shots-stable.ps1 -Exe <kb-app.exe（要用 cargo build -p kb-app --features shots 编的）> [-Groups board,line,space,page]
# 查什么 / 防什么：前后对比像素拿来当证据的前提是"同一份代码画两遍一样"；这条先把底噪量出来，才分得清改动和噪声。
# 容差（2026-11-25 量出来的）：vello 的 GPU 计算着色器用原子操作排段，浮点累加顺序每次不同，同一份 DrawList、同一个渲染器连画两遍
#   也会有 1~5 个字节差 1 个色阶（不是应用的问题：帧里没有时间 / 哈希序 / 后台结果，截图路径全部同步）。
#   所以判：最大通道差 <= 1，且差的字节数 <= 总字节数的 0.001%（1920x1080 约 83 个；实测 <= 5）。再大就是真有不确定的来源。
param(
    [Parameter(Mandatory)][string]$Exe,
    [string[]]$Groups = @('board', 'line', 'space', 'page'),
    [int]$MaxDelta = 1,
    [double]$MaxFraction = 1e-5
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
public static class ShotDiff {
    static byte[] Px(string path, out int w, out int h) {
        using (var bmp = new Bitmap(path)) {
            w = bmp.Width; h = bmp.Height;
            var d = bmp.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            var buf = new byte[d.Stride * h];
            System.Runtime.InteropServices.Marshal.Copy(d.Scan0, buf, 0, buf.Length);
            bmp.UnlockBits(d);
            return buf;
        }
    }
    // 返回 {差的字节数, 最大通道差, 总字节数}；尺寸不同时总字节数为 -1
    public static long[] Compare(string a, string b) {
        int wa, ha, wb, hb;
        var x = Px(a, out wa, out ha); var y = Px(b, out wb, out hb);
        if (wa != wb || ha != hb) return new long[] { 0, 0, -1 };
        long n = 0, m = 0;
        for (int i = 0; i < x.Length; i++) { int d = Math.Abs(x[i] - y[i]); if (d > 0) { n++; if (d > m) m = d; } }
        return new long[] { n, m, x.Length };
    }
}
'@ -ReferencedAssemblies System.Drawing

$tmp = Join-Path ([IO.Path]::GetTempPath()) ('shots-stable-' + [guid]::NewGuid().ToString('N'))
$fail = 0; $total = 0
try {
    foreach ($g in $Groups) {
        $dirs = 'a', 'b' | ForEach-Object { Join-Path $tmp "$g-$_" }
        foreach ($d in $dirs) {
            & $Exe --fake --shots $g $d | Out-Null
            if ($LASTEXITCODE -ne 0) { Write-Output "! $g：kb-app 退出码 $LASTEXITCODE"; exit 1 }
        }
        $files = Get-ChildItem $dirs[0] -Recurse -Filter *.png
        if (-not $files) { Write-Output "! $g：没出图"; $fail++; continue }
        $worst = 0
        foreach ($f in $files) {
            $rel = $f.FullName.Substring($dirs[0].Length + 1)
            $r = [ShotDiff]::Compare($f.FullName, (Join-Path $dirs[1] $rel))
            $total++
            if ($r[2] -lt 0) { Write-Output "! $g/$rel  两遍尺寸不同"; $fail++; continue }
            $worst = [math]::Max($worst, $r[0])
            if ($r[1] -gt $MaxDelta -or $r[0] -gt $r[2] * $MaxFraction) { Write-Output ('! {0}/{1}  差 {2} 字节，最大差 {3}' -f $g, $rel, $r[0], $r[1]); $fail++ }
        }
        Write-Output ('  {0}：{1} 张，单张最多差 {2} 字节' -f $g, $files.Count, $worst)
    }
} finally { Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue }
if ($fail) { Write-Output "不稳定（$fail 项）"; exit 1 }
Write-Output "稳定（$total 张，容差：最大通道差 <= $MaxDelta，差的字节 <= $($MaxFraction * 100)%）"
