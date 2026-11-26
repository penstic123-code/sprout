// 画：把 view.js 的元素清单和 edges.js 的连线画到画布上，顺手记下可点的区域（hits）。
// 纸叠纸：每个大分支一种低饱和色（主题色板），越往里纸越实、略浮一层淡投影；
// 手绘感只来自铅笔描边，形状都是标准圆角矩形。名字：框的名字在左上角标签上，字号按屏幕像素固定。

import { css, parseColor } from '../color.js';
import { polyline, roundRect } from '../geom.js';
import { wrap } from '../text.js';
import { elbow, sideElbow, treeElbow, roundedPath, midpoint, pickBundles, pickLines } from './edges.js';
import { Batch, pencil, seedOf } from './ink.js';
import { stackSheet } from './view.js';
import { LOOK, settings } from './settings.js';

const clamp = (v) => Math.max(0, Math.min(1, v));

// $token 按主题的 [tokens] 解开（风格可以盖掉）。
const token = (theme, name) => {
  let v = theme.tree.tokens?.[name];
  while (typeof v === 'string' && v.startsWith('$')) v = theme.tree.tokens[v.slice(1)];
  return v;
};

export class Drawer {
  constructor(ctx, theme, cam, m, space) {
    // 线条：crisp = 一条干净的深色墨线（负责人 2026-11-24 定的方向）；pencil = 主题里的铅笔笔触。
    const pc = settings.stroke === 'crisp' ? { ...theme.pencil, passes: 1, jitter: 0, width_var: 0, overshoot: 0, grain: 0 } : theme.pencil;
    Object.assign(this, { ctx, theme, cam, m, space, pc, hits: [] });
    const t = theme.t;
    this.ink = parseColor(t.node.card.title.color);
    this.ink2 = parseColor(t.node.card.body.color);
    this.paper = parseColor(token(theme, 'card') ?? '#FBF8F2');
    this.ground = parseColor(t.global.background);
    this.font = t.node.card.body.font; // 卡上正文标题：干净的正文字
    this.body = t.node.card.body.font;
    this.hand = token(theme, 'font_hand') ?? this.body; // 框名、枢纽名：手写感的标题字
    this.line = [...this.ink.slice(0, 3), this.ink[3] * 0.85]; // 所有形状同一种墨线
  }

  pal(id) {
    const names = this.theme.palettes;
    const p = this.theme.t.palette[names[this.m.nodes.get(id).branch % names.length]];
    return { bg: parseColor(p.bg), line: parseColor(p.line), mid: parseColor(p.mid) };
  }

  screen(r) {
    const [x, y] = this.cam.toScreen(r.x, r.y);
    return { x, y, w: r.w * this.cam.zoom, h: r.h * this.cam.zoom };
  }

  visible(s, pad = 40) {
    return s.x + s.w > -pad && s.y + s.h > -pad && s.x < this.cam.w + pad && s.y < this.cam.h + pad;
  }

  // 纸深度：越往里越实（frameAlpha 的两端之间按层数插）。
  solidity(id) {
    const [a, b] = LOOK.frameAlpha;
    return a + (b - a) * clamp((this.m.nodes.get(id).depth - 1) / 2);
  }

  // ── 背景：进到某个框里时，整个画布就是那张纸 ──
  inside() {
    const R = this.space.root;
    if (!R || !settings.tint) return;
    const { bg } = this.pal(R);
    this.ctx.fillStyle = css(bg, this.solidity(R) * 0.3); // 很淡：只提示"在这张纸里"，不让画面发暗
    this.ctx.fillRect(0, 0, this.cam.w, this.cam.h);
  }

  all({ list, links, v }, routes, hover, extra) {
    this.hits = [];
    const byKey = new Map(list.map((it) => [it.key, it]));
    const scr = new Map(list.map((it) => [it.key, this.screen(it.rect)]));
    this.inside();
    // 树状图里同层上下排着，关系线从右边绕出去（括号形），不压在骨架上。
    const route = v > 0.5 ? sideElbow : elbow;
    // 合并的线压在框下面：框外的线不从框面上穿过去。
    // 树状图里只画最右一列之间的合并线（括号在树外侧）；上一层之间的会横穿下一列，不画。
    const inner = (g) => byKey.get(g.a)?.level === 2 && byKey.get(g.b)?.level === 2;
    const shown = pickBundles(routes.bundles, settings.bundleBudget, hover);
    const bundles = v > 0.5 ? shown.filter(inner) : shown;
    this.bundles(bundles.filter((g) => !inner(g)), scr, byKey, v > 0.5 ? route : null);
    for (const it of list) if (it.kind === 'frame' && this.visible(scr.get(it.key))) this.frame(it, scr.get(it.key));
    // 框里两张收起的卡之间的合并线画在纸面上。
    this.bundles(bundles.filter(inner), scr, byKey, v > 0.5 ? route : null);
    if (links.length) this.treeLinks(links, scr, byKey, v);
    this.lines(pickLines(routes.lines, settings.cardLines, hover), scr, byKey, route);
    // 先画外层下属，再画框里的下属（压在上面）。
    for (const lvl of [0, 1, 2]) {
      for (const it of list) {
        if (it.level !== lvl || it.kind === 'frame') continue;
        const s = scr.get(it.key);
        if (!this.visible(s)) continue;
        if (it.kind === 'pivot') this.pivot(it, s);
        else this.card(it, s);
      }
    }
    for (const it of list) if (it.kind === 'frame' && this.visible(scr.get(it.key), 200)) this.tab(it, scr.get(it.key));
    this.proposals(byKey, scr, extra.proposals);
    if (hover && scr.has(hover)) this.ports(scr.get(hover));
    if (extra.drag) this.rubber(extra.drag, scr);
    return scr;
  }

  // ── 展开的框：一张浅色的纸 ──
  frame(it, s) {
    const ctx = this.ctx;
    const { bg, line } = this.pal(it.id);
    const r = Math.min(LOOK.radius * 1.6, s.w / 6);
    const c = roundRect(s.x, s.y, s.x + s.w, s.y + s.h, r);
    ctx.save();
    ctx.globalAlpha = it.alpha;
    this.shadow();
    // 纸是不透明的：框外的线从框下面过，不透上来。
    ctx.fillStyle = css(mix(this.ground, bg, this.solidity(it.id)));
    ctx.fill(c.toPath());
    ctx.restore();
    pencil(ctx, this.pc, c, this.line, 1.4, seedOf(it.id), { alpha: it.alpha, clean: s.w < LOOK.pencilMin });
    this.hits.push({ kind: 'item', key: it.key, it, s });
  }

  // 框左上角的标签：收起时的那张卡缩成它。字号按屏幕像素固定。
  tab(it, s) {
    const ctx = this.ctx;
    const size = LOOK.tab[0];
    const [px, py] = LOOK.tabPad;
    const n = this.m.nodes.get(it.id);
    ctx.font = `400 ${size}px ${this.hand}`;
    const tw = ctx.measureText(n.title).width;
    ctx.font = `400 ${size * 0.75}px ${this.body}`;
    const cw = ctx.measureText(String(n.count)).width;
    const w = tw + cw + px * 2 + 8;
    const h = size + py * 2;
    const x = s.x + Math.min(14, s.w * 0.04);
    const y = s.y - h * 0.62;
    const { bg, line } = this.pal(it.id);
    const c = roundRect(x, y, x + w, y + h, h * 0.3);
    ctx.save();
    ctx.globalAlpha = it.alpha;
    ctx.fillStyle = css(bg);
    ctx.fill(c.toPath());
    ctx.restore();
    pencil(ctx, this.pc, c, this.line, 1.3, seedOf(it.id) + 5, { alpha: it.alpha });
    ctx.save();
    ctx.globalAlpha = it.alpha;
    ctx.textBaseline = 'middle';
    ctx.fillStyle = css(this.ink);
    ctx.font = `400 ${size}px ${this.hand}`;
    ctx.fillText(n.title, x + px, y + h / 2 + 1);
    ctx.fillStyle = css(this.ink2);
    ctx.font = `400 ${size * 0.75}px ${this.body}`;
    ctx.fillText(String(n.count), x + px + tw + 8, y + h / 2 + 1);
    ctx.restore();
    this.hits.push({ kind: 'tab', key: it.key, it, s: { x, y, w, h } });
  }

  // ── 普通卡 ──
  card(it, s) {
    const ctx = this.ctx;
    const n = this.m.nodes.get(it.id);
    const { line, bg } = this.pal(it.id);
    const k = s.w / (n.hub ? LOOK.pivotCard[0] : LOOK.card[0]);
    const c = roundRect(s.x, s.y, s.x + s.w, s.y + s.h, LOOK.radius * k);
    ctx.save();
    ctx.globalAlpha = it.alpha;
    if (s.w > 24) this.shadow();
    ctx.fillStyle = css(n.hub ? bg : this.paper);
    ctx.fill(c.toPath());
    ctx.restore();
    pencil(ctx, this.pc, c, this.line, n.hub ? 1.8 : 1.2, seedOf(it.id), { alpha: it.alpha, clean: s.w < LOOK.pencilMin });
    this.title(n.title, s, k, it.alpha, n.hub ? 1.1 : 1);
    this.hits.push({ kind: 'item', key: it.key, it, s });
  }

  // ── 收起的枢纽卡：A 名字和数量；B 再加后面叠着的几张纸 ──
  pivot(it, s) {
    const ctx = this.ctx;
    const n = this.m.nodes.get(it.id);
    const { line, bg } = this.pal(it.id);
    const k = s.w / LOOK.pivotCard[0];
    const r = LOOK.radius * k;
    const clean = s.w < LOOK.pencilMin;
    // B：叠着的纸。展开时这几张纸散成下属，所以跟着展开进度淡掉。
    if (settings.look === 'B' && settings.view === 'frame') {
      const a = it.alpha * (1 - (it.t ?? 0));
      for (let i = LOOK.stack - 1; i >= 0; i--) {
        const p = stackSheet({ x: s.x, y: s.y, w: s.w, h: s.h }, i);
        const c = roundRect(p.x, p.y, p.x + p.w, p.y + p.h, r);
        ctx.save();
        ctx.globalAlpha = a;
        ctx.fillStyle = css(this.paper);
        ctx.fill(c.toPath());
        ctx.restore();
        pencil(ctx, this.pc, c, this.line, 1, seedOf(it.id) + i + 1, { alpha: a * 0.7, clean });
      }
    }
    const c = roundRect(s.x, s.y, s.x + s.w, s.y + s.h, r);
    ctx.save();
    ctx.globalAlpha = it.alpha;
    this.shadow();
    ctx.fillStyle = css(bg);
    ctx.fill(c.toPath());
    ctx.restore();
    pencil(ctx, this.pc, c, this.line, 1.4, seedOf(it.id), { alpha: it.alpha, clean });
    const h = this.title(n.title, s, k, it.alpha, 1.35, -0.12, this.hand);
    const px = LOOK.titleSize * 0.8 * k;
    if (px >= 5) {
      ctx.save();
      ctx.globalAlpha = it.alpha;
      ctx.fillStyle = css(this.ink2);
      ctx.font = `400 ${px}px ${this.body}`;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'top';
      ctx.fillText(String(n.count), s.x + s.w / 2, s.y + s.h / 2 + h / 2 - s.h * 0.06);
      ctx.restore();
    }
    this.hits.push({ kind: 'item', key: it.key, it, s });
  }

  // 卡上的标题：在卡自己的单位里折行（和缩放无关、可缓存），再按屏幕字号画。返回高度（像素）。
  // k：卡的一个单位是多少屏幕像素。
  title(str, s, k, alpha, scale = 1, dy = 0, font = this.font) {
    const size = LOOK.titleSize * scale;
    const px = size * k;
    const pad = 12 * scale;
    const weight = font === this.hand ? 400 : 500;
    const lines = wrap(str, { font, weight, size }, s.w / k - pad * 2, 2);
    const lh = px * 1.3;
    if (px < 3) return lines.length * lh;
    const ctx = this.ctx;
    ctx.save();
    ctx.globalAlpha = alpha * clamp((px - 3) / 3);
    ctx.fillStyle = css(this.ink);
    ctx.font = `${weight} ${px}px ${font}`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    const y0 = s.y + s.h / 2 + dy * s.h - ((lines.length - 1) * lh) / 2;
    lines.forEach((l, i) => ctx.fillText(l, s.x + s.w / 2, y0 + i * lh));
    ctx.restore();
    return lines.length * lh;
  }

  shadow() {
    const [blur, dy, color] = LOOK.shadow;
    Object.assign(this.ctx, { shadowBlur: blur, shadowOffsetY: dy, shadowColor: color });
  }

  // ── 连线 ──
  bundles(bundles, scr, byKey, route) {
    const ctx = this.ctx;
    const theme = this.theme;
    const B = theme.t.edge.bundle;
    const bcolor = parseColor(B.color);
    // 条数多的更显眼：透明度也按对数随条数走（最多的那条最实）。
    const most = Math.log2(2 + Math.max(1, ...bundles.map((g) => g.count)));
    for (const g of bundles) {
      const [A, Bk] = [scr.get(g.a), scr.get(g.b)];
      if (!A || !Bk || (!this.visible(A, 400) && !this.visible(Bk, 400))) continue;
      const a = Math.min(byKey.get(g.a).alpha, byKey.get(g.b).alpha);
      // 合并的线走直线、两端落在框边上，粗细按条数的对数长（每翻一倍加 grow）。
      const pts = route ? route(A, Bk) : straight(A, Bk);
      const w = B.width * 0.5 + B.grow * 0.6 * Math.log2(g.count);
      pencil(ctx, this.pc, route ? roundedPath(pts, LOOK.elbowR) : polyline(pts), bcolor, w, seedOf(g.a + g.b), { alpha: a * (0.25 + (0.75 * Math.log2(1 + g.count)) / most), clean: true });
      this.hits.push({ kind: 'bundle', pts, g });
    }
  }

  lines(lines, scr, byKey, route) {
    const ctx = this.ctx;
    const theme = this.theme;
    const sus = theme.t.edge.status.suggested;
    const batch = new Batch();
    for (const l of lines) {
      const [A, Bk] = [scr.get(l.a), scr.get(l.b)];
      if (!A || !Bk || (!this.visible(A, 300) && !this.visible(Bk, 300))) continue;
      // 卡在屏幕上太小时线淡出，免得一团乱线。
      const small = Math.min(A.w, Bk.w);
      const fade = clamp((small - 30) / 50);
      const a = Math.min(byKey.get(l.a).alpha, byKey.get(l.b).alpha) * fade;
      if (a <= 0.01) continue;
      const st = theme.edge(l.e.kind ?? 'semantic');
      const suggested = l.e.status === 'suggested';
      const pts = route(A, Bk);
      const color = suggested ? [...st.color.slice(0, 3), st.color[3] * sus.alpha] : st.color;
      const pattern = suggested ? sus.dash : st.dash ?? [];
      // 卡小的时候线也细看不清抖动，走干净线、攒批画。
      const path = roundedPath(pts, LOOK.elbowR);
      if (small < 90) batch.add(path, color, st.width, pattern, a);
      else pencil(ctx, this.pc, path, color, st.width, l.e.i, { pattern, alpha: a });
      if (st.arrow) batch.add(arrowHead(pts, st.arrow * 0.8), color, 1.3, [], a);
      if (l.e.note) this.note(l.e.note, pts, Math.min(byKey.get(l.a).rect.w / LOOK.card[0], 1.5) * this.cam.zoom, a);
      this.hits.push({ kind: 'line', pts, e: l.e });
    }
    batch.flush(ctx);
  }

  // 批注：线中间一行手写小字，字小到看不清就不画。
  note(text, pts, scale, alpha) {
    const px = 15 * scale;
    if (px < LOOK.noteMin) return;
    const [x, y] = midpoint(pts);
    const ctx = this.ctx;
    ctx.save();
    ctx.globalAlpha = alpha;
    ctx.font = `400 ${px}px ${this.hand}`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'bottom';
    ctx.lineWidth = 4;
    ctx.strokeStyle = css(parseColor(this.theme.global.background), 0.85);
    ctx.strokeText(text, x, y - 3);
    ctx.fillStyle = css(this.ink2);
    ctx.fillText(text, x, y - 3);
    ctx.restore();
  }

  // 树状图的父子线：骨架，用包含关系的线样。
  treeLinks(links, scr, byKey, v) {
    const st = this.theme.edge('contains');
    const batch = new Batch();
    for (const [p, c] of links) {
      const [A, B] = [scr.get(p), scr.get(c)];
      if (!A || !B || (!this.visible(A, 300) && !this.visible(B, 300))) continue;
      const a = v * Math.min(byKey.get(p)?.alpha ?? 0, byKey.get(c)?.alpha ?? 0);
      const path = roundedPath(treeElbow(A, B), LOOK.elbowR);
      if (B.w < 90) batch.add(path, st.color, st.width, [], a);
      else pencil(this.ctx, this.pc, path, st.color, st.width, seedOf(p + c), { alpha: a });
    }
    batch.flush(this.ctx);
  }

  // ── 提议的新框：淡虚线框圈住那几张卡，右上角确认、拒绝 ──
  proposals(byKey, scr, props) {
    const ctx = this.ctx;
    for (const p of props) {
      const rs = p.cards.map((c) => byKey.get(c)?.alpha > 0.6 && scr.get(c)).filter(Boolean);
      if (rs.length < 2) continue;
      let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
      for (const r of rs) [x0, y0, x1, y1] = [Math.min(x0, r.x), Math.min(y0, r.y), Math.max(x1, r.x + r.w), Math.max(y1, r.y + r.h)];
      const pad = Math.max(8, rs[0].h * 0.25);
      [x0, y0, x1, y1] = [x0 - pad, y0 - pad, x1 + pad, y1 + pad];
      if (x1 - x0 < 60 || !this.visible({ x: x0, y: y0, w: x1 - x0, h: y1 - y0 })) continue;
      const c = roundRect(x0, y0, x1, y1, 14);
      ctx.save();
      ctx.fillStyle = css(this.ink2, 0.04);
      ctx.fill(c.toPath());
      ctx.restore();
      pencil(ctx, this.pc, c, this.line, 1.2, seedOf(p.id), { pattern: [7, 6], alpha: 0.6 });
      ctx.save();
      ctx.font = `400 ${LOOK.tab[1]}px ${this.hand}`;
      ctx.fillStyle = css(this.ink2, 0.8);
      ctx.textBaseline = 'bottom';
      ctx.fillText(p.name, x0 + 10, y0 - 4);
      ctx.restore();
      // 两个小圆钮：勾、叉。
      const R = 12;
      [['accept', x1 - R * 3 - 4], ['reject', x1 - R]].forEach(([kind, cx]) => {
        const cy = y0;
        ctx.save();
        ctx.fillStyle = css(this.paper);
        ctx.strokeStyle = css(this.ink2, 0.7);
        ctx.lineWidth = 1.2;
        ctx.beginPath();
        ctx.arc(cx, cy, R, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();
        ctx.strokeStyle = css(kind === 'accept' ? parseColor('#6E8F64') : this.ink2);
        ctx.lineWidth = 1.6;
        ctx.lineCap = 'round';
        ctx.beginPath();
        if (kind === 'accept') {
          ctx.moveTo(cx - 5, cy);
          ctx.lineTo(cx - 1.5, cy + 4);
          ctx.lineTo(cx + 5, cy - 4);
        } else {
          ctx.moveTo(cx - 4, cy - 4);
          ctx.lineTo(cx + 4, cy + 4);
          ctx.moveTo(cx + 4, cy - 4);
          ctx.lineTo(cx - 4, cy + 4);
        }
        ctx.stroke();
        ctx.restore();
        this.hits.push({ kind, p, s: { x: cx - R, y: cy - R, w: R * 2, h: R * 2 } });
      });
    }
  }

  // ── 随意连线：悬停时四个连接点；拖动时一条橡皮线 ──
  ports(s) {
    const ctx = this.ctx;
    ctx.save();
    for (const [x, y] of portsOf(s)) {
      ctx.fillStyle = css(this.paper);
      ctx.strokeStyle = css(this.ink2);
      ctx.lineWidth = 1.3;
      ctx.beginPath();
      ctx.arc(x, y, LOOK.portR, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
    }
    ctx.restore();
  }

  rubber(drag, scr) {
    const A = scr.get(drag.from);
    if (!A) return;
    const T = drag.to && scr.get(drag.to);
    const pts = T ? elbow(A, T) : [drag.port, [drag.x, drag.y]];
    pencil(this.ctx, this.pc, roundedPath(pts, LOOK.elbowR), this.ink2, 1.4, 1, { pattern: T ? [] : [4, 4] });
  }
}

export const portsOf = (s) => [[s.x + s.w / 2, s.y], [s.x + s.w, s.y + s.h / 2], [s.x + s.w / 2, s.y + s.h], [s.x, s.y + s.h / 2]];

// 箭头：终点处一个开口的尖（屏幕像素）。
function arrowHead(pts, size) {
  const [p, q] = [pts.at(-2), pts.at(-1)];
  const l = Math.hypot(q[0] - p[0], q[1] - p[1]) || 1;
  const [dx, dy] = [(q[0] - p[0]) / l, (q[1] - p[1]) / l];
  return polyline([
    [q[0] - dx * size - dy * size * 0.55, q[1] - dy * size + dx * size * 0.55],
    q,
    [q[0] - dx * size + dy * size * 0.55, q[1] - dy * size - dx * size * 0.55],
  ]);
}

// 两个矩形中心连线和各自边框的交点。
function straight(A, B) {
  const ca = [A.x + A.w / 2, A.y + A.h / 2];
  const cb = [B.x + B.w / 2, B.y + B.h / 2];
  const cut = (c, r, d) => {
    const t = Math.min(Math.abs(r.w / 2 / (d[0] || 1e-9)), Math.abs(r.h / 2 / (d[1] || 1e-9)));
    return [c[0] + d[0] * t, c[1] + d[1] * t];
  };
  const d = [cb[0] - ca[0], cb[1] - ca[1]];
  return [cut(ca, A, d), cut(cb, B, [-d[0], -d[1]])];
}

const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
