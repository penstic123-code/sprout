// 框里的排布（space.md 新规则 9）：有关系的靠近、没关系的离远，不排成网格。
// 每个框一份自己的坐标（框自己的单位），第一次用到时算，之后不动——已有的卡不动，
// 新来的（确认提议后出现的新框）放到和它最相关的已有卡旁边的空处。
//
// 做法：从关系最多的下属开始放在原点；以后每次挑和已放的最亲的那个，目标点是它亲近的
// 已放者的加权中心，从目标点往外绕螺旋找第一个不重叠的空处。没有关系的最后放，自然落在外圈。
// 位置带一点按 id 的小错位，保留手工摆放的感觉。

import { affinity } from './model.js';
import { hash, signed } from '../pencil.js';
import { LOOK, settings } from './settings.js';

const cache = new Map(); // pivot id → { items: Map(id → {x,y,w,h}), bounds }

export const clearLayouts = () => cache.clear();

// 下属在父框里占的大小：普通卡是卡大小；枢纽占它展开后的框大小（收起时卡在框中间），
// 这样展开不用推开邻居。框随下属数增长，没有上限。
export function footprint(m, id) {
  const n = m.nodes.get(id);
  if (!n.pivot || !n.children.length) return n.pivot || n.hub ? LOOK.pivotCard : LOOK.card;
  const w = LOOK.pivotCard[0] * (1 + settings.frame * Math.sqrt(n.children.length));
  return [w, w * 0.68];
}

export function layoutOf(m, pivot) {
  let L = cache.get(pivot);
  if (!L) cache.set(pivot, (L = place(m, pivot, new Map())));
  return L;
}

// 新下属加进已有排布（已有的不动）。
export function addToLayout(m, pivot, id) {
  const L = cache.get(pivot);
  if (!L) return;
  cache.set(pivot, place(m, pivot, L.items, [id]));
}

// 某些卡离开了（被收进新框），排布里去掉它们，其余不动。
export function dropFromLayout(pivot, ids) {
  const L = cache.get(pivot);
  if (L) for (const id of ids) L.items.delete(id);
}

function place(m, pivot, items, only = null) {
  const kids = m.nodes.get(pivot).children;
  const aff = affinity(m, pivot);
  const gap = settings.spacing;
  const unit = LOOK.card[0] + gap;
  const grid = new Grid(LOOK.card[0] + gap);
  for (const [id, r] of items) grid.add(id, r);
  const deg = (id) => [...aff.get(id).values()].reduce((a, b) => a + b, 0);
  const todo = new Set(only ?? kids.filter((k) => !items.has(k)));
  const centre = m.nodes.get(pivot).centre;

  while (todo.size) {
    // 挑和已放的最亲的；都没关系时挑自身关系最多的（中心卡优先）。
    let best = null;
    let bestScore = -1;
    for (const id of todo) {
      let s = 0;
      for (const [o, w] of aff.get(id)) if (items.has(o)) s += w;
      const score = items.size ? s * 1000 + deg(id) : (id === centre ? 1e9 : deg(id));
      if (score > bestScore) [best, bestScore] = [id, score];
    }
    todo.delete(best);
    const [w, h] = footprint(m, best);
    // 目标点：亲近的已放者按权重的中心；没有就是原点（没关系的落在外圈）。
    let tx = 0;
    let ty = 0;
    let tw = 0;
    for (const [o, wt] of aff.get(best)) {
      const r = items.get(o);
      if (r) [tx, ty, tw] = [tx + (r.x + r.w / 2) * wt, ty + (r.y + r.h / 2) * wt, tw + wt];
    }
    if (tw) [tx, ty] = [tx / tw, ty / tw];
    const seed = hash([...best].reduce((a, c) => a * 31 + c.charCodeAt(0), 7) >>> 0);
    const cands = spiral(grid, tx, ty, w, h, gap, seed);
    const r = tw ? cheapest(cands, aff.get(best), items, aff, unit) : cands[0];
    items.set(best, r);
    grid.add(best, r);
  }
  return { items, bounds: boundsOf(items.values()) };
}

// 从 (tx, ty) 往外绕，收集前几个和已放的都隔开 gap 的空位（rect 中心对准试探点），由 cheapest 挑。
function spiral(grid, tx, ty, w, h, gap, seed) {
  const step = (Math.min(w, h) + gap) * 0.35;
  const out = [];
  for (let ring = 0; ring < 400 && out.length < LOOK.candidates; ring++) {
    const rad = ring * step;
    const count = ring ? Math.ceil((Math.PI * 2 * rad) / step) : 1;
    const a0 = signed(seed + ring) * Math.PI;
    for (let i = 0; i < count && out.length < LOOK.candidates; i++) {
      const a = a0 + (i / count) * Math.PI * 2;
      const jx = signed(seed + i * 7 + 1) * gap * 0.3;
      const jy = signed(seed + i * 7 + 2) * gap * 0.3;
      const r = { x: tx + Math.cos(a) * rad - w / 2 + jx, y: ty + Math.sin(a) * rad * 0.8 - h / 2 + jy, w, h };
      if (!grid.hits(r, gap)) out.push(r);
    }
  }
  return out.length ? out : [{ x: tx - w / 2, y: ty - h / 2, w, h }];
}

// 候选里挑代价最小的：到亲近的已放者的距离（按权重）+ 新拉出的线和已有线交叉的次数。
// 只看已放的，已有的卡不动。距离按一张卡加一份间距为单位，和卡大小无关。
function cheapest(cands, mine, items, aff, unit) {
  const segs = [];
  for (const [a, row] of aff) {
    const ra = items.get(a);
    if (!ra) continue;
    for (const [b, wt] of row) {
      const rb = items.get(b);
      if (rb && a < b) segs.push([a, b, mid(ra), mid(rb), wt]);
    }
  }
  let best = null;
  let bestCost = Infinity;
  for (const r of cands) {
    const c = mid(r);
    // 轻微往中间收、竖着比横着贵：框是横的，别排成一条细长的竖链。
    let cost = (LOOK.compact * Math.hypot(c[0], c[1] * LOOK.tall)) / unit;
    for (const [o, wt] of mine) {
      const ro = items.get(o);
      if (!ro) continue;
      const co = mid(ro);
      cost += (wt * Math.hypot(c[0] - co[0], c[1] - co[1])) / unit;
      for (const [a, b, p, q] of segs) if (a !== o && b !== o && cross(c, co, p, q)) cost += wt * LOOK.crossCost;
    }
    if (cost < bestCost) [best, bestCost] = [r, cost];
  }
  return best;
}

const mid = (r) => [r.x + r.w / 2, r.y + r.h / 2];
const turn = (a, b, c) => (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
// 线段 ab 和 cd 是否交叉（端点不算）。
const cross = (a, b, c, d) => turn(a, b, c) * turn(a, b, d) < 0 && turn(c, d, a) * turn(c, d, b) < 0;

export function boundsOf(rects) {
  let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
  for (const r of rects) [x0, y0, x1, y1] = [Math.min(x0, r.x), Math.min(y0, r.y), Math.max(x1, r.x + r.w), Math.max(y1, r.y + r.h)];
  return x0 === Infinity ? { x: 0, y: 0, w: 1, h: 1 } : { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

// 粗格子：查重叠只看附近几格。
class Grid {
  cells = new Map();
  constructor(size) { this.size = size; }
  keys(r, pad) {
    const s = this.size;
    const out = [];
    for (let gx = Math.floor((r.x - pad) / s); gx <= Math.floor((r.x + r.w + pad) / s); gx++) {
      for (let gy = Math.floor((r.y - pad) / s); gy <= Math.floor((r.y + r.h + pad) / s); gy++) out.push(`${gx},${gy}`);
    }
    return out;
  }
  add(id, r) {
    for (const k of this.keys(r, 0)) (this.cells.get(k) ?? this.cells.set(k, []).get(k)).push(r);
  }
  hits(r, pad) {
    for (const k of this.keys(r, pad)) {
      for (const o of this.cells.get(k) ?? []) {
        if (r.x < o.x + o.w + pad && o.x < r.x + r.w + pad && r.y < o.y + o.h + pad && o.y < r.y + r.h + pad) return true;
      }
    }
    return false;
  }
}
