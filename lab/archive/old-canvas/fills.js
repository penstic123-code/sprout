// 填充方式（样式字段 fill_mode）：同一个颜色，不同的铺法。每种只决定 fillStyle，几何不变。
// solid 纯色 / wash 水彩晕染（中间淡、边缘深）/ hatch 斜线排线 / dots 网点 / grain 颗粒 / none 不填。
// 图案在屏幕像素里平铺，跟着节点平移（节点绘制时整体 translate），所以拖动时纹理不滑。

import { css } from './color.js';
import { grainPattern } from './pencil.js';

const tiles = new Map();

function tile(ctx, key, size, draw) {
  let p = tiles.get(key);
  if (!p) {
    const c = new OffscreenCanvas(size, size);
    draw(c.getContext('2d'), size);
    p = ctx.createPattern(c, 'repeat');
    tiles.set(key, p);
  }
  return p;
}

export function fillStyle(ctx, mode, color, [x0, y0, x1, y1]) {
  if (color[3] <= 0 || mode === 'none') return null;
  const key = `${mode}|${color.map((v) => Math.round(v * 100)).join(',')}`;
  switch (mode) {
    case 'wash': {
      const [cx, cy] = [(x0 + x1) / 2, (y0 + y1) / 2];
      const g = ctx.createRadialGradient(cx, cy - (y1 - y0) * 0.1, 0, cx, cy, Math.hypot(x1 - x0, y1 - y0) / 2);
      g.addColorStop(0, css(color, 0.45));
      g.addColorStop(0.75, css(color, 0.8));
      g.addColorStop(1, css(color, 1));
      return g;
    }
    case 'hatch':
      return tile(ctx, key, 8, (g, n) => {
        g.fillStyle = css(color, 0.3);
        g.fillRect(0, 0, n, n);
        g.strokeStyle = css(color, 1);
        g.lineWidth = 1.1;
        g.beginPath();
        for (const o of [-n, 0, n]) {
          g.moveTo(o, n);
          g.lineTo(o + n, 0);
        }
        g.stroke();
      });
    case 'dots':
      return tile(ctx, key, 6, (g, n) => {
        g.fillStyle = css(color, 0.35);
        g.fillRect(0, 0, n, n);
        g.fillStyle = css(color, 1);
        for (const [x, y] of [[0, 0], [n, 0], [0, n], [n, n], [n / 2, n / 2]]) {
          g.beginPath();
          g.arc(x, y, 1.5, 0, Math.PI * 2);
          g.fill();
        }
      });
    case 'grain':
      return grainPattern(ctx, color, 0.6);
    default:
      return css(color);
  }
}
