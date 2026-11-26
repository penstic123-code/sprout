// j 的主页看板（s=home&v=j）。画进 #main（导航和对话栏留着）；样式在 v3-home.css，只用 material.css 的 body.vj 令牌。
// 主页是一张默认页面，上面四个视图（views.md「主页」）：今天的待办（today × list）、待确认的提议（waiting × list）、
// 学习进度（progress × list）、最近的笔记（全部卡按 updated 倒序 × gallery）。每个视图一张纸，纸里只有状态，没有说明文字。
// 用户只管记，AI 每天整理一次：所以"待确认"= 昨晚那次整理留下的提议，每条只能接受或不要，处理完这块就空了。
(() => {
  const ORGANIZED_AT = '昨晚 23:00';
  const NOTE_MIN = 184;            // 画廊一张卡最窄 184px；一行放得下几张就显示几张，只排一行（多了不换行，最新的在左）
  const GAP = 16;                  // 画廊卡距，和 CSS 的 --g 一致
  const OUT_MS = 260;              // 提议接受 / 不要后收起的时长

  // 区域：名字和颜色跟白板的框一致；健康同日程屏（青柠已给写作）
  const R = {
    read: ['读书', 'var(--v-violet)'], write: ['写作', 'var(--v-lime)'], work: ['工作', 'var(--v-teal)'],
    idea: ['灵感', 'var(--v-coral)'], run: ['健康', 'color-mix(in srgb,var(--v-lime),var(--v-teal))'],
    course: ['课程', 'var(--v-sky)'], home: ['小屋', 'var(--v-sun)'],
  };
  // 今天的待办：due = 今天的卡；at = 有时间的写时间；r 可以没有（没归位的待办没有色签）
  const TODOS = [
    { t: '访谈 5 位用户', r: 'work', at: '09:30', done: true },
    { t: '读《置身事内》第 4 章', r: 'read', at: '14:00' },
    { t: '周四前把跑鞋送去换底', r: 'run' },
    { t: '年终长文 写开头', r: 'write' },
    { t: '交房租' },
  ];
  // 待确认的提议：v = 动作（角注），a → b 是动作的两头；b 是区域时画实心色签
  const PROPOSALS = [
    { v: '放进', a: '周六去旧书市', to: 'idea' },
    { v: '合并', a: '雨后的梧桐', b: '梧桐叶的颜色' },
    { v: '连线', a: '债务与风险', b: '土地财政是发动机' },
    { v: '放进', a: '可供性与意符', to: 'course' },
  ];
  // 学习进度：白板上的进度组件（progress 来源），数 = 已做 / 共
  const PROGRESS = [
    { t: '置身事内', r: 'read', n: 4, of: 9, u: '章' },
    { t: '设计心理学', r: 'course', n: 6, of: 12, u: '课' },
    { t: '年终长文', r: 'write', n: 1, of: 3, u: '段' },
    { t: '11 月跑量', r: 'run', n: 38, of: 60, u: '公里' },
  ];
  // 最近的笔记：按 updated 倒序；ph = 照片卡（照片出血，同白板）
  const NOTES = [
    { tt: '土地财政是发动机', r: 'read', at: '刚才', bd: '地方政府靠卖地拿钱，再拿去修路建城，城市变值钱，地也更贵。' },
    { tt: '雨后的梧桐', r: 'idea', at: '1 小时前', ph: 'street', cap: '雨后的梧桐', d: '11.24' },
    { tt: '结构：三段一转折', r: 'write', at: '今天 10:12', bd: '搬家、整理、交钥匙；转折放在最后一下。' },
    { tt: '访谈提纲 v2', r: 'work', at: '昨天', bd: '先问上次整理笔记是什么时候，再问为什么停了。' },
    { tt: '可供性与意符', r: 'course', at: '昨天', bd: '门把手告诉你拉，平板告诉你推。' },
    { tt: '厨房吊柜尺寸', r: 'home', at: '周一', bd: '宽 180，深 35，离台面 70。' },
    { tt: '债务与风险', r: 'read', at: '周一', bd: '城投债为什么会越滚越大。' },
  ];

  const tab = (r) => (r ? `<i class="hm-rt" style="--rv:${R[r][1]}"></i>` : '');
  const head = (title, n, extra = '') => `<h3><span>${title}</span><em>${n}</em><span class="sp"></span>${extra}</h3>`;
  const CHECK = '<svg viewBox="0 0 24 24"><path d="M6.5 12.5l3.6 3.6 7.4-8"/></svg>';
  const CROSS = '<svg viewBox="0 0 24 24"><path d="M7.5 7.5l9 9M16.5 7.5l-9 9"/></svg>';

  const todoRow = (x, i) => `<li class="hm-todo${x.done ? ' done' : ''}" data-i="${i}"><span class="hm-tick">${CHECK}</span>
    <span class="t">${x.t}</span>${x.at ? `<span class="at">${x.at}</span>` : ''}${tab(x.r)}</li>`;
  const propRow = (p) => `<li class="hm-prop"><div class="w"><div class="t">${p.a}${p.to ? `<span class="ar">→</span><span class="rg">${tab(p.to)}${R[p.to][0]}</span>` : `<span class="ar">${p.v === '合并' ? '+' : '—'}</span>${p.b}`}</div>
    <div class="v">${p.v}</div></div><button class="hm-btn ok">${CHECK}</button><button class="hm-btn no">${CROSS}</button></li>`;
  const progRow = (p) => `<li class="hm-prog" style="--rv:${R[p.r][1]}"><div class="t">${tab(p.r)}<span>${p.t}</span><span class="sp"></span><em>${p.n} / ${p.of} ${p.u}</em></div>
    <span class="hm-bar"><i style="width:${(100 * p.n) / p.of}%"></i></span></li>`;
  const noteCard = (n, i) => `<div class="hm-note${n.ph ? ' ph' : ''}" data-i="${i}">${n.ph ? `<div class="pic">${photo(n.ph)}</div>` : ''}
    <div class="tt">${n.tt}</div>${n.bd ? `<div class="bd">${n.bd}</div>` : ''}<div class="mt">${tab(n.r)}<span>${R[n.r][0]}</span><span class="sp"></span><span>${n.at}</span></div></div>`;

  const left = () => TODOS.filter((x) => !x.done).length;

  // 点开笔记：同收集盒，进沉浸编辑页；路径是它所在的区域
  function open(n) {
    const sheet = pageJ(false, { tt: n.tt, bd: n.bd || '', ph: n.ph, cap: n.cap, d: n.d });
    sheet.querySelector('.zpath').innerHTML = `<span class="hm-path">${tab(n.r)}${R[n.r][0]}</span>`;
    const close = () => {
      removeEventListener('keydown', esc);
      sheet.classList.add('out');
      sheet.addEventListener('animationend', () => sheet.remove(), { once: true });
    };
    const esc = (e) => e.key === 'Escape' && close();
    sheet.querySelector('.back').addEventListener('click', close);
    addEventListener('keydown', esc);
  }

  // 提议处理掉：先淡出右移，再收起高度（只动 opacity / transform / height），最后从列表里拿掉、张数减一
  function settle(row, box) {
    const h = row.offsetHeight;
    row.animate([{ opacity: 1, transform: 'none', height: h + 'px' }, { opacity: 0, transform: 'translateX(24px)', height: h + 'px', offset: 0.55 }, { opacity: 0, transform: 'translateX(24px)', height: '0px', paddingTop: 0, paddingBottom: 0 }], { duration: OUT_MS, easing: 'ease-in' })
      .finished.then(() => {
        row.remove();
        const n = box.querySelectorAll('.hm-prop').length;
        box.querySelector('h3 em').textContent = n;
        box.classList.toggle('empty', !n);
      });
  }

  // 画廊只排一行：按宽度算放得下几张，多出来的藏起来（不缩卡、不换行）
  function fit(row) {
    const cols = Math.max(1, Math.floor((row.clientWidth + GAP) / (NOTE_MIN + GAP)));
    row.style.setProperty('--cols', cols);
    [...row.children].forEach((c, i) => (c.hidden = i >= cols));
  }

  SCREENS.home = () => {
    $('main').innerHTML = `<div class="hm">
      <header class="hm-hd"><h2>11 月 25 日</h2><span>周三</span></header>
      <div class="hm-grid">
        <section class="hm-box hm-a">${head('今天', left())}<ul>${TODOS.map(todoRow).join('')}</ul></section>
        <section class="hm-box hm-b">${head('待确认', PROPOSALS.length, `<span class="when">${ORGANIZED_AT}</span>`)}<ul>${PROPOSALS.map(propRow).join('')}</ul><div class="hm-none">${CHECK}</div></section>
        <section class="hm-box hm-c">${head('学习进度', PROGRESS.length)}<ul>${PROGRESS.map(progRow).join('')}</ul></section>
        <section class="hm-recent">${head('最近', NOTES.length)}<div class="hm-row">${NOTES.map(noteCard).join('')}</div></section>
      </div>
    </div>`;
    const m = $('main');
    const todo = m.querySelector('.hm-a');
    todo.addEventListener('click', (e) => {
      const li = e.target.closest('.hm-todo');
      if (!li) return;
      TODOS[li.dataset.i].done = !TODOS[li.dataset.i].done;
      li.classList.toggle('done');
      todo.querySelector('h3 em').textContent = left();
    });
    const box = m.querySelector('.hm-b');
    box.addEventListener('click', (e) => {
      const b = e.target.closest('.hm-btn');
      if (b && !b.disabled) { b.parentNode.querySelectorAll('.hm-btn').forEach((x) => (x.disabled = true)); settle(b.parentNode, box); }
    });
    const row = m.querySelector('.hm-row');
    row.addEventListener('click', (e) => {
      const c = e.target.closest('.hm-note');
      if (c) open(NOTES[c.dataset.i]);
    });
    fit(row);
    new ResizeObserver(() => fit(row)).observe(row);
  };
})();
