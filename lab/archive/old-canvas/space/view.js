// 空间状态（space.md 新规则 3、6、7）：进到了哪一层（面包屑）、哪些框展开着、框视图还是树状图，
// 以及每帧要画的元素清单。规则和画法分开：这里只算"什么东西、在哪、多不透明"，draw.js 去画。
//
// 坐标：相机在"当前空间"的坐标里。当前空间的直接下属按 layout.js 的位置摆；展开的框里，
// 下属的坐标是那个框自己的，乘上缩放 s、加上偏移才到当前空间（xf）。进入一个框 = 把相机换算到
// 它的坐标、把它压进路径，画面不跳。
//
// 只两层：当前空间的下属（卡、收起的枢纽、展开的框）+ 展开的框里的下属。框里的下属想展开时
// （它的下属字在屏幕上看得清了），就进入外面那个框——外面那层不再画，名字进面包屑。

import { ROOT } from './model.js';
import { layoutOf, boundsOf, footprint } from './layout.js';
import { treeLayout } from './tree.js';
import { LOOK, settings } from './settings.js';

const ease = (t) => 1 - (1 - t) ** 3;
const clamp = (v) => Math.max(0, Math.min(1, v));
const lerp = (a, b, t) => a + (b - a) * t;
export const lerpRect = (a, b, t) => ({ x: lerp(a.x, b.x, t), y: lerp(a.y, b.y, t), w: lerp(a.w, b.w, t), h: lerp(a.h, b.h, t) });
const centred = (r, [w, h]) => ({ x: r.x + (r.w - w) / 2, y: r.y + (r.h - h) / 2, w, h });

export class Space {
  stack = [ROOT];
  open = new Map(); // 当前空间直接下属里的枢纽 id → { t: 0..1, target: 0|1 }
  viewT = 0; // 0 框视图，1 树状图
  version = 0; // 可见结构变了就加一（连线的代表元素要重算）
  xfs = new Map();
  fonts = new Map(); // 枢纽 id → 下属最小标题字号
  fade = null; // 进入框时外面的兄弟渐隐：{ items（新空间坐标里）, t }

  constructor(m, cam) {
    Object.assign(this, { m, cam });
  }

  get root() { return this.stack.at(-1); }
  isFrame(id) { const n = this.m.nodes.get(id); return n.pivot && n.children.length > 0; }
  changed() { this.version++; this.xfs.clear(); }
  // 排布或框大小变了：缓存的字号也作废。
  relaid() { this.fonts.clear(); this.changed(); }

  // 枢纽 F 在父空间 P 里：F 的坐标 → P 的坐标 = o + s·p。
  xf(P, F) {
    const key = `${P}>${F}`;
    let x = this.xfs.get(key);
    if (!x) {
      const r = layoutOf(this.m, P).items.get(F);
      const b = layoutOf(this.m, F).bounds;
      const pad = LOOK.framePad * r.w;
      const s = Math.min((r.w - 2 * pad) / b.w, (r.h - 2 * pad) / b.h);
      x = { s, ox: r.x + r.w / 2 - s * (b.x + b.w / 2), oy: r.y + r.h / 2 - s * (b.y + b.h / 2), frame: r };
      this.xfs.set(key, x);
    }
    return x;
  }

  // ── 进入、返回：只换算相机，画面不动 ──
  enter(F) {
    const X = this.xf(this.root, F);
    this.fade = settings.anim > 0 && this.viewT === 0 ? { items: this.leaving(F, X), t: 0 } : null;
    const c = this.cam;
    [c.x, c.y, c.zoom] = [(c.x - X.ox) / X.s, (c.y - X.oy) / X.s, c.zoom * X.s];
    this.stack.push(F);
    this.open.clear();
    this.changed();
  }

  // 进入 F 时要渐隐的：当前画面里 F 之外的元素（F 自己的下属原地接上，不用渐隐），换算到 F 的坐标。
  leaving(F, X) {
    return this.items().list
      .filter((it) => it.id !== F && it.parent !== F)
      .map((it) => ({ ...it, key: `fade:${it.key}`, fade: true, rect: { x: (it.rect.x - X.ox) / X.s, y: (it.rect.y - X.oy) / X.s, w: it.rect.w / X.s, h: it.rect.h / X.s } }));
  }

  pop() {
    if (this.stack.length < 2) return false;
    const F = this.stack.pop();
    this.fade = null;
    const X = this.xf(this.root, F);
    const c = this.cam;
    [c.x, c.y, c.zoom] = [X.ox + c.x * X.s, X.oy + c.y * X.s, c.zoom / X.s];
    this.open.clear();
    this.open.set(F, { t: 1, target: 1 });
    this.changed();
    return true;
  }

  // ── 展开规则：按下属卡标题在屏幕上的字号，带回差 ──
  // F 的下属里最小的标题字号（F 自己的单位）：普通卡是标题字号，收起的枢纽卡的字随卡放大。
  fontIn(F) {
    let f = this.fonts.get(F);
    if (f === undefined) {
      const n = this.m.nodes.get(F);
      this.fonts.set(F, (f = Math.min(...n.children.map((c) => (this.isFrame(c) ? LOOK.titleSize * 1.2 * (footprint(this.m, c)[0] * LOOK.pivotShare) / LOOK.pivotCard[0] : LOOK.titleSize)))));
    }
    return f;
  }
  readable(F, scale) { return this.fontIn(F) * scale * this.cam.zoom; }

  // 每帧调一次：定各框的展开目标；框里的下属也想展开时进入外框。返回是否进入了。
  update(dt, onScreen, allowEnter = true) {
    const T = settings.readable;
    const H = settings.hysteresis;
    const kids = this.m.nodes.get(this.root).children.filter((id) => this.isFrame(id));
    for (const F of kids) {
      const o = this.open.get(F) ?? { t: 0, target: 0 };
      const r = this.readable(F, this.xf(this.root, F).s);
      const target = (o.target ? r >= T - H : r >= T) ? 1 : 0;
      if (target !== o.target) this.changed();
      o.target = target;
      this.open.set(F, o);
    }
    // 动画进度
    const step = settings.anim > 0 ? dt / settings.anim : 1;
    let busy = false;
    for (const o of this.open.values()) {
      if (o.t !== o.target) {
        o.t = o.target ? Math.min(1, o.t + step) : Math.max(0, o.t - step);
        busy = true;
      }
    }
    if (this.fade) {
      this.fade.t += step;
      if (this.fade.t >= 1) this.fade = null;
      busy = true;
    }
    const vt = settings.view === 'tree' ? 1 : 0;
    if (this.viewT !== vt) {
      this.viewT = vt > this.viewT ? Math.min(1, this.viewT + step) : Math.max(0, this.viewT - step);
      busy = true;
    }
    if (this.viewT > 0 || !allowEnter) return { busy };
    // 进入：展开的框里有下属也够大了，挑离屏幕中心最近的那个的外框进去。
    let best = null;
    for (const F of kids) {
      if (this.open.get(F).target !== 1) continue;
      const X = this.xf(this.root, F);
      for (const G of this.m.nodes.get(F).children) {
        if (!this.isFrame(G)) continue;
        const g = this.xf(F, G);
        if (this.readable(G, X.s * g.s) < T) continue;
        const r = g.frame;
        const cx = X.ox + X.s * (r.x + r.w / 2);
        const cy = X.oy + X.s * (r.y + r.h / 2);
        if (!onScreen({ x: X.ox + X.s * r.x, y: X.oy + X.s * r.y, w: X.s * r.w, h: X.s * r.h })) continue;
        const d = Math.hypot(cx - this.cam.x, cy - this.cam.y);
        if (!best || d < best.d) best = { F, d };
      }
    }
    if (best) this.enter(best.F);
    return { busy: busy || !!best };
  }

  // 一直缩小：当前空间自己的下属字小于阈值减回差，就退回上一层（这个框在那边收起）。
  maybePop() {
    if (this.root !== ROOT && this.readable(this.root, 1) < settings.readable - settings.hysteresis) return this.pop();
    return false;
  }

  // ── 元素清单 ──
  // 每个元素 { key, kind: card | pivot | frame, id, rect（当前空间坐标）, alpha, level: 1|2 }。
  // pivot = 收起的枢纽卡；frame = 展开的框（key 前缀 frame:）。树状图、框视图各算一份，按 key 插值。
  items() {
    const v = ease(this.viewT);
    const needT = this.viewT > 0;
    const F = this.frameItems(needT);
    if (!needT) return { list: [...this.fading(), ...F.map.values()], links: [], v };
    const T = this.treeItems(F);
    const list = [];
    for (const key of new Set([...F.map.keys(), ...T.map.keys()])) {
      const a = F.map.get(key);
      const b = T.map.get(key);
      const ra = a?.rect ?? F.ghost.get(key) ?? b.rect;
      const rb = b?.rect ?? T.ghost.get(key) ?? ra;
      const it = { ...(a ?? b), rect: lerpRect(ra, rb, v), alpha: lerp(a?.alpha ?? 0, b?.alpha ?? 0, v) };
      if (it.alpha > 0.01) list.push(it);
    }
    return { list, links: T.links, v };
  }

  // 刚进入一个框时，外面的兄弟用同样的中等速度淡出。
  fading() {
    if (!this.fade) return [];
    const a = 1 - ease(this.fade.t);
    return this.fade.items.map((it) => ({ ...it, alpha: it.alpha * a }));
  }

  frameItems(needGhost) {
    const m = this.m;
    const R = this.root;
    const L = layoutOf(m, R);
    const map = new Map();
    const ghost = new Map();
    for (const id of m.nodes.get(R).children) {
      const r = L.items.get(id);
      if (!this.isFrame(id)) {
        map.set(id, { key: id, kind: 'card', id, rect: r, alpha: 1, level: 1 });
        continue;
      }
      const t = this.open.get(id)?.t ?? 0;
      const e = ease(t);
      const card = pivotCard(r);
      // 展开时卡缩向左上角，变成框的标签（标签按屏幕像素，这里换算回当前空间的单位）。
      const z = this.cam.zoom;
      const tab = { x: r.x + 14 / z, y: r.y - 18 / z, w: 130 / z, h: 28 / z };
      if (e < 1) map.set(id, { key: id, kind: 'pivot', id, rect: lerpRect(card, tab, e), alpha: 1 - e, level: 1, t });
      if (e > 0) map.set(`frame:${id}`, { key: `frame:${id}`, kind: 'frame', id, rect: lerpRect(card, r, e), alpha: Math.min(1, e * 1.5), level: 1, t });
      if (e <= 0 && !needGhost) continue;
      // 下属：从卡后面那叠纸散开，按离中心的远近错开一点（手工感）。
      const X = this.xf(R, id);
      const LL = layoutOf(m, id);
      const kids = m.nodes.get(id).children;
      const N = kids.length;
      const cb = LL.bounds;
      const order = [...kids].sort((a, b) => dist(LL.items.get(a), cb) - dist(LL.items.get(b), cb));
      order.forEach((c, rank) => {
        const lr = LL.items.get(c);
        const fin = { x: X.ox + X.s * lr.x, y: X.oy + X.s * lr.y, w: X.s * lr.w, h: X.s * lr.h };
        const sheet = stackSheet(card, rank);
        const start = centred(sheet, [fin.w, fin.h].map((d, i) => Math.min(d, card[i ? 'h' : 'w'])));
        const p = clamp((t - (rank / N) * 0.4) / 0.6);
        if (needGhost) ghost.set(c, start);
        if (p <= 0) return;
        const kind = this.isFrame(c) ? 'pivot' : 'card';
        // 框里的枢纽卡按它自己框的大小摆，收起的卡在中间。
        const rect = lerpRect(start, kind === 'pivot' ? pivotCard(fin) : fin, ease(p));
        map.set(c, { key: c, kind, id: c, rect, alpha: clamp(p * 2.5) * Math.min(1, e * 1.5), level: 2, parent: id });
      });
    }
    return { map, ghost, bounds: L.bounds };
  }

  treeItems(F) {
    const frameY = new Map([...F.map.values()].map((it) => [it.id, it.rect.y + it.rect.h / 2]));
    const b = F.bounds;
    const { rects, links } = treeLayout(this.m, this.root, frameY, [b.x + b.w / 2, b.y + b.h / 2]);
    const map = new Map();
    const ghost = new Map();
    for (const [id, r] of rects) {
      const kind = this.m.nodes.get(id).pivot && this.m.nodes.get(id).children.length ? 'pivot' : 'card';
      map.set(id, { key: id, kind, id, rect: r, alpha: 1, level: id === this.root ? 0 : r.k < 1 ? 2 : 1 });
      ghost.set(`frame:${id}`, r);
    }
    // 根卡只在树里有：框视图那边从内容左边淡入。
    F.ghost.set(this.root, rects.get(this.root));
    return { map, ghost, links };
  }

  // 树状图的外框和根卡（看全部时用）。
  treeBounds() {
    const F = this.frameItems(false);
    const T = this.treeItems(F);
    return { bounds: boundsOf([...T.map.values()].map((it) => it.rect)), root: T.map.get(this.root).rect };
  }

  contentBounds() {
    return boundsOf(layoutOf(this.m, this.root).items.values());
  }
}

// 收起的枢纽卡：在它的框位置中间，大小随框（框大说明下属多，卡也大一些、名字也大一些）。
export function pivotCard(r) {
  const [w0, h0] = LOOK.pivotCard;
  const w = r.w * LOOK.pivotShare;
  return centred(r, [w, (w * h0) / w0]);
}

const dist = (r, b) => Math.hypot(r.x + r.w / 2 - (b.x + b.w / 2), r.y + r.h / 2 - (b.y + b.h / 2));

// 收起的卡后面叠着的第 i 张纸（B 样子画的也是这几张）：往右上错开一点。
export function stackSheet(card, i) {
  const k = (i % LOOK.stack) + 1;
  const d = card.w * 0.025 * k;
  return { x: card.x + d, y: card.y - d, w: card.w, h: card.h };
}
