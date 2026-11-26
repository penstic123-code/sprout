// j 的收集盒屏（s=inbox&v=j）。画进 #main（导航和对话栏留着）；样式在 v3-inbox.css，只用 material.css 的 body.vj 令牌。
// 整理是"AI + 手动"（主人 2026-11-25 定）：每条都带 AI 猜的去处（空心色签）。每晚 AI 只摆它有把握的那些（离开收集盒），
// 拿不准的留在这里、带着建议：点一下色签就照建议放过去，或者自己拖。所以收集盒会攒下好几天。
// 样子是图书馆的卡片目录柜（主人 2026-11-26 定）：一整只柜子，一格抽屉装一组 ——
//   时间（默认）：一天一格（今天 / 昨天 / 11 月 23 日），更早的几天合成一格"更早"；
//   主题：AI 涌现的主题一格一格，"未归类"排最前（inbox.md 第 2 节）；一张卡在两个主题里就两格都有。
// 抽屉面：标签框（凹槽里插一张小卡：名字、日期、张数）+ 指扣；面上沿露出几张卡的顶边，卡越多露得越多；有新卡的标签角上一颗小点。
// 点抽屉面 = 拉开：柜子底下滑出这格的内里（凹下去的槽，卡照原来的卡面排），同时只开一格；空抽屉拉不开，标签写"空"。
// 为什么内里放在柜子底下而不是插在那一排后面：抽屉只有 4–5 格，1280 和 1920 都排成一排，柜子始终完整，眼睛不用跳。
// 顶上一行小记录"昨晚整理"：AI 昨晚摆了几张、去了哪几块，点开能逐张撤回（撤回的卡回到"昨天"那格）。
// 导入（inbox.md 第 5 节）：右上"导入"选文件，或把文件拖到窗口上；进度行 + 卡一张张出现在"今天"那格，还在取文字的写"取文字"。
// 截图：&g=topic 主题，&last=1 展开昨晚整理，&open=1 拉开第 2 格（昨天），&m=drop 拖进来的蒙层，&m=importing 导入中。
// 收集盒里也可以有白板（主人 2026-11-26）：读书页右边那块摘录白板一建就在这里（一本书一块），整理时整块挪到某个区域、成一张文件夹卡；
//   卡面 = 一张小白板缩略（摘录卡的位置）+ 书名 + 张数，点开回到那本书的阅读页。
// 白板底部托盘（v3-tray.js）用同一份数据和同一个卡面：window.inboxJ。
(() => {
  const ORGANIZE_AT = '23:00';
  const OPEN_DAYS = 3;             // 时间视图里单独一格的天数（今天、昨天、前天）；更早的合成一格
  const COL = 340, GAP = 28, MAX_COLS = 3;   // 抽屉里卡列宽固定（同以前），列数按窗口取 1–3
  // 柜子的数：PAD 柜子内边距；FRONT_MIN 抽屉面最窄（再窄就换行）、GAP_F 抽屉面间距；FRONT_H 抽屉面高；
  // PEEK_MAX 面上最多露几张卡顶，PEEK_STEP 每张往上错开多少；SLIDE 拉开时长；STAGGER "都照建议放好"一张张飞走的间隔
  const CAB = { PAD: 22, FRONT_MIN: 150, GAP_F: 14, FRONT_H: 106, PEEK_MAX: 5, PEEK_STEP: 3, SLIDE: 300, STAGGER: 70 };
  const IMPORT_TICK = 280;         // 演示：每张卡出现的间隔（ms）
  const EXTRACT_MS = 1400;         // 演示：最后一张出现后多久取完文字、进度行收起
  const WAVE_BARS = 34;            // 语音条的竖线数：一张卡宽里排得下、又看得出起伏
  const WAVE_SEED = 7;             // 波形固定种子，截图可复现

  // 区域：名字和颜色跟白板的框一致（颜色用全彩那一版，同框名前的小页签）；f = 白板上那块框的 id（托盘放卡时用）
  const R = {
    read: ['读书 · 置身事内', '--v-violet'],
    write: ['写作 · 年终长文', '--v-lime'],
    work: ['工作 · 第四季度', '--v-teal'],
    idea: ['灵感', '--v-coral'],
    run: ['健康 · 跑步', '--v-green'],
    course: ['课程 · 设计心理学', '--v-sky'],
    home: ['小屋改造', '--v-sun'],
  };
  // 天：下标就是卡的 d
  const DAYS = [['今天', '11 月 25 日'], ['昨天', '11 月 24 日'], ['11 月 23 日', '周一'], ['11 月 21 日', '周六'], ['11 月 18 日', '周二']];
  const TOPICS = [['city', '城市与财政'], ['essay', '年终长文'], ['run', '跑步'], ['design', '设计与工具']];
  // 演示数据：k = 种类，t = 记录时间，to = AI 猜的去处，tp = AI 给的主题（空 = 未归类）
  const ITEMS = [
    { d: 0, k: 'board', t: '15:20', to: 'read', tp: ['city'], tt: '置身事内', n: 3, kids: ['土地财政是发动机', '城投债为什么最难算', '土地出让金 2010–2020'], go: '?s=read&v=j&m=book' },
    { d: 0, k: 'note', t: '刚才', to: 'read', tp: [], tt: '周六去旧书市', bd: '文庙那边每周六早上有旧书摊，七点开始，九点以后好书就没了。', isNew: true },
    { d: 0, k: 'voice', t: '18:40', to: 'write', tp: ['essay'], len: '0:42', bd: '转折那段，也许不写搬家，写把钥匙交出去的那一下。' },
    { d: 0, k: 'chat', t: '14:05', to: 'work', tp: [], bd: '访谈加一问：你上次整理笔记是什么时候？' },
    { d: 0, k: 'todo', t: '09:30', to: 'run', tp: ['run'], bd: '周四前把跑鞋送去换底' },
    { d: 1, k: 'photo', t: '17:20', to: 'idea', tp: [], ph: 'street', cap: '雨后的梧桐', d2: '11.24' },
    { d: 1, k: 'link', t: '21:10', to: 'course', tp: ['design', 'essay'], tt: '为什么卡片笔记总是越记越乱', src: 'sspai.com' },
    { d: 1, k: 'file', t: '10:02', to: 'read', tp: ['city'], tt: '土地出让金 2010–2020.png', size: '284 KB' },
    { d: 2, k: 'note', t: '22:15', to: 'read', tp: ['city'], tt: '城投债和土地财政是一件事吗', bd: '一个是借钱，一个是还钱的来源，第 6 章再看一遍。' },
    { d: 2, k: 'todo', t: '08:50', to: 'idea', tp: [], bd: '给阿青寄钢笔字帖' },
    { d: 3, k: 'note', t: '19:30', to: 'run', tp: ['run'], tt: '膝盖疼先停两天', bd: '下坡太快，周一再试 3 公里。' },
    { d: 3, k: 'link', t: '12:04', to: 'read', tp: ['city'], tt: '路网密度和街道活力', src: 'thepaper.cn' },
    { d: 4, k: 'photo', t: '16:40', to: 'home', tp: [], ph: 'room', cap: '吊柜尺寸量好了', d2: '11.18' },
  ];
  // 昨晚 AI 摆好的（有把握的那些）：标题 + 去处；撤回一张 = 它回到收集盒（昨天那组）
  const LAST = [
    { tt: '土地财政是发动机', to: 'read' }, { tt: '债务与风险', to: 'read' }, { tt: '图书馆三楼', to: 'read' },
    { tt: '开头：从一张旧车票写起', to: 'write' }, { tt: '结构：三段一转折', to: 'write' }, { tt: '访谈 5 位用户', to: 'work' },
  ];
  const LAST_AT = '昨晚 23:02';
  // &m=importing 的演示：已导进来的三张（最新的还在取文字）+ 一次大批导入的进度
  const IMPORTED = [
    { d: 0, k: 'pdf', t: '刚才', tp: [], isNew: true, tt: '地方债务报告 2023.pdf', size: '42 页 · 3.1 MB', ex: true },
    { d: 0, k: 'note', t: '刚才', tp: [], isNew: true, tt: '读书摘录 · 第五章', bd: '标签、双链、图片都跟着进来了。' },
    { d: 0, k: 'file', t: '刚才', tp: [], isNew: true, tt: '城投债规模.png', size: '196 KB' },
  ];
  const KIND_ICON = { note: 'note', voice: 'mic', chat: 'chat', todo: 'edit', photo: 'img', link: 'clip', file: 'img', pdf: 'note', board: 'board' };
  const svg = (d) => `<svg class="ico" viewBox="0 0 24 24">${d}</svg>`;
  const I_IN = svg('<path d="M12 4v11M7.5 10.5L12 15l4.5-4.5M5 14v4.5c0 .8.7 1.5 1.5 1.5h11c.8 0 1.5-.7 1.5-1.5V14"/>');
  const I_UNDO = svg('<path d="M9 7L5 11l4 4"/><path d="M5 11h9a5 5 0 0 1 0 10h-2"/>');
  const I_DOWN = svg('<path d="M7 10l5 5 5-5"/>');
  const I_OK = svg('<path d="M5 12.5l4.5 4.5L19 7.5"/>');

  // 去处（AI 猜的）：空心色签 + 浅墨区域名；它本身就是"照建议放过去"的按钮
  const tab = (id) => `<i style="--rv:var(${R[id][1]})"></i>${R[id][0]}`;
  const guess = (id) => `<button class="guess" data-ok>${tab(id)}</button>`;
  const where = (n) => n.ex ? '<span class="im-ex"><i></i>取文字</span>' : n.to ? guess(n.to) : '';
  const meta = (n) => `<div class="mt">${ic(KIND_ICON[n.k])}<span>${n.t}</span><span class="sp"></span>${where(n)}</div>`;

  function wave() {
    let x = WAVE_SEED;
    const r = () => ((x = (x * 16807) % 2147483647) / 2147483647);
    return Array.from({ length: WAVE_BARS }, (_, i) => `<i style="height:${Math.round(18 + 70 * r() * Math.sin(Math.PI * (i + 1) / (WAVE_BARS + 1)))}%"></i>`).join('');
  }
  // 附件缩略图：图片 = 一张小柱状图；PDF = 一页纸上几行字
  const chartThumb = () => `<svg viewBox="0 0 64 48"><rect width="64" height="48" fill="var(--inset)"/>${[14, 20, 26, 31, 24, 34, 40].map((h, i) => `<rect x="${7 + i * 7.4}" y="${42 - h}" width="4.4" height="${h}" rx="1" fill="${i === 6 ? 'var(--v-violet)' : 'var(--ink-4)'}"/>`).join('')}</svg>`;
  const pageThumb = () => `<svg viewBox="0 0 64 48"><rect width="64" height="48" fill="var(--inset)"/><rect x="18" y="5" width="28" height="38" rx="2" fill="var(--face)"/>${[11, 16, 21, 26, 31].map((y, i) => `<rect x="22" y="${y}" width="${i === 4 ? 12 : 20}" height="2" rx="1" fill="var(--ink-4)"/>`).join('')}</svg>`;

  // 小白板：桌面色底上几张白卡（第一张带书的颜色细条），像从远处看那块白板
  const boardThumb = () => `<svg viewBox="0 0 300 120" preserveAspectRatio="xMidYMid slice"><rect width="300" height="120" fill="var(--inset)"/>${[[24, 22, 92, 44, 1], [130, 16, 76, 58], [220, 30, 58, 40], [40, 76, 70, 30], [124, 84, 88, 24]].map(([x, y, w, h, c]) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="5" fill="var(--face)"/>${c ? `<rect x="${x + 8}" y="${y + 9}" width="22" height="4" rx="2" fill="var(--v-violet)"/>` : `<rect x="${x + 8}" y="${y + 9}" width="${w * .5}" height="3" rx="1.5" fill="var(--ink-4)"/>`}`).join('')}</svg>`;

  // 卡面：每种一个画法，外壳（卡纸、角注、点开）共用
  const BODY = {
    note: (n) => `<div class="tt">${n.tt}</div><div class="bd">${n.bd}</div>`,
    voice: (n) => `<div class="wv"><span class="play"><svg viewBox="0 0 24 24"><path d="M9 7l8 5-8 5z" fill="currentColor"/></svg></span><span class="bars">${wave()}</span><span class="len">${n.len}</span></div><div class="bd">${n.bd}</div>`,
    chat: (n) => `<div class="bd big">${n.bd}</div>`,
    todo: (n) => `<div class="td"><i></i><span>${n.bd}</span></div>`,
    photo: (n) => `<div class="ph">${photo(n.ph)}</div><div class="cap">${n.cap}</div>`,
    link: (n) => `<div class="tt sm">${n.tt}</div><div class="src">${n.src}</div>`,
    file: (n) => `<div class="fl"><span class="th">${chartThumb()}</span><span><b>${n.tt}</b><small>${n.size}</small></span></div>`,
    board: (n) => `<div class="bdv">${boardThumb()}</div><div class="tt">${n.tt}<span class="bn">${n.n} 张</span></div>`,
    pdf: (n) => `<div class="fl"><span class="th">${pageThumb()}</span><span><b>${n.tt}</b><small>${n.size}</small></span></div>`,
  };
  const card = (n) => `<div class="ic k-${n.k}${n.fresh ? ' im-new' : ''}" data-i="${ITEMS.indexOf(n)}">${n.k === 'photo' ? BODY.photo(n) + meta(n) : meta(n) + BODY[n.k](n)}</div>`;

  // 视图状态。open = 拉开的那格（键），slide = 这次画要不要放拉开的动画（只在换格那一下放，别的重画不放）
  let view = 'time', open = null, slide = false, lastOpen = false, prog = null, timer = 0;   // 初值在 SCREENS.inbox 里按网址设（Q 在主脚本里，本文件加载时还没有）

  // 抽屉：k 键、name 标签名、sub 标签第二行（日期 / 星期）、items 里面的卡
  function drawers() {
    if (view === 'topic') return [{ k: 'none', name: '未归类', items: ITEMS.filter((n) => !n.tp.length) }, ...TOPICS.map(([k, name]) => ({ k, name, items: ITEMS.filter((n) => n.tp.includes(k)) }))];
    return [...DAYS.slice(0, OPEN_DAYS).map(([name, sub], d) => ({ k: `d${d}`, name, sub, items: ITEMS.filter((n) => n.d === d) })),
      { k: 'old', name: '更早', sub: `${DAYS.at(-1)[0]}起`, items: ITEMS.filter((n) => n.d >= OPEN_DAYS) }];
  }
  const count = (dr) => `${dr.sub ? `${dr.sub} · ` : ''}${dr.items.length} 张`;

  // 抽屉面：先画露出来的卡顶（远的先画、在上；每张带它去处的小色签，像目录卡的导卡），再画面板盖住它们的下半截
  function front(dr) {
    const n = dr.items.length, pk = dr.items.slice(0, CAB.PEEK_MAX);
    const peeks = pk.map((it, i) => `<i style="--d:${pk.length - 1 - i};--x:${12 + ((i * 29) % 64)}%${it.to ? `;--rv:var(${R[it.to][1]})` : ''}"></i>`).reverse().join('');
    const dot = dr.items.some((x) => x.isNew) ? '<i class="cb-dot"></i>' : '';
    return `<button class="cb-f${dr.k === open && n ? ' on' : ''}" data-k="${dr.k}"${n ? '' : ' disabled'}><span class="cb-pk">${peeks}</span>
      <span class="cb-face"><span class="cb-lb"><span class="cb-lc"><b>${dr.name}${n ? `<em>${n}</em>` : ''}</b>${n ? (dr.sub ? `<small>${dr.sub}</small>` : '') : '<small>空</small>'}</span>${dot}</span><span class="cb-pull"></span></span></button>`;
  }
  // 拉开的内里：一行抽屉名 + "都照建议放好"（这格里有建议的才出），下面卡照原来的列排
  const inside = (dr) => `<div class="cb-in${slide ? ' in' : ''}"><div class="cb-hd"><b>${dr.name}</b><span>${count(dr)}</span><span class="sp"></span>
      ${dr.items.some((n) => n.to) ? `<button class="go cb-all">${I_OK}<span>都照建议放好</span></button>` : ''}</div><div class="cards">${dr.items.map(card).join('')}</div></div>`;
  function cabinet(inner) {
    const ds = drawers(), cur = ds.find((d) => d.k === open && d.items.length);
    const fit = Math.max(1, Math.floor((inner + CAB.GAP_F) / (CAB.FRONT_MIN + CAB.GAP_F))), per = Math.ceil(ds.length / Math.ceil(ds.length / fit));
    return `<div class="cb${slide ? ' in' : ''}"><div class="cb-row" style="--per:${per}">${ds.map(front).join('')}</div>${cur ? inside(cur) : ''}</div>`;
  }

  // 昨晚整理：一行小记录（张数 + 每块几张），点开逐张撤回
  function last() {
    if (!LAST.length) return '';
    const per = Object.entries(LAST.reduce((m, n) => ((m[n.to] = (m[n.to] || 0) + 1), m), {}));
    const chips = per.map(([id, c]) => `<span class="lst-c"><i style="background:var(${R[id][1]})"></i>${R[id][0].split(' · ')[0]} ${c}</span>`).join('');
    const rows = LAST.map((n, i) => `<div class="lst-r"><span class="lst-t">${n.tt}</span><span class="lst-c"><i style="background:var(${R[n.to][1]})"></i>${R[n.to][0]}</span><button class="lst-u" data-u="${i}">${I_UNDO}</button></div>`).join('');
    return `<div class="lst${lastOpen ? ' on' : ''}"><button class="lst-h">${ic('bolt')}<span>${LAST_AT}</span><b>放好 ${LAST.length} 张</b>${chips}<span class="sp"></span>${I_DOWN}</button><div class="lst-b">${rows}</div></div>`;
  }

  const header = () => `<header class="hd"><h2>收集盒</h2><span class="n">${ITEMS.length}</span>
      <div class="vw"><button class="${view === 'time' ? 'on' : ''}" data-v="time">时间</button><button class="${view === 'topic' ? 'on' : ''}" data-v="topic">主题</button></div><span class="sp"></span>
      <button class="go im-btn">${I_IN}<span>导入</span></button><input class="im-file" type="file" multiple hidden>
      <span class="when"><i></i>今晚 ${ORGANIZE_AT}</span><button class="go">${ic('bolt')}<span>现在整理</span></button></header>`;
  // 进度行：只显示状态 —— 导入 n / 总数、一条细进度、×（停在当前批之后，已建的卡留下）
  const progress = (p) => p ? `<div class="im-pg"><span>导入</span><span class="im-num"><b>${p.done.toLocaleString()}</b> / ${p.total.toLocaleString()}</span><span class="im-track"><i style="width:${(p.done / p.total) * 100}%"></i></span><button class="im-x">${ic('x')}</button></div>` : '';

  // 点开：同白板的卡，进沉浸编辑页；路径一律是"收集盒"（还没归位）
  function show(n) {
    if (n.go) return (location.search = n.go);   // 白板：回到它所在的那一页
    const sheet = n.isNew ? pageJ(true) : pageJ(false, { tt: n.tt || n.cap || n.bd, bd: n.tt ? n.bd || n.src || '' : '', ph: n.ph, cap: n.cap, d: n.d2 });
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
  // 照建议放过去：卡朝右上飞走、淡出，然后从收集盒里拿掉。一张或一串（"都照建议放好"：一张张错开飞，最后一张落地才重画）
  function accept(els) {
    const ns = els.map((el) => ITEMS[el.dataset.i]);
    els.forEach((el, i) => { el.style.animationDelay = `${i * CAB.STAGGER}ms`; el.classList.add('im-go'); });
    els.at(-1)?.addEventListener('animationend', () => { ns.forEach(take); render(); }, { once: true });
  }
  const take = (n) => { const i = ITEMS.indexOf(n); if (i >= 0) ITEMS.splice(i, 1); };
  // 拉开 / 推回一格：开着的那格先推回去（短退场），再画新的那格滑出来；点开着的那格 = 推回去
  function toggle(box, k) {
    const next = open === k ? null : k, d = box.querySelector('.cb-in');
    const go = () => { open = next; slide = !!next; render(); };
    if (!d) return go();
    d.classList.add('out');
    d.addEventListener('animationend', (e) => e.target === d && go());   // 里面的卡也有动画，冒上来的不算
  }

  function render() {
    const m = $('main'), w = m.clientWidth - 64 - 2 * CAB.PAD;
    const top = m.querySelector('.ibx')?.scrollTop || 0;
    const cols = Math.max(1, Math.min(MAX_COLS, Math.floor((w + GAP) / (COL + GAP))));
    const v = Object.entries({ col: COL, gap: GAP, pad: CAB.PAD, gapf: CAB.GAP_F, fh: CAB.FRONT_H, step: CAB.PEEK_STEP, peek: CAB.PEEK_MAX * CAB.PEEK_STEP, slide: CAB.SLIDE }).map(([k, x]) => `--${k}:${x}${k === 'slide' ? 'ms' : 'px'}`).join(';');
    m.innerHTML = `<div class="ibx" style="${v};--n:${cols}">${header()}${progress(prog)}${last()}${cabinet(cols * COL + (cols - 1) * GAP)}</div>`;
    const box = m.querySelector('.ibx');
    box.scrollTop = top;
    ITEMS.forEach((n) => delete n.fresh);   // 进场动画只放出现的那一次
    slide = false;
    box.addEventListener('click', (e) => {
      const t = e.target, c = t.closest('.ic'), n = c && ITEMS[c.dataset.i];
      if (t.closest('[data-ok]')) return accept([c]);
      if (c) return show(n);
      const f = t.closest('.cb-f');
      if (f) return f.disabled || toggle(box, f.dataset.k);
      if (t.closest('.cb-all')) return accept([...box.querySelectorAll('.cb-in .ic')].filter((el) => ITEMS[el.dataset.i].to));
      const v = t.closest('.vw button');
      if (v && v.dataset.v !== view) { view = v.dataset.v; open = drawers()[0].k; return render(); }
      const u = t.closest('.lst-u');
      if (u) { const [x] = LAST.splice(+u.dataset.u, 1), at = ITEMS.findIndex((n) => n.d >= 1); ITEMS.splice(at < 0 ? ITEMS.length : at, 0, { d: 1, k: 'note', t: '23:02', to: x.to, tp: [], tt: x.tt, bd: '', fresh: true, isNew: true }); return render(); }
      if (t.closest('.lst-h')) { lastOpen = !lastOpen; box.querySelector('.lst').classList.toggle('on', lastOpen); }
    });
    const file = box.querySelector('.im-file');
    box.querySelector('.im-btn').addEventListener('click', () => file.click());
    file.addEventListener('change', () => run(file.files));
    box.querySelector('.im-x')?.addEventListener('click', () => { clearInterval(timer); prog = null; render(); });
  }

  // 导入演示：文件一张张进今天顶上；图片、PDF 先标"取文字"，最后一起取完
  const kind = (name) => /\.pdf$/i.test(name) ? 'pdf' : /\.(png|jpe?g|gif|webp|heic)$/i.test(name) ? 'file' : 'note';
  const size = (b) => b > 1 << 20 ? `${(b / (1 << 20)).toFixed(1)} MB` : `${Math.max(1, Math.round(b / 1024))} KB`;
  function run(files) {
    const items = [...files].map((f) => {
      const k = kind(f.name), base = { d: 0, k, t: '刚才', tp: [], isNew: true };
      return k === 'note' ? { ...base, tt: f.name.replace(/\.[^.]+$/, ''), bd: '' } : { ...base, tt: f.name, size: size(f.size), ex: true };
    });
    if (!items.length) return;
    clearInterval(timer);
    prog = { done: 0, total: items.length };
    timer = setInterval(() => {
      ITEMS.unshift({ ...items[prog.done], fresh: true });
      if (++prog.done === prog.total) {
        clearInterval(timer);
        setTimeout(() => { ITEMS.forEach((n) => delete n.ex); prog = null; render(); }, EXTRACT_MS);
      }
      render();
    }, IMPORT_TICK);
  }

  // 把文件拖到窗口上：任何 j 屏都接，拖着文件时才出蒙层。不在收集盒时放下先换到收集盒（样张换屏带不走文件，只演示导入中）
  const hasFiles = (e) => [...(e.dataTransfer?.types || [])].includes('Files');
  function veil(n) {
    if (document.querySelector('.im-drop')) return;
    document.body.insertAdjacentHTML('beforeend', `<div class="im-drop"><div class="im-zone"><span class="im-ring">${ic('inbox')}</span><b>放进收集盒</b>${n ? `<small>${n} 个文件</small>` : ''}</div></div>`);
  }
  const unveil = () => document.querySelector('.im-drop')?.remove();
  addEventListener('dragover', (e) => { if (PJ && hasFiles(e)) { e.preventDefault(); veil(); } });
  addEventListener('dragleave', (e) => { if (!e.relatedTarget) unveil(); });
  addEventListener('drop', (e) => {
    if (!PJ || !hasFiles(e)) return;
    e.preventDefault();
    unveil();
    if (S === 'inbox') run(e.dataTransfer.files);
    else location.search = '?s=inbox&v=j&m=importing';
  });

  // 给白板托盘用：同一份数据、同一个卡面、同一个"拿掉"
  window.inboxJ = { items: ITEMS, regions: R, card, take };

  SCREENS.inbox = () => {
    const m = Q.get('m');
    view = Q.get('g') === 'topic' ? 'topic' : 'time';
    lastOpen = !!Q.get('last');
    open = (drawers()[+Q.get('open') || 0] || drawers()[0]).k;   // 默认拉开第一格（今天 / 未归类）
    if (m === 'importing') { ITEMS.unshift(...IMPORTED); prog = { done: 120, total: 3400 }; }
    render();
    addEventListener('resize', () => S === 'inbox' && render());
    if (m === 'drop') veil(3);
  };
})();
