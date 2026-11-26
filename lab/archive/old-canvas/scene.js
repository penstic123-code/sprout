// 快照 + 视口 + 主题 → 一帧画面（architecture.md 第 4 节）。只读数据，不改快照。
// 远处的节点被视口裁掉；每个节点的绘制指令按（样式、缩放）缓存，平移时只回放。

import { css } from './color.js';
import { polyline } from './geom.js';
import { level } from './lod.js';
import { MapLabels, isDeep, paintLabels, step, treeOf } from './map.js';
import { Motion } from './motion.js';
import { nodeSize, paintNode } from './node.js';
import { Painter, replay } from './painter.js';
import { drawPaper } from './paper.js';
import { hash, isClean } from './pencil.js';

export class Scene {
  motion = new Motion();
  recs = new Map();
  visible = [];
  lod = 'dot';
  upper = 0; // 地图上哪一层是"上层"（map.js）
  map = new MapLabels();
  epoch = 0; // 字体加载完等外部变化时加一，丢掉所有缓存

  // ui = { hover, selected, settling }。settling：缩放手势进行中，旧记录按比例放缩着先用。
  draw(ctx, theme, cam, board, ui, now) {
    this.motion.begin();
    const lod = board.lod ?? (this.lod = level(cam.zoom, theme.lod, this.lod));
    drawPaper(ctx, theme, cam);
    const upper = step(cam.zoom, theme.map.enter, theme.map.hysteresis, this.upper);
    const upperChanged = upper !== this.upper;
    this.upper = upper;

    const items = this.place(theme, cam, board, ui, lod, now, upper, upperChanged);
    // 地名：背景字压在连线和节点下面，其余压在节点上面。样式墙没有层级，不画。
    const labels = board.lod ? { back: [], front: [] } : this.map.frame(theme, cam, board, items, upper, now, ctx);
    paintLabels(ctx, labels.back);
    this.edges(ctx, theme, cam, board, new Map(items.map((it) => [it.n.id, it])), lod);
    if (board.labels.length) this.labels(ctx, theme, cam, board.labels);

    // 悬停、选中的画在最上面。
    items.sort((a, b) => a.top - b.top);
    for (const it of items) {
      const { n, s, k, skin } = it;
      let rec = this.recs.get(n.id);
      const same = rec && rec.s === s && rec.v === theme.version && rec.e === this.epoch && rec.skin === skin;
      if (!same || (rec.k !== k && !ui.settling)) {
        const p = new Painter(ctx, theme, k, n.id);
        paintNode(p, s, theme.skin(skin), n, theme.kindName(n.kind));
        rec = { ops: p.ops, s, k, v: theme.version, e: this.epoch, skin };
        this.recs.set(n.id, rec);
      }
      replay(ctx, rec.ops, it.x, it.y, s.opacity, k / rec.k);
    }
    paintLabels(ctx, labels.front);
    this.visible = items;
    return this.motion.active || (!board.lod && this.map.active);
  }

  // 视口内的节点：算目标样式、交给过渡、定位置。视口外的不碰（回到视口时直接到位）。
  place(theme, cam, board, ui, lod, now, upper, upperChanged) {
    const levels = board.lod ? null : treeOf(board).level;
    const pal = theme.palettes;
    const margin = Math.max(330 * cam.zoom, 150);
    const out = [];
    for (const n of board.nodes) {
      const [sx, sy] = cam.toScreen(n.x, n.y);
      if (sx < -margin || sy < -margin || sx > cam.w + margin || sy > cam.h + margin) continue;
      const skin = theme.skinOf(n.kind, n.skin);
      const deep = levels && isDeep(levels.get(n.id), upper, theme.map.levels);
      const states = [n.id === ui.hover && 'hover', n.id === ui.selected && 'selected', deep && 'deep'].filter(Boolean);
      // 假数据没写状态时：按 id 一半草稿一半已确认，草稿的样子（[status.draft]）有对照。
      const target = theme.nodeStyle(lod, n.kind, skin, pal[n.tint % pal.length], states, n.status ?? (n.id % 2 ? 'draft' : 'confirmed'));
      const why = n.lastLod !== lod ? 'lod' : upperChanged ? 'map' : n.lastSkin !== skin ? 'default' : 'hover';
      n.lastLod = lod;
      n.lastSkin = skin;
      const s = this.motion.value(n.id, target, theme.transition(why), now);
      // 尺寸单位 → 像素：fixed = 1 不随白板缩放（点、标签），0 跟着缩放（卡片）。
      const u = cam.zoom + (1 - cam.zoom) * s.fixed;
      const k = u * s.scale;
      const [w, h] = nodeSize(s, k);
      const y = sy - s.lift * u;
      out.push({ n, s, k, skin, x: sx, y, rect: [sx - w / 2, y - h / 2, sx + w / 2, y + h / 2], top: states.length, deep });
    }
    return out;
  }

  // 连线压在节点下面，两头收到节点边上，终点一个箭头。点级别只画干净的细线，一次成批。
  edges(ctx, theme, cam, board, at, lod) {
    const plain = lod === 'dot' || isClean(theme.pencil);
    const batches = new Map();
    for (const e of board.edges) {
      const A = at.get(e.from);
      const B = at.get(e.to);
      if (!A && !B) continue;
      const a = A ? [A.x, A.y] : cam.toScreen(board.nodes[e.from].x, board.nodes[e.from].y);
      const b = B ? [B.x, B.y] : cam.toScreen(board.nodes[e.to].x, board.nodes[e.to].y);
      const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
      if (len < 1) continue;
      const d = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
      const p0 = A ? edgePoint(A, d, 1) : a;
      const p1 = B ? edgePoint(B, d, -1) : b;
      if ((p1[0] - p0[0]) * d[0] + (p1[1] - p0[1]) * d[1] <= 2) continue; // 两个节点叠在一起
      const style = theme.edge(e.rel);
      // 连向淡下去的节点（地图上更深的层级）的线跟着淡。
      const alpha = Math.min(A ? A.s.opacity : 1, B ? B.s.opacity : 1);
      if (plain) {
        const key = `${e.rel}|${alpha}`;
        const list = batches.get(key) ?? (batches.set(key, []), batches.get(key));
        list.push(p0, p1);
        if (lod !== 'dot') list.push(...arrow(p1, d, style.arrow));
        continue;
      }
      const p = new Painter(ctx, theme, cam.zoom, hash((e.from * 7919) ^ e.to));
      // 虚线按屏幕像素写，painter 的长度按世界单位记，所以除以缩放（同 Rust edge.rs）。
      const dash = (style.dash ?? [0, 0]).map((v) => v / cam.zoom);
      p.line(polyline([p0, p1]), style.color, style.width, { dash });
      const [l, tip, , r] = arrow(p1, d, style.arrow);
      p.line(polyline([l, tip, r]), style.color, style.width, { sub: 1 });
      replay(ctx, p.ops, 0, 0, alpha);
    }
    for (const [key, list] of batches) {
      const [rel, alpha] = key.split('|');
      const style = theme.edge(rel);
      ctx.beginPath();
      for (let i = 0; i < list.length; i += 2) {
        ctx.moveTo(...list[i]);
        ctx.lineTo(...list[i + 1]);
      }
      ctx.strokeStyle = css(style.color, Number(alpha));
      ctx.lineWidth = style.width;
      ctx.setLineDash(lod === 'dot' ? [] : style.dash ?? []);
      ctx.stroke();
      ctx.setLineDash([]);
    }
  }

  // 样式墙的行列标题，钉在世界坐标上。
  labels(ctx, theme, cam, labels) {
    ctx.save();
    ctx.fillStyle = css(theme.color(theme.ui.panel.title.color), 0.75);
    ctx.textBaseline = 'middle';
    ctx.font = `500 ${Math.max(9, 19 * cam.zoom)}px ${theme.global.font}`;
    for (const l of labels) {
      const [x, y] = cam.toScreen(l.x, l.y);
      ctx.textAlign = l.align;
      ctx.fillText(l.kind ? theme.kindName(l.kind) : (theme.skin(l.skin).name ?? l.skin), x, y);
    }
    ctx.restore();
  }

  hit(x, y) {
    for (let i = this.visible.length - 1; i >= 0; i--) {
      const r = this.visible[i].rect;
      if (x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3]) return this.visible[i].n;
    }
    return null;
  }
}

// 从节点中心沿方向 d 走到矩形边上，再留 3 像素空隙。
function edgePoint(it, d, sign) {
  const [hw, hh] = [(it.rect[2] - it.rect[0]) / 2, (it.rect[3] - it.rect[1]) / 2];
  const t = Math.min(hw / Math.max(Math.abs(d[0]), 1e-6), hh / Math.max(Math.abs(d[1]), 1e-6)) + 3;
  return [it.x + d[0] * t * sign, it.y + d[1] * t * sign];
}

// 箭头的两条短线，按批画时是两段（左-尖、尖-右）。
function arrow(tip, d, size) {
  const [bx, by] = [tip[0] - d[0] * size, tip[1] - d[1] * size];
  const [nx, ny] = [-d[1] * size * 0.55, d[0] * size * 0.55];
  return [[bx + nx, by + ny], tip, tip, [bx - nx, by - ny]];
}
