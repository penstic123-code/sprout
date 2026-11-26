// j 的全局搜索（s=search&v=j，任何 j 屏上 Ctrl+K 或导航里的放大镜都能叫出来）。样式在 v3-search.css。
// 浮层盖在当前屏上：桌面蒙一层淡桌面色（不模糊），正中偏上一张面板：一行大字是打的字，下面是结果。
// 结果只分两组：卡片 / 会话。当前条是"拿起来的纸"（卡面 + 卡边 + e1），上下键移动、回车打开、Esc 关。
// 打字即查：样张里按字面包含过滤演示数据；程序里是 search 命令（混合检索）+ 会话按字扫，见 editor.md「全局搜索」。
(() => {
  const DEMO_Q = '土地';
  // 区域：名字 + 区域色（同白板框名前的小页签、同收集盒）
  const R = { read: ['读书 · 置身事内', '--v-violet'], home: ['小屋改造', '--v-sun'], write: ['写作 · 年终长文', '--v-lime'] };
  // g = 组；at = 卡所在的区域 / 会话的日期；ph = 照片卡（行首放缩略图）
  const ROWS = [
    { g: 'card', t: '土地财政是发动机', s: '地方靠卖地融资，投进基建，地价上涨又回到财政。', at: 'read' },
    { g: 'card', t: '债务与风险', s: '城投以土地作抵押，为什么最难算。', at: 'read' },
    { g: 'card', t: '图书馆三楼', s: '第 3 章的批注页 · 土地与融资', at: 'read', ph: 'lake' },
    { g: 'card', t: '旧木地板翻新', s: '老房的土地证和产权年限先查清。', at: 'home' },
    { g: 'card', t: '开头：从一张旧车票写起', s: '2019 年的硬座票，站名褪了色。', at: 'write' },
    { g: 'chat', t: '这周的读书笔记', s: '卖地的钱为什么能撑起土地财政，又为什么停不下来？', at: '今天 23:05' },
    { g: 'chat', t: '小屋改造预算', s: '宅基地的土地证要不要先去补办。', at: '11 月 18 日' },
  ];
  const GROUPS = [['card', '卡片'], ['chat', '会话']];
  let el = null, hits = [], cur = 0;

  const mark = (s, q) => s.split(q).join(`<b>${q}</b>`);
  const lead = (r) => r.ph ? `<span class="sr-lead">${photo(r.ph)}</span>` : `<span class="sr-lead">${ic(r.g === 'chat' ? 'chat' : 'note')}</span>`;
  const where = (r) => r.g === 'card' ? `<span class="sr-at"><i style="background:var(${R[r.at][1]})"></i>${R[r.at][0]}</span>` : `<span class="sr-at">${r.at}</span>`;
  const row = (r, q, i) => `<div class="sr-row${i === cur ? ' on' : ''}" data-i="${i}">${lead(r)}<span class="sr-tx"><b>${mark(r.t, q)}</b><small>${mark(r.s, q)}</small></span>${where(r)}</div>`;

  function find(q) {
    hits = q ? GROUPS.flatMap(([g]) => ROWS.filter((r) => r.g === g && (r.t + r.s).includes(q))) : [];
    cur = 0;
    let i = 0;
    el.querySelector('.sr-list').innerHTML = GROUPS.map(([g, name]) => {
      const rs = hits.filter((r) => r.g === g);
      return rs.length ? `<div class="sr-g">${name}<span>${rs.length}</span></div>${rs.map((r) => row(r, q, i++)).join('')}` : '';
    }).join('');
  }
  function move(d) {
    if (!hits.length) return;
    cur = (cur + d + hits.length) % hits.length;
    el.querySelectorAll('.sr-row').forEach((x) => x.classList.toggle('on', +x.dataset.i === cur));
    el.querySelector('.sr-row.on').scrollIntoView({ block: 'nearest' });
  }

  // 打开一条：卡进沉浸编辑页（同白板、收集盒点卡）；会话切到对话栏里那一场
  function go(r) {
    close();
    if (r.g === 'chat') {
      const sess = $('chat').querySelector('.pick-sess span');
      if (sess) sess.textContent = r.t;
      return;
    }
    const sheet = pageJ(false, N.find((n) => n.tt === r.t || n.cap === r.t) || { tt: r.t, bd: r.s });
    const shut = () => { removeEventListener('keydown', esc); sheet.classList.add('out'); sheet.addEventListener('animationend', () => sheet.remove(), { once: true }); };
    const esc = (e) => e.key === 'Escape' && shut();
    sheet.querySelector('.back').addEventListener('click', shut);
    addEventListener('keydown', esc);
  }

  function open(q = '') {
    if (el || document.querySelector('.zen')) return;
    document.body.insertAdjacentHTML('beforeend', `<div class="sr-veil"></div><div class="sr">
      <label class="sr-in">${ic('search')}<input value="${q}" spellcheck="false"></label><div class="sr-list"></div></div>`);
    el = document.querySelector('.sr');
    const input = el.querySelector('input');
    find(q);
    input.focus();
    input.setSelectionRange(q.length, q.length);
    input.addEventListener('input', () => find(input.value.trim()));
    input.addEventListener('keydown', (e) => {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); move(e.key === 'ArrowDown' ? 1 : -1); }
      else if (e.key === 'Enter' && hits[cur]) go(hits[cur]);
      else if (e.key === 'Escape') close();
    });
    el.querySelector('.sr-list').addEventListener('click', (e) => { const r = e.target.closest('.sr-row'); if (r) go(hits[r.dataset.i]); });
    document.querySelector('.sr-veil').addEventListener('click', close);
  }
  function close() {
    if (!el) return;
    el.remove(); document.querySelector('.sr-veil').remove();
    el = null;
  }

  // 全局入口：Ctrl+K（Mac 上 ⌘K）和导航右上第一枚圆钮（放大镜）；只在 j 生效
  addEventListener('keydown', (e) => {
    if (PJ && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); el ? close() : open(); }
  });
  addEventListener('click', (e) => {
    const b = PJ && e.target.closest('#side .rb');
    if (b && b === document.querySelector('#side .rb')) open();
  });

  SCREENS.search = () => { board(false); open(DEMO_Q); };
})();
