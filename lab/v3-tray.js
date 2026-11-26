// j 白板底部的收集盒托盘（s=board&v=j；&tray=1 一进来就开着，给截图用）。样式在 v3-tray.css。
// 从底下升起一条托盘，盖住底部工具条（开着时工具条退下）：收集盒的卡排成一行横着滚，卡面就是收集盒那张（window.inboxJ）缩小版，带着 AI 建议的去处。
// 按住一张往上拖到白板上松手 = 放在松手处（卡从托盘里那张变成白板上的卡，张数减一）；松回托盘里 = 取消。托盘开着可以接着拖。
// 叫出来：点对话栏的"n 条待整理"（白板屏上不再跳去收集盒页），或按 I；收起：Esc、点顶上的把手。
// 由 v3-flow.js 在白板镜头就位后调用一次：window.trayJ(main)。落点 = 屏幕坐标经 #world 的变换矩阵反算成白板坐标。
(() => {
  const CARD_W = 220, NOTE_H = 132, PHOTO_H = 200;   // 放到白板上的卡（白板尺寸，px）
  const DRAG_MIN = 4;                                // 按下后移动超过这么多 px 才算拖（否则是点开）
  let tray = null, main = null;

  // 屏幕点 → 白板点：#world 的 transform-origin 是 0 0、贴在 #main 左上角
  function toWorld(sx, sy) {
    const world = main.querySelector('#world'), b = main.getBoundingClientRect();
    return new DOMMatrix(getComputedStyle(world).transform).inverse().transformPoint(new DOMPoint(sx - b.left, sy - b.top));
  }

  // 把收集盒的一条变成白板上的一张卡，左上角落在白板点 p
  function place(n, p) {
    const fr = F.find((f) => f.id === n.to);
    const tt = n.tt || n.cap || n.bd;
    const c = n.k === 'board'   // 白板 → 文件夹卡（双击进去就是那块白板）
      ? { k: 'dir', f: fr?.id, x: p.x, y: p.y, w: 240, h: 300, ph: 'lake', name: n.tt, ct: n.n, kids: n.kids.slice(0, 2), more: n.n - 2 }
      : n.k === 'photo'
      ? { k: 'photo', f: fr?.id, x: p.x, y: p.y, w: CARD_W, h: PHOTO_H, ph: n.ph, cap: n.cap, d: n.d2 }
      : { k: 'note', f: fr?.id, x: p.x, y: p.y, w: CARD_W, h: NOTE_H, tt, bd: n.tt ? n.bd || n.src || '' : '' };
    const world = main.querySelector('#world');
    world.insertAdjacentHTML('beforeend', item(c));
    const el = world.lastElementChild;
    el.dataset.i = N.push(c) - 1;   // 点它照常打开（v3-flow.js 按 data-i 查 N）
    el.style.setProperty('--rc', `var(${MUTED[fr?.c || '--lav']})`);
    el.querySelectorAll('.tt').forEach((t) => (t.innerHTML = `<span>${t.innerHTML}</span>`));
    el.classList.add('tr-born');
    return el;
  }

  function count() {
    tray.querySelector('.tr-n').textContent = inboxJ.items.length;
    const b = $('chat').querySelector('.digest b');
    if (b) b.textContent = inboxJ.items.length;
  }

  // 拖：按下记起点；动起来后原卡留个淡影，拿一张"幽灵"跟着指针；松手在托盘上方就放，否则飞回去
  function drag(e, el) {
    const n = inboxJ.items[el.dataset.i], r0 = el.getBoundingClientRect();
    const dx = e.clientX - r0.left, dy = e.clientY - r0.top;
    let ghost = null;
    const move = (ev) => {
      if (!ghost) {
        if (Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) < DRAG_MIN) return;
        ghost = el.cloneNode(true);
        ghost.classList.add('tr-ghost');
        Object.assign(ghost.style, { width: `${r0.width}px`, height: `${r0.height}px` });
        tray.appendChild(ghost);
        el.classList.add('tr-lift');
      }
      ghost.style.transform = `translate(${ev.clientX - dx}px,${ev.clientY - dy}px) rotate(-2deg)`;
    };
    const up = (ev) => {
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', up);
      if (!ghost) return;
      const over = ev.clientY < tray.getBoundingClientRect().top;
      if (over) {
        const card = place(n, toWorld(ev.clientX - dx, ev.clientY - dy)), r = card.getBoundingClientRect();
        // 幽灵落到白板卡的位置和大小上、淡掉；白板卡同时淡入（.tr-born）
        ghost.style.transition = 'transform .26s ease-out, opacity .26s, width .26s, height .26s';
        Object.assign(ghost.style, { transform: `translate(${r.left}px,${r.top}px)`, width: `${r.width}px`, height: `${r.height}px`, opacity: 0 });
        inboxJ.take(n);
        el.classList.add('tr-gone');
        el.addEventListener('transitionend', () => { el.remove(); reindex(); }, { once: true });
        count();
      } else {
        ghost.style.transition = 'transform .22s ease-out';
        ghost.style.transform = `translate(${r0.left}px,${r0.top}px)`;
        el.classList.remove('tr-lift');
      }
      ghost.addEventListener('transitionend', () => ghost.remove(), { once: true });
    };
    addEventListener('pointermove', move);
    addEventListener('pointerup', up);
  }
  // 拿掉一张后，剩下的卡重新对上数据下标
  const reindex = () => tray.querySelectorAll('.tr-row .ic').forEach((c, i) => (c.dataset.i = i));

  function open() {
    if (tray || document.querySelector('.zen')) return;
    main.insertAdjacentHTML('beforeend', `<div class="tr"><button class="tr-hd"><i></i></button>
      <div class="tr-top"><b>收集盒</b><span class="tr-n">${inboxJ.items.length}</span><span class="sp"></span><button class="tr-all">${ic('exp')}</button></div>
      <div class="tr-row">${inboxJ.items.map(inboxJ.card).join('')}</div></div>`);
    tray = main.lastElementChild;
    reindex();
    count();   // 对话栏的"n 条待整理"跟收集盒同一个数
    main.classList.add('tray-on');
    // 托盘里的按下、滚轮不交给白板（白板拿它们平移、缩放）；竖滚轮换成横滚
    tray.addEventListener('pointerdown', (e) => {
      e.stopPropagation();
      const c = e.target.closest('.ic');
      if (c && e.button === 0 && !e.target.closest('button')) drag(e, c);
    });
    tray.addEventListener('wheel', (e) => { e.stopPropagation(); e.preventDefault(); tray.querySelector('.tr-row').scrollLeft += e.deltaY + e.deltaX; }, { passive: false });
    tray.querySelector('.tr-hd').addEventListener('click', close);
    tray.querySelector('.tr-all').addEventListener('click', () => (location.search = '?s=inbox&v=j'));
  }
  function close() {
    if (!tray) return;
    const t = tray;
    tray = null;
    main.classList.remove('tray-on');
    t.classList.add('out');
    t.addEventListener('animationend', () => t.remove(), { once: true });
  }

  window.trayJ = (m) => {
    if (main) return;
    main = m;
    // 白板屏上"待整理"叫出托盘：捕获阶段先接住，不让它跳去收集盒页
    $('chat').addEventListener('click', (e) => {
      if (!e.target.closest('.digest')) return;
      e.stopPropagation();
      tray ? close() : open();
    }, true);
    addEventListener('keydown', (e) => {
      if (e.target.closest?.('input, [contenteditable]') || document.querySelector('.zen, .sr')) return;
      if (e.key === 'Escape') close();
      else if (e.key.toLowerCase() === 'i' && !e.ctrlKey && !e.metaKey && !e.altKey) tray ? close() : open();
    });
    if (Q.get('tray')) open();
  };
})();
