// j 的收集盒屏（s=inbox&v=j）。画进 #main（导航和对话栏留着）；样式在 v3-inbox.css，只用 material.css 的 body.vj 令牌。
// 收集盒 = 上次整理以后记下的所有东西。每天整理一次就清空，所以里面通常只有今天、最多加上昨天：
// 版面因此是"一天一列、最新的天在左、列里最新的在上"，不需要筛选、排序、分组这些控件。
// 每条只给三样状态：什么时候记的、是哪种（图标）、今晚大概会放到哪（空心色签 = 还没定）。
(() => {
  const ORGANIZE_AT = '23:00';
  const WAVE_BARS = 34;            // 语音条的竖线数：一张卡宽里排得下、又看得出起伏
  const WAVE_SEED = 7;             // 波形固定种子，截图可复现

  // 区域：名字和颜色跟白板的框一致（颜色用全彩那一版，同框名前的小页签）
  const R = {
    read: ['读书 · 置身事内', '--v-violet'],
    write: ['写作 · 年终长文', '--v-lime'],
    work: ['工作 · 第四季度', '--v-teal'],
    idea: ['灵感', '--v-coral'],
    run: ['健康 · 跑步', '--v-lime'],
    course: ['课程 · 设计心理学', '--v-sky'],
  };
  // 演示数据：k = 种类（决定卡的画法和角上的图标），t = 记录时间，to = 今晚大概放进的区域
  const DAYS = [
    ['今天', '11 月 25 日', [
      { k: 'note', t: '刚才', to: 'read', tt: '周六去旧书市', bd: '文庙那边每周六早上有旧书摊，七点开始，九点以后好书就没了。', isNew: true },
      { k: 'voice', t: '18:40', to: 'write', len: '0:42', bd: '转折那段，也许不写搬家，写把钥匙交出去的那一下。' },
      { k: 'chat', t: '14:05', to: 'work', bd: '访谈加一问：你上次整理笔记是什么时候？' },
      { k: 'todo', t: '09:30', to: 'run', bd: '周四前把跑鞋送去换底' },
    ]],
    ['昨天', '11 月 24 日', [
      { k: 'photo', t: '17:20', to: 'idea', ph: 'street', cap: '雨后的梧桐', d: '11.24' },
      { k: 'link', t: '21:10', to: 'course', tt: '为什么卡片笔记总是越记越乱', src: 'sspai.com' },
      { k: 'file', t: '10:02', to: 'read', tt: '土地出让金 2010–2020.png', size: '284 KB' },
    ]],
  ];
  const KIND_ICON = { note: 'note', voice: 'mic', chat: 'chat', todo: 'edit', photo: 'img', link: 'clip', file: 'img' };

  const guess = (id) => `<span class="guess" style="--rv:var(${R[id][1]})"><i></i>${R[id][0]}</span>`;
  const meta = (n) => `<div class="mt">${ic(KIND_ICON[n.k])}<span>${n.t}</span><span class="sp"></span>${guess(n.to)}</div>`;

  function wave() {
    let x = WAVE_SEED;
    const r = () => ((x = (x * 16807) % 2147483647) / 2147483647);
    return Array.from({ length: WAVE_BARS }, (_, i) => `<i style="height:${Math.round(18 + 70 * r() * Math.sin(Math.PI * (i + 1) / (WAVE_BARS + 1)))}%"></i>`).join('');
  }
  // 截图卡的缩略图：一张小柱状图，代表"附件是一张图"
  const chartThumb = () => `<svg viewBox="0 0 64 48"><rect width="64" height="48" fill="#EEF0F3"/>${[14, 20, 26, 31, 24, 34, 40].map((h, i) => `<rect x="${7 + i * 7.4}" y="${42 - h}" width="4.4" height="${h}" rx="1" fill="${i === 6 ? 'var(--v-violet)' : '#B9BEC6'}"/>`).join('')}</svg>`;

  // 卡面：每种一个画法，外壳（卡纸、角注、点开）共用
  const BODY = {
    note: (n) => `<div class="tt">${n.tt}</div><div class="bd">${n.bd}</div>`,
    voice: (n) => `<div class="wv"><span class="play"><svg viewBox="0 0 24 24"><path d="M9 7l8 5-8 5z" fill="currentColor"/></svg></span><span class="bars">${wave()}</span><span class="len">${n.len}</span></div><div class="bd">${n.bd}</div>`,
    chat: (n) => `<div class="bd big">${n.bd}</div>`,
    todo: (n) => `<div class="td"><i></i><span>${n.bd}</span></div>`,
    photo: (n) => `<div class="ph">${photo(n.ph)}</div><div class="cap">${n.cap}</div>`,
    link: (n) => `<div class="tt sm">${n.tt}</div><div class="src">${n.src}</div>`,
    file: (n) => `<div class="fl"><span class="th">${chartThumb()}</span><span><b>${n.tt}</b><small>${n.size}</small></span></div>`,
  };
  const card = (n, di, i) => `<div class="ic k-${n.k}" data-d="${di}" data-i="${i}">${n.k === 'photo' ? BODY.photo(n) + meta(n) : meta(n) + BODY[n.k](n)}</div>`;
  const column = ([day, date, items], di) => `<section class="col"><h3>${day}<span>${date}</span></h3>${items.map((n, i) => card(n, di, i)).join('')}</section>`;

  function header(count) {
    return `<header class="hd"><h2>收集盒</h2><span class="n">${count}</span><span class="sp"></span>
      <span class="when"><i></i>今晚 ${ORGANIZE_AT}</span><button class="go">${ic('bolt')}<span>现在整理</span></button></header>`;
  }

  // 点开：同白板的卡，进沉浸编辑页；路径一律是"收集盒"（还没归位）
  function open(n) {
    const sheet = n.isNew ? pageJ(true) : pageJ(false, { tt: n.tt || n.cap || n.bd, bd: n.tt ? n.bd || n.src || '' : '', ph: n.ph, cap: n.cap, d: n.d });
    sheet.querySelector('.zpath').innerHTML = '<span class="inbox"><i></i>收集盒</span>';
    const close = () => {
      removeEventListener('keydown', esc);
      sheet.classList.add('out');
      sheet.addEventListener('animationend', () => sheet.remove(), { once: true });
    };
    const esc = (e) => e.key === 'Escape' && close();
    sheet.querySelector('.back').addEventListener('click', close);
    addEventListener('keydown', esc);
  }

  SCREENS.inbox = () => {
    const count = DAYS.reduce((s, d) => s + d[2].length, 0);
    $('main').innerHTML = `<div class="ibx">${header(count)}<div class="cols">${DAYS.map(column).join('')}</div></div>`;
    $('main').querySelector('.cols').addEventListener('click', (e) => {
      const c = e.target.closest('.ic');
      if (c) open(DAYS[c.dataset.d][2][c.dataset.i]);
    });
  };
})();
