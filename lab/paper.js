// 纸面：底色 + 底纹（[global] texture = { kind, color, spacing }）。
// 底纹钉在世界坐标上，拖动时跟着走；方格、点阵、横线随缩放在一倍到两倍之间循环，
// 远看近看密度都差不多。纤维、粉笔灰、颗粒是纸本身的质感，只平移不缩放。

import { css } from './color.js';
import { hash } from './pencil.js';

const cache = new Map();

function makeTile(ctx, kind, color, n) {
  const size = ['fiber', 'chalk', 'noise'].includes(kind) ? 256 : Math.max(4, Math.round(n));
  const c = new OffscreenCanvas(size, size);
  const g = c.getContext('2d');
  const rnd = (i) => hash(i * 2654435761) / 4294967296;
  // 纹理平铺无缝：靠近边缘的笔画在对边再画一遍。
  const wrapped = (draw) => {
    for (const dx of [-size, 0, size]) for (const dy of [-size, 0, size]) draw(dx, dy);
  };
  g.strokeStyle = g.fillStyle = css(color);
  g.lineWidth = 1;
  if (kind === 'grid') {
    g.fillRect(0, 0, size, 1);
    g.fillRect(0, 0, 1, size);
  } else if (kind === 'dots') {
    g.beginPath();
    g.arc(size / 2, size / 2, 1.2, 0, Math.PI * 2);
    g.fill();
  } else if (kind === 'lines') {
    g.fillRect(0, size - 1, size, 1);
  } else if (kind === 'fiber') {
    // 纸纤维：许多短而弯的细线，方向随机。
    for (let i = 0; i < 260; i++) {
      const [x0, y0, a, l] = [rnd(i) * size, rnd(i + 1e4) * size, rnd(i + 2e4) * Math.PI, 4 + rnd(i + 3e4) * 14];
      g.globalAlpha = 0.25 + rnd(i + 4e4) * 0.6;
      wrapped((dx, dy) => {
        const [x, y] = [x0 + dx, y0 + dy];
        g.beginPath();
        g.moveTo(x, y);
        g.quadraticCurveTo(x + Math.cos(a) * l * 0.5 + 2, y + Math.sin(a) * l * 0.5, x + Math.cos(a) * l, y + Math.sin(a) * l);
        g.stroke();
      });
    }
  } else if (kind === 'chalk') {
    // 粉笔灰：大片淡淡的擦痕 + 零星粉末。
    for (let i = 0; i < 40; i++) {
      const [x0, y0, r] = [rnd(i) * size, rnd(i + 1e4) * size, 20 + rnd(i + 2e4) * 50];
      wrapped((dx, dy) => {
        const [x, y] = [x0 + dx, y0 + dy];
        const gr = g.createRadialGradient(x, y, 0, x, y, r);
        gr.addColorStop(0, css(color, 0.35));
        gr.addColorStop(1, css(color, 0));
        g.fillStyle = gr;
        g.fillRect(x - r, y - r, r * 2, r * 2);
      });
    }
    g.fillStyle = css(color);
    for (let i = 0; i < 900; i++) g.fillRect(rnd(i + 5e4) * size, rnd(i + 6e4) * size, 1, 1);
  } else if (kind === 'noise') {
    for (let i = 0; i < 2600; i++) {
      g.globalAlpha = rnd(i + 7e4);
      g.fillRect(rnd(i) * size, rnd(i + 1e4) * size, 1, 1);
    }
  }
  return { pattern: ctx.createPattern(c, 'repeat'), size };
}

export function drawPaper(ctx, theme, cam) {
  const { background, texture } = theme.global;
  ctx.fillStyle = css(theme.color(background));
  ctx.fillRect(0, 0, cam.w, cam.h);
  if (!texture || texture.kind === 'none') return;
  const key = `${theme.version}`;
  let t = cache.get(key);
  if (!t) {
    cache.clear();
    t = makeTile(ctx, texture.kind, theme.color(texture.color), texture.spacing);
    cache.set(key, t);
  }
  const [ox, oy] = cam.toScreen(0, 0);
  let scale = 1;
  if (t.size < 256) {
    scale = cam.zoom;
    while (scale < 1) scale *= 2;
    while (scale >= 2) scale /= 2;
  }
  t.pattern.setTransform(new DOMMatrix().translate(ox, oy).scale(scale));
  ctx.fillStyle = t.pattern;
  ctx.fillRect(0, 0, cam.w, cam.h);
}
