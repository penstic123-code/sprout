// 墨水笔的一笔：把一条标准路径（SVG 路径字符串）画成一块实心的带状多边形。
// 为什么不用 stroke-width：参考图的线是"人手画的"——粗细跟着手的压力起伏、起笔收笔变细、
// 闭合形状收笔时越过起点一小段。这些只能把线当成"有宽度的面"自己算出来。
// 参数全来自主题 [pencil]（jitter / width_var / overshoot / taper……），种子按元素定，不闪。
// Rust 侧对应 kb-scene/src/pencil.rs：同样的取样点 → 同样的两侧偏移 → 一个填充多边形。

import { hash, smooth } from '../pencil.js';

const probe = document.createElementNS('http://www.w3.org/2000/svg', 'path');
const host = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
host.style.cssText = 'position:absolute;width:0;height:0;visibility:hidden';
host.appendChild(probe);
document.body.appendChild(host);

// 一个路径字符串拆成子路径（每段以绝对坐标 M 开头）。
const subpaths = (d) => d.split(/(?=M)/).map((s) => s.trim()).filter(Boolean);

// 沿路径取样：返回 [{x, y, nx, ny, s}]。xf 把局部坐标（如 24 网格）映射到画面：[缩放, dx, dy]。
function sample(d, step, extra, xf) {
  probe.setAttribute('d', d);
  const L = probe.getTotalLength();
  if (!(L > 1e-3)) throw new Error(`墨线路径无效: ${d}`);
  const closed = /z\s*$/i.test(d);
  const total = L + (closed ? extra / xf[0] : 0);
  const n = Math.max(2, Math.ceil((total * xf[0]) / step));
  const at = (s) => probe.getPointAtLength(closed ? ((s % L) + L) % L : Math.max(0, Math.min(L, s)));
  const pts = [];
  for (let i = 0; i <= n; i++) {
    const s = (i / n) * total;
    const p = at(s);
    const a = at(s - 0.4);
    const b = at(s + 0.4);
    let tx = b.x - a.x;
    let ty = b.y - a.y;
    const tl = Math.hypot(tx, ty) || 1;
    tx /= tl;
    ty /= tl;
    pts.push({ x: p.x * xf[0] + xf[1], y: p.y * xf[0] + xf[2], nx: -ty, ny: tx, s: s * xf[0] });
  }
  return { pts, len: total * xf[0], base: L * xf[0] };
}

const f = (v) => v.toFixed(1);

// 一段取样点 → 一个带状多边形的路径字符串。两端按 taper 收细，末端补半圆让笔头是圆的。
function ribbon(pts, len, w, pc, seed, base = len) {
  const taper = pc.taper ?? 0;
  const left = [];
  const right = [];
  for (const q of pts) {
    const head = Math.min(1, q.s / 7);
    const tail = Math.min(1, (len - q.s) / 12);
    const t = 1 - taper * (1 - Math.min(head * 0.6 + 0.4, tail));
    const hw = (w / 2) * t * (1 + pc.width_var * smooth(seed + 3, q.s / pc.width_wavelength));
    // 闭合形状收笔越过起点的那一小段往外漂一点，就是参考图里拐角/接口处的"出头"。
    const j = pc.jitter * smooth(seed + 2, q.s / pc.jitter_wavelength) + Math.max(0, q.s - base) * 0.5;
    left.push([q.x + q.nx * (j + hw), q.y + q.ny * (j + hw)]);
    right.push([q.x + q.nx * (j - hw), q.y + q.ny * (j - hw)]);
  }
  const ring = left.concat(right.reverse());
  return `M${ring.map((p) => `${f(p[0])} ${f(p[1])}`).join('L')}Z`;
}

// 主入口：d 是路径，w 是线宽（画面像素），seed 定形，xf 见 sample，dash = [实, 虚]（每段各是一笔）。
export function ink(d, w, seed, pc, { xf = [1, 0, 0], dash = null } = {}) {
  let out = '';
  subpaths(d).forEach((sub, k) => {
    const sd = hash((seed * 31 + k) >>> 0);
    const { pts, len, base } = sample(sub, pc.step ?? 2, pc.overshoot ?? 0, xf);
    if (!dash) return (out += ribbon(pts, len, w, pc, sd, base));
    // 虚线：每一段单独收笔，像手一段一段点出来的；段长带一点随机。
    const [on, off] = dash;
    let s0 = 0;
    let i = 0;
    while (s0 < len) {
      const jit = 1 + 0.25 * smooth(sd + 9, i++);
      const s1 = Math.min(len, s0 + on * jit);
      const seg = pts.filter((q) => q.s >= s0 && q.s <= s1).map((q) => ({ ...q, s: q.s - s0 }));
      if (seg.length > 1) out += ribbon(seg, s1 - s0, w, { ...pc, taper: Math.max(pc.taper ?? 0, 0.5) }, sd + i);
      s0 = s1 + off;
    }
  });
  return out;
}

// 常用几何的路径字符串（标准几何，手感全交给 ink）。
export const rectD = (x, y, w, h, r) => {
  r = Math.min(r, w / 2, h / 2);
  return `M${x + r} ${y}H${x + w - r}A${r} ${r} 0 0 1 ${x + w} ${y + r}V${y + h - r}A${r} ${r} 0 0 1 ${x + w - r} ${y + h}H${x + r}A${r} ${r} 0 0 1 ${x} ${y + h - r}V${y + r}A${r} ${r} 0 0 1 ${x + r} ${y}Z`;
};
export const circleD = (cx, cy, r) => `M${cx - r} ${cy}A${r} ${r} 0 1 0 ${cx + r} ${cy}A${r} ${r} 0 1 0 ${cx - r} ${cy}Z`;
