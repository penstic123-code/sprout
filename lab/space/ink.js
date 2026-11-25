// 铅笔描边，直接画到画布上（实验室白板用 painter.js 记指令再回放；这里元素每帧位置都在变，
// 直接画更简单）。算法就是 lab/pencil.js（和 kb-scene/src/pencil.rs 同一个），这里只是调用。

import { css } from '../color.js';
import { dash, sample } from '../geom.js';
import { grainPattern, hash, isClean, strokeRun } from '../pencil.js';

// contour 是屏幕坐标的轮廓；width 屏幕像素；pattern 是虚线 [实, 空]（屏幕像素）。
// clean = true 时画干净线（元素太小时，抖动看不清还费时）。
export function pencil(ctx, pc, contour, color, width, seed, { pattern = [], clean = false, alpha = 1 } = {}) {
  if (width <= 0.05 || color[3] * alpha <= 0.005) return;
  const style = !clean && pc.grain > 0 ? grainPattern(ctx, color, pc.grain) : css(color);
  ctx.save();
  ctx.globalAlpha *= alpha;
  if (clean || isClean(pc)) {
    ctx.strokeStyle = css(color);
    ctx.lineWidth = width;
    ctx.setLineDash(pattern);
    ctx.lineJoin = ctx.lineCap = 'round';
    ctx.stroke(contour.toPath());
    ctx.restore();
    return;
  }
  ctx.fillStyle = style;
  let runs = sample(contour, pc.step, 1, pc.overshoot);
  if (pattern.length) runs = dash(runs, pattern);
  const base = ctx.globalAlpha;
  runs.forEach((run, i) => {
    for (const { path, alpha: a } of strokeRun(run, pc, width, hash((seed * 31 + i) >>> 0))) {
      ctx.globalAlpha = base * a;
      ctx.fill(path);
    }
  });
  ctx.restore();
}

// 字符串 id → 种子（同一元素每帧同一个抖动）。
export const seedOf = (id) => {
  let h = 7;
  for (let i = 0; i < id.length; i++) h = (Math.imul(h, 31) + id.charCodeAt(i)) >>> 0;
  return hash(h);
};

// 干净线攒成一批：同色、同宽、同虚线、透明度相近的合成一条路径一次画完。
// 树状图、框里卡多的时候几百条线，逐条描边太慢。
export class Batch {
  groups = new Map();
  add(contour, color, width, pattern = [], alpha = 1) {
    const a = Math.round(alpha * 10) / 10;
    if (a <= 0) return;
    const key = `${color.join(',')}|${width}|${pattern.join(',')}|${a}`;
    let g = this.groups.get(key);
    if (!g) this.groups.set(key, (g = { path: new Path2D(), color, width, pattern, alpha: a }));
    contour.toPath(g.path);
  }
  flush(ctx) {
    ctx.save();
    ctx.lineJoin = ctx.lineCap = 'round';
    for (const g of this.groups.values()) {
      ctx.globalAlpha = g.alpha;
      ctx.strokeStyle = css(g.color);
      ctx.lineWidth = g.width;
      ctx.setLineDash(g.pattern);
      ctx.stroke(g.path);
    }
    ctx.restore();
    this.groups.clear();
  }
}
