// j 的日程屏（s=plan&v=j）。画进 #main（导航和对话栏留着）；样式在 v3-plan.css，只用 material.css 的 body.vj 令牌。
// 两个视图，顶行开关切换：四象限（默认，目标 + 短期卡）和本周（&m=week，周历）。四象限部分在文件后半（MX_ 开头）。
// 周历分工：数据（事件、区域）→ 排道（同一天重叠的并排）→ 画（只写 CSS 变量，位置由 CSS 从变量算）→ 拖（改数据，重写变量）。
// 时间一律用"当天第几分钟"，换算成像素只在 CSS 里做一次（--mpx = 每分钟多少像素）。

const PL = {
  H0: 8, H1: 22,          // 可见时段 8:00–22:00
  SNAP: 15,               // 拖动、拉长都吸到 15 分钟
  MIN_HOUR_PX: 40,        // 一小时最少 40px（一小时的块要放得下标题 + 时间两行）；窗口高了就按内容撑满
  NOW: 15 * 60 + 40,      // 现在 15:40 —— 样张取白天时刻，好让线落在可见时段里（真程序取系统时间）
  TODAY: 2,               // 周三
  DRAG_START_PX: 3,       // 按下后移动超过 3px 才算拖，否则算点开
  TWO_LINE_PX: 38,        // 块矮于 38px（放不下标题 + 时间两行）就并成一行；按像素判断，窗口高了同样 45 分钟也能排两行
  PAD: 10,                // 格子上下各留 10px，首尾的钟点字不被裁
  NOW_CLEAR: 25,          // 现在的时间签前后 25 分钟内的钟点字让开
  WEEK: { y: 2026, m: 11, d0: 23 },
};
// 区域色 = 白板区域的色。健康取青柠和青绿的中间色：纯青柠已给了写作，旧的 --mint 在白面上太淡、细条看不见
const PL_REGION = { 读书: 'var(--v-violet)', 写作: 'var(--v-lime)', 工作: 'var(--v-teal)', 灵感: 'var(--v-coral)', 健康: 'color-mix(in srgb,var(--v-lime),var(--v-teal))', 课程: 'var(--v-sky)', 日语: 'var(--v-sky)', 小屋: 'var(--v-sun)' };
const plH = (h, m = 0) => h * 60 + m;
// 事件：d = 周几（0 = 周一），s / e = 分钟。标题都是白板上已有的卡。
const PL_EVENTS = [
  { t: '读《置身事内》第 3 章', r: '读书', d: 0, s: plH(9), e: plH(10, 30) },
  { t: '年终长文 写开头', r: '写作', d: 0, s: plH(14), e: plH(16) },
  { t: '设计心理学 课', r: '课程', d: 1, s: plH(10), e: plH(11, 30) },
  { t: '跑步 5 公里', r: '健康', d: 1, s: plH(19), e: plH(19, 45) },
  { t: '访谈 5 位用户', r: '工作', d: 2, s: plH(9, 30), e: plH(11) },
  { t: '雨后的梧桐', r: '灵感', d: 2, s: plH(13), e: plH(13, 30) },
  { t: '读《置身事内》第 4 章', r: '读书', d: 2, s: plH(14), e: plH(15, 30) },
  { t: '跑步 5 公里', r: '健康', d: 2, s: plH(19, 30), e: plH(20, 15) },
  { t: '设计心理学 课', r: '课程', d: 3, s: plH(10), e: plH(11, 30) },
  { t: '年终长文 写第二段', r: '写作', d: 3, s: plH(15), e: plH(17) },
  { t: '发布 0.3 版本', r: '工作', d: 4, s: plH(10), e: plH(12) },
  { t: '访谈 5 位用户', r: '工作', d: 4, s: plH(14, 30), e: plH(15, 30) },
  { t: '小屋：量厨房吊柜', r: '小屋', d: 5, s: plH(10), e: plH(11, 30) },
  { t: '跑步 5 公里', r: '健康', d: 6, s: plH(8, 30), e: plH(9, 15) },
  { t: '读《置身事内》第 5 章', r: '读书', d: 6, s: plH(20), e: plH(21, 30) },
];
// 待安排：没有时间的卡，拖到格子上就成了事件（时长是它自带的估计）
const PL_TODO = [
  { t: '整理竞品笔记', r: '工作', dur: 60 },
  { t: '债务与风险', r: '读书', dur: 45 },
  { t: '结构：三段一转折', r: '写作', dur: 90 },
];

const plClock = (m) => `${String(Math.floor(m / 60)).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`;
const plSpan = (ev) => `${plClock(ev.s)}–${plClock(ev.e)}`;
const plSnap = (m) => Math.round(m / PL.SNAP) * PL.SNAP;
const plClamp = (v, a, b) => Math.min(b, Math.max(a, v));

/* 排道：一天里互相重叠的事件分成一簇，簇里按开始时间依次放进第一条空着的道；簇宽 = 道数。
   道不是平分列宽（1280 下一列才 127px，平分后字竖着排），而是错开叠放：第 k 道左边让出 k/(道数+1) 列宽，后开始的压在上面，
   前一个的标题在上方露着。 */
function plLanes(events) {
  for (let d = 0; d < 7; d++) {
    const day = events.filter((ev) => ev.d === d).sort((a, b) => a.s - b.s || b.e - a.e);
    let cluster = [], ends = [], clusterEnd = -1;
    const close = () => cluster.forEach((ev) => (ev.lanes = ends.length));
    for (const ev of day) {
      if (ev.s >= clusterEnd) { close(); cluster = []; ends = []; }
      let lane = ends.findIndex((end) => end <= ev.s);
      if (lane < 0) lane = ends.push(0) - 1;
      ends[lane] = ev.e; ev.lane = lane; cluster.push(ev);
      clusterEnd = Math.max(clusterEnd, ev.e);
    }
    close();
  }
}

/* 画一个事件块：位置全在 CSS 变量里，拖动时只改变量 */
function plBlockHtml(ev, i) {
  return `<div class="sch-ev" data-i="${i}" style="--rv:${PL_REGION[ev.r]}"><b></b><span></span><i class="sch-grip"></i></div>`;
}
function plPlace(el, ev) {
  const st = el.style;
  st.setProperty('--d', ev.d); st.setProperty('--s', ev.s); st.setProperty('--e', ev.e);
  st.setProperty('--lane', ev.lane ?? 0); st.setProperty('--lanes', ev.lanes ?? 1);
  const mpx = parseFloat(el.closest('.sch-grid').style.getPropertyValue('--mpx'));
  el.classList.toggle('sch-short', (ev.e - ev.s) * mpx < PL.TWO_LINE_PX);
  el.querySelector('b').textContent = ev.t;
  el.querySelector('span').textContent = plSpan(ev);
}
function plPlaceAll(root, events) {
  plLanes(events);
  root.querySelectorAll('.sch-ev').forEach((el) => plPlace(el, events[el.dataset.i]));
}

/* 格子高度：一小时 = 可用高度 / 小时数，但不少于 MIN_HOUR_PX（少于时格子自己滚动） */
function plFit(grid) {
  const hours = PL.H1 - PL.H0;
  const hourPx = Math.max(PL.MIN_HOUR_PX, (grid.clientHeight - 2 * PL.PAD) / hours);
  grid.style.setProperty('--mpx', `${hourPx / 60}px`);
  grid.style.setProperty('--pad', `${PL.PAD}px`);
}

/* 拖：pointer 事件。mode = move（整块，可跨天）或 size（底边）。数据先改，再重写变量。 */
function plDrag(root, events, el, e0, mode, grab = 0) {
  const lay = root.querySelector('.sch-lay'), grid = root.querySelector('.sch-grid');
  const ev = events[el.dataset.i], from = { d: ev.d, s: ev.s, e: ev.e };
  const mpx = parseFloat(grid.style.getPropertyValue('--mpx'));
  const toMin = (y) => (y - lay.getBoundingClientRect().top) / mpx + plH(PL.H0);
  let moved = mode === 'drop';
  el.setPointerCapture(e0.pointerId);
  const move = (e) => {
    if (!moved && Math.hypot(e.clientX - e0.clientX, e.clientY - e0.clientY) < PL.DRAG_START_PX) return;
    moved = true; el.classList.add('sch-lift'); root.classList.add('sch-dragging');
    if (mode === 'size') {
      ev.e = plClamp(plSnap(toMin(e.clientY)), ev.s + PL.SNAP, plH(PL.H1));
    } else {
      const r = lay.getBoundingClientRect(), dur = from.e - from.s;
      ev.d = plClamp(Math.floor(((e.clientX - r.left) / r.width) * 7), 0, 6);
      ev.s = plClamp(plSnap(toMin(e.clientY) - grab), plH(PL.H0), plH(PL.H1) - dur);
      ev.e = ev.s + dur;
    }
    ev.lane = 0; ev.lanes = 1;   // 拖着的块占满一列，落下后再排道
    plPlace(el, ev);
  };
  const up = () => {
    el.removeEventListener('pointermove', move);
    el.classList.remove('sch-lift'); root.classList.remove('sch-dragging');
    plPlaceAll(root, events);
  };
  el.addEventListener('pointermove', move);
  el.addEventListener('pointerup', up, { once: true });
  el.addEventListener('pointercancel', up, { once: true });
  return { move, el };
}

/* 待安排拖进格子：先生成一个事件块跟着指针，再交给同一套 move 拖法；落在格子外就退回列表。 */
function plFromTodo(root, events, chip, e0) {
  const item = PL_TODO[chip.dataset.t];
  const ev = { t: item.t, r: item.r, d: PL.TODAY, s: plH(PL.H0), e: plH(PL.H0) + item.dur };
  const i = events.push(ev) - 1;
  root.querySelector('.sch-lay').insertAdjacentHTML('beforeend', plBlockHtml(ev, i));
  const el = root.querySelector(`.sch-ev[data-i="${i}"]`);
  chip.classList.add('sch-gone');
  const { move } = plDrag(root, events, el, e0, 'drop', item.dur / 2);
  move(e0);
  el.addEventListener('pointerup', (e) => {
    const r = root.querySelector('.sch-grid').getBoundingClientRect();
    const inside = e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
    if (inside) return chip.remove();
    el.remove(); events[i] = { d: -1, s: 0, e: 0 }; chip.classList.remove('sch-gone');   // 占位，保持 data-i 下标不乱
  }, { once: true });
}

/* ───── 两个视图共用的顶行 ───── */
const PL_VIEWS = { mx: '四象限', week: '本周' };
function plSwitchHtml(on) {
  return `<div class="sch-seg">${Object.entries(PL_VIEWS).map(([k, n]) => `<div class="${k === on ? 'sch-on' : ''}" data-view="${k}">${n}</div>`).join('')}</div>`;
}
function plHeadHtml(view, title, middle, right) {
  return `<div class="sch-hd"><h2>${title}</h2>${plSwitchHtml(view)}${middle}<div class="sch-sp"></div>${right}<div class="sch-btn">${ic('plus')}</div></div>`;
}

/* ───── 本周视图 ───── */
function plWeekHeadHtml() {
  const { m, d0 } = PL.WEEK;
  const todo = PL_TODO.map((it, k) => `<div class="sch-chip" data-t="${k}" style="--rv:${PL_REGION[it.r]}"><b>${it.t}</b><span>${it.dur} 分</span></div>`).join('');
  const nav = `<div class="sch-nav"><div class="sch-btn sch-prev">${ic('chev')}</div><div class="sch-btn">${ic('chev')}</div><div class="sch-btn sch-txt">今天</div></div>`;
  return plHeadHtml('week', `${m}月 ${d0}–${d0 + 6}日`, nav, `<div class="sch-todo"><small>待安排</small>${todo}</div>`);
}
function plDaysHtml() {
  const names = ['一', '二', '三', '四', '五', '六', '日'];
  return `<div class="sch-days"><i></i>${names.map((n, k) => `<div class="sch-day${k === PL.TODAY ? ' sch-today' : ''}"><b>${PL.WEEK.d0 + k}</b><span>周${n}</span></div>`).join('')}</div>`;
}
function plGridHtml(events) {
  const hours = Array.from({ length: PL.H1 - PL.H0 + 1 }, (_, k) => PL.H0 + k);
  return `<div class="sch-grid" style="--h0:${plH(PL.H0)};--h1:${plH(PL.H1)}"><div class="sch-inner">
    <div class="sch-gut">${hours.map((h) => `<span class="${Math.abs(plH(h) - PL.NOW) < PL.NOW_CLEAR ? 'sch-hide' : ''}" style="--s:${plH(h)}">${plClock(plH(h))}</span>`).join('')}
      <span class="sch-nt" style="--s:${PL.NOW}">${plClock(PL.NOW)}</span></div>
    <div class="sch-lay">
      ${hours.map((h) => `<i class="sch-hl" style="--s:${plH(h)}"></i>`).join('')}
      <i class="sch-col-today" style="--d:${PL.TODAY}"></i>
      <i class="sch-now" style="--d:${PL.TODAY};--s:${PL.NOW}"></i>
      ${events.map(plBlockHtml).join('')}
    </div></div></div>`;
}
function plWeek(root) {
  const events = PL_EVENTS.map((ev) => ({ ...ev }));
  root.innerHTML = `${plWeekHeadHtml()}${plDaysHtml()}${plGridHtml(events)}`;
  const grid = root.querySelector('.sch-grid');
  plFit(grid);
  plPlaceAll(root, events);
  const todo = root.querySelector('.sch-todo');
  new ResizeObserver(() => {
    plFit(grid); plPlaceAll(root, events);
    todo.classList.toggle('sch-over', todo.scrollWidth > todo.clientWidth);   // 只有真放不下时才淡出
  }).observe(root);   // 窗口变、对话栏收起都会改格子大小；宽度全是百分比，只有一小时的高度要重算
  root.querySelector('.sch-lay').addEventListener('pointerdown', (e) => {
    const el = e.target.closest('.sch-ev');
    if (!el || e.button !== 0) return;
    e.preventDefault();
    const mpx = parseFloat(grid.style.getPropertyValue('--mpx'));
    const grab = (e.clientY - el.getBoundingClientRect().top) / mpx;   // 抓在块里的哪一分钟，拖时保持不变
    plDrag(root, events, el, e, e.target.classList.contains('sch-grip') ? 'size' : 'move', grab);
  });
  root.querySelector('.sch-todo').addEventListener('pointerdown', (e) => {
    const chip = e.target.closest('.sch-chip');
    if (!chip || e.button !== 0) return;
    e.preventDefault();
    plFromTodo(root, events, chip, e);
  });
}

/* ───── 四象限视图 ─────
   三层目标：长期（今年）→ 中期（本月 / 本季，各属一个长期）→ 短期（四象限里的卡，各服务一个中期，也可以不属任何目标）。
   归属靠嵌套表达：中期目标是长期目标卡里的内嵌小块；颜色一路传下去（长期的区域色 = 中期进度条色 = 短期卡的细条色）。 */
const MX_LONG = [
  { id: 'w', t: '写完年终长文并发表', r: '写作', done: 35, of: 100, unit: '%' },
  { id: 'b', t: '读完 24 本书', r: '读书', done: 17, of: 24 },
  { id: 'r', t: '跑一场半马', r: '健康', done: 46, of: 100, unit: '%' },
  { id: 'j', t: '日语过 N3', r: '日语', done: 30, of: 100, unit: '%' },
  { id: 'k', t: '做出自己的知识工具', r: '工作', done: 2, of: 5 },
];
const MX_MID = [
  { id: 'w1', g: 'w', t: '年终长文 6,000 字', when: '11月', done: 3200, of: 6000, unit: '%' },
  { id: 'w2', g: 'w', t: '找三家投稿处', when: '12月', done: 1, of: 3 },
  { id: 'b1', g: 'b', t: '读完《置身事内》', when: '11月', done: 3, of: 8 },
  { id: 'b2', g: 'b', t: '本季写两篇书评', when: 'Q4', done: 1, of: 2 },
  { id: 'r1', g: 'r', t: '每周跑 3 次', when: '本月', done: 7, of: 12 },
  { id: 'r2', g: 'r', t: '月跑量 80 公里', when: '11月', done: 46, of: 80 },
  { id: 'j1', g: 'j', t: '完成 N3 模拟题 2 套', when: '12月', done: 0, of: 2 },
  { id: 'j2', g: 'j', t: '背完 N3 词汇', when: 'Q4', done: 620, of: 1500, unit: '%' },
  { id: 'k1', g: 'k', t: '发布 0.3 版本', when: '11月', done: 4, of: 6 },
  { id: 'k2', g: 'k', t: '访谈 20 位用户', when: 'Q4', done: 8, of: 20 },
];
// 四个象限按动作命名（马上做 / 排时间 / 顺手做 / 放一放），下标 = mxQuad 的返回值：0 右上、1 左上、2 右下、3 左下
const MX_QUADS = ['马上做', '排时间', '顺手做', '放一放'];
const MX = {
  PAD_X: 18, PAD_Y: 46,   // 坐标面的留白；上下 46 放象限名，卡不压到名字上
  GAP: 10,                // 初排时卡与卡之间至少留 10px
  SETTLE_ROUNDS: 6,       // 初排避让最多推 6 轮
};
// 短期卡：u = 紧急、v = 重要（0–1），就是它在坐标面上的位置
const MX_TASKS = [
  { t: '发布 0.3 版本', u: 0.92, v: 0.94, m: 'k1', at: '周五 10:00' },
  { t: '访谈 5 位用户', u: 0.74, v: 0.8, m: 'k2', at: '周五 14:30' },
  { t: '年终长文 写第二段', u: 0.6, v: 0.64, m: 'w1', at: '周四 15:00' },
  { t: '读《置身事内》第 4 章', u: 0.36, v: 0.9, m: 'b1', at: '周三 14:00' },
  { t: '跑步 5 公里', u: 0.12, v: 0.76, m: 'r1', at: '周三 19:30' },
  { t: 'N3 模拟题 第 1 套', u: 0.3, v: 0.62, m: 'j1' },
  { t: '书评提纲：置身事内', u: 0.04, v: 0.58, m: 'b2' },
  { t: '回复投稿邮件', u: 0.86, v: 0.36, m: 'w2', at: '周四' },
  { t: '整理竞品笔记', u: 0.62, v: 0.2, m: 'k2' },
  { t: '交房租', u: 0.96, v: 0.08, at: '周六' },
  { t: '整理相册', u: 0.28, v: 0.24 },
  { t: '换桌面壁纸', u: 0.06, v: 0.06 },
];
const mxMid = (id) => MX_MID.find((m) => m.id === id);
const mxColor = (midId) => (midId ? PL_REGION[MX_LONG.find((l) => l.id === mxMid(midId).g).r] : 'transparent');
const mxPct = (x) => `${Math.round((x.done / x.of) * 100)}%`;
const mxCount = (x) => (x.unit === '%' ? mxPct(x) : `${x.done.toLocaleString()}/${x.of.toLocaleString()}`);
// 进度行：细条 + 数（+ 期限）。数放在条的右边而不是标题旁，窄卡里标题能用满整行
const mxProg = (x, when = '') => `<div class="sch-prog"><i class="sch-bar"><i style="width:${mxPct(x)}"></i></i><em>${mxCount(x)}</em>${when && `<span>${when}</span>`}</div>`;

function mxGoalsHtml() {
  const mid = (m) => `<div class="sch-mid" data-m="${m.id}"><b>${m.t}</b>${mxProg(m, m.when)}</div>`;
  return `<div class="sch-goals">${MX_LONG.map((l) => `<div class="sch-goal" style="--rv:${PL_REGION[l.r]}">
    <div class="sch-long"><i class="sch-tag"></i><b>${l.t}</b></div>${mxProg(l)}
    ${MX_MID.filter((m) => m.g === l.id).map(mid).join('')}</div>`).join('')}</div>`;
}
// 短期卡：标题 + 一行（所属中期的小签 · 时间）。没归属的卡没有细条也没有小签
function mxCardInner(task) {
  const m = task.m && mxMid(task.m);
  return `<b>${task.t}</b><div class="sch-meta">${m ? `<span class="sch-for">${m.t}</span>` : ''}${task.at ? `<span class="sch-at">${task.at}</span>` : ''}</div>`;
}
function mxCardHtml(task, i) {
  return `<div class="sch-card" data-i="${i}" style="--rv:${mxColor(task.m)}">${mxCardInner(task)}</div>`;
}
/* 坐标面：一块面，两根轴在中间相交。横轴 = 紧急（左不急 → 右急），竖轴 = 重要（下不重要 → 上重要）。
   卡的位置就是它的优先级：u = 紧急 0–1，v = 重要 0–1；象限由卡的中心落在哪一边决定，不另存。
   位置换算：卡的左上角 = 内区左上 + (u, 1 - v) × (内区 − 卡大小)，所以 u、v 取 0 或 1 时卡正好贴着内区边，不会出界。 */
function mxPlaneHtml(tasks) {
  const corner = (q, cls) => `<div class="sch-qn ${cls}" data-q="${q}"><b>${MX_QUADS[q]}</b><span></span></div>`;
  return `<div class="sch-plane">
    <i class="sch-ax sch-ax-x"></i><i class="sch-ax sch-ax-y"></i>
    <span class="sch-al sch-al-l">不急</span><span class="sch-al sch-al-r">急</span>
    <span class="sch-al sch-al-t">重要</span><span class="sch-al sch-al-b">不重要</span>
    ${corner(0, 'sch-tr')}${corner(1, 'sch-tl')}${corner(2, 'sch-br')}${corner(3, 'sch-bl')}
    ${tasks.map(mxCardHtml).join('')}</div>`;
}
const mxQuad = (t) => (t.v >= 0.5 ? (t.u >= 0.5 ? 0 : 1) : (t.u >= 0.5 ? 2 : 3));
// 内区：面减去四周留白（上下留出象限名那一条）。返回换算用的尺寸
function mxBox(plane, card) {
  const { PAD_X, PAD_Y } = MX;
  return { x0: PAD_X, y0: PAD_Y, w: plane.clientWidth - 2 * PAD_X - card.offsetWidth, h: plane.clientHeight - 2 * PAD_Y - card.offsetHeight };
}
function mxPut(plane, card, t) {
  const b = mxBox(plane, card);
  card.style.left = `${b.x0 + t.u * b.w}px`;
  card.style.top = `${b.y0 + (1 - t.v) * b.h}px`;
}
function mxFromPx(plane, card, left, top, t) {
  const b = mxBox(plane, card);
  t.u = plClamp((left - b.x0) / b.w, 0, 1);
  t.v = plClamp(1 - (top - b.y0) / b.h, 0, 1);
}
/* 初排避让：按重要从高到低放，撞上已放好的卡就竖着推开（中心在下就往下推，在上就往上推），推几轮。
   只在第一次排时做；之后卡在哪由用户拖定，不再自动挪。 */
function mxSettle(plane, tasks) {
  const cards = [...plane.querySelectorAll('.sch-card')];
  const box = (c) => ({ l: c.offsetLeft, t: c.offsetTop, r: c.offsetLeft + c.offsetWidth, b: c.offsetTop + c.offsetHeight });
  for (let round = 0; round < MX.SETTLE_ROUNDS; round++) {
    let moved = false;
    cards.forEach((c, i) => cards.slice(0, i).forEach((o) => {
      const a = box(c), p = box(o), g = MX.GAP;
      if (a.l >= p.r + g || a.r + g <= p.l || a.t >= p.b + g || a.b + g <= p.t) return;
      const down = a.t + a.b >= p.t + p.b;   // 中心在下面就往下推，否则往上推
      mxFromPx(plane, c, a.l, down ? p.b + g : p.t - g - c.offsetHeight, tasks[c.dataset.i]);
      mxPut(plane, c, tasks[c.dataset.i]);
      moved = true;
    }));
    if (!moved) break;
  }
}
function mxCounts(root, tasks) {
  root.querySelectorAll('.sch-qn').forEach((n) => (n.querySelector('span').textContent = tasks.filter((t) => mxQuad(t) === +n.dataset.q).length));
}

/* 拖短期卡：在面上自由移动（连续，不吸附），浮起 e2；松手时位置换回 u、v，越过中线就换了象限（张数跟着变）。
   落在中期目标上 = 把卡挂到那个目标下（换细条色和小签），卡回原来的位置。 */
function mxDrag(root, tasks, card, e0) {
  const plane = root.querySelector('.sch-plane'), task = tasks[card.dataset.i];
  const from = { left: card.offsetLeft, top: card.offsetTop };
  let dragging = false, mid = null;
  const move = (e) => {
    if (!dragging && Math.hypot(e.clientX - e0.clientX, e.clientY - e0.clientY) < PL.DRAG_START_PX) return;
    dragging = true; card.classList.add('sch-lift'); root.classList.add('sch-dragging');
    card.style.left = `${from.left + e.clientX - e0.clientX}px`;
    card.style.top = `${from.top + e.clientY - e0.clientY}px`;
    mid?.classList.remove('sch-hot');
    mid = document.elementFromPoint(e.clientX, e.clientY)?.closest('.sch-mid');
    mid?.classList.add('sch-hot');
    if (!mid) { mxFromPx(plane, card, card.offsetLeft, card.offsetTop, task); mxCounts(root, tasks); }
  };
  const up = () => {
    card.removeEventListener('pointermove', move);
    if (!dragging) return;
    card.classList.remove('sch-lift'); root.classList.remove('sch-dragging');
    if (mid) {
      task.m = mid.dataset.m; mid.classList.remove('sch-hot');
      card.innerHTML = mxCardInner(task); card.style.setProperty('--rv', mxColor(task.m));
      mxFromPx(plane, card, from.left, from.top, task);
    }
    mxPut(plane, card, task);   // 拖出面外的卡被收回边上
    mxCounts(root, tasks);
  };
  card.setPointerCapture(e0.pointerId);
  card.addEventListener('pointermove', move);
  card.addEventListener('pointerup', up, { once: true });
  card.addEventListener('pointercancel', up, { once: true });
}
function plMatrix(root) {
  const tasks = MX_TASKS.map((t) => ({ ...t }));
  root.innerHTML = `${plHeadHtml('mx', '2026 · 11月', '', '')}${mxGoalsHtml()}${mxPlaneHtml(tasks)}`;
  const plane = root.querySelector('.sch-plane');
  const layout = () => plane.querySelectorAll('.sch-card').forEach((c) => mxPut(plane, c, tasks[c.dataset.i]));
  layout();
  mxSettle(plane, tasks);
  mxCounts(root, tasks);
  new ResizeObserver(layout).observe(plane);   // 窗口变、对话栏收起：按 u、v 重新换算，相对位置不变
  plane.addEventListener('pointerdown', (e) => {
    const card = e.target.closest('.sch-card');
    if (!card || e.button !== 0) return;
    e.preventDefault();
    mxDrag(root, tasks, card, e);
  });
}

/* ───── 入口：按 &m= 选视图；开关原地切换并改网址，不重载 ───── */
function plShow(main, view) {
  main.innerHTML = `<div class="sch sch-${view}"></div>`;
  const root = main.firstChild;
  (view === 'week' ? plWeek : plMatrix)(root);
  root.querySelector('.sch-seg').addEventListener('click', (e) => {
    const v = e.target.closest('[data-view]')?.dataset.view;
    if (!v || v === view) return;
    const q = new URLSearchParams(location.search);
    if (v === 'week') q.set('m', 'week'); else q.delete('m');
    history.replaceState(null, '', `?${q}`);
    plShow(main, v);
  });
}
SCREENS.plan = () => plShow($('main'), Q.get('m') === 'week' ? 'week' : 'mx');
