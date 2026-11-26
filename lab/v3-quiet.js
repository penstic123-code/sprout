// 安静风格（&look=quiet）带的东西：真实照片、几种新卡、卡片样式一览（&kinds=1）、小过渡、回放昨晚的整理（&replay=1 或按 R）。
// 规矩和数在 docs/design/ui-redesign.md「风格试样：安静」。只动 transform / opacity。
(() => {
  const q = new URLSearchParams(location.search);
  const on = (q.get('look') || '').split('.').includes('quiet');
  const QK = (window.QK = { on, kinds: on && !!q.get('kinds') });
  if (!on) return;

  QK.LINE_R = 28;                          // 连线拐角半径（j 是 14）：弯得缓，不像流程图
  QK.MS = { grow: 220, gone: 160, line: 320, lod: 200 };
  QK.REPLAY = { fly: 620, gap: 260, from: .3, over: 6, lines: 300 };   // 每张飞多久、隔多久、起始大小、落下前多抬几 px、线淡入
  const EASE = 'cubic-bezier(.2,.8,.2,1)';

  QK.photo = (k) => `<img src="img/${k}.jpg" alt="" draggable="false">`;

  // 新卡：一个种类只管"里面放什么"，样子（便签、深色、淡色底）仍是卡面皮肤（n.ed.skin）
  const check = '<svg viewBox="0 0 24 24"><path d="M6 12.5l4 4 8-9"/></svg>';
  QK.item = (n, wrap) => {
    if (n.k === 'text') return wrap(`<div class="qk"><p>${n.tx}</p></div>`, 0);
    if (n.k === 'big') return wrap(`<div class="qk"><span class="sp"></span><h3>${n.tx}</h3>${n.by ? `<small>${n.by}</small>` : ''}</div>`, 0);
    if (n.k === 'image') return wrap(`<div class="ph2">${QK.photo(n.ph)}</div>`, n.pile ? 1 : 0);
    if (n.k === 'cite') return wrap(`<div class="qk"><blockquote>${n.tx}</blockquote><small>${n.by}</small></div>`, 0);
    if (n.k === 'link') return wrap(`<div class="ph2">${QK.photo(n.ph)}</div><div class="qk"><small><i></i>${n.site}</small><div class="tt">${n.tt}</div></div>`, 0);
    if (n.k === 'todo') return wrap(`<div class="qk"><div class="tt">${n.tt}</div><ul>${n.items.map(([t, d]) => `<li${d ? ' class="done"' : ''}><i>${d ? check : ''}</i>${t}</li>`).join('')}</ul></div>`, 0);
    return '';
  };

  // 卡片样式一览：一块自己的演示白板，不碰主人的那块
  QK.DATA = {
    F: [{ id: 'kt', name: '文字', n: 6, x: 16, y: 56, w: 1608, h: 248, c: '--sky' }],
    N: [
      { k: 'note', f: 'kt', x: 40, y: 80, w: 260, h: 200, tt: '标题 + 正文', bd: '最常用的一种。标题一行，正文按卡的高度截在整行上。' },
      { k: 'text', f: 'kt', x: 324, y: 80, w: 260, h: 200, tx: '没有标题的一段话。随手记下来的东西多半没有标题，也不该逼人起一个。' },
      { k: 'big', f: 'kt', x: 608, y: 80, w: 300, h: 200, tx: '慢一点，想清楚。', by: '11 月 26 日' },
      { k: 'text', f: 'kt', x: 932, y: 80, w: 200, h: 200, tx: '周五前回访谈邮件', c: '--butter', ed: { skin: 'sticky' } },
      { k: 'text', f: 'kt', x: 1156, y: 80, w: 200, h: 200, tx: '牛奶、鸡蛋、挂面', c: '--mint', ed: { skin: 'sticky' } },
      { k: 'text', f: 'kt', x: 1380, y: 80, w: 220, h: 200, tx: '深色卡：压住版面的那一块。一屏里一两张就够。', ed: { skin: 'dark' } },
      { k: 'image', x: 40, y: 360, w: 300, h: 400, ph: 'hill' },
      { k: 'photo', x: 364, y: 360, w: 280, h: 230, ph: 'lake', cap: '图书馆三楼', d: '11.20' },
      { k: 'image', x: 364, y: 630, w: 280, h: 130, ph: 'tea', pile: 1 },
      { k: 'link', x: 668, y: 360, w: 260, h: 250, ph: 'desk', site: 'ia.net', tt: '写作时把界面都收起来' },
      { k: 'cite', x: 952, y: 360, w: 300, h: 190, tx: '政府不是市场的对立面，而是市场的一部分。', by: '兰小欢 · 置身事内 · p.87', c: '--lav' },
      { k: 'todo', x: 1276, y: 360, w: 300, h: 190, tt: '搬家前', items: [['量厨房吊柜', 1], ['约搬家公司'], ['退宽带']] },
      { k: 'dir', x: 668, y: 650, w: 250, h: 270, name: '小屋改造', ct: 12, kids: ['厨房吊柜尺寸', '旧木地板翻新', '灯具清单'], more: 9, ph: 'room', c: '--butter' },
      { k: 'note', x: 952, y: 590, w: 300, h: 150, tt: '淡色底', bd: '跟着区域色走的一层很淡的底。', c: '--coral', ed: { skin: 'tint', deco: 'line' } },
      { k: 'note', x: 1276, y: 590, w: 300, h: 150, tt: '卡纸', bd: '暖一点、厚一点的纸，留给想留住的东西。', ed: { skin: 'stock' } },
    ],
    L: [[[1252, 455], [1276, 455]]],
  };

  /* ── 小过渡 ── */
  const ok = () => !matchMedia('(prefers-reduced-motion: reduce)').matches;
  QK.grow = (els) => ok() && els.forEach((el) => el?.animate([{ scale: .86, opacity: 0 }, { scale: 1, opacity: 1 }], { duration: QK.MS.grow, easing: EASE }));
  QK.gone = (els, done) => {
    els = els.filter(Boolean);
    if (!ok() || !els.length) return done();
    Promise.all(els.map((el) => el.animate([{ scale: 1, opacity: 1 }, { scale: .9, opacity: 0 }], { duration: QK.MS.gone, easing: 'cubic-bezier(.4,0,1,1)', fill: 'forwards' }).finished)).then(done);
  };
  QK.drawLine = (p) => {   // 新连上的线：从起点画到终点
    if (!p || !ok()) return;
    const len = p.getTotalLength();
    p.animate([{ strokeDasharray: len, strokeDashoffset: len }, { strokeDasharray: len, strokeDashoffset: 0 }], { duration: QK.MS.line, easing: EASE });
  };
  QK.lod = (world) => ok() && world.animate([{ opacity: .55 }, { opacity: 1 }], { duration: QK.MS.lod, easing: 'ease-out' });   // 换细节档：淡一下再回来

  /* ── 回放昨晚的整理：卡从对话栏"待整理"那里一张张飞到自己的位置 ── */
  let playing = [];
  QK.replay = (freezeAt) => {
    const main = document.getElementById('main'), world = main?.querySelector('#world'), src = document.querySelector('#chat .digest');
    if (!world || !ok() && freezeAt == null) return;
    playing.forEach((a) => a.cancel());
    const m = new DOMMatrix(getComputedStyle(world).transform), mb = main.getBoundingClientRect();
    const sb = src?.getBoundingClientRect() || { left: mb.left, top: mb.top + 80, width: 0, height: 0 };
    const sx = (sb.left + sb.width / 2 - mb.left - m.e) / m.a, sy = (sb.top + sb.height / 2 - mb.top - m.f) / m.a;
    const R = QK.REPLAY;
    const cards = [...world.querySelectorAll(':scope > .dk')].filter((el) => ['read', 'write'].includes(window.QK_N?.[el.dataset.i]?.f));
    const frames = [...world.querySelectorAll(':scope > .fr')];
    playing = cards.map((el, i) => {
      const n = window.QK_N[el.dataset.i], dx = sx - (n.x + n.w / 2), dy = sy - (n.y + n.h / 2);
      const tag = frames[window.QK_F.findIndex((f) => f.id === n.f)]?.querySelector('.nm i');
      tag?.animate([{ scale: 1 }, { scale: 1.7 }, { scale: 1 }], { duration: 360, delay: i * R.gap + R.fly * .8, easing: EASE });   // 落下时区域的页签跳一下
      return el.animate([
        { translate: `${dx}px ${dy}px`, scale: R.from, opacity: 0 },
        { opacity: 1, offset: .15 },
        { translate: `0 ${-R.over}px`, scale: 1.03, opacity: 1, offset: .8 },
        { translate: '0 0', scale: 1, opacity: 1 },
      ], { duration: R.fly, delay: i * R.gap, easing: EASE, fill: 'backwards' });
    });
    const lines = world.querySelector('#lines');
    playing.push(lines.animate([{ opacity: 0 }, { opacity: 1 }], { duration: R.lines, delay: cards.length * R.gap + R.fly * .6, fill: 'backwards' }));
    if (freezeAt != null) playing.forEach((a) => { a.pause(); a.currentTime = freezeAt; });   // 截图用：停在第几毫秒
  };
  const skip = () => { playing.forEach((a) => a.playState !== 'finished' && a.finish()); playing = []; };
  addEventListener('pointerdown', skip, true);
  addEventListener('keydown', (e) => {
    if (e.target.closest?.('[contenteditable],input,textarea')) return;
    if (e.key === 'r' || e.key === 'R') QK.replay(); else skip();
  });
  if (q.get('replay')) {
    const go = () => document.body.dataset.ready ? QK.replay(q.get('rt') ? +q.get('rt') : null) : setTimeout(go, 60);
    addEventListener('DOMContentLoaded', go);
  }
})();
