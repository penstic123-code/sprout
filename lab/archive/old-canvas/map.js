// 地图层级和地名（design/visual.md「按层级显示和地图文字」），和 kb-scene 的 tree.rs + map.rs 同一个算法：
// 层级 = 包含关系的深度（主父节点取第一条包含关系），区域是第 0 层，和区域同名的根节点就是区域本身。
// 缩放过 enter[k] 时第 k+1 层成为"上层"（带回差）；同时带文字的只有 levels 层，更深的节点盖 [state.deep]。
// 地名标在每一团的平均中心，字号按屏幕像素固定；层级高、团大的先放，放不下的不画；换层交给 motion.js 淡入淡出。

import { css } from './color.js';
import { Motion } from './motion.js';

// 一串从小到大的分界线，带回差：返回缩放在第几格（同 lod.rs 的 step）。
export function step(zoom, bounds, h, prev) {
  return bounds.filter((b, i) => (prev > i ? zoom >= b - h : zoom >= b + h)).length;
}

export const slotOf = (level, upper, levels) => {
  const s = level + 1 - upper;
  return s >= 0 && s <= levels ? s : null;
};
export const isDeep = (level, upper, levels) => level >= upper + levels;

// board → { level: Map(节点 → 层级), groups: [{ key, name, level, tint, members }] }，按板子缓存。
export function treeOf(board) {
  if (board.tree) return board.tree;
  const parent = new Map();
  for (const e of board.edges) if (e.rel === 'contains' && !parent.has(e.to)) parent.set(e.to, e.from);
  const regions = new Map((board.regions ?? []).map((r) => [r.id, r]));
  const level = new Map();
  const members = new Map();
  for (const n of board.nodes) {
    const chain = [n.id];
    for (let p = parent.get(n.id); p !== undefined && !chain.includes(p); p = parent.get(p)) chain.push(p);
    const root = board.nodes[chain.at(-1)];
    const base = regions.get(root.region)?.name === root.c.title ? 0 : 1;
    level.set(n.id, base + chain.length - 1);
    for (const a of chain) (members.get(a) ?? (members.set(a, []), members.get(a))).push(n.id);
  }
  const groups = [];
  for (const r of regions.values()) {
    const list = board.nodes.filter((n) => n.region === r.id).map((n) => n.id);
    if (list.length) groups.push({ key: `r${r.id}`, name: r.name, level: 0, tint: r.tint, members: list });
  }
  for (const [id, list] of members) {
    const n = board.nodes[id];
    if (list.length > 1 && level.get(id) > 0) {
      groups.push({ key: `n${id}`, name: n.c.title, level: level.get(id), tint: regions.get(n.region)?.tint ?? n.tint, members: list });
    }
  }
  groups.sort((a, b) => a.level - b.level || b.members.length - a.members.length || (a.key < b.key ? -1 : 1));
  return (board.tree = { level, groups });
}

export class MapLabels {
  motion = new Motion();
  at = new Map(); // key → [槽, 候选位置]
  started = false;

  // items：这一帧画出来的节点（含 rect、s）。返回 { back, front } 两组要画的地名。
  frame(theme, cam, board, items, upper, now, measure) {
    this.motion.begin();
    const tree = treeOf(board);
    const map = theme.map;
    const spec = theme.transition('map');
    const shown = new Map(items.map((it) => [it.n.id, it]));
    const end = (id) => {
      const it = shown.get(id);
      if (it) return { at: [it.x, it.y], rect: it.rect };
      const [x, y] = cam.toScreen(board.nodes[id].x, board.nodes[id].y);
      return { at: [x, y], rect: [x, y, x, y] };
    };
    const takenBack = [];
    const takenFront = items.filter((it) => !it.deep).map((it) => it.rect); // 没淡成点的节点
    const out = { back: [], front: [] };
    for (const g of tree.groups) {
      const pal = theme.palettes[g.tint % theme.palettes.length];
      const s = slotOf(g.level, upper, map.levels);
      const style = s === null ? null : theme.mapLabel(s, pal);
      const sp = spots(g.members.map(end));
      let placed = null;
      if (style) {
        const [w, h] = extent(g.name, style, measure);
        const taken = s === 0 ? takenBack : takenFront;
        for (let i = 0; i < (s === 0 ? 1 : 3) && !placed; i++) {
          const r = rect(sp[i], w, h, i, map.gap);
          if (overlaps(r, [0, 0, cam.w, cam.h]) && !taken.some((t) => overlaps(grow(r, map.gap), t))) {
            taken.push(r);
            placed = [s, i, style];
          }
        }
      }
      let target;
      if (placed) {
        if (this.started && !this.at.has(g.key)) this.motion.value(g.key, theme.mapLabel(placed[0], pal, true), spec, now);
        this.at.set(g.key, placed.slice(0, 2));
        target = style;
      } else if (this.at.has(g.key)) {
        target = theme.mapLabel(this.at.get(g.key)[0], pal, true);
        if (!target) continue;
      } else continue;
      const cur = this.motion.value(g.key, target, spec, now);
      const [slot, i] = this.at.get(g.key);
      if (cur.opacity <= 0) {
        if (target.opacity <= 0) this.at.delete(g.key);
        continue;
      }
      const [w, h] = extent(g.name, cur, measure);
      (slot === 0 ? out.back : out.front).push({ name: g.name, s: cur, r: rect(sp[i], w, h, i, map.gap) });
    }
    this.started = true;
    this.active = this.motion.active;
    return out;
  }
}

// 逐字摆放：每个字按量出的宽度加字距往右排。
export function paintLabels(ctx, list) {
  ctx.save();
  ctx.textBaseline = 'top';
  ctx.textAlign = 'left';
  for (const { name, s, r } of list) {
    ctx.font = `${Math.round(s.weight)} ${s.size}px ${s.font}`;
    ctx.fillStyle = css(s.color, s.opacity);
    let x = r[0];
    for (const ch of name) {
      ctx.fillText(ch, x, r[1]);
      x += ctx.measureText(ch).width + s.tracking;
    }
  }
  ctx.restore();
}

function spots(ends) {
  let [sx, sy] = [0, 0];
  const b = [Infinity, Infinity, -Infinity, -Infinity];
  for (const e of ends) {
    sx += e.at[0];
    sy += e.at[1];
    b[0] = Math.min(b[0], e.rect[0]);
    b[1] = Math.min(b[1], e.rect[1]);
    b[2] = Math.max(b[2], e.rect[2]);
    b[3] = Math.max(b[3], e.rect[3]);
  }
  const c = [sx / ends.length, sy / ends.length];
  return [c, [c[0], b[1]], [c[0], b[3]]];
}

function rect(p, w, h, i, gap) {
  const cy = i === 1 ? p[1] - h / 2 - gap : i === 2 ? p[1] + h / 2 + gap : p[1];
  return [p[0] - w / 2, cy - h / 2, p[0] + w / 2, cy + h / 2];
}

function extent(name, s, measure) {
  measure.font = `${Math.round(s.weight)} ${s.size}px ${s.font}`;
  let w = 0;
  for (const ch of name) w += measure.measureText(ch).width;
  return [w + s.tracking * Math.max([...name].length - 1, 0), s.size];
}

const grow = (r, d) => [r[0] - d, r[1] - d, r[2] + d, r[3] + d];
const overlaps = (a, b) => a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1];
