// 内容槽怎么画（plan.md 5.2a）：功能提供内容（标题、正文、清单……），皮肤规定排哪些、按什么顺序。
// 按顺序从上往下排，放不下就截断——先少画几行，再丢掉后面的槽，不报错。类型标签固定在底部。

import { roundRect, polyline } from './geom.js';

// 某一级上这种文字看不看得见（点和标签级把正文的 max_lines 设成 0）。
export const shown = (ts) => ts.opacity > 0.01 && Math.round(ts.max_lines) >= 1;

const lineH = (p, ts) => ts.size * ts.line_height * p.k;
const fit = (p, ts, h) => Math.min(Math.round(ts.max_lines), Math.floor((h + 0.5) / lineH(p, ts)));

function text(p, str, ts, b, al) {
  return p.text(str, ts, b.x, b.y, b.w, { align: al, maxLines: fit(p, ts, b.h) });
}

// 问号章：一个小圆圈里一个字，跟在标题左边。
function stamp(p, s, glyph, x, y, d) {
  const c = roundRect(x, y, x + d, y + d, d);
  p.line(c, s.accent, s.stroke.width * p.k * 0.9, { sub: 7 });
  const ts = { ...s.title, color: s.accent, size: s.title.size * 0.8, weight: 700, line_height: d / (s.title.size * 0.8 * p.k) };
  p.text(glyph, ts, x + d / 2, y, d, { align: 'center', maxLines: 1 });
}

export const SLOTS = {
  title(p, s, c, b, al) {
    const ts = s.title;
    if (c.mark && al !== 'center' && shown(s.body)) {
      const d = lineH(p, ts) * 0.95;
      stamp(p, s, c.mark, b.x, b.y, d);
      const gap = d + s.padding * p.k * 0.5;
      return text(p, c.title, ts, { ...b, x: b.x + gap, w: b.w - gap }, al);
    }
    return text(p, c.title, ts, b, al);
  },
  sub: (p, s, c, b, al) => (shown(s.body) ? text(p, c.sub, s.tag, b, al) : 0),
  body: (p, s, c, b, al) => text(p, c.body, s.body, b, al),
  source: (p, s, c, b, al) => (shown(s.body) ? text(p, `— ${c.source}`, s.tag, b, al) : 0),
  count: (p, s, c, b, al) => (shown(s.body) ? text(p, c.count, s.tag, b, al) : 0),
  formula(p, s, c, b, al) {
    if (!shown(s.body)) return 0;
    const ts = { ...s.body, font: p.theme.global.font_mono, size: s.body.size * 1.12 };
    return text(p, c.formula, ts, b, al);
  },
  items(p, s, c, b, al) {
    if (!shown(s.body)) return 0;
    if (al === 'center') b = { ...b, x: b.x - b.w / 2 };
    const lh = lineH(p, s.body);
    const n = Math.min(c.items.length, fit(p, s.body, b.h));
    const box = s.body.size * 0.85 * p.k;
    c.items.slice(0, n).forEach((it, i) => {
      const y = b.y + i * lh + (lh - box) / 2;
      p.line(roundRect(b.x, y, b.x + box, y + box, box * 0.2), s.stroke.color, s.stroke.width * p.k * 0.8, { sub: 20 + i });
      if (it.done) {
        const check = polyline([[b.x + box * 0.15, y + box * 0.5], [b.x + box * 0.42, y + box * 0.8], [b.x + box * 1.05, y - box * 0.1]]);
        p.line(check, s.accent, s.stroke.width * p.k * 1.2, { sub: 40 + i });
      }
      const ts = it.done ? { ...s.body, opacity: s.body.opacity * 0.55 } : s.body;
      const gap = box + s.padding * p.k * 0.5;
      p.text(it.text, ts, b.x + gap, b.y + i * lh, b.w - gap, { maxLines: 1 });
    });
    return n * lh;
  },
  // 图片占位：一座山、一个太阳，铅笔线画在浅色底上。
  image(p, s, c, b, al) {
    if (!shown(s.body)) return 0;
    const h = Math.min(b.h, b.w * 0.62);
    if (h < 14 * p.k) return 0;
    const x = al === 'center' ? b.x - b.w / 2 : b.x;
    const [x1, y1] = [x + b.w, b.y + h];
    p.fill(roundRect(x, b.y, x1, y1, 3 * p.k), s.fill2);
    const u = (fx, fy) => [x + b.w * fx, b.y + h * fy];
    p.line(polyline([u(0.08, 0.86), u(0.36, 0.42), u(0.55, 0.68), u(0.7, 0.5), u(0.92, 0.86)], true), s.accent, s.stroke.width * p.k, { sub: 60 });
    const [sx, sy] = u(0.76, 0.24);
    const r = h * 0.1;
    p.line(roundRect(sx - r, sy - r, sx + r, sy + r, r), s.accent, s.stroke.width * p.k, { sub: 61 });
    return h;
  },
};

const has = (c, name) => (name === 'items' ? c.items?.length > 0 : name === 'image' ? !!c.image : !!c[name]);

// 底部的类型标签：一个色点 + 功能名。
function tag(p, s, name, x, y, w, al) {
  const ts = s.tag;
  const lh = lineH(p, ts);
  const d = ts.size * 0.6 * p.k;
  const cx = al === 'center' ? x - w / 2 : x;
  if (ts.opacity > 0.01) p.fill(roundRect(cx, y + (lh - d) / 2, cx + d, y + (lh + d) / 2, d), [...s.accent.slice(0, 3), s.accent[3] * ts.opacity]);
  p.text(name, ts, al === 'center' ? x : x + d * 1.8, y, w - d * 1.8, { align: al, maxLines: 1 });
  return lh;
}

// 在 area（[x0,y0,x1,y1] 像素）里按皮肤的 slots 顺序排内容。claimed 是被装饰拿去自己画的槽。
export function layout(p, s, skin, c, kindName, area, claimed) {
  const al = skin.align ?? 'start';
  const pad = s.padding * p.k;
  const gap = pad * 0.45;
  const w = area[2] - area[0] - pad * 2;
  const x = al === 'center' ? (area[0] + area[2]) / 2 : area[0] + pad;
  // 上下留白不超过"一行标题正好居中"所需，标签那么矮的形状里标题也放得下（同 kb-scene node.rs）。
  const pv = Math.min(pad, Math.max(0, (area[3] - area[1] - lineH(p, s.title)) / 2));
  let bottom = area[3] - pv;
  if (skin.slots.includes('tag') && !claimed.has('tag') && shown(s.tag)) {
    bottom -= tag(p, s, kindName, x, bottom - lineH(p, s.tag), w, al) + gap;
  }
  const names = skin.slots.filter((n) => SLOTS[n] && !claimed.has(n) && has(c, n));
  const run = (top, dry) => {
    p.dry = dry;
    let y = top;
    for (const n of names) {
      if (bottom - y < 4) break;
      const h = SLOTS[n](p, s, c, { x, y, w, h: bottom - y }, al);
      if (h > 0) y += h + gap;
    }
    p.dry = false;
    return Math.max(0, y - top - gap);
  };
  const free = area[3] - area[1] - run(area[1] + pv, true);
  run(al === 'center' ? area[1] + free / 2 : area[1] + Math.min(pv, free / 2), false);
}
