// 卡纸齿纹，v3.html 和 card.html 共用一份。
// f：卡纸齿纹烘成一块 320px 可平铺的图，当 CSS 背景用。参数和 paper.html 的 #paper-tooth 一致（含义见那里的注释）；
// 噪声都加 stitchTiles 才能无缝平铺；斑驳频率取 1/160，让它在 320 里正好两个周期；
// 斑驳振幅比 paper.html 减半 —— 这里的卡和气泡比贺卡小得多，原振幅在小气泡上成了一块块灰斑。
function toothTile(fill, k) {
  const cm = "values='0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  1 0 0 0 0'";
  const tile = "<svg xmlns='http://www.w3.org/2000/svg' width='320' height='320'><filter id='t' x='0' y='0' width='100%' height='100%' color-interpolation-filters='sRGB'>"
    + "<feTurbulence type='fractalNoise' baseFrequency='0.07 0.14' numOctaves='3' seed='7' stitchTiles='stitch'/><feColorMatrix " + cm + " result='a'/>"
    + "<feTurbulence type='fractalNoise' baseFrequency='0.05 0.22' numOctaves='2' seed='3' stitchTiles='stitch'/><feColorMatrix " + cm + " result='b'/>"
    + "<feComposite in='a' in2='b' operator='arithmetic' k2='0.6' k3='0.45' k4='-0.05' result='h'/>"
    + "<feDiffuseLighting in='h' surfaceScale='1.6' lighting-color='#fff' result='l'><feDistantLight azimuth='225' elevation='58'/></feDiffuseLighting>"
    + "<feComposite in='l' in2='SourceGraphic' operator='arithmetic' k2='" + k + "' k3='1' k4='" + (-k * 0.72).toFixed(4) + "' result='lit'/>"
    + "<feTurbulence type='fractalNoise' baseFrequency='0.00625' numOctaves='2' seed='21' stitchTiles='stitch'/>"
    + "<feColorMatrix values='1 0 0 0 0  1 0 0 0 0  1 0 0 0 0  0 0 0 0 1' result='m'/>"
    + "<feComposite in='lit' in2='m' operator='arithmetic' k2='1' k3='0.018' k4='-0.009'/></filter>"
    + "<rect width='320' height='320' fill='" + fill + "' filter='url(#t)'/></svg>";
  return 'url("data:image/svg+xml,' + encodeURIComponent(tile) + '")';
}
