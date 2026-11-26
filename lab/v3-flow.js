// j 的交互原型：一张白板、一台镜头（worldJ / camJ 在 v3.html）。只在 v=j 生效；静态截图不受影响。
//   滚轮：以指针为中心无缝缩放，近看 ↔ 远看、三档细节都跟着缩放走；空白处拖动：平移
//   单击卡 = 选中、双击 / 回车 = 打开这张卡的纸（选中、改大小、换色、进子白板都在 v3-edit.js）；远看点区域名：飞到这块；右上"＋"：新建空纸
//   纸：左上返回或 Esc 关上；新建的纸写了字，关上后进收集盒（对话栏"待整理"+1），空纸直接丢掉
if (PJ) {
  const main = $('main');
  const Z_MIN = .12, Z_MAX = 1.6, STEP = 1.0015;   // STEP：每 1 单位滚轮的缩放倍数（触控板细滚也连续）
  let cam = null, inbox = 7, open = null;

  // 每次换镜头发一声 pb-cam：编辑层（选中框、浮条）按屏上位置跟着走，不必知道镜头怎么动
  const apply = () => { camJ(main, cam.z, cam.x, cam.y); dispatchEvent(new Event('pb-cam')); };
  function start() {
    if (S !== 'board' && S !== 'far') return;
    const box = worldJ(main), bw = main.clientWidth, bh = main.clientHeight;
    if (S === 'far') {
      const z = +Q.get('z') || Math.min((bw - 80) / (box.x1 - box.x0), (bh - 176) / (box.y1 - box.y0));
      cam = { z, x: (bw - (box.x1 - box.x0) * z) / 2 - box.x0 * z, y: 92 - box.y0 * z + ((bh - 176) - (box.y1 - box.y0) * z) / 2 };
    } else {   // 和静态近看截图同一个起始镜头
      const z = Math.min(1.1, bw / 1200, (bh - 236) / 745);
      cam = { z, x: 14 * z, y: 70 };
    }
    apply();
    dispatchEvent(new Event('pb-board'));   // 白板画好了：编辑层从这里接手
  }
  // 以屏上一点为中心缩放：那一点下面的白板位置不动
  function zoomAt(px, py, k) {
    const z = Math.min(Z_MAX, Math.max(Z_MIN, cam.z * k)), r = z / cam.z;
    cam = { z, x: px - (px - cam.x) * r, y: py - (py - cam.y) * r };
  }
  // 飞到一个镜头：缩放走对数插值，看起来匀速
  function fly(to, ms = 420, done) {
    const from = { ...cam }, t0 = performance.now();
    const step = (t) => {
      const u = Math.min(1, (t - t0) / ms), e = 1 - Math.pow(1 - u, 3);
      cam = { z: from.z * Math.pow(to.z / from.z, e), x: from.x + (to.x - from.x) * e, y: from.y + (to.y - from.y) * e };
      apply();
      if (u < 1) requestAnimationFrame(step); else done?.();
    };
    requestAnimationFrame(step);
  }

  let raf = 0, acc = 0, at = [0, 0];
  main.addEventListener('wheel', (e) => {
    if (!cam) return;
    e.preventDefault();
    const b = main.getBoundingClientRect();
    acc += e.deltaY * (e.deltaMode === 1 ? 33 : 1);
    at = [e.clientX - b.left, e.clientY - b.top];
    if (!raf) raf = requestAnimationFrame(() => { raf = 0; zoomAt(at[0], at[1], Math.pow(STEP, -acc)); acc = 0; apply(); });
  }, { passive: false });

  let drag = null;
  main.addEventListener('pointerdown', (e) => {
    if (!cam || e.button !== 0 || e.target.closest('.tools,.topbar') || window.flowJ.noPan(e)) return;
    drag = { x: e.clientX, y: e.clientY, cx: cam.x, cy: cam.y, moved: false };
  });
  addEventListener('pointermove', (e) => {
    if (!drag) return;
    const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
    if (!drag.moved && Math.hypot(dx, dy) < 4) return;
    drag.moved = true;
    main.style.cursor = 'grabbing';
    cam.x = drag.cx + dx; cam.y = drag.cy + dy;
    apply();
  });
  addEventListener('pointerup', () => { main.style.cursor = ''; setTimeout(() => (drag = null)); });

  function openSheet(isNew, n) {
    if (open) return;
    open = pageJ(isNew, isNew ? 'blank' : n);
    open.querySelector('.back').addEventListener('click', closeSheet);
    if (isNew) open.querySelector('h1').focus();
  }
  function closeSheet() {
    if (!open) return;
    const el = open, wrote = [...el.querySelectorAll('[contenteditable]')].some((x) => x.textContent.trim());
    open = null;
    el.classList.add('out');
    el.addEventListener('animationend', () => el.remove(), { once: true });
    if (wrote) {
      const b = $('chat').querySelector('.digest b');
      b.textContent = ++inbox;
      b.classList.remove('bump'); void b.offsetWidth; b.classList.add('bump');
    }
  }

  main.addEventListener('click', (e) => {
    if (!cam || drag?.moved) return;
    const fr = e.target.closest('.fr');
    if (fr && e.target.closest('.nm') && cam.z < NEAR_Z) {   // 远看点区域名：飞到这块铺满窗口
      const f = F[[...main.querySelectorAll('#world > .fr')].indexOf(fr)], bw = main.clientWidth, bh = main.clientHeight;
      const z = Math.min(1.1, (bw - 120) / f.w, (bh - 200) / f.h);
      fly({ z, x: (bw - f.w * z) / 2 - f.x * z, y: 90 + (bh - 200 - f.h * z) / 2 - f.y * z });
    }
  });
  // 给编辑层的口子：读 / 设镜头、飞、开纸；noPan 由编辑层改写（按在卡、手柄、浮条上，或按着 Shift 框选时不平移）
  window.flowJ = { cam: () => cam, setCam: (c) => { cam = { ...c }; apply(); }, apply, fly, openSheet, noPan: () => false };
  $('side').querySelectorAll('.rb')[1]?.addEventListener('click', () => openSheet(true));
  addEventListener('keydown', (e) => e.key === 'Escape' && closeSheet());

  // 对话栏收起 / 展开；记在本地，换屏后照旧
  const setChat = (off) => { document.body.classList.toggle('chat-off', off); localStorage.setItem('pb-chat-off', off ? '1' : '0'); };
  document.body.classList.toggle('chat-off', Q.get('chat') === 'off' || localStorage.getItem('pb-chat-off') === '1');   // &chat=off 给截图用
  document.body.insertAdjacentHTML('beforeend', `<div class="chat-fab">${ic('chat')}</div>`);
  document.querySelector('.chat-fab').addEventListener('click', () => setChat(false));
  const chatEl = $('chat');
  chatEl.querySelector('[data-a="hide"]')?.addEventListener('click', () => setChat(true));
  // 过去的对话：点会话名打开 / 收起；点一场就切过去（样张里只换名字）
  const sessEl = chatEl.querySelector('.pick-sess');
  sessEl?.addEventListener('click', () => chatEl.classList.toggle('histing'));
  chatEl.querySelectorAll('.hrow, .hnew').forEach((r) => r.addEventListener('click', () => {
    chatEl.querySelectorAll('.hrow.on').forEach((x) => x.classList.remove('on'));
    r.classList.add('on');
    sessEl.querySelector('span').textContent = r.querySelector('.ht')?.textContent || '新对话';
    chatEl.classList.remove('histing');
  }));
  if (Q.get('hist')) chatEl.classList.add('histing');   // &hist=1 给截图用
  // 选取对话：点头上的圈进入 / 退出；点一轮（我说的或 AI 答的都行）选中这一整轮
  const pickBtn = chatEl.querySelector('[data-a="pick"]');
  const picked = () => (chatEl.querySelector('.pickbar b').textContent = new Set([...chatEl.querySelectorAll('.sel[data-r]')].map((e) => e.dataset.r)).size);
  pickBtn?.addEventListener('click', () => {
    const on = chatEl.classList.toggle('picking');
    pickBtn.classList.toggle('on', on);
    if (!on) chatEl.querySelectorAll('.sel').forEach((e) => e.classList.remove('sel'));
    picked();
  });
  chatEl.addEventListener('click', (e) => {
    const m = chatEl.classList.contains('picking') && e.target.closest('[data-r]');
    if (!m) return;
    chatEl.querySelectorAll(`[data-r="${m.dataset.r}"]`).forEach((x) => x.classList.toggle('sel'));
    picked();
  });
  if (Q.get('pick')) { pickBtn?.click(); chatEl.querySelectorAll('[data-r="1"]').forEach((x) => x.classList.add('sel')); picked(); }   // &pick=1 给截图用
  // 导航换屏；对话栏"待整理"进收集盒
  $('side').querySelector('.me')?.addEventListener('click', () => (location.search = '?s=me&v=j' + LOOK));
  $('side').querySelectorAll('.tab[data-s]').forEach((t) => t.addEventListener('click', () => (location.search = `?s=${t.dataset.s}&v=j` + LOOK)));
  $('chat').querySelector('.digest')?.addEventListener('click', () => (location.search = '?s=inbox&v=j' + LOOK));
  document.fonts.ready.then(() => { start(); if (S === 'board') window.trayJ?.(main); });
}
