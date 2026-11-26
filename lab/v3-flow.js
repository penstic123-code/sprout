// j 的交互原型：把白板、远看、编辑页、新建串起来。只在 v=j 时生效；v3.html 的静态截图（s= 各屏）不受影响。
//   白板：滚轮往外 → 远看；点卡 → 打开这张卡的纸；右上"＋" → 新建空纸
//   远看：滚轮连续缩放（三档细节跟着切），放大回到近看的缩放 → 回白板；点区域名 → 回白板；点卡 → 打开
//   纸：左上返回或 Esc 关上；新建的纸写了字，关上后进收集盒（对话栏"待整理"+1），空纸直接丢掉
if (PJ) {
  const main = $('main');
  const NEAR_Z = .62;   // 远看放大过这个缩放，就回到近看的白板
  let view = S === 'far' ? 'far' : 'board', z = 0, inbox = 7, open = null;

  const shown = () => (view === 'far' ? N : N.filter((n) => n.y < 780));   // 和 board() 画卡的筛法一致，下标对得上
  const zoomNow = () => +main.querySelector('.zoom')?.textContent.replace('%', '') / 100;
  function go(v, zz) {
    view = v;
    board(v === 'far', zz);
    z = v === 'far' ? zoomNow() : 0;
    const list = shown();
    main.querySelectorAll('#world > .dk').forEach((el, i) => (el.dataset.i = N.indexOf(list[i])));
  }

  function openSheet(isNew, n) {
    if (open) return;
    open = pageJ(isNew, isNew ? 'blank' : n);
    open.querySelector('.back').addEventListener('click', closeSheet);
    if (isNew) open.querySelector('h1').focus();
  }
  function closeSheet() {
    if (!open) return;
    const el = open, wrote = [...el.querySelectorAll('[contenteditable]')].some((e) => e.textContent.trim());
    open = null;
    el.classList.add('out');
    el.addEventListener('animationend', () => el.remove(), { once: true });
    if (wrote) {
      const b = $('chat').querySelector('.digest b');
      b.textContent = ++inbox;
      b.classList.remove('bump'); void b.offsetWidth; b.classList.add('bump');
    }
  }

  let pending = 0;
  main.addEventListener('wheel', (e) => {
    e.preventDefault();
    if (pending) return;
    pending = requestAnimationFrame(() => {
      pending = 0;
      const k = e.deltaY > 0 ? 1 / 1.15 : 1.15;
      if (view === 'board') { if (k < 1) go('far'); return; }
      const nz = Math.max(.12, z * k);
      if (nz > NEAR_Z) go('board'); else go('far', nz);
    });
  }, { passive: false });

  main.addEventListener('click', (e) => {
    const card = e.target.closest('.dk');
    if (card && card.dataset.i >= 0) return openSheet(false, N[card.dataset.i]);
    if (view === 'far' && e.target.closest('.fr .nm')) go('board');
  });
  $('side').querySelectorAll('.rb')[1]?.addEventListener('click', () => openSheet(true));
  addEventListener('keydown', (e) => e.key === 'Escape' && closeSheet());

  if (S === 'board' || S === 'far') document.fonts.ready.then(() => go(view));
}
