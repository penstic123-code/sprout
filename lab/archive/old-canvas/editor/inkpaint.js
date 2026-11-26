// 笔迹 → 画面，照 kb-scene/src/ink/paint.rs：画笔走白板同一套铅笔笔触（../painter.js 的 Painter.line），
// 荧光笔是一条带圆头的带子、铺颗粒；颜色、粗细、透明度都来自主题 [stroke.*]。只画，不管规则。
import { css } from '../color.js';
import { polyline } from '../geom.js';
import { Painter, replay } from '../painter.js';
import { grainPattern, isClean } from '../pencil.js';
import { curve } from './inkfit.js';

// 压力 p 时的半宽（占满宽的比例）。
const half = (ink, p) => 0.5 * (1 - (ink.pressure ?? 0) * (1 - Math.max(0, Math.min(1, p))));

// pts：页面坐标的点 [x, y, 压力]；alpha：整体透明度（删掉段落后留下的、正被橡皮擦过的更淡）。
export function paintStroke(ctx, theme, tool, pts, seed, alpha = 1, color = null) {
  const ink = theme.t.stroke[tool];
  const pc = theme.pencil;
  const line = curve(pts, pc.step);
  if (line.length < 2) return;
  const rgba = color ?? theme.color(ink.color);
  const a = alpha * (ink.alpha ?? 1);
  if (tool === 'lasso') {
    ctx.save();
    ctx.globalAlpha = a;
    ctx.strokeStyle = css(rgba);
    ctx.lineWidth = ink.width;
    ctx.setLineDash(ink.dash ?? []);
    ctx.beginPath();
    line.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
    ctx.stroke();
    ctx.restore();
    return;
  }
  if (tool === 'pen' && !isClean(pc)) {
    const avg = (line.reduce((s, p) => s + half(ink, p[2]), 0) / line.length) * 2;
    const p = new Painter(ctx, theme, 1, seed);
    p.line(polyline(line.map(([x, y]) => [x, y])), rgba, ink.width * avg);
    replay(ctx, p.ops, 0, 0, a);
    return;
  }
  ctx.save();
  ctx.globalAlpha = a;
  ctx.fillStyle = pc.grain > 0 ? grainPattern(ctx, rgba, pc.grain) : css(rgba);
  ctx.fill(ribbon(line, (p) => ink.width * half(ink, p)));
  ctx.restore();
}

// 一条线 → 带子的轮廓：左边过去，末端半圆，右边回来，起点半圆。叠在一起的地方不加深。
function ribbon(line, hw) {
  const n = line.length;
  const normal = (i) => {
    const [a, b] = [line[Math.max(0, i - 1)], line[Math.min(n - 1, i + 1)]];
    const l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1e-6;
    return [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
  };
  const path = new Path2D();
  const side = (i, s) => {
    const [nx, ny] = normal(i);
    const w = hw(line[i][2]) * s;
    return [line[i][0] + nx * w, line[i][1] + ny * w];
  };
  path.moveTo(...side(0, 1));
  for (let i = 1; i < n; i++) path.lineTo(...side(i, 1));
  const cap = (i, [nx, ny]) => path.arc(line[i][0], line[i][1], hw(line[i][2]), Math.atan2(ny, nx), Math.atan2(ny, nx) - Math.PI, true);
  cap(n - 1, normal(n - 1));
  for (let i = n - 1; i >= 0; i--) path.lineTo(...side(i, -1));
  const [nx, ny] = normal(0);
  cap(0, [-nx, -ny]);
  path.closePath();
  return path;
}
