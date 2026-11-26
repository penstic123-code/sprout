// j 的日程屏（s=plan&v=j）。画进 #main（导航和对话栏留着）；样式在 v3-plan.css，只用 material.css 的 body.vj 令牌。
// 分工：数据（事件、区域）→ 排道（同一天重叠的并排）→ 画（只写 CSS 变量，位置由 CSS 从变量算）→ 拖（改数据，重写变量）。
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
const PL_REGION = { 读书: 'var(--v-violet)', 写作: 'var(--v-lime)', 工作: 'var(--v-teal)', 灵感: 'var(--v-coral)', 健康: 'color-mix(in srgb,var(--v-lime),var(--v-teal))', 课程: 'var(--v-sky)', 小屋: 'var(--v-sun)' };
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

function plHeadHtml() {
  const { m, d0 } = PL.WEEK;
  const todo = PL_TODO.map((it, k) => `<div class="sch-chip" data-t="${k}" style="--rv:${PL_REGION[it.r]}"><b>${it.t}</b><span>${it.dur} 分</span></div>`).join('');
  return `<div class="sch-hd">
    <h2>${m}月 ${d0}–${d0 + 6}日</h2>
    <div class="sch-nav"><div class="sch-btn sch-prev">${ic('chev')}</div><div class="sch-btn">${ic('chev')}</div><div class="sch-btn sch-txt">今天</div></div>
    <div class="sch-sp"></div>
    <div class="sch-todo"><small>待安排</small>${todo}</div>
    <div class="sch-btn">${ic('plus')}</div>
  </div>`;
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

SCREENS.plan = () => {
  const events = PL_EVENTS.map((ev) => ({ ...ev }));
  const main = $('main');
  main.innerHTML = `<div class="sch">${plHeadHtml()}${plDaysHtml()}${plGridHtml(events)}</div>`;
  const root = main.firstChild, grid = root.querySelector('.sch-grid');
  plFit(grid);
  plPlaceAll(root, events);
  new ResizeObserver(() => { plFit(grid); plPlaceAll(root, events); }).observe(grid);   // 窗口变、对话栏收起都会改格子大小；宽度全是百分比，只有一小时的高度要重算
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
};
