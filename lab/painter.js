// 画笔：皮肤和内容槽调用它画东西，它把结果记成一串绘制指令（相对元素中心的屏幕像素）。
// 记下来的指令可以反复回放：平移时只是换个位置回放，不用重算铅笔笔触和折行。
// 指令种类对应 plan.md 5.4 的图元：填充（含阴影）、描边、文字。

import { css } from './color.js';
import { fillStyle } from './fills.js';
import { dash, sample } from './geom.js';
import { grainPattern, hash, isClean, strokeRun } from './pencil.js';
import { fontOf, wrap } from './text.js';

export class Painter {
  ops = [];
  dry = false; // 只量高度不记指令（居中排版时先量一遍）

  // k：一个尺寸单位是多少屏幕像素；seed：元素 id。
  constructor(ctx, theme, k, seed) {
    Object.assign(this, { ctx, theme, k, seed });
  }

  fill(contour, color, mode = 'solid', { shadow, offset } = {}) {
    if (this.dry) return;
    const style = fillStyle(this.ctx, mode, color, contour.bounds ?? bounds(contour));
    if (!style) return;
    this.ops.push({ kind: 'fill', path: contour.toPath(), style, shadow, dx: offset?.[0] ?? 0, dy: offset?.[1] ?? 0 });
  }

  // 铅笔描边。width 是屏幕像素，dash 是尺寸单位；sub 区分同一元素里的不同线条，让它们的抖动各不相同。
  line(contour, color, width, { dash: pattern = [], sub = 0 } = {}) {
    if (this.dry || width <= 0.05 || color[3] <= 0) return;
    const pc = this.theme.pencil;
    const style = pc.grain > 0 ? grainPattern(this.ctx, color, pc.grain) : css(color);
    if (isClean(pc)) {
      this.ops.push({ kind: 'stroke', path: contour.toPath(), style, width, dash: pattern.map((d) => d * this.k) });
      return;
    }
    let runs = sample(contour, pc.step, this.k, pc.overshoot);
    if (pattern.length) runs = dash(runs, pattern);
    runs.forEach((run, i) => {
      for (const { path, alpha } of strokeRun(run, pc, width, hash((this.seed * 31 + sub * 977 + i) >>> 0))) {
        this.ops.push({ kind: 'fill', path, style, alpha, dx: 0, dy: 0 });
      }
    });
  }

  // 文字：x, y 是左上角（居中时 x 是中线），maxW 是像素。返回占用的高度（像素）。
  // 字太小时不画，但照样返回高度，排版在各级缩放下保持一致。
  text(str, ts, x, y, maxW, { align = 'start', maxLines = ts.max_lines } = {}) {
    const n = Math.round(maxLines);
    if (!str || n <= 0 || maxW <= 0) return 0;
    const lines = wrap(str, ts, maxW / this.k, n);
    const lh = ts.size * ts.line_height * this.k;
    const a = ts.color[3] * ts.opacity;
    if (!this.dry && a > 0.01 && ts.size * this.k >= 3) {
      this.ops.push({ kind: 'text', lines, font: fontOf(ts, ts.size * this.k), x, y: y + (lh - ts.size * this.k) / 2, lh, style: css(ts.color, ts.opacity), align });
    }
    return lines.length * lh;
  }
}

function bounds(contour) {
  const xs = [contour.start[0]];
  const ys = [contour.start[1]];
  for (const s of contour.segs) {
    const pts = s.b ? [s.b] : [[s.c[0] - s.r, s.c[1] - s.r], [s.c[0] + s.r, s.c[1] + s.r]];
    for (const p of pts) xs.push(p[0]), ys.push(p[1]);
  }
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
}

// 回放：平移到 (x, y)，整体透明度 alpha，scale 用于缩放手势进行中临时复用旧记录。
export function replay(ctx, ops, x, y, alpha, scale = 1) {
  ctx.save();
  ctx.translate(x, y);
  if (scale !== 1) ctx.scale(scale, scale);
  ctx.textBaseline = 'top';
  for (const op of ops) {
    ctx.globalAlpha = alpha * (op.alpha ?? 1);
    if (op.kind === 'fill') {
      if (op.shadow) Object.assign(ctx, op.shadow);
      ctx.fillStyle = op.style;
      if (op.dx || op.dy) {
        ctx.translate(op.dx, op.dy);
        ctx.fill(op.path);
        ctx.translate(-op.dx, -op.dy);
      } else ctx.fill(op.path);
      if (op.shadow) ctx.shadowColor = 'transparent';
    } else if (op.kind === 'stroke') {
      ctx.strokeStyle = op.style;
      ctx.lineWidth = op.width;
      ctx.setLineDash(op.dash);
      ctx.stroke(op.path);
      ctx.setLineDash([]);
    } else {
      ctx.font = op.font;
      ctx.fillStyle = op.style;
      ctx.textAlign = op.align === 'center' ? 'center' : 'left';
      op.lines.forEach((l, i) => ctx.fillText(l, op.x, op.y + i * op.lh));
    }
  }
  ctx.restore();
}
