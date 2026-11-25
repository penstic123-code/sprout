// 鼠标和键盘：滚轮缩放（一直缩小会退回上一层）、拖空白平移、从连接点拖到别的元素连线、
// 双击枢纽进入、双击线写批注、Esc 返回、Ctrl+Z 撤销上一条连线。
// 只把手势翻译成 app 上的动作，规则在 view.js / model.js。

import { distTo } from './edges.js';
import { portsOf } from './draw.js';
import { LOOK } from './settings.js';

const inside = (s, x, y) => x >= s.x && y >= s.y && x <= s.x + s.w && y <= s.y + s.h;

export function bindInput(canvas, app) {
  const hitAt = (x, y, kinds = ['item', 'tab']) => {
    const hits = app.drawer?.hits ?? [];
    for (let i = hits.length - 1; i >= 0; i--) if (kinds.includes(hits[i].kind) && hits[i].s && !hits[i].it?.fade && inside(hits[i].s, x, y)) return hits[i];
    return null;
  };
  const portAt = (x, y) => {
    const s = app.hover && app.screens?.get(app.hover);
    if (!s) return null;
    return portsOf(s).find(([px, py]) => Math.hypot(px - x, py - y) <= LOOK.portR + 5) ?? null;
  };

  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    app.cam.zoomAt(e.offsetX, e.offsetY, Math.exp(-e.deltaY / 500), { zoom_min: 1e-4, zoom_max: 1e4 });
    if (e.deltaY > 0) app.space.maybePop();
    app.fly = null;
    app.dirty();
  }, { passive: false });

  let pan = null;
  canvas.addEventListener('pointerdown', (e) => {
    const [x, y] = [e.offsetX, e.offsetY];
    canvas.setPointerCapture(e.pointerId);
    const button = hitAt(x, y, ['accept', 'reject']);
    if (button) return app.decide(button.p, button.kind === 'accept');
    const port = portAt(x, y);
    if (port) {
      app.drag = { from: app.hover, port, x, y, to: null };
      return app.dirty();
    }
    pan = { x: e.clientX, y: e.clientY };
  });

  canvas.addEventListener('pointermove', (e) => {
    const [x, y] = [e.offsetX, e.offsetY];
    if (app.drag) {
      const h = hitAt(x, y);
      Object.assign(app.drag, { x, y, to: h && h.key !== app.drag.from ? h.key : null });
      return app.dirty();
    }
    if (pan) {
      app.cam.pan(e.clientX - pan.x, e.clientY - pan.y);
      [pan.x, pan.y] = [e.clientX, e.clientY];
      app.fly = null;
      canvas.classList.add('dragging');
      return app.dirty();
    }
    // 悬停：在元素上，或者在它的连接点上（点在边上，半个露在外面）。
    const key = portAt(x, y) ? app.hover : hitAt(x, y)?.key ?? null;
    if (key !== app.hover) {
      app.hover = key;
      app.dirty();
    }
  });

  canvas.addEventListener('pointerup', () => {
    if (app.drag?.to) app.connect(app.drag.from, app.drag.to);
    app.drag = pan = null;
    canvas.classList.remove('dragging');
    app.dirty();
  });

  canvas.addEventListener('dblclick', (e) => {
    const [x, y] = [e.offsetX, e.offsetY];
    const h = hitAt(x, y);
    if (h && (h.it.kind === 'pivot' || h.it.kind === 'frame')) return app.enterNode(h.it.id);
    if (h) return;
    const line = (app.drawer?.hits ?? []).filter((t) => t.kind === 'line').find((t) => distTo(t.pts, x, y) < 7);
    if (line) annotate(line.e, x, y);
  });

  // 批注：线中间弹一个小输入框，回车存进这条关系的说明里。
  function annotate(edge, x, y) {
    const box = Object.assign(document.createElement('input'), { className: 'note', value: edge.note ?? '', maxLength: 40 });
    Object.assign(box.style, { left: `${x}px`, top: `${y}px` });
    document.body.append(box);
    box.focus();
    const done = (save) => {
      if (save) edge.note = box.value.trim() || undefined;
      box.remove();
      app.dirty();
    };
    box.onkeydown = (k) => {
      if (k.key === 'Enter') done(true);
      if (k.key === 'Escape') done(false);
      k.stopPropagation();
    };
    box.onblur = () => done(true);
  }

  addEventListener('keydown', (e) => {
    if (e.key === 'Escape') app.back();
    if (e.key === 'z' && (e.ctrlKey || e.metaKey)) app.undo();
  });
}
