// 连线（space.md 新规则 4、8）：
// - 每条关系的两头各找"代表"：自己看得见就是自己，不然是最近的看得见的上级（收起的枢纽卡或框）。
// - 两头都是自己（真看得见）→ 画真实的线；否则按两个代表合成一条，粗细表示条数，不写数字。
// - 路线：四个连接点（上下左右），正交折线、圆角。树状图里父子线从父的右边接到子的左边。

import { ROOT } from './model.js';
import { Contour } from '../geom.js';

// 可见清单 → { lines: [{e, a, b}], bundles: [{a, b, count}] }，a / b 是元素 key。
export function routeSet(m, root, visible) {
  const keyOf = (id) => (visible.has(id) ? id : visible.has(`frame:${id}`) ? `frame:${id}` : null);
  const repCache = new Map();
  const rep = (id) => {
    if (repCache.has(id)) return repCache.get(id);
    let r = null;
    for (let n = m.nodes.get(id); n && n.id !== root && n.id !== ROOT; n = m.nodes.get(n.parent)) {
      const k = keyOf(n.id);
      if (k) { r = k; break; }
    }
    repCache.set(id, r);
    return r;
  };
  // 当前空间的直接下属里，包含 id 的那个。
  const rootDepth = m.nodes.get(root).depth;
  const top = (id) => {
    let n = m.nodes.get(id);
    while (n.depth > rootDepth + 1) n = m.nodes.get(n.parent);
    return n.id;
  };
  const lines = [];
  const bundles = new Map();
  for (const e of m.edges) {
    if (e.status === 'rejected') continue;
    let a = rep(e.a);
    let b = rep(e.b);
    if (!a || !b || a === b) continue;
    if (a === e.a && b === e.b) lines.push({ e, a, b });
    else {
      // 不在同一个外层框里的，合到两个外层元素之间（框和框之间一条），不从框里的小卡拉出去。
      const ta = top(e.a);
      const tb = top(e.b);
      if (ta !== tb) [a, b] = [keyOf(ta) ?? a, keyOf(tb) ?? b];
      const k = a < b ? `${a}|${b}` : `${b}|${a}`;
      const g = bundles.get(k) ?? bundles.set(k, { a, b, count: 0 }).get(k);
      g.count++;
    }
  }
  return { lines, bundles: [...bundles.values()] };
}

// ── 默认只画最重要的几条（space.md 规则 4）：悬停的元素显出它的全部 ──
const bare = (k) => k.replace(/^frame:/, '');

// 每个元素按排序留前 budget 条；keep(条) 为真才画。rank 大的先留。
function topSets(items, budget, ends, rank) {
  const by = new Map();
  for (const it of items) for (const k of ends(it)) (by.get(k) ?? by.set(k, []).get(k)).push(it);
  const top = new Map();
  for (const [k, list] of by) top.set(k, new Set(list.sort((p, q) => rank(q) - rank(p)).slice(0, budget)));
  return top;
}

// 框和框之间的合并线：每个框留最粗的 budget 条，任何一头留下就画；悬停的框画全部。
export function pickBundles(bundles, budget, hover) {
  const h = hover && bare(hover);
  const top = topSets(bundles, budget, (g) => [g.a, g.b], (g) => g.count);
  return bundles.filter((g) => top.get(g.a).has(g) || top.get(g.b).has(g) || (h && (bare(g.a) === h || bare(g.b) === h)));
}

// 真实的线：每张卡留最强的 budget 条，两头都留下才画（所以每张卡最多 budget 条）；
// 确认的先于建议的，再按权重；用户自己连的一定画；悬停的卡画全部。
export function pickLines(lines, budget, hover) {
  const rank = (l) => (l.e.status === 'suggested' ? 0 : 10) + (l.e.weight ?? 1);
  const top = topSets(lines, budget, (l) => [l.a, l.b], rank);
  return lines.filter((l) => l.e.user || hover === l.a || hover === l.b || (top.get(l.a).has(l) && top.get(l.b).has(l)));
}

// 两个屏幕矩形之间的折线：按相对位置选连接点。返回折点 [[x,y]…]。
export function elbow(A, B) {
  const ac = [A.x + A.w / 2, A.y + A.h / 2];
  const bc = [B.x + B.w / 2, B.y + B.h / 2];
  const dx = bc[0] - ac[0];
  const dy = bc[1] - ac[1];
  // 横向分开得多（按两者宽高归一）就走左右，否则走上下。
  if (Math.abs(dx) / (A.w + B.w) > Math.abs(dy) / (A.h + B.h)) {
    const s = Math.sign(dx) || 1;
    const p = [ac[0] + (s * A.w) / 2, ac[1]];
    const q = [bc[0] - (s * B.w) / 2, bc[1]];
    const mx = (p[0] + q[0]) / 2;
    return [p, [mx, p[1]], [mx, q[1]], q];
  }
  const s = Math.sign(dy) || 1;
  const p = [ac[0], ac[1] + (s * A.h) / 2];
  const q = [bc[0], bc[1] - (s * B.h) / 2];
  const my = (p[1] + q[1]) / 2;
  return [p, [p[0], my], [q[0], my], q];
}

// 树状图的父子线：父右边 → 子左边，中间竖着走。
export function treeElbow(A, B) {
  const p = [A.x + A.w, A.y + A.h / 2];
  const q = [B.x, B.y + B.h / 2];
  const mx = p[0] + Math.max(12, (q[0] - p[0]) * 0.45);
  return [p, [mx, p[1]], [mx, q[1]], q];
}

// 树状图里的关系线：两头都从右边出去，在右侧竖着连（离得越远绕得越宽，像一层层括号）。
export function sideElbow(A, B) {
  const p = [A.x + A.w, A.y + A.h / 2];
  const q = [B.x + B.w, B.y + B.h / 2];
  const x = Math.max(p[0], q[0]) + 14 + Math.min(80, Math.abs(q[1] - p[1]) * 0.06);
  return [p, [x, p[1]], [x, q[1]], q];
}

// 折点 → 圆角折线轮廓（直线段 + 四分之一圆弧），给铅笔描边用。r 是屏幕像素。
export function roundedPath(pts, r) {
  const c = new Contour().move(...pts[0]);
  for (let i = 1; i < pts.length - 1; i++) {
    const [a, p, b] = [pts[i - 1], pts[i], pts[i + 1]];
    const l1 = Math.hypot(p[0] - a[0], p[1] - a[1]);
    const l2 = Math.hypot(b[0] - p[0], b[1] - p[1]);
    const rr = Math.min(r, l1 / 2, l2 / 2);
    if (rr < 0.5 || l1 < 1e-6 || l2 < 1e-6) { c.line(...p); continue; }
    const d1 = [(p[0] - a[0]) / l1, (p[1] - a[1]) / l1];
    const d2 = [(b[0] - p[0]) / l2, (b[1] - p[1]) / l2];
    const cross = d1[0] * d2[1] - d1[1] * d2[0];
    if (Math.abs(cross) < 1e-6) { c.line(...p); continue; }
    const s = [p[0] - d1[0] * rr, p[1] - d1[1] * rr];
    const cx = s[0] + d2[0] * rr;
    const cy = s[1] + d2[1] * rr;
    const a0 = Math.atan2(s[1] - cy, s[0] - cx);
    c.arc(cx, cy, rr, a0, a0 + (cross > 0 ? Math.PI / 2 : -Math.PI / 2));
  }
  return c.line(...pts.at(-1));
}

// 折线按长度的中点和那里的方向（批注、建议线的按钮放这里）。
export function midpoint(pts) {
  const seg = [];
  let total = 0;
  for (let i = 1; i < pts.length; i++) {
    const l = Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]);
    seg.push(l);
    total += l;
  }
  let half = total / 2;
  for (let i = 0; i < seg.length; i++) {
    if (half <= seg[i] || i === seg.length - 1) {
      const t = seg[i] ? half / seg[i] : 0;
      const [a, b] = [pts[i], pts[i + 1]];
      return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    }
    half -= seg[i];
  }
  return pts[0];
}

// 点到折线的距离（屏幕像素），双击线写批注时判断点中了哪条。
export function distTo(pts, x, y) {
  let best = Infinity;
  for (let i = 1; i < pts.length; i++) {
    const [a, b] = [pts[i - 1], pts[i]];
    const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    const l2 = dx * dx + dy * dy || 1;
    const t = Math.max(0, Math.min(1, ((x - a[0]) * dx + (y - a[1]) * dy) / l2));
    best = Math.min(best, Math.hypot(x - a[0] - dx * t, y - a[1] - dy * t));
  }
  return best;
}
