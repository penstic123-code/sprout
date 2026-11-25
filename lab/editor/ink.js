// 编辑页上的笔迹（design/editor.md「在编辑页上画」）：输入、锚点、重排后跟着走。画法在 inkpaint.js，几何在 inkfit.js。
//
// 锚点：每一笔记下挨着哪一块（块 id）、块里第几个字（段内偏移），和相对那个字的位置。
// 前面加字、段落下移，或者页面变窄、字折到下一行，笔迹都跟着那个字走；
// 块被删掉，笔迹留在最后见到的位置、变淡（[ui.page_ink_orphan]），等用户处理。
// 不切换模式：手写笔（pointerType 'pen'）直接画；鼠标是打字，按住设置里的键（Alt / 空格）才画。
// 空格模式下，正文有光标时空格照常打字，所以空格只在没在打字时算"按住画"。
import { SETTINGS } from './settings.js';
import { blocks } from './doc.js';
import { bounds, finish, inside, push, segDist } from './inkfit.js';
import { paintStroke } from './inkpaint.js';

let nextId = 1;

export class Ink {
  strokes = []; // { id, tool, block, rel: [[x,y,p]], last: [x,y], orphan }
  tool = 'pen';
  selected = new Set();
  held = false;

  constructor({ app, scroll, sheet, canvas, title, body }) {
    Object.assign(this, { app, scroll, sheet, canvas, title, body, ctx: canvas.getContext('2d') });
    title.dataset.id = 'title';
    this.listen();
  }

  // 块现在的框（页面坐标）；title 也算一块。
  origins() {
    const s = this.sheet.getBoundingClientRect();
    const map = new Map();
    for (const el of [this.title, ...blocks(this.body)]) {
      const r = el.getBoundingClientRect();
      map.set(el.dataset.id, { el, x: r.left - s.left, y: r.top - s.top, h: r.height });
    }
    return map;
  }

  // 块里第 n 个字现在的左上角（页面坐标）；找不到（字被删光了）就用块的左上角。
  charAt(o, n) {
    if (n == null) return [o.x, o.y];
    const walk = document.createTreeWalker(o.el, NodeFilter.SHOW_TEXT);
    for (let t = walk.nextNode(); t; t = walk.nextNode()) {
      if (n < t.length) {
        const r = document.createRange();
        r.setStart(t, n);
        r.setEnd(t, n + 1);
        const rect = r.getClientRects()[0];
        if (!rect) break;
        const s = this.sheet.getBoundingClientRect();
        return [rect.left - s.left, rect.top - s.top];
      }
      n -= t.length;
    }
    return [o.x, o.y];
  }

  // 页面上一点落在块里第几个字；不在字上（比如页边）就是 null，只跟着块走。
  charOf(o, x, y) {
    const s = this.sheet.getBoundingClientRect();
    const r = document.caretRangeFromPoint?.(x + s.left, y + s.top);
    if (!r || !o.el.contains(r.startContainer) || r.startContainer.nodeType !== 3) return null;
    let n = 0;
    const walk = document.createTreeWalker(o.el, NodeFilter.SHOW_TEXT);
    for (let t = walk.nextNode(); t && t !== r.startContainer; t = walk.nextNode()) n += t.length;
    return Math.min(n + r.startOffset, o.el.textContent.length - 1);
  }

  // 笔迹现在的点（页面坐标）。顺便记下最后见到的锚点位置，块被删时就停在那里。
  place(st, at) {
    const o = at.get(st.block);
    st.orphan = !o;
    if (o) st.last = this.charAt(o, st.char);
    return st.rel.map(([x, y, p]) => [x + st.last[0], y + st.last[1], p]);
  }

  // 一笔画完：挂到中心所在（或最近）的那一块。
  add(tool, pts) {
    const st = { id: nextId++, tool };
    this.anchor(st, pts, this.origins());
    this.strokes.push(st);
    return st;
  }

  anchor(st, pts, at) {
    const [, y0, , y1] = bounds(pts);
    const cy = (y0 + y1) / 2;
    let best = null;
    let bestD = Infinity;
    for (const [id, o] of at) {
      const d = cy < o.y ? o.y - cy : cy > o.y + o.h ? cy - o.y - o.h : 0;
      if (d < bestD) [best, bestD] = [id, d];
    }
    const o = at.get(best);
    // 扁的一笔（下划线）属于它上面那行字：往上探一点找字，免得落到下一行。
    const [x0, , x1] = bounds(pts);
    const char = this.charOf(o, (x0 + x1) / 2, y1 - y0 < 12 ? y0 - 8 : cy);
    const [ox, oy] = this.charAt(o, char);
    Object.assign(st, { block: best, char, last: [ox, oy], orphan: false, rel: pts.map(([x, y, p]) => [x - ox, y - oy, p]) });
  }

  // 正文变了、页面大小变了：重新量块的位置，重画。
  layout() {
    const dpr = devicePixelRatio || 1;
    const [w, h] = [this.sheet.offsetWidth, this.sheet.offsetHeight];
    if (this.canvas.width !== Math.round(w * dpr) || this.canvas.height !== Math.round(h * dpr)) {
      Object.assign(this.canvas, { width: Math.round(w * dpr), height: Math.round(h * dpr) });
      Object.assign(this.canvas.style, { width: `${w}px`, height: `${h}px` });
    }
    this.dpr = dpr;
    this.draw();
  }

  draw() {
    const { ctx, app } = this;
    const theme = app.theme;
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
    const at = this.origins();
    const faded = theme.ui.page_ink_orphan.opacity;
    const accent = theme.color(theme.ui.state.selected.fill);
    this.at = at;
    for (const st of this.strokes) {
      const pts = this.place(st, at);
      const alpha = (st.orphan ? faded : 1) * (this.erasing?.has(st) ? 0.3 : 1);
      paintStroke(ctx, theme, st.tool, pts, st.id, alpha, this.selected.has(st) && st.tool === 'pen' ? accent : null);
    }
    if (this.live) paintStroke(ctx, theme, this.live.tool, this.live.pts, 0);
  }

  // ── 输入 ──
  pos(e) {
    const s = this.sheet.getBoundingClientRect();
    return [e.clientX - s.left, e.clientY - s.top, e.pointerType === 'pen' ? e.pressure : 1];
  }

  listen() {
    const typing = () => document.activeElement?.isContentEditable;
    const isKey = (e) => (SETTINGS.drawKey === 'Alt' ? e.key === 'Alt' : e.code === 'Space' && !typing());
    const hold = (on) => {
      this.held = on;
      document.body.classList.toggle('drawing', on);
    };
    addEventListener('keydown', (e) => {
      if (isKey(e)) e.preventDefault(), hold(true);
    });
    addEventListener('keyup', (e) => {
      if (isKey(e) || (SETTINGS.drawKey === 'Space' && e.code === 'Space')) e.preventDefault(), hold(false);
    });
    addEventListener('blur', () => hold(false));

    const el = this.scroll;
    el.addEventListener('pointerdown', (e) => {
      if (e.pointerType !== 'pen' && !this.held) return;
      e.preventDefault();
      e.stopPropagation();
      el.setPointerCapture(e.pointerId);
      const tool = e.buttons & 32 ? 'eraser' : this.tool;
      const p = this.pos(e);
      this.drag = { tool, pts: [p], from: p, moving: tool === 'lasso' && this.hitSelection(p) };
      if (tool === 'eraser') this.erasing = new Set();
      this.step(p);
    }, true);
    el.addEventListener('pointermove', (e) => {
      if (!this.drag) return;
      for (const ev of e.getCoalescedEvents?.() ?? [e]) this.step(this.pos(ev));
    });
    el.addEventListener('pointerup', () => this.end());
    el.addEventListener('pointercancel', () => this.end());
  }

  step(p) {
    const d = this.drag;
    const theme = this.app.theme;
    if (d.moving) {
      const [dx, dy] = [p[0] - d.from[0], p[1] - d.from[1]];
      for (const st of this.selected) st.rel = st.rel.map(([x, y, q]) => [x + dx, y + dy, q]);
      d.from = p;
    } else if (d.tool === 'eraser') {
      const r = theme.t.stroke.eraser.width;
      for (const st of this.strokes) {
        const pts = this.place(st, this.at ?? this.origins());
        if (pts.some((q, i) => segDist(p, q, pts[Math.min(i + 1, pts.length - 1)]) < r)) this.erasing.add(st);
      }
    } else {
      push(d.pts, p, theme.t.stroke.sample);
      this.live = { tool: d.tool, pts: d.pts };
    }
    this.draw();
  }

  end() {
    const d = this.drag;
    if (!d) return;
    this.drag = this.live = null;
    const s = this.app.theme.t.stroke;
    const at = this.origins();
    if (d.moving) {
      // 挪完重新挂锚：挪到哪一段旁边就跟哪一段走。
      for (const st of this.selected) this.anchor(st, this.place(st, at), at);
    } else if (d.tool === 'eraser') {
      this.strokes = this.strokes.filter((st) => !this.erasing.has(st));
      this.erasing = null;
    } else if (d.tool === 'lasso') {
      this.selected = new Set(this.strokes.filter((st) => {
        const [x0, y0, x1, y1] = bounds(this.place(st, at));
        return inside(d.pts, [(x0 + x1) / 2, (y0 + y1) / 2]);
      }));
    } else if (d.pts.length > 1) {
      this.add(d.tool, finish(d.pts, s.smooth, s.tolerance));
    }
    this.draw();
  }

  hitSelection(p) {
    return [...this.selected].some((st) => {
      const [x0, y0, x1, y1] = bounds(this.place(st, this.at ?? this.origins()));
      return p[0] >= x0 - 8 && p[0] <= x1 + 8 && p[1] >= y0 - 8 && p[1] <= y1 + 8;
    });
  }
}
