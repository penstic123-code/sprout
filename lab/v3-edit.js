// j 白板编辑（?s=board&v=j）：选中、移动、改大小、换色换卡面、"⋯"里的其余操作、进出子白板。样式在 v3-edit.css。
// 镜头和缩放归 v3-flow.js（window.flowJ）；卡和框照旧由 v3.html 的 worldJ 画，这里只改数据（F / N / L）和元素的位置样式。
// 规矩：
//   单击选中，Shift 单击加减选，Shift 拖空白处框选（普通拖空白处仍是平移）。
//   打开分三级：单击选中 → 双击或回车聚焦看（卡飞到中间放大、可直接改字）→ 聚焦看右上"展开"进沉浸编辑页；文件夹卡和区域双击进子白板。
//   选中一个：选中框 + 手柄；拖卡移动，吸 8px 网格，碰到别的卡的边 / 中线就吸过去并画一条细线。
//   浮条两级：一级几颗图标钮（颜色 / 卡面 / 边框 / 标题 / 字号 / 更多；区域是颜色 / 样式 / 封面 / 更多），点开在原地换成这一类的选项。
//   选项指着就先在卡上预览，点了才算；右键菜单只放操作。
//   进子白板：镜头先飞进这张卡 / 这块区域，再淡出旧白板、淡入里面的白板；左上路径点"首页"、Esc 或 Backspace 退回，动画反过来。
// 截图：&sel=<卡名或区域 id> 选中，&bar=c 浮条展开某一类（&more=1 = 更多），&focus=<卡名> 聚焦看，&sub=hut 直接在小屋改造里面。
addEventListener('pb-board', () => window.edJ || edInit(), { once: true });

// 所有手感数字在这一处（搬进程序时进设置）
const ED = {
  HANDLE: 8,          // 角手柄屏上边长（px），抓取范围是它的两倍
  BAR_H: [14, 5],     // 边手柄：屏上长 × 宽（px），横在上下边、竖在左右边
  SIDE_MIN: 56,       // 边在屏上短于这个就不出边手柄，只留四角（角优先）
  RING_GAP: 3,        // 选中框离卡边（屏上 px）
  PILL: [14, 20],     // 改大小时"宽 × 高"小签离指针（屏上 px）
  GRID: 8,            // 移动 / 改大小吸附的网格（白板单位）
  GUIDE: 6,           // 对齐线吸附距离（屏上 px）
  DRAG: 4,            // 按下后移动多少才算拖（屏上 px）
  MIN_CARD: [120, 72], MIN_FOLDER: [160, 180], MIN_PHOTO: 100, MIN_FRAME: [200, 140],
  FRAME_PAD: 24,      // 改框大小时框边离里面的卡至少多远
  DUP: 24,            // 复制件错开多少
  BAR_GAP: 12,        // 浮条离选中物
  BAR_MS: 200,        // 浮条一级 ↔ 二级换宽度、淡入（ms）
  FOCUS_W: 640,       // 聚焦看：卡放大到多宽（屏上 px，窗口窄时两边各留 24）
  FOCUS_H: 0.8,       // 聚焦看：卡最高占白板高度的多少，再多正文在卡里滚
  FOCUS_MS: 280,      // 聚焦看：卡从板上飞到中间 / 飞回去（ms）
  BAR_TOP: 64,        // 浮条不进顶上这一条（路径和缩放读数）；放不下就放到下面
  FLY: 320,           // 进子白板：镜头飞进去（ms）
  FADE: 260,          // 新旧白板交叉淡入淡出（ms）
  PUSH: 1.14,         // 交叉淡化时旧白板再放大多少（退回时缩小同样倍数）
  FIT: [92, 84, 48],  // 子白板初始镜头留白：上（路径）、下（工具条）、两边
};
// 七个区域色（按色相排，同 material.css 的 --v-*）；卡面五种、框样式三种、标题装饰四种、边框三种。顺序就是界面上的顺序
const ED_COLORS = ['--coral', '--butter', '--lime', '--mint', '--teal', '--sky', '--lav'];
const ED_SKINS = { n: ['plain', 'tint', 'sticky', 'stock', 'dark'], f: ['tray', 'outline', 'none'] };
const ED_SKIN_NAME = { plain: '纯白', tint: '淡色底', sticky: '便利贴', stock: '卡纸', dark: '深色' };
const ED_DECO = { none: '无', mark: '荧光笔', line: '下划线', tab: '页签' };
const ED_BD = ['none', 'thin', 'thick'];
const ED_BD_NAME = { none: '无', thin: '细线', thick: '粗线' };
const ED_FSK_NAME = { tray: '浅槽', outline: '边线', none: '无' };
// 浮条一级的几类（顺序就是钮的顺序）：卡 / 区域 / 卡和区域混选
const ED_TABS = { n: ['c', 'sk', 'bd', 'deco', 'fs', 'more'], f: ['c', 'sk', 'cov', 'more'], mix: ['c', 'more'] };
const ED_FS = ['s', 'm', 'l'];
// 选项 → 数据里的哪一格（c 是卡自己的颜色，'' = 跟框走）
const ED_KEY = { sk: 'skin', deco: 'deco', bd: 'bd', fs: 'fs' };
const ED_CUR = { n: 'ns-resize', s: 'ns-resize', e: 'ew-resize', w: 'ew-resize', nw: 'nwse-resize', se: 'nwse-resize', ne: 'nesw-resize', sw: 'nesw-resize' };
// 小屋改造里面的白板（样张假数据）：两块区域 + 两张散卡，坐标是它自己的
const ED_HUT = () => ({
  name: '小屋改造',
  F: [
    { id: 'kit', name: '厨房', n: 3, x: 40, y: 60, w: 540, h: 344, c: '--butter' },
    { id: 'liv', name: '客厅', n: 3, x: 620, y: 60, w: 470, h: 344, c: '--teal' },
  ],
  N: [
    { k: 'photo', f: 'kit', x: 64, y: 128, w: 240, h: 238, ph: 'room', cap: '旧橱柜', d: '11.12' },
    { k: 'note', f: 'kit', x: 320, y: 128, w: 236, h: 140, tt: '厨房吊柜尺寸', bd: '离台面 65 厘米，深 35，到顶不留缝。' },
    { k: 'note', f: 'kit', x: 320, y: 284, w: 236, h: 96, tt: '台面', bd: '石英石，留一道挡水边。' },
    { k: 'note', f: 'liv', x: 644, y: 128, w: 206, h: 150, tt: '旧木地板翻新', bd: '先打磨，再上两遍木蜡油，周末做完。' },
    { k: 'note', f: 'liv', x: 866, y: 128, w: 200, h: 150, tt: '灯具清单', bd: '吊灯一盏、壁灯两盏、落地灯一盏。' },
    { k: 'note', f: 'liv', x: 644, y: 294, w: 422, h: 86, tt: '周六去建材市场', bd: '', c: '--butter', ed: { skin: 'sticky' } },
    { k: 'note', x: 40, y: 464, w: 260, h: 130, tt: '预算', bd: '两万以内，地板占一半，灯具三千。', c: '--coral' },
    { k: 'photo', x: 328, y: 464, w: 252, h: 200, ph: 'street', cap: '想要的样子', d: '11.03', c: '--teal' },
  ],
  links: [[0, 1], [1, 2], [3, 4]],
});
// 小图标（24 格单线，同 v3.html 的 I）
const ED_IC = {
  go: '<path d="M9 5H5v14h14v-4"/><path d="M13 5h6v6M19 5l-8 8"/>',
  fs: '<path d="M4 18l5-12 5 12M5.6 14h6.8M15 18l3-7 3 7M15.8 16h4.4"/>',
  link: '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>',
  dup: '<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3"/>',
  lock: '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
  fc: '<rect x="4" y="7" width="13" height="13" rx="2"/><path d="M8 4h10a2 2 0 0 1 2 2v10"/>',
  cov: '<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M4 15l4-4 4 4 3-3 5 5"/>',
  del: '<path d="M5 7h14M10 7V5h4v2M7 7l1 13h8l1-13"/>',
  none: '<circle cx="12" cy="12" r="7"/><path d="M7 17L17 7"/>',
  open: '<path d="M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7"/>',
  more: '<circle cx="6" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="18" cy="12" r="1.2"/>',
};
const edIc = (k) => `<svg viewBox="0 0 24 24">${ED_IC[k]}</svg>`;

function edInit() {
  if (!PJ || S !== 'board') return;
  const main = $('main'), fl = window.flowJ;
  const ui = Object.assign(document.createElement('div'), { className: 'ed-ui' });
  const path = Object.assign(document.createElement('div'), { className: 'ed-path' });
  let sel = [], menu = null, g = null, linking = null, busy = false, pv = null, tab = null, fx = null;   // pv：正在预览的选项和预览前的数据；tab：浮条展开的那一类（null = 一级）；fx：聚焦看
  const stack = [], subs = new Map();   // stack：进去时把外面那层的数据和镜头存下；subs：每个入口一份里面的白板（改动留着）
  window.edJ = { sel: () => sel };

  /* ── 坐标、取元素 ── */
  const world = () => main.querySelector('#world');   // 交叉淡化时还有一个旧白板的影子，它排在后面
  const cam = () => fl.cam();
  const scr = (o) => { const c = cam(); return { x: o.x * c.z + c.x, y: o.y * c.z + c.y, w: o.w * c.z, h: o.h * c.z }; };
  const local = (e) => { const b = main.getBoundingClientRect(); return [e.clientX - b.left, e.clientY - b.top]; };
  const snap = (v) => Math.round(v / ED.GRID) * ED.GRID;
  const kids = (f) => N.filter((n) => n.f === f.id);
  const isFar = () => cam().z < NEAR_Z;
  const enterable = (s) => s.t === 'f' || s.o.k === 'dir' || s.o.k === 'mini';
  const elOf = (s) => s.t === 'n' ? world().querySelector(`:scope > .dk[data-i="${N.indexOf(s.o)}"]`) : world().querySelectorAll(':scope > .fr')[F.indexOf(s.o)];
  const rectOf = (o) => ({ x: o.x, y: o.y, w: o.w, h: o.h });
  const nameOf = (n) => n.tt || n.name || n.cap;
  const colorOf = (o) => o.c || F.find((f) => f.id === o.f)?.c || '--lav';   // 卡没自己选色就跟框走，散卡默认淡紫（同 worldJ）
  let zTop = 2;   // 最近按过的卡排到最上面（远看地图档不管，卡叠照样盖住卡）
  // 按下的是什么：卡；近看时的区域名（远看点区域名是飞过去，归 v3-flow）
  function pick(t) {
    const d = t.closest('#world > .dk');
    if (d && d.parentElement === world()) return { t: 'n', o: N[d.dataset.i] };
    const nm = !isFar() && t.closest('#world > .fr > .nm');
    if (nm && nm.parentElement.parentElement === world()) return { t: 'f', o: F[[...world().querySelectorAll(':scope > .fr')].indexOf(nm.parentElement)] };
    return null;
  }
  fl.noPan = (e) => e.shiftKey || !!pick(e.target) || !!e.target.closest('.ed-ui *,.ed-path');

  /* ── 数据 → 样子 ── */
  function paint(s, deep) {
    const el = elOf(s), o = s.o, ed = o.ed || {};
    if (!el) return;
    if (s.t === 'f') {
      el.style.setProperty('--rv', `var(${o.c})`);   // j 里 --lav… 都直接指 --v-*（material.css），不再绕 MUTED（它把天蓝并进了青）
      el.style.setProperty('--rc', `var(${o.c})`);
      el.dataset.skin = ed.skin || 'tray';
      if ('cover' in ed) {   // 封面：自动（v3.html 的 coverJ）/ 区域里的某张照片 / 线图 / 不要
        el.querySelectorAll(':scope > .cov, :scope > .gly').forEach((x) => x.remove());
        const v = ed.cover;
        el.insertAdjacentHTML('beforeend', v === 'auto' ? coverJ(o) : v === 'glyph' ? `<svg class="gly" viewBox="0 0 24 24">${GLYPH[o.id] || ED_IC.cov}</svg>` : v && v.ph ? `<div class="cov">${photo(v.ph)}</div>` : '');
      }
      if (deep) kids(o).forEach((n) => n.c || paint({ t: 'n', o: n }));   // 没自己选色的卡跟框走
      return;
    }
    const c = colorOf(o);
    if (ed.z) { el.dataset.z = ''; el.style.setProperty('--ez', ed.z); }
    el.style.setProperty('--rc', `var(${c})`);
    el.style.setProperty('--rv', `var(${c})`);
    el.classList.remove('sticky');   // 便利贴只是卡面的一种（data-skin），不再按卡名
    el.dataset.skin = ed.skin || 'plain';
    el.dataset.deco = ed.deco || (document.body.classList.contains('look-quiet') ? 'none' : 'mark');   // 安静风格：荧光笔不是默认
    el.dataset.bd = ed.bd || 'none';
    el.dataset.fs = ed.fs || 'm';
    el.classList.toggle('ed-fc', !!ed.fc);
  }
  function decorate() {
    F.forEach((o) => paint({ t: 'f', o }));
    N.forEach((o) => paint({ t: 'n', o }));
  }
  // 卡改了大小：正文重新按整行截（同 worldJ 的量法）、窄卡标题降档、远看标题上限重算
  function refit(el, n) {
    if (!el) return;
    const bd = el.querySelector('.bd');
    if (bd) {
      bd.style.display = bd.style.flex = bd.style.height = '';
      bd.classList.remove('fade');
      if (bd.scrollHeight > bd.clientHeight + 1) {
        const lh = parseFloat(getComputedStyle(bd).lineHeight), k = Math.floor(bd.clientHeight / lh);
        if (k < 1) bd.style.display = 'none';
        else { bd.style.flex = 'none'; bd.style.height = `${k * lh}px`; bd.classList.add('fade'); }
      }
    }
    el.classList.toggle('narrow', n.w < 240);
    const h = n.k === 'dir' ? n.h * .48 : n.h;
    el.style.setProperty('--tmax', `${Math.min((n.w * .84) / 3, (h * .8) / 2.5).toFixed(1)}px`);
  }
  const place = (el, o) => Object.assign(el.style, { left: `${o.x}px`, top: `${o.y}px`, width: `${o.w}px`, height: `${o.h}px` });
  // 连线：端点落在旧外框上的，挪到新外框的对应位置；相邻路点只顺着那一段的方向挪，折线保持横平竖直
  function fitLines(a, b) {
    const on = (q) => q[0] >= a.x - 3 && q[0] <= a.x + a.w + 3 && q[1] >= a.y - 3 && q[1] <= a.y + a.h + 3;
    for (const P of L) for (const [i, j] of [[0, 1], [P.length - 1, P.length - 2]]) {
      const q = P[i];
      if (!on(q)) continue;
      const nx = Math.abs(q[0] - a.x) < 3 ? b.x : Math.abs(q[0] - a.x - a.w) < 3 ? b.x + b.w : b.x + (q[0] - a.x) * b.w / a.w;
      const ny = Math.abs(q[1] - a.y) < 3 ? b.y : Math.abs(q[1] - a.y - a.h) < 3 ? b.y + b.h : b.y + (q[1] - a.y) * b.h / a.h;
      if (q[1] === P[j][1]) P[j][1] += ny - q[1]; else P[j][0] += nx - q[0];
      q[0] = nx; q[1] = ny;
    }
  }
  const drawLines = () => (world().querySelector('#lines').innerHTML = [...L, ...farLinks()].map((p) => { const e = p[p.length - 1]; return `<path class="ln" d="${orth(p, QK.LINE_R || 14)}"/><circle class="dt" cx="${p[0][0]}" cy="${p[0][1]}" r="3.6"/><circle class="dt" cx="${e[0]}" cy="${e[1]}" r="3.6"/>`; }).join(''));
  // 两张卡之间的直角折线：左右排就右边中点 → 左边中点，否则底边中点 → 顶边中点（同 farLinks）
  function route(a, b) {
    if (b.x + b.w < a.x || (b.y + b.h < a.y && !(b.x > a.x + a.w))) [a, b] = [b, a];
    if (b.x > a.x + a.w) { const y0 = a.y + a.h / 2, y1 = b.y + b.h / 2, mx = (a.x + a.w + b.x) / 2; return [[a.x + a.w, y0], [mx, y0], [mx, y1], [b.x, y1]]; }
    const x0 = a.x + a.w / 2, x1 = b.x + b.w / 2, my = (a.y + a.h + b.y) / 2;
    return [[x0, a.y + a.h], [x0, my], [x1, my], [x1, b.y]];
  }
  function rerender() { worldJ(main); fl.apply(); decorate(); main.append(ui, path); draw(); }

  /* ── 编辑层：选中框、手柄、进入钮、浮条、菜单 ── */
  function draw() {
    if (!cam()) return;
    const z = cam().z, gp = ED.RING_GAP, one = sel.length === 1 ? sel[0] : null, quiet = g?.moved || busy;
    if (fx) { ui.innerHTML = ''; return; }   // 聚焦看开着：板上的选中框、浮条都先收起
    // 选中框的圆角跟着卡（实验台会改 --r-card），再加上离边的距离，外圈才和卡边平行
    const css = getComputedStyle(document.body), rad = { n: parseFloat(css.getPropertyValue('--r-card')) || 16, f: parseFloat(css.getPropertyValue('--r-l')) || 20 };
    world().querySelectorAll(':scope > .ed-sel').forEach((el) => el.classList.remove('ed-sel'));
    let h = '';
    for (const s of sel) {
      const r = scr(s.o), lock = s.o.ed?.lock;
      if (s.t === 'n') elOf(s)?.classList.add('ed-sel');
      h += `<div class="ed-ring${lock ? ' lock' : ''}" style="left:${r.x - gp}px;top:${r.y - gp}px;width:${r.w + 2 * gp}px;height:${r.h + 2 * gp}px;border-radius:${rad[s.t] * z + gp}px">${lock ? edIc('lock') : ''}</div>`;
    }
    if (one && !quiet && !one.o.ed?.lock) {
      const r = scr(one.o), x = { w: r.x - gp, e: r.x + r.w + gp, '': r.x + r.w / 2 }, y = { n: r.y - gp, s: r.y + r.h + gp, '': r.y + r.h / 2 };
      // 角手柄排在最后（盖在边手柄上面，抓取范围重叠时角优先）；边太短就只留四角；照片锁比例只给四角
      const sides = one.t === 'n' && one.o.k === 'photo' ? [] : [r.w > ED.SIDE_MIN && 'n', r.w > ED.SIDE_MIN && 's', r.h > ED.SIDE_MIN && 'e', r.h > ED.SIDE_MIN && 'w'].filter(Boolean);
      for (const k of [...sides, 'nw', 'ne', 'se', 'sw']) h += `<i class="ed-h" data-h="${k}" style="left:${x[k.replace(/[ns]/, '')]}px;top:${y[k.replace(/[ew]/, '')]}px;--hs:${ED.HANDLE}px;--hl:${ED.BAR_H[0]}px;--hw:${ED.BAR_H[1]}px"></i>`;
    }
    if (g?.kind === 'size' && g.moved && g.at) h += `<div class="ed-size${g.tick ? ' tk' : ''}" style="left:${g.at[0] + ED.PILL[0]}px;top:${g.at[1] + ED.PILL[1]}px">${Math.round(g.s.o.w)} × ${Math.round(g.s.o.h)}</div>`;
    if (one && !quiet && enterable(one)) { const r = scr(one.o); h += `<b class="ed-go" data-a="go" style="left:${r.x + r.w - 40}px;top:${r.y + 10}px">${edIc('go')}</b>`; }
    if (g?.kind === 'marq' && g.r) h += `<div class="ed-marq" style="left:${g.r.x}px;top:${g.r.y}px;width:${g.r.w}px;height:${g.r.h}px"></div>`;
    for (const d of g?.guides || []) { const a = scr(d); h += `<div class="ed-gd" style="left:${a.x}px;top:${a.y}px;width:${Math.max(1, a.w)}px;height:${Math.max(1, a.h)}px"></div>`; }
    if (linking?.p) { const r = scr(linking.o); h += `<svg class="ed-tmp"><path d="M${r.x + r.w / 2} ${r.y + r.h / 2} L${linking.p[0]} ${linking.p[1]}"/></svg>`; }
    const old = ui.querySelector('.ed-bar'), ow = old?.offsetWidth, otab = old?.dataset.tab;
    if (sel.length && !quiet && !linking && !menu) h += bar(!old);
    if (menu && sel.length && !quiet) h += `<div class="ed-menu">${menuHtml()}</div>`;
    ui.innerHTML = h;
    placeBar();
    // 浮条换一级：宽度从旧的长到新的（浮条以中心定位，所以向两边长），里面的钮淡入
    const nb = ui.querySelector('.ed-bar');
    if (nb && old && otab !== nb.dataset.tab) {
      nb.animate([{ width: `${ow}px` }, { width: `${nb.offsetWidth}px` }], { duration: ED.BAR_MS, easing: 'cubic-bezier(.2,.8,.2,1)' });
      nb.querySelector('.ed-in').animate([{ opacity: 0, transform: 'translateX(4px)' }, { opacity: 1, transform: 'none' }], { duration: ED.BAR_MS, easing: 'ease-out' });
    }
  }
  // 浮条两级：一级是几颗图标钮（每颗画出当前的值）；点一颗，浮条在原地换成这一类的选项，左边一个返回小箭头。
  // 选了选项浮条不收（好接着试）；Esc、返回箭头、点别处回一级。卡 / 区域 / 混选各有自己那几类。
  function bar(fresh) {
    const allN = sel.every((s) => s.t === 'n'), allF = sel.every((s) => s.t === 'f'), o = sel[0].o, ed = o.ed || {};
    const tabs = allN ? ED_TABS.n : allF ? ED_TABS.f : ED_TABS.mix;
    if (!tabs.includes(tab)) tab = null;   // 换了选中物（卡 ↔ 区域），它没有这一类就回一级
    const c = `var(${colorOf(o)})`, own = `style="--rv:${c};--rc:${c}"`, on = (v, cur) => (v === cur ? ' on' : '');
    const skin = ed.skin || (allF ? 'tray' : 'plain'), deco = ed.deco || 'mark', bd = ed.bd || 'none', fs = ed.fs || 'm';
    const t1 = {   // 一级：每类一颗钮，钮上就是当前的样子
      c: `<i class="ed-cdot${o.c ? '' : ' follow'}" style="--d:${c}"></i>`,
      sk: allF ? `<i class="ed-fsk ${skin}" style="--d:${c}"></i>` : `<i class="ed-swatch fc-${skin}" ${own}></i>`,
      bd: `<i class="ed-bdi ${bd}"></i>`,
      deco: `<span class="ed-smp dc-${deco}" ${own}><span class="tt"><span>标</span></span></span>`,
      fs: `<span class="ed-fsi fs-${fs}">A</span>`,
      cov: edIc('cov'),
      more: edIc('more'),
    };
    const name = { c: '颜色', sk: allF ? '样式' : '卡面', bd: '边框', deco: '标题', fs: '字号', cov: '封面', more: '更多' };
    let inner;
    if (!tab) inner = tabs.map((k) => `<b class="ed-tab" data-tab="${k}" title="${name[k]}">${t1[k]}</b>`).join('');
    else {
      const act = (a, label, ic = a) => `<b class="ed-act" data-a="${a}">${edIc(ic)}<span>${label}</span></b>`;
      const opts = {
        c: () => ED_COLORS.map((k) => `<b class="ed-dot${on(k, o.c)}" data-c="${k}" style="--d:var(${k})"></b>`).join('') + (allN ? `<b class="ed-dot ed-follow${o.c ? '' : ' on'}" data-c="" title="跟框走" style="--d:var(${F.find((f) => f.id === o.f)?.c || '--lav'})"></b>` : ''),
        sk: () => allF ? ED_SKINS.f.map((k) => `<b class="ed-pill${on(k, skin)}" data-sk="${k}"><i class="ed-fsk ${k}" style="--d:${c}"></i>${ED_FSK_NAME[k]}</b>`).join('')
          : ED_SKINS.n.map((k) => `<b class="ed-pill fc-${k}${on(k, skin)}" data-sk="${k}" ${own}>${ED_SKIN_NAME[k]}</b>`).join(''),
        bd: () => ED_BD.map((k) => `<b class="ed-sq${on(k, bd)}" data-bd="${k}" title="${ED_BD_NAME[k]}"><i class="ed-bdi ${k}"></i></b>`).join(''),
        deco: () => Object.entries(ED_DECO).map(([k, nm]) => `<b class="ed-pill${on(k, deco)}" data-deco="${k}"><span class="ed-smp dc-${k}" ${own}><span class="tt"><span>${nm}</span></span></span></b>`).join(''),
        fs: () => ED_FS.map((k) => `<b class="ed-sq${on(k, fs)}" data-fs="${k}"><span class="ed-fsi fs-${k}">A</span></b>`).join(''),
        cov: () => {   // 封面只在最远一档看得见：自动 / 区域里的照片 / 线图 / 不要
          const v = ed.cover ?? 'auto', cv = (k, html, x) => `<b class="ed-cv${v === x ? ' on' : ''}" data-cov="${k}">${html}</b>`;
          return cv('auto', '自动', 'auto') + kids(o).filter((n) => n.k === 'photo').map((p) => cv(N.indexOf(p), photo(p.ph), p)).join('')
            + cv('glyph', `<svg class="g" viewBox="0 0 24 24">${GLYPH[o.id] || ED_IC.cov}</svg>`, 'glyph') + cv('none', `<svg class="g" viewBox="0 0 24 24">${ED_IC.none}</svg>`, 'none');
        },
        more: () => (sel.length === 1 && sel[0].t === 'n' ? act('link', '连线') : '') + act('dup', '复制') + act('lock', ed.lock ? '解锁' : '锁定')
          + (allN ? act('fc', ed.fc ? '取消闪卡' : '闪卡') : '') + `<i class="ed-sep"></i>` + act('del', '删除'),
      };
      inner = `<b class="ed-back" data-a="back" title="返回"><svg viewBox="0 0 24 24"><path d="M14 6l-6 6 6 6"/></svg></b><i class="ed-sep"></i>${opts[tab]()}`;
    }
    return `<div class="ed-bar${fresh ? ' pop' : ''}" data-tab="${tab || ''}"><div class="ed-in">${inner}</div></div>`;
  }
  // 右键菜单：只放操作（样子都在浮条里），出在指针处
  function menuHtml() {
    const allN = sel.every((s) => s.t === 'n'), one = sel.length === 1 ? sel[0] : null, ed = sel[0].o.ed || {};
    const row = (a, label, ic = a) => `<div class="ed-row" data-a="${a}">${edIc(ic)}<span>${label}</span></div>`;
    let h = '';
    if (one && enterable(one)) h += row('go', '进入');
    else if (one) h += row('focus', '打开', 'open');
    if (one?.t === 'n') h += row('link', '连线');
    h += row('dup', '复制') + row('lock', ed.lock ? '解锁' : '锁定');
    if (allN) h += row('fc', ed.fc ? '取消闪卡' : '做成闪卡');
    return h + `<i class="ed-hr"></i>` + row('del', '删除');
  }
  // 浮条在选中物上方居中（left 是中心，CSS 往左挪半个自己），顶上放不下就到下面；右键菜单在指针处
  function placeBar() {
    const b = ui.querySelector('.ed-bar'), m = ui.querySelector('.ed-menu'), W = main.clientWidth, H = main.clientHeight;
    const clampX = (x, w) => Math.max(8, Math.min(W - w - 8, x));
    if (b) {
      // 区域的名字在托盘上方，算进选中物的外框，浮条不压住名字
      const mt = main.getBoundingClientRect().top;
      const rs = sel.map((s) => { const r = scr(s.o), nm = s.t === 'f' && elOf(s)?.querySelector('.nm'); if (nm) { const t = nm.getBoundingClientRect().top - mt; r.h += r.y - t; r.y = t; } return r; }), x0 = Math.min(...rs.map((r) => r.x)), x1 = Math.max(...rs.map((r) => r.x + r.w));
      const y0 = Math.min(...rs.map((r) => r.y)), y1 = Math.max(...rs.map((r) => r.y + r.h)), bw = b.offsetWidth, bh = b.offsetHeight;
      let top = y0 - ED.RING_GAP - ED.BAR_GAP - bh;
      if (top < ED.BAR_TOP) top = Math.min(H - bh - 8, y1 + ED.RING_GAP + ED.BAR_GAP);
      b.style.left = `${clampX((x0 + x1) / 2 - bw / 2, bw) + bw / 2}px`;
      b.style.top = `${Math.max(ED.BAR_TOP, top)}px`;
    }
    if (m) {
      const mw = m.offsetWidth, mh = m.offsetHeight, [x, y] = menu.xy;
      m.style.left = `${clampX(x, mw)}px`;
      m.style.top = `${Math.max(8, Math.min(H - mh - 8, y))}px`;
    }
  }

  /* ── 操作 ── */
  // 换样子：只改数据再按数据重画（预览和点下去走同一条路）；c 为 '' 就是跟框走
  function restyle(a, v) {
    for (const s of sel) {
      if (a === 'c') { if (v) s.o.c = v; else if (s.t === 'n') delete s.o.c; }
      else (s.o.ed ||= {})[ED_KEY[a]] = v;
      paint(s, a === 'c');
      if (a === 'fs') refit(elOf(s), s.o);
    }
  }
  // 预览：指着选项时先记下选中物原来的颜色和样子，换上；移开或换了别的选项就还原
  const OPT = '[data-c],[data-sk],[data-deco],[data-bd],[data-fs]';
  const optOf = (b) => { const d = b.dataset; const a = 'c' in d ? 'c' : Object.keys(ED_KEY).find((k) => k in d); return [a, d[a]]; };
  function unpreview() {
    if (!pv) return;
    for (const [s, c, e] of pv.was) { if (c) s.o.c = c; else delete s.o.c; s.o.ed = e; paint(s, true); }
    pv = null;
  }
  function act(a, v) {
    const objs = sel.map((s) => s.o), ed = (o) => (o.ed ||= {});
    if (a in ED_KEY || a === 'c') { pv = null; restyle(a, v); }   // 点下去：预览变成真的
    else if (a === 'cov') { ed(sel[0].o).cover = v; paint(sel[0]); }
    else if (a === 'tab') tab = v;
    else if (a === 'back') tab = null;
    else if (a === 'go') return enter(sel[0]);
    else if (a === 'focus') { menu = null; return focus(sel[0]); }
    else if (a === 'lock') { const on = !objs[0].ed?.lock; objs.forEach((o) => (ed(o).lock = on)); menu = null; tab = null; }
    else if (a === 'fc') { const on = !objs[0].ed?.fc; sel.forEach((s) => { ed(s.o).fc = on; paint(s); elOf(s)?.animate([{ transform: 'scale(1)' }, { transform: 'scale(.96)' }, { transform: 'scale(1)' }], 240); }); menu = null; tab = null; }
    else if (a === 'link') { linking = { o: objs[0] }; main.classList.add('ed-linking'); menu = null; tab = null; }
    else if (a === 'dup') {   // 复制：选中的卡和选中框里的卡一起错开放，框带上它的卡
      const out = [], map = new Map();
      for (const s of sel) if (s.t === 'f') { const f = { ...s.o, id: s.o.id + '+' + F.length, ed: { ...s.o.ed }, x: s.o.x + ED.DUP, y: s.o.y + ED.DUP }; F.push(f); map.set(s.o.id, f.id); out.push({ t: 'f', o: f }); }
      const cards = new Set([...sel.filter((s) => s.t === 'n').map((s) => s.o), ...sel.filter((s) => s.t === 'f').flatMap((s) => kids(s.o))]);
      for (const n of cards) { const c = { ...n, ed: { ...n.ed }, x: n.x + ED.DUP, y: n.y + ED.DUP, f: map.get(n.f) || n.f }; N.push(c); if (sel.some((s) => s.o === n)) out.push({ t: 'n', o: c }); }
      sel = out; menu = null; tab = null; rerender(); QK.grow?.(out.map(elOf)); return;
    }
    else if (a === 'del' && QK.gone && v !== 'now') return QK.gone(sel.map(elOf), () => act('del', 'now'));   // 先缩回去再删
    else if (a === 'del') {   // 删框只删框，里面的卡留在原处（原始材料不丢）；删卡连它的线一起删
      for (const o of objs) {
        if (F.includes(o)) { F.splice(F.indexOf(o), 1); kids(o).forEach((n) => delete n.f); continue; }
        const r = rectOf(o), on = (q) => q[0] >= r.x - 3 && q[0] <= r.x + r.w + 3 && q[1] >= r.y - 3 && q[1] <= r.y + r.h + 3;
        for (let i = L.length; i--;) if (on(L[i][0]) || on(L[i][L[i].length - 1])) L.splice(i, 1);
        for (let i = FAR_LINKS.length; i--;) if (FAR_LINKS[i].includes(nameOf(o))) FAR_LINKS.splice(i, 1);
        N.splice(N.indexOf(o), 1);
      }
      sel = []; menu = null; tab = null; return rerender();
    }
    draw();
  }
  ui.addEventListener('click', (e) => {
    const b = e.target.closest(`${OPT},[data-cov],[data-tab],[data-a]`);
    if (!b) return;
    const d = b.dataset;
    if (b.matches(OPT)) act(...optOf(b));
    else if (d.tab) act('tab', d.tab);
    else if (d.cov) act('cov', /^\d+$/.test(d.cov) ? N[d.cov] : d.cov);
    else act(d.a);
  });
  ui.addEventListener('pointerover', (e) => {
    const b = e.target.closest(OPT), k = b && optOf(b).join(':');
    if (pv?.k === k) return;
    unpreview();
    if (!b) return;
    pv = { k, was: sel.map((s) => [s, s.o.c, s.o.ed && { ...s.o.ed }]) };
    restyle(...optOf(b));
  });
  ui.addEventListener('pointerout', (e) => e.relatedTarget?.closest?.(OPT) || unpreview());
  ui.addEventListener('pointerdown', (e) => e.target.closest('.ed-h') || e.stopPropagation());   // 浮条、菜单上的按下不算点白板

  /* ── 指针：选、移、改大小、框选 ── */
  main.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || busy || !cam() || e.target.closest('.tools,.topbar,.ed-path,.bench')) return;
    unpreview();
    const p = local(e), hd = e.target.closest('.ed-h');
    if (hd) {
      const s = sel[0], o = s.o, kidsBox = s.t === 'f' && kids(o).length ? kids(o).reduce((b, n) => ({ x0: Math.min(b.x0, n.x - ED.FRAME_PAD), y0: Math.min(b.y0, n.y - ED.FRAME_PAD), x1: Math.max(b.x1, n.x + n.w + ED.FRAME_PAD), y1: Math.max(b.y1, n.y + n.h + ED.FRAME_PAD) }), { x0: Infinity, y0: Infinity, x1: -Infinity, y1: -Infinity }) : null;
      const min = s.t === 'f' ? ED.MIN_FRAME : enterable(s) ? ED.MIN_FOLDER : o.k === 'photo' ? [ED.MIN_PHOTO, ED.MIN_PHOTO * o.h / o.w] : ED.MIN_CARD;
      if (s.t === 'n') { (o.ed ||= {}).z = ++zTop; paint(s); }   // 改大小的卡也排到最上面，长大时不钻到邻卡底下
      g = { kind: 'size', k: hd.dataset.h, p, s, r0: rectOf(o), min, box: kidsBox, el: elOf(s) };
      main.classList.add('ed-sizing');   // 拖着时整块白板都显示这个方向的指针，不会滑过卡就变回小手
      main.style.setProperty('--ed-cur', ED_CUR[g.k]);
      return;
    }
    const hit = pick(e.target);
    if (linking) {   // 连线：点第二张卡连上；点别处取消
      if (hit && hit.t === 'n' && hit.o !== linking.o) { L.push(route(linking.o, hit.o)); drawLines(); QK.drawLine?.(world().querySelectorAll('#lines .ln')[L.length - 1]); }
      linking = null; main.classList.remove('ed-linking'); return draw();
    }
    menu = null; tab = null;   // 点别处：浮条收回一级
    if (hit) {
      const i = sel.findIndex((s) => s.o === hit.o);
      if (e.shiftKey) { if (i < 0) sel.push(hit); else sel.splice(i, 1); return draw(); }
      if (i < 0) sel = [hit];
      if (hit.t === 'n') { (hit.o.ed ||= {}).z = ++zTop; paint(hit); }
      if (!hit.o.ed?.lock && hit.t === 'n') elOf(hit)?.classList.add('ed-lift');   // 按住就抬起一点、影变深；松手落回
      // 一起移动的：选中的卡 + 选中框和它里面的卡；锁住的不动
      const frames = sel.filter((s) => s.t === 'f' && !s.o.ed?.lock).map((s) => s.o);
      const cards = new Set([...sel.filter((s) => s.t === 'n' && !s.o.ed?.lock).map((s) => s.o), ...frames.flatMap(kids)]);
      const items = [...frames.map((o) => ({ o, t: 'f' })), ...[...cards].map((o) => ({ o, t: 'n' }))].map((it) => ({ ...it, x: it.o.x, y: it.o.y, el: elOf(it) }));
      g = { kind: 'move', p, was: i >= 0, hit, items, lead: items.find((it) => it.o === hit.o), solo: items.length === 1 && hit.t === 'n' };
      return draw();
    }
    g = e.shiftKey ? { kind: 'marq', p, base: [...sel] } : { kind: 'pan', p };   // 普通拖空白处：v3-flow 平移；没拖动就是点空白，清掉选中
  });
  addEventListener('pointermove', (e) => {
    if (linking) { linking.p = local(e); return draw(); }
    if (!g) return;
    const p = local(e), dx = p[0] - g.p[0], dy = p[1] - g.p[1], z = cam().z;
    if (!g.moved && Math.hypot(dx, dy) < ED.DRAG) return;
    g.moved = true;
    if (g.kind === 'move' && g.lead) moveTo(dx / z, dy / z);
    else if (g.kind === 'size') { g.at = p; sizeTo(dx / z, dy / z, e.shiftKey, e.altKey); }
    else if (g.kind === 'marq') {
      const r = { x: Math.min(p[0], g.p[0]), y: Math.min(p[1], g.p[1]), w: Math.abs(dx), h: Math.abs(dy) };
      const hits = (a, all) => all ? a.x >= r.x && a.y >= r.y && a.x + a.w <= r.x + r.w && a.y + a.h <= r.y + r.h : a.x < r.x + r.w && a.x + a.w > r.x && a.y < r.y + r.h && a.y + a.h > r.y;
      // 卡碰到就选，框要整块框进来
      g.r = r;
      sel = [...g.base, ...N.filter((o) => hits(scr(o), false)).map((o) => ({ t: 'n', o })), ...F.filter((o) => hits(scr(o), true)).map((o) => ({ t: 'f', o }))].filter((s, i, a) => a.findIndex((x) => x.o === s.o) === i);
    }
    if (g.kind !== 'pan') draw();
  });
  addEventListener('pointerup', (e) => {
    if (!g) return;
    const was = g;
    g = null;
    main.classList.remove('ed-sizing');
    world().querySelectorAll(':scope > .ed-lift').forEach((el) => el.classList.remove('ed-lift'));
    if (was.kind === 'move' && !was.moved && was.was && !e.shiftKey) sel = [was.hit];   // 多选里单击一张：只留这张
    if (was.kind === 'move' && was.moved) drop(was);
    if (was.kind === 'pan' && !was.moved) sel = [];
    draw();
  });
  // 移动：主卡吸网格；只拖一张卡时先看能不能对齐到别的卡的边 / 中线（屏上 ED.GUIDE 以内）
  function moveTo(wx, wy) {
    const L0 = g.lead;
    let nx = L0.x + wx, ny = L0.y + wy;
    g.guides = [];
    if (g.solo) {
      const o = L0.o, t = ED.GUIDE / cam().z;
      let bx = null, by = null;
      for (const n of N) {
        if (n === o) continue;
        for (const [k, a] of [[0, nx], [.5, nx + o.w / 2], [1, nx + o.w]]) for (const b of [n.x, n.x + n.w / 2, n.x + n.w]) if (Math.abs(a - b) < t && (!bx || Math.abs(a - b) < Math.abs(bx.d))) bx = { d: b - a, at: b, n };
        for (const [k, a] of [[0, ny], [.5, ny + o.h / 2], [1, ny + o.h]]) for (const b of [n.y, n.y + n.h / 2, n.y + n.h]) if (Math.abs(a - b) < t && (!by || Math.abs(a - b) < Math.abs(by.d))) by = { d: b - a, at: b, n };
      }
      nx = bx ? nx + bx.d : snap(nx);
      ny = by ? ny + by.d : snap(ny);
      if (bx) { const y0 = Math.min(ny, bx.n.y), y1 = Math.max(ny + o.h, bx.n.y + bx.n.h); g.guides.push({ x: bx.at, y: y0, w: 0, h: y1 - y0 }); }
      if (by) { const x0 = Math.min(nx, by.n.x), x1 = Math.max(nx + o.w, by.n.x + by.n.w); g.guides.push({ x: x0, y: by.at, w: x1 - x0, h: 0 }); }
    } else { nx = snap(nx); ny = snap(ny); }
    const ddx = nx - L0.x, ddy = ny - L0.y;
    for (const it of g.items) {
      const a = rectOf(it.o);
      it.o.x = it.x + ddx; it.o.y = it.y + ddy;
      if (it.t === 'n') fitLines(a, rectOf(it.o));
      if (it.el) place(it.el, it.o);
    }
    drawLines();
  }
  // 改大小：先算新的宽高（Alt 从中心往两边长，所以变化加倍），吸网格、不小于最小尺寸；
  // Shift 或照片锁比例（只拉边时另一边跟着按比例变，拉角时看哪边变得多）；再按"对面的边不动 / Alt 时中心不动"放回去；框不小于里面的卡
  function sizeTo(wx, wy, keep, mid) {
    const { k, r0, min, box, s, el } = g, o = s.o, a = rectOf(o), m = mid ? 2 : 1;
    const sx = k.includes('e') ? 1 : k.includes('w') ? -1 : 0, sy = k.includes('s') ? 1 : k.includes('n') ? -1 : 0;
    let w = Math.max(min[0], snap(r0.w + sx * wx * m)), h = Math.max(min[1], snap(r0.h + sy * wy * m));
    if (keep || (o.k === 'photo' && s.t === 'n')) {
      const ar = r0.w / r0.h;
      if (!sy || (sx && w / r0.w > h / r0.h)) h = w / ar; else w = h * ar;
      if (w < min[0]) [w, h] = [min[0], min[0] / ar];
      if (h < min[1]) [w, h] = [min[1] * ar, min[1]];
    }
    let x0 = mid || !sx ? r0.x + (r0.w - w) / 2 : sx < 0 ? r0.x + r0.w - w : r0.x;
    let y0 = mid || !sy ? r0.y + (r0.h - h) / 2 : sy < 0 ? r0.y + r0.h - h : r0.y;
    let x1 = x0 + w, y1 = y0 + h;
    if (box) { x0 = Math.min(x0, box.x0); y0 = Math.min(y0, box.y0); x1 = Math.max(x1, box.x1); y1 = Math.max(y1, box.y1); }
    g.tick = Math.round(x1 - x0) !== Math.round(a.w) || Math.round(y1 - y0) !== Math.round(a.h);   // 跳到下一格：小签轻轻一跳
    Object.assign(o, { x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
    place(el, o);
    if (s.t === 'n') { fitLines(a, rectOf(o)); refit(el, o); drawLines(); }
  }
  // 放下：卡的中心落在哪块框里就归那块（没自己选色的卡跟着换色）；拖出所有框就不属于框
  function drop(was) {
    for (const it of was.items) if (it.t === 'n' && !was.items.some((x) => x.t === 'f' && x.o.id === it.o.f)) {
      const n = it.o, cx = n.x + n.w / 2, cy = n.y + n.h / 2, f = F.find((f) => cx > f.x && cx < f.x + f.w && cy > f.y && cy < f.y + f.h);
      if (f) n.f = f.id; else if (F.some((x) => x.id === n.f)) delete n.f;
      paint({ t: 'n', o: n });
    }
  }
  main.addEventListener('dblclick', (e) => {
    const hit = !busy && pick(e.target);
    if (!hit) return;
    if (enterable(hit)) enter(hit); else focus(hit);
  });
  main.addEventListener('contextmenu', (e) => {
    const hit = pick(e.target);
    if (!hit) return;
    e.preventDefault();
    if (!sel.some((s) => s.o === hit.o)) sel = [hit];
    menu = { xy: local(e) };
    draw();
  });
  addEventListener('keydown', (e) => {
    // Esc 顺序：关纸（归 v3-flow）→ 关聚焦看 → 取消连线 → 关右键菜单 / 浮条回一级 → 清选中 → 退回上一层
    if (document.querySelector('.zen:not(.out)') || busy) return;   // 正在退场的纸不算
    if (fx) { if (e.key === 'Escape') unfocus(); return; }   // 聚焦看开着：正在打字也能 Esc 关；别的键归卡里的字
    if (e.target.closest?.('[contenteditable],input,textarea')) return;
    unpreview();
    if (e.key === 'Escape') {
      if (linking) { linking = null; main.classList.remove('ed-linking'); } else if (menu) menu = null; else if (tab) tab = null; else if (sel.length) sel = []; else if (stack.length) return exit();
      draw();
    } else if (e.key === 'Backspace' || e.key === 'Delete') {
      if (sel.length) act('del'); else if (e.key === 'Backspace' && stack.length) exit();
    } else if (e.key === 'Enter' && sel.length === 1) {
      if (enterable(sel[0])) enter(sel[0]); else focus(sel[0]);
    }
  }, true);   // 抢在 v3-flow 关纸之前看：按下时纸还开着，这一下只归纸（关了纸回到聚焦看）

  /* ── 聚焦看：双击 / 回车打开卡的第二级（第一级是选中，第三级是沉浸编辑页） ── */
  // 复制板上那张卡放进一层压暗的罩子里，从它在板上的位置飞到中间放大（FLIP，只动 transform）；标题、正文直接可改，改动随打随写回板上的卡。
  // 右上角"展开"进沉浸编辑页（v3-flow 的纸），关掉纸回到这里；点罩子或 Esc 飞回板上原位。
  function focus(s) {
    const n = s.o, src = elOf(s);
    if (fx || !src) return;
    sel = [s]; menu = null; tab = null;
    const wrap = Object.assign(document.createElement('div'), { className: 'ed-fwrap' }), card = src.cloneNode(true);
    card.classList.remove('ed-sel', 'ed-lift', 'narrow');
    card.removeAttribute('data-z');
    card.removeAttribute('style');
    for (const p of ['--rv', '--rc']) card.style.setProperty(p, src.style.getPropertyValue(p));
    card.querySelectorAll('.bd').forEach((b) => { b.removeAttribute('style'); b.classList.remove('fade'); });   // 板上按小卡截过的正文放开
    const edits = [['.tt>span', 'tt'], ['.bd', 'bd']].map(([q, k]) => [card.querySelector(q), k]).filter(([el, k]) => el && typeof n[k] === 'string');
    for (const [el, k] of edits) {
      el.contentEditable = 'plaintext-only';
      el.addEventListener('input', () => {   // 写回数据和板上那张卡（重排正文，下次聚焦也是新的字）
        n[k] = el.textContent;
        const b = src.querySelector(k === 'tt' ? '.tt>span' : '.bd');
        if (b) b.textContent = el.textContent;
        refit(src, n);
      });
    }
    wrap.append(card);
    wrap.insertAdjacentHTML('beforeend', `<b class="ed-fopen" title="展开">${edIc('open')}</b>`);
    const root = Object.assign(document.createElement('div'), { className: 'ed-fx' });
    root.innerHTML = '<div class="ed-dim"></div>';
    root.append(wrap);
    main.append(root);
    const W = main.clientWidth, H = main.clientHeight, w = Math.min(ED.FOCUS_W, W - 48);
    Object.assign(wrap.style, { width: `${w}px` });
    wrap.style.setProperty('--fh', `${H * ED.FOCUS_H}px`);   // 卡最高多少，CSS 里给 .cd
    const h = wrap.offsetHeight, end = { x: (W - w) / 2, y: (H - h) / 2, w, h };
    Object.assign(wrap.style, { left: `${end.x}px`, top: `${end.y}px` });
    fx = { s, root, wrap, src, end };
    draw();
    src.style.opacity = 0;   // 板上那张"被拿起来了"
    flyCard(fx, scr(n), end);
    root.querySelector('.ed-dim').animate([{ opacity: 0 }, { opacity: 1 }], { duration: ED.FOCUS_MS, easing: 'ease-out' });
    root.addEventListener('pointerdown', (e) => e.stopPropagation());   // 罩子上的按下不算白板的（不平移、不清选中）
    root.addEventListener('wheel', (e) => e.stopPropagation());   // 罩子上滚轮不缩放后面的白板
    root.querySelector('.ed-dim').addEventListener('click', unfocus);
    root.querySelector('.ed-fopen').addEventListener('click', () => fl.openSheet(false, n));
  }
  // 从 a 飞到 b（都是白板里的屏上外框）；wrap 摆在终点 f.end，动画只给 transform
  function flyCard(f, a, b, done) {
    const e = f.end, t = (r) => `translate(${r.x - e.x}px,${r.y - e.y}px) scale(${r.w / e.w},${r.h / e.h})`;
    const an = f.wrap.animate([{ transform: t(a) }, { transform: t(b) }], { duration: ED.FOCUS_MS, easing: 'cubic-bezier(.2,.8,.2,1)', fill: 'forwards' });
    if (done) an.onfinish = done;
  }
  function unfocus() {
    if (!fx) return;
    const f = fx;
    fx = null;
    f.wrap.querySelectorAll('[contenteditable]').forEach((el) => el.blur());
    f.root.querySelector('.ed-dim').animate([{ opacity: 1 }, { opacity: 0 }], { duration: ED.FOCUS_MS, easing: 'ease-in', fill: 'forwards' });
    flyCard(f, f.end, scr(f.s.o), () => { f.src.style.opacity = ''; f.root.remove(); draw(); });
  }
  addEventListener('pb-cam', draw);

  /* ── 子白板：进去、退回 ── */
  // 里面的白板：小屋改造用样张数据；区域 = 它自己的卡（去掉框，框名进路径）；别的文件夹按目录里的子项生成几张
  function subOf(s) {
    const o = s.o;
    if (s.t === 'f') {
      const dx = o.x - 40, dy = o.y - 60, inF = ([x, y]) => x >= o.x && x <= o.x + o.w && y >= o.y && y <= o.y + o.h;
      return { name: o.name, F: [], N: kids(o).map((n) => ({ ...n, f: undefined, c: n.c || o.c, x: n.x - dx, y: n.y - dy })), L: L.filter((P) => P.every(inF)).map((P) => P.map(([x, y]) => [x - dx, y - dy])) };
    }
    if (o.name === '小屋改造') { const h = ED_HUT(); return { name: h.name, F: h.F, N: h.N, L: h.links.map(([a, b]) => route(h.N[a], h.N[b])) }; }
    const ks = o.kids || ['第一周', '第二周', '第三周'];
    return { name: o.name, F: [], L: [], N: [{ k: 'photo', x: 40, y: 60, w: 260, h: 220, ph: o.ph || 'lake', cap: o.name, d: '', c: o.c }, ...ks.map((tt, i) => ({ k: 'note', x: 320 + (i % 2) * 232, y: 60 + Math.floor(i / 2) * 150, w: 216, h: 134, tt, bd: '', c: o.c }))] };
  }
  const swap = (d) => { F.splice(0, F.length, ...d.F); N.splice(0, N.length, ...d.N); L.splice(0, L.length, ...d.L); FAR_LINKS.splice(0, FAR_LINKS.length, ...(d.FL || [])); };
  const viewport = () => [main.clientWidth, main.clientHeight];
  // 让一个外框铺满窗口的镜头（k < 1 留一点边）
  function fitCam(r, k = 1, [t, b, sd] = [0, 0, 0]) {
    const [W, H] = viewport(), z = Math.min((W - 2 * sd) / r.w, (H - t - b) / r.h) * k;
    return { z, x: (W - r.w * z) / 2 - r.x * z, y: t + (H - t - b - r.h * z) / 2 - r.y * z };
  }
  function homeCam() {
    const all = [...F, ...N], x0 = Math.min(...all.map((o) => o.x)), y0 = Math.min(...all.map((o) => o.y));
    const r = { x: x0, y: y0, w: Math.max(...all.map((o) => o.x + o.w)) - x0, h: Math.max(...all.map((o) => o.y + o.h)) - y0 };
    const c = fitCam(r, 1, ED.FIT);
    return c.z > 1 ? fitCam(r, 1 / c.z, ED.FIT) : c;   // 内容少时不放大过 100%
  }
  // 以窗口中心把镜头缩放 k 倍
  const scaled = (c, k) => { const [W, H] = viewport(); return { z: c.z * k, x: W / 2 - (W / 2 - c.x) * k, y: H / 2 - (H / 2 - c.y) * k }; };
  // 交叉淡化：旧白板留一个影子在上面，放大（进）或缩小（退）着淡出；新白板在下面淡入
  function crossfade(snapHtml, k) {
    world().insertAdjacentHTML('afterend', snapHtml);
    const ghost = world().nextElementSibling, [W, H] = viewport(), w = world();
    ghost.classList.add('ed-ghost');
    ghost.style.setProperty('--ed-t', `${ED.FADE}ms`);
    w.style.opacity = 0;
    w.style.transition = `opacity ${ED.FADE}ms ease`;
    requestAnimationFrame(() => requestAnimationFrame(() => {
      ghost.style.transform = `translate(${W / 2}px,${H / 2}px) scale(${k}) translate(${-W / 2}px,${-H / 2}px) ${ghost.style.transform}`;
      ghost.style.opacity = 0;
      w.style.opacity = 1;
    }));
    setTimeout(() => { ghost.remove(); w.style.transition = w.style.opacity = ''; }, ED.FADE + 40);
  }
  function drawPath() {
    main.classList.toggle('ed-in', stack.length > 0);
    path.innerHTML = stack.length ? `<div class="ptitle"><div class="crumbs">${stack.map((s, i) => `<span data-d="${i}">${s.name}</span>${ic('chev')}`).join('')}</div><h2>${stack[stack.length - 1].sub.name}</h2></div>` : '';
  }
  path.addEventListener('click', (e) => {
    const d = e.target.closest('[data-d]')?.dataset.d;
    if (d == null) return;
    const up = () => stack.length > +d && exit(up);
    up();
  });
  function enter(s, instant) {
    if (busy) return;
    const sub = subs.get(s.o) || subs.set(s.o, subOf(s)).get(s.o), back = { ...cam() }, fill = fitCam(rectOf(s.o));
    const go = () => {
      stack.push({ name: stack.length ? stack[stack.length - 1].sub.name : '首页', F: [...F], N: [...N], L: [...L], FL: [...FAR_LINKS], back, fill, sub });
      const snapHtml = world().outerHTML;
      swap(sub);
      sel = []; menu = null;
      rerender();
      drawPath();
      const home = homeCam();
      if (instant) { busy = false; return fl.setCam(home); }
      fl.setCam(scaled(home, 1 / ED.PUSH));
      crossfade(snapHtml, ED.PUSH);
      fl.fly(home, ED.FADE, () => { busy = false; draw(); });
    };
    busy = true; sel = []; menu = null; draw();
    if (instant) go(); else fl.fly(fill, ED.FLY, go);
  }
  function exit(done) {
    if (busy || !stack.length) return;
    busy = true;
    const top = stack.pop();
    Object.assign(top.sub, { F: [...F], N: [...N], L: [...L] });
    const snapHtml = world().outerHTML;
    swap(top);
    sel = []; menu = null;
    rerender();
    drawPath();
    fl.setCam(top.fill);
    crossfade(snapHtml, 1 / ED.PUSH);
    fl.fly(top.back, ED.FLY + ED.FADE, () => { busy = false; draw(); done?.(); });
  }

  /* ── 开场 ── */
  const st = N.find((n) => n.tt === STICKY);   // 样张里那张便利贴：改成"便利贴卡面 + 黄色"，以后可以换
  if (st) { st.c = '--butter'; st.ed = { skin: 'sticky' }; }
  decorate();
  main.append(ui, path);
  if (Q.get('sub') === 'hut') enter({ t: 'n', o: N.find((n) => n.name === '小屋改造') }, true);
  const want = Q.get('sel');
  if (want) {
    const f = F.find((f) => f.id === want), n = N.find((n) => nameOf(n) === want);
    sel = f ? [{ t: 'f', o: f }] : n ? [{ t: 'n', o: n }] : [];
    tab = Q.get('more') ? 'more' : Q.get('bar');   // &bar=c 等：浮条直接展开那一类
  }
  draw();
  const fq = Q.get('focus'), fn = fq && N.find((n) => nameOf(n) === fq);
  if (fn) focus({ t: 'n', o: fn });   // &focus=<卡名>：截图用，直接聚焦看
}
