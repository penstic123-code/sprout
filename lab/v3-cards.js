// j 的闪卡屏（s=cards&v=j）。样式在 v3-cards.css，只用 material.css 的 body.vj 令牌。
//   默认：画进 #main（导航、对话栏留着）—— 今天到期的总数 + 一个"开始"，下面按白板区域分托盘放牌组。
//   &m=study / &m=open：沉浸（复用编辑页的 .zen 外壳）。为什么沉浸：复习时只看一张卡，和编辑页"桌上只剩一张纸"同一条规矩。
//   答案盖着一张卡纸，沿一排齿孔撕下：纸跟着手走，过了撕开点才松脱，松手后带着手速落下去；齿孔上面那条纸根留在卡上。
//   撕纸只动 transform / opacity（纸纹是烘好的背景图，撕口是 clip-path 多边形，一次算好），每帧没有滤镜。

// ── 数（搬进主题当设置）──
const FC = {
  cardW: 640,          // 卡宽，不随窗口变（同编辑页纸宽的规矩）
  cardH: [420, 540],   // 卡高：在这个范围里按窗口高取
  top: 84,             // 卡离窗口顶的最小距离（让开顶栏）
  rateRoom: 130,       // 卡下面留给评分按钮的高度
  qZone: 0.42,         // 问题区占卡高
  qBig: 6,             // 问题 ≤ 6 字用大字号，否则中字号（字号在 css）
  stubH: 14,           // 撕下后留在卡上的纸根高
  holeGap: 12,         // 齿孔间距
  holeR: 1.7,          // 齿孔半径
  jag: 1.1,            // 撕口两孔之间的毛刺幅度
  coreOff: 1.6,        // 纸芯（撕口露出的白边）比表层多出来的宽
  cover: '#EBE6DE',    // 封纸色：比卡面暗、略暖，一眼看出"盖着"
  coverK: 0.10,        // 封纸齿纹强度（同 f 的卡纸）
  resist: 0.35,        // 没撕开前，纸只跟手走这么多（还连着齿孔）
  tearPx: 90,          // 拖过这么远纸就松脱
  clickPx: 6,          // 拖动小于这个算点一下：直接撕
  rotPerPx: 0.07,      // 纸跟手时每像素转多少度
  rotMax: 18,
  fallMs: 620,         // 落下时长（加速曲线 = 重力）
  fallRot: 24,         // 落下时再多转的角度
  throwMs: 260,        // 手速 × 这么久 = 落下时横向多飞的距离
  nextMs: 180,         // 换下一张：旧卡滑走
};

// ── 样例数据：牌组按白板区域分；卡都是从笔记里生成的 ──
const FC_REGIONS = [
  { name: '读书', c: '--v-violet', decks: [{ name: '置身事内', due: 8, all: 34, keep: 62, next: '土地财政为什么是发动机？' }, { name: '原则', due: 3, all: 18, keep: 80, next: '极度透明' }] },
  { name: '课程', c: '--v-sky', decks: [{ name: '设计心理学', due: 6, all: 21, keep: 45, next: '示能' }] },
  { name: '日语', c: '--v-coral', decks: [{ name: 'N3 语法', due: 6, all: 48, keep: 38, next: 'て形：五段动词' }, { name: 'N3 单词', due: 0, all: 120, keep: 71, next: '曖昧' }] },
  { name: '写作', c: '--v-lime', decks: [{ name: '年终长文', due: 0, all: 12, keep: 90, next: '结构：三段一转折' }] },
];
const FC_CARDS = [
  { r: '课程', d: '设计心理学', c: '--v-sky', ch: '第 1 章', q: '示能', a: '东西自己告诉你能怎么用。门把手的形状就在说：拉，还是推。', src: '示能与意符' },
  { r: '课程', d: '设计心理学', c: '--v-sky', ch: '第 2 章', q: '反馈', a: '做完一个动作，马上知道结果。按下电梯键，灯要亮。', src: '反馈要快' },
  { r: '课程', d: '设计心理学', c: '--v-sky', ch: '第 1 章', q: '映射', a: '控制和结果在位置上对应。四个旋钮排成和四个灶眼一样的方阵，就不会拧错。', src: '映射：炉灶' },
  { r: '读书', d: '置身事内', c: '--v-violet', ch: '第 3 章', q: '土地财政为什么是发动机？', a: '卖地的钱投进基建，周边地价上涨，下一轮卖地更值钱，循环就转起来了。', src: '土地财政是发动机' },
  { r: '日语', d: 'N3 语法', c: '--v-coral', ch: '第 6 课', q: 'て形：五段动词', a: '音便。う・つ・る → って，む・ぶ・ぬ → んで，く → いて，ぐ → いで，す → して。', src: 'て形' },
];
const FC_RATES = [['again', '忘了', '1 分钟'], ['wave', '模糊', '1 天'], ['tick', '记得', '4 天']];
const FC_START = 3;   // 样张停在今天第 3 张

// 这屏要的三个图标，加进 v3.html 的图标表（只在本屏调用时加，不改 v3.html）
function fcIcons() {
  Object.assign(I, {
    play: '<path d="M8 5.5v13l10.5-6.5z"/>',
    again: '<path d="M5 12a7 7 0 1 0 2.1-5"/><path d="M5 4.5V9h4.5"/>',
    wave: '<path d="M4 12c2.7-4 5.3-4 8 0s5.3 4 8 0"/>',
    tick: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
  });
}

/* ───────── 默认：今天 + 托盘里的牌组 ───────── */
function fcHome() {
  const due = FC_REGIONS.map((g) => ({ ...g, n: g.decks.reduce((s, d) => s + d.due, 0) }));
  const total = due.reduce((s, g) => s + g.n, 0);
  const seg = due.filter((g) => g.n).map((g) => `<i style="flex:${g.n};background:var(${g.c})"></i>`).join('');
  const legend = due.filter((g) => g.n).map((g) => `<span><i style="background:var(${g.c})"></i>${g.name}<small>${g.n}</small></span>`).join('');
  const deck = (d) => `<div class="deck ${d.due ? 'due' : ''}"><div class="dt">${d.name}</div><div class="dq">${d.next}</div>
    <div class="df">${d.due ? `<b>${d.due}</b>` : `<b class="done">${ic('tick')}</b>`}<small>/ ${d.all}</small><span class="keep"><i style="width:${d.keep}%"></i></span></div></div>`;
  const tray = (g) => `<div class="tray" style="--rv:var(${g.c})"><div class="nm"><i></i><b>${g.name}</b><small>${g.n || ''}</small></div>
    <div class="decks">${g.decks.map(deck).join('')}</div></div>`;
  $('main').innerHTML = `<div class="fch">
    <h2>闪卡</h2>
    <section class="today">
      <div class="big"><b>${total}</b><span>今天</span></div>
      <div class="mix"><div class="split">${seg}</div><div class="legend">${legend}</div></div>
      <div class="meta">约 14 分钟<br>连续 12 天</div>
      <button class="go">${ic('play')}开始</button>
    </section>
    <section class="trays">${due.map(tray).join('')}</section></div>`;
  $('main').querySelectorAll('.go, .deck.due').forEach((b) => b.addEventListener('click', () => (location.search = '?s=cards&v=j&m=study')));
}

/* ───────── 复习：一张卡，答案盖着纸 ───────── */
function fcStudy(open) {
  const root = document.body.appendChild(Object.assign(document.createElement('div'), { className: 'zen fcz' }));
  root.style.setProperty('--cover-tex', toothTile(FC.cover, FC.coverK));
  root.innerHTML = `<div class="zbar"><span class="zb back">${ic('chev')}</span><span class="zpath"></span><span class="sp"></span><span class="prog"></span></div>
    <div class="desk"></div>`;
  root.querySelector('.back').addEventListener('click', () => (location.search = '?s=cards&v=j'));
  const total = FC_REGIONS.reduce((s, g) => s + g.decks.reduce((t, d) => t + d.due, 0), 0);
  let pos = FC_START;
  const show = (revealed) => {
    fcCard(root, FC_CARDS[(pos - 1) % FC_CARDS.length], pos, total, revealed);
    root.querySelectorAll('.rate button').forEach((b) => b.addEventListener('click', next));
  };
  const next = () => {
    if (!root.classList.contains('open')) return;
    const card = root.querySelector('.fcard');
    card.animate([{}, { transform: 'translateX(-48px)', opacity: 0 }], { duration: FC.nextMs, easing: 'ease-in', fill: 'forwards' })
      .finished.then(() => { pos = pos % total + 1; show(false); });
  };
  addEventListener('keydown', (e) => {
    if (e.key === ' ') { e.preventDefault(); root.querySelector('.peel')?.dispatchEvent(new Event('tear')); }
    if (['1', '2', '3'].includes(e.key)) next();
  });
  show(open);
}

// 画一张卡（问题、答案、封纸、评分），算好封纸形状，绑上撕纸
function fcCard(root, c, pos, total, revealed) {
  const h = Math.max(FC.cardH[0], Math.min(FC.cardH[1], innerHeight - FC.top - FC.rateRoom));
  const top = Math.max(FC.top, (innerHeight - h - FC.rateRoom) / 2);
  const qh = Math.round(h * FC.qZone);
  root.classList.toggle('open', revealed);
  root.querySelector('.zpath').innerHTML = [c.r, c.d].map((t) => `<span>${t}</span>`).join(ic('chev'));
  root.querySelector('.prog').innerHTML = `${pos} / ${total}<i><b style="width:${(pos / total) * 100}%"></b></i>`;
  const desk = root.querySelector('.desk');
  Object.entries({ top, width: FC.cardW, '--ch': h, '--qh': qh, '--stub': FC.stubH }).forEach(([k, v]) => desk.style.setProperty(k, v + 'px'));
  desk.innerHTML = `<div class="under u2"></div><div class="under u1"></div>
    <article class="fcard" style="--rv:var(${c.c})">
      <div class="qz"><div class="cm"><i></i>${c.d} · ${c.ch}</div><div class="q ${[...c.q].length > FC.qBig ? 'long' : ''}">${c.q}</div></div>
      <div class="az"><p>${c.a}</p><div class="ref"><b>${c.src}</b><span>${c.r}</span></div></div>
      <div class="cover"><div class="core"></div><div class="stub"></div>${revealed ? '' : '<div class="peel"><div class="shade"></div><div class="paper"><div class="gloss"></div></div></div>'}</div>
    </article>
    <div class="rate">${FC_RATES.map(([i, t, s]) => `<button>${ic(i)}<span>${t}</span><small>${s}</small></button>`).join('')}</div>`;
  fcShape(desk.querySelector('.cover'));
  const peel = desk.querySelector('.peel');
  if (peel) fcTearable(peel, () => root.classList.add('open'));
}

/* ── 撕口：一排齿孔，两孔之间是细毛刺。纸根和封纸共用同一条线，合在一起时齿孔正好是两边各半个缺口 ── */
function fcSeam(w, seed) {
  const r = rng(seed), items = [];
  for (let cx = FC.holeGap / 2; cx < w; cx += FC.holeGap) {
    items.push({ x: cx - FC.holeGap / 2, y: r() * 2 * FC.jag }, { x: cx - FC.holeGap / 4, y: r() * 2 * FC.jag }, { hole: cx });
  }
  items.push({ x: w, y: r() * 2 * FC.jag });
  return items;
}
// 把撕口展开成点列；dir = +1 缺口朝下（封纸的上沿），-1 朝上（纸根的下沿）；y0 = 线在本元素里的高度
function fcSeamPts(items, dir, y0) {
  const pts = [];
  for (const it of items) {
    if (it.hole === undefined) { pts.push([it.x, y0 + it.y]); continue; }
    for (let k = 0; k <= 6; k++) { const a = Math.PI * (1 - k / 6); pts.push([it.hole + Math.cos(a) * FC.holeR, y0 + dir * Math.sin(a) * FC.holeR]); }
  }
  return pts;
}
const fcArc = (cx, cy, r, a0, a1) => Array.from({ length: 7 }, (_, k) => { const a = a0 + (a1 - a0) * k / 6; return [cx + Math.cos(a) * r, cy + Math.sin(a) * r]; });
const fcPoly = (pts) => `polygon(${pts.map(([x, y]) => `${x.toFixed(1)}px ${y.toFixed(1)}px`).join(',')})`;

// 封纸三层：纸芯（撕口的白边）、纸根（留在卡上）、封纸（撕下来的那张）。尺寸量一次，形状写成 clip-path。
function fcShape(cover) {
  const w = cover.offsetWidth, h = cover.offsetHeight, R = parseFloat(getComputedStyle(cover.parentElement).borderBottomLeftRadius);
  const pad = FC.jag + FC.holeR + FC.coreOff + 1, seam = fcSeam(w, 7), y = FC.stubH;   // 撕口在 cover 里的高度 = 纸根高
  const back = (pts) => pts.slice().reverse();
  cover.querySelector('.stub').style.clipPath = fcPoly([[0, 0], [w, 0], ...back(fcSeamPts(seam, -1, y))]);
  cover.querySelector('.core').style.clipPath = fcPoly([[0, 0], [w, 0], ...back(fcSeamPts(fcSeam(w, 11), -1, y + FC.coreOff))]);
  for (const el of cover.querySelectorAll('.stub, .core')) el.style.height = y + pad + 'px';
  const peel = cover.querySelector('.peel');
  if (!peel) return;
  const ph = h - (y - pad), sy = pad;   // 封纸从撕口上方 pad 处开始，撕口在它里面的高度 = pad
  peel.style.top = y - pad + 'px';
  peel.querySelector('.paper').style.clipPath = fcPoly([...fcSeamPts(seam, 1, sy), ...fcArc(w - R, ph - R, R, 0, Math.PI / 2), ...fcArc(R, ph - R, R, Math.PI / 2, Math.PI)]);
  peel.querySelector('.paper').style.backgroundPosition = `0 ${pad - y}px`;   // 纸纹和纸根对齐，撕之前看不出接缝
  peel.querySelector('.shade').style.top = sy + 'px';
}

/* ── 撕：按下 → 纸抬起（影子出来）；拖 → 还连着齿孔时只跟一部分，过了撕开点松脱、完全跟手；
      松手 → 过了撕开点或只是点一下就落下去，否则弹回 ── */
function fcTearable(peel, onOpen) {
  let s = null;
  const pose = (dx, dy) => {
    const d = Math.hypot(dx, dy), k = d < FC.tearPx ? FC.resist : (FC.tearPx * FC.resist + d - FC.tearPx) / d;
    const rot = Math.max(-FC.rotMax, Math.min(FC.rotMax, dx * k * FC.rotPerPx));
    return { x: dx * k, y: dy * k, rot, d };
  };
  const apply = (p) => {
    peel.style.transform = `translate(${p.x}px,${p.y}px) rotate(${p.rot}deg)`;
    peel.querySelector('.gloss').style.opacity = Math.min(1, p.d / (FC.tearPx * 2));
  };
  const fall = (p, vx) => {
    peel.classList.add('drag');
    onOpen();
    const dir = Math.sign(vx || p.x || 1);
    peel.animate([{ transform: `translate(${p.x}px,${p.y}px) rotate(${p.rot}deg)` },
      { transform: `translate(${p.x + vx * FC.throwMs + dir * 60}px,${innerHeight}px) rotate(${p.rot + dir * FC.fallRot}deg)` }],
      { duration: FC.fallMs, easing: 'cubic-bezier(.45,0,.9,.6)', fill: 'forwards' }).finished.then(() => peel.remove());
  };
  peel.addEventListener('pointerdown', (e) => {
    const b = peel.getBoundingClientRect();
    peel.setPointerCapture(e.pointerId);
    peel.style.transformOrigin = `${e.clientX - b.left}px ${e.clientY - b.top}px`;   // 绕手指转，像捏着纸的那一点
    peel.classList.add('drag');
    s = { x: e.clientX, y: e.clientY, lx: e.clientX, lt: e.timeStamp, vx: 0, p: pose(0, 0) };
  });
  peel.addEventListener('pointermove', (e) => {
    if (!s) return;
    s.vx = (e.clientX - s.lx) / Math.max(1, e.timeStamp - s.lt); s.lx = e.clientX; s.lt = e.timeStamp;
    apply((s.p = pose(e.clientX - s.x, e.clientY - s.y)));
  });
  peel.addEventListener('pointerup', () => {
    if (!s) return;
    const { p, vx } = s; s = null;
    if (p.d < FC.clickPx) return fall({ x: 0, y: 0, rot: 0 }, 0.6);
    if (p.d > FC.tearPx) return fall(p, vx);
    peel.classList.remove('drag');
    peel.style.transform = ''; peel.querySelector('.gloss').style.opacity = 0;
  });
  peel.addEventListener('tear', () => fall({ x: 0, y: 0, rot: 0 }, 0.6));
}

SCREENS.cards = () => {
  fcIcons();
  const m = Q.get('m');
  if (m === 'study' || m === 'open') fcStudy(m === 'open');
  else fcHome();
};
