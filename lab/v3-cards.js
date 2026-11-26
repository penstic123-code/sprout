// j 的闪卡屏（s=cards&v=j）。样式在 v3-cards.css，只用 material.css 的 body.vj 令牌。
//   一张闪卡就是一条笔记：标题 = 问题，正文 = 答案（docs/design/recall.md）；状态由稳定度来：新 / 学习中 / 记住了，另有"到期"。
//   卡包：用户自己建、改名、换色、删；包里可以有子卡包。删卡包 / 子卡包时卡往上一层走，顶层的上一层是收集盒（今晚 AI 再归位）。
//   视图：首页（卡包 + 搜索）→ 打开卡包（&m=deck&d=）→ 复习（&m=study，沉浸）→ 结束（&m=done）。都在页内切换，网址跟着变，后退可用。
//   复习：答案盖着一张卡纸，沿齿孔撕下（主人选定）；揭开后拖卡评分：右 = 记得，左 = 忘了，上 = 模糊。
//   动画只动 transform / opacity；所有数在 FC，CSS 用到的数由 fcVars 写成 CSS 变量，一份真相。

// ── 数（搬进主题当设置）──
const FC = {
  // 揭开答案：flip 翻面（默认，主人 2026-11-26：天天几十张，翻面安静、快）/ tear 撕封纸（设置里可换；样张 &reveal=tear）
  reveal: 'flip',
  turnMs: 460,         // 翻面一整圈（前一半转到侧面换内容，后一半转回来）
  // 复习卡与封纸（撕纸）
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
  // 拖卡评分
  rateX: 120,          // 横拖过这么远松手 = 记得 / 忘了
  rateY: 100,          // 上拖过这么远松手 = 模糊
  tiltPerPx: 0.06,     // 卡跟手时每像素转多少度（绕卡底中点）
  tiltMax: 14,
  flyOut: 140,         // 评完先朝评分方向再飞这么远，再落到已做堆
  flyMs: 420,          // 飞到已做堆
  pileS: 0.12,         // 落到堆上时缩到卡宽的这么多
  riseMs: 340,         // 下一张从后面那叠升上来
  navMs: 260,          // ‹ › 换卡
  judgeMs: 900,        // 选择 / 填空判完后停这么久，让人看清对错，再自动评分飞走
  qZoneKind: { choice: 0.32, img: 0.5 },   // 这两种题问题区占卡高（选项、图要地方）
  dotsMax: 30,         // 进度点最多这么多个，再多换成细条
  // 首页卡包 = 文件夹（主人 2026-11-26 选定）：后片带页签，卡从夹口露出一截，前片上是封面
  folderW: 224, folderH: 200,   // 整个文件夹
  frontK: 0.74,        // 前片占高
  coverK: 0.52,        // 封面占前片高
  peekMax: 3,          // 夹口最多露几张卡（每 4 张露一张）
  openDeg: 16,         // 悬停时前片往前翻的角度
  peekRise: 10,        // 悬停时露出的卡往上抽
  // 右边浮着的卡（悬停哪个卡包就浮出它的卡；默认是到期最多的那包）
  stageMax: 6,         // 最多浮几张
  stageCard: 216,      // 浮卡宽，高 = 宽 × 2/3
  stageAt: [[4, 4, -4], [50, 0, 3], [24, 29, -1.5], [62, 33, 4.5], [2, 58, 2.5], [44, 63, -3]],   // 左 % / 上 % / 转角
  peekMs: 90,          // 悬停停这么久才换（扫过不闪）
  bobPx: 4, bobS: [4.2, 6.4],   // 浮着的上下漂：幅度、一圈秒数（每张不同）
  // 一叠（复习的已做堆、结束的三堆、拖卡时的目标）
  packW: 210, packH: 140,
  layerPx: 3,          // 一叠里每层露出的厚度
  packPer: 2,          // 每层代表几张卡：厚度 = ⌈张数 / 2⌉ 层
  packMax: 12,         // 最多这么多层（再厚不画）
  fanDeg: 4,           // 悬停时上面三张散开的角度（每张）
  fanLift: 6,          // 悬停时顶上那张抬起
  colors: ['--v-violet', '--v-sky', '--v-coral', '--v-lime', '--v-teal'],   // 卡包可选的颜色；--v-sun 留给收集盒
  // 卡包里的网格
  tileW: 216,          // 网格卡最小宽，高 = 宽 × 2/3
  tileBig: 6,          // 问题 ≤ 6 字用大字号
  flipMs: 420,         // 翻面
  moveMs: 380,         // 卡挪位（打开卡包、筛选、删、移、收下 AI 的卡）
  inMs: 260,           // 新出现的东西淡入
  stagger: 28, staggerMax: 14,   // 打开卡包时卡一张张滑出，每张晚这么多毫秒，最多晚 14 张
  dragPx: 4,           // 拖动超过这么远才算拖（否则是点）
  dropS: 0.5,          // 拖着的卡悬在目标卡包上时缩到这么大
  hits: 8,             // 搜索最多列这么多张卡
  // 结束
  landMs: 420, landGap: 70,   // 三堆卡落下；堆与堆、层与层错开
  spring: 'cubic-bezier(.3,1.3,.5,1)',   // 轻微过冲：有弹性但不晃
};
const FC_RM = matchMedia('(prefers-reduced-motion: reduce)').matches;
const fcAnim = (el, kf, ms, o = {}) => el.animate(kf, { duration: FC_RM ? 1 : ms, easing: FC.spring, fill: 'backwards', ...o, delay: FC_RM ? 0 : o.delay || 0 });

// ── 样例数据：卡包是用户自己的（这里恰好和白板区域同名）；一行一张卡：问题|答案|状态（n 新 l 学习中 k 记住了，! 今天到期）──
// cov：封面 = 图片路径（lab/img，出处见 CREDITS.md）或 photo 的种类；没有就用线图（GLYPH，按 id）；covAt = 图片裁切对准哪里
const FC_DECKS = [
  { id: 'read', name: '读书', c: '--v-violet', cov: 'img/read.jpg', covAt: '50% 18%', kids: [{ id: 'zsns', name: '置身事内' }, { id: 'yz', name: '原则' }] },
  { id: 'course', name: '设计心理学', c: '--v-sky', cov: 'img/course.jpg', kids: [] },
  { id: 'jp', name: '日语', c: '--v-coral', cov: 'img/jp.jpg', kids: [{ id: 'n3g', name: 'N3 语法' }, { id: 'n3w', name: 'N3 单词' }] },
  { id: 'write', name: '写作', c: '--v-lime', cov: 'img/write.jpg', kids: [] },
  { id: 'inbox', name: '收集盒', c: '--v-sun', kids: [], fixed: true },
];
const FC_RAW = {
  zsns: `土地财政为什么是发动机？|卖地的钱投进基建，周边地价上涨，下一轮卖地更值钱，循环就转起来了。|l!
城投公司是什么？|地方政府设立的融资平台，以土地作抵押向银行借钱，修路建园区。|l!
分税制改革是哪一年？|1994 年。中央拿走增值税大头，地方财权变小、事权不变。|k
地方为什么爱招商引资？|税收、就业和考核都靠它；地价也跟着企业落地往上走。|l!
地方债的风险在哪？|地价一停涨，抵押品缩水，借新还旧就转不动了。|n!
政府和市场是什么关系？|政府不是市场的对立面，而是市场的一部分。|k
转移支付|中央把收上来的钱再分给地方，补地区之间的差距。|l
土地出让金|政府把几十年的土地使用权一次卖给开发商收的钱。|n`,
  yz: `极度透明|把想法和问题摊开，让对的人看见，错误才能尽早被纠正。|l!
痛苦 + 反思 = ？|进步。痛苦提醒你有问题，反思把它变成规律。|k
可信度加权|按每个人在这件事上的记录给意见加权，不是一人一票。|l!
五步流程|目标 → 问题 → 诊断 → 方案 → 执行。|k
把自己当机器|把自己看成机器里的一个零件，从外面看它怎么运转。|n`,
  course: `示能|东西自己告诉你能怎么用。门把手的形状就在说：拉，还是推。|l!
反馈|做完一个动作，马上知道结果。按下电梯键，灯要亮。|l!
映射|控制和结果在位置上对应。四个旋钮排成和四个灶眼一样的方阵，就不会拧错。|l!
意符|告诉你在哪儿操作的记号，比如门上写着"推"的牌子。|k!
约束|让错误的操作做不出来，比如 U 盘只能一个方向插进去。|k
概念模型|用户心里对东西怎么运转的那张图，越接近真实越少犯错。|n!`,
  n3g: `て形：五段动词|音便。う・つ・る → って，む・ぶ・ぬ → んで，く → いて，ぐ → いで，す → して。|l!
〜ばかり|刚刚……；光……。食べたばかり = 刚吃完。|l!
〜うちに|趁……的时候。若いうちに = 趁年轻。|k
〜わけではない|并不是……。嫌いなわけではない = 并不是讨厌。|n!
〜ようにする|尽量做到……。早く寝るようにする。|l`,
  n3w: `曖昧|あいまい · 模糊不清|k
我慢|がまん · 忍耐|k!
迷惑|めいわく · 麻烦、打扰|l!
遠慮|えんりょ · 客气|k
素直|すなお · 坦率、听话|l
丁寧|ていねい · 礼貌、细致|k
苦手|にがて · 不擅长|k
油断|ゆだん · 大意|n!
我が儘|わがまま · 任性|n
面倒|めんどう · 麻烦|k
懐かしい|なつかしい · 怀念|l!
勿体ない|もったいない · 可惜|n`,
  write: `结构：三段一转折|前两段铺开，第三段转，最后一段收回到开头的意象。|k
开头怎么起？|从一个具体的物件起，比如一张旧车票。|k
删什么？|删掉解释，留下画面。|l!
标题|短，名词，不剧透。|k`,
  inbox: `番茄工作法一轮多久？|25 分钟专注，5 分钟休息，四轮后长休。|n
光合作用的产物|葡萄糖和氧气。|n`,
};
let FC_N = 0;
const FC_CARDS = Object.entries(FC_RAW).flatMap(([deck, s]) => s.split('\n').map((l) => {
  const [q, a, f] = l.split('|');
  return { id: `c${++FC_N}`, deck, q, a, st: { n: 'new', l: 'learn', k: 'known' }[f[0]], due: f.includes('!'), made: FC_N };
}));
// 别的题型（recall.md「题型和闪卡写法」）：t = choice 选择（opts：[字, 对?]，可以多个对）/ cloze 填空（问题里 ==答案==）/ type 作答；img = 问题里的图（photo 的种类）
const FC_MORE = [
  { deck: 'n3g', t: 'choice', q: '「食べたばかり」是什么意思？', opts: [['刚吃完', 1], ['光吃不干别的', 0], ['正要去吃', 0], ['吃了很久', 0]] },
  { deck: 'course', t: 'choice', q: '下面哪些是意符？', opts: [['门上写着"推"的牌子', 1], ['地上画的排队线', 1], ['门把手的形状', 0], ['U 盘只能一个方向插', 0]] },
  { deck: 'zsns', t: 'cloze', q: '分税制改革在 ==1994== 年，中央拿走了 ==增值税== 的大头。' },
  { deck: 'course', t: 'type', q: '用一句话说清"映射"', a: '控制和结果在位置上对应。四个旋钮排成和四个灶眼一样的方阵，就不会拧错。' },
  { deck: 'course', q: '这张照片的构图叫什么？', img: 'lake', a: '三分法：地平线压在下三分之一，月亮落在右上的交点。' },
];
FC_MORE.forEach((c) => FC_CARDS.push({ id: `c${++FC_N}`, a: '', st: 'learn', due: true, made: FC_N, ...c }));
const fcMulti = (c) => c.opts.filter((o) => o[1]).length > 1;
const fcKind = (c) => c.img ? 'img' : c.t === 'choice' && fcMulti(c) ? 'multi' : c.t || 'qa';
// 选项打乱：按卡 id 定一个固定顺序（每次看到的一样，截图可复现）
const fcOrder = (c) => c.opts.map((_, i) => i).sort((a, b) => fcHash(c.id + a) - fcHash(c.id + b));
const fcHash = (t) => [...t].reduce((h, ch) => (h * 31 + ch.charCodeAt(0)) % 9973, 7);

// AI 每晚从笔记里出的卡，等用户收下或不要
const FC_SUGGEST = [
  { deck: 'zsns', q: '土地财政的循环什么时候停？', a: '地价不再上涨的时候：抵押品缩水，借新还旧转不动。', src: '债务与风险' },
  { deck: 'yz', q: '可信度从哪来？', a: '在这件事上至少三次做成过，并且讲得清为什么。', src: '决策那一节' },
  { deck: 'n3w', q: '大げさ', a: 'おおげさ · 夸张', src: '第 7 课生词' },
  { deck: 'n3g', q: '〜ことにする', a: '决定……（自己的决定）。毎日走ることにした。', src: '第 7 课' },
  { deck: 'course', q: '可发现性', a: '看一眼就知道能做什么、在哪儿做。', src: '示能与意符' },
];
const FC_RATES = [['again', '忘了', '1 分钟'], ['wave', '模糊', '1 天'], ['tick', '记得', '4 天']];
const FC_START = 3;   // 直接打开 &m=study 的样张停在第 3 张（前两张已评）
const FC_STREAK = 12;

// 这屏要的图标，加进 v3.html 的图标表（只在本屏调用时加，不改 v3.html）
function fcIcons() {
  Object.assign(I, {
    play: '<path d="M8 5.5v13l10.5-6.5z"/>',
    again: '<path d="M5 12a7 7 0 1 0 2.1-5"/><path d="M5 4.5V9h4.5"/>',
    wave: '<path d="M4 12c2.7-4 5.3-4 8 0s5.3 4 8 0"/>',
    tick: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
    trash: '<path d="M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12"/>',
    move: '<path d="M4 8.5h7l2 2h7V18c0 .8-.7 1.5-1.5 1.5h-13c-.8 0-1.5-.7-1.5-1.5z"/><path d="M4 8.5V6.5c0-.8.7-1.5 1.5-1.5H10l2 2"/>',
    enter: '<path d="M10 5H6.5C5.7 5 5 5.7 5 6.5v11c0 .8.7 1.5 1.5 1.5H10"/><path d="M13 8l4 4-4 4M9 12h8"/>',
    pack: '<rect x="4" y="8" width="16" height="11" rx="2.5"/><path d="M6 5.5h12"/>',
  });
}

/* ───────── 数据小工具 ───────── */
const fcPack = (id) => FC_DECKS.find((p) => p.id === id || p.kids.some((k) => k.id === id));
const fcIn = (p) => FC_CARDS.filter((c) => c.deck === p.id || p.kids.some((k) => k.id === c.deck));
const fcPath = (id) => { const p = fcPack(id), k = p.kids.find((k) => k.id === id); return k ? [p.name, k.name] : [p.name]; };
const fcNext = (c) => c.due ? '到期' : c.st === 'new' ? '新' : `${c.st === 'learn' ? 1 + c.made % 4 : 9 + c.made % 23} 天`;
const fcKeep = (cs) => cs.length ? Math.round(100 * cs.filter((c) => c.st === 'known').length / cs.length) : 0;
const fcCrumbs = (ts) => ts.map((t) => `<span>${t}</span>`).join(ic('chev'));
const FC_FILTERS = [['all', '全部', () => true], ['new', '新', (c) => c.st === 'new'], ['learn', '学习中', (c) => c.st === 'learn'], ['known', '记住了', (c) => c.st === 'known'], ['due', '到期', (c) => c.due]];
// 一叠的厚度：每 packPer 张一层，层与层错开 layerPx（首页卡包、复习的已做堆、结束的三堆、拖卡时的目标都用它）
function fcStack(n) {
  const L = Math.max(1, Math.min(FC.packMax, Math.ceil(n / FC.packPer)));
  return { L, html: `<div class="fsk">${Array.from({ length: L }, (_, k) => `<i style="--k:${L - k}"></i>`).join('')}</div>` };
}
// 搬家：卡挪到另一个卡包（或子卡包）
const fcMove = (ids, to) => FC_CARDS.forEach((c) => ids.includes(c.id) && (c.deck = to));
const fcDrop = (ids) => ids.forEach((id) => FC_CARDS.splice(FC_CARDS.findIndex((c) => c.id === id), 1));

// FLIP：记下每个 [data-id] 的位置 → 改 DOM → 新位置倒放回旧位置，再弹回原处。只动 transform / opacity。
// from(el, i) 给元素指定起点，优先于旧位置（打开卡包时 = 卡包；收下 AI 的卡时 = 那张建议卡）；两样都没有就淡入。
function fcFlip(root, change, from) {
  const was = new Map([...root.querySelectorAll('[data-id]')].map((e) => [e.dataset.id, e.getBoundingClientRect()]));
  change();
  [...root.querySelectorAll('[data-id]')].forEach((e, i) => {
    const a = from?.(e, i) || was.get(e.dataset.id), b = e.getBoundingClientRect();
    if (!a) return fcAnim(e, [{ opacity: 0, transform: 'scale(.92)' }, {}], FC.inMs);
    const dx = a.left + a.width / 2 - b.left - b.width / 2, dy = a.top + a.height / 2 - b.top - b.height / 2;
    if (Math.abs(dx) + Math.abs(dy) < 1 && !a.rot) return;
    fcAnim(e, [{ transform: `translate(${dx}px,${dy}px) rotate(${a.rot || 0}deg) scale(${a.width / b.width})` }, {}], FC.moveMs, { delay: a.delay || 0 });
  });
}

/* ───────── 小菜单（卡包、子卡包、卡的 "⋯"，首页的 "＋"）─────────
   项：{ i 图标, t 字, act } ；{ colors: 当前色, pick }；删除带 confirm：点第一下变成"确认删除 + 去向"，第二下才删。
   act 返回数组 = 原地换成下一级（"移到" 的目标列表）。 */
function fcMenu(anchor, items) {
  document.querySelector('.fcmenu')?.remove();
  const m = document.body.appendChild(Object.assign(document.createElement('div'), { className: 'fcmenu' }));
  const draw = (list) => {
    m.innerHTML = list.map((it, k) => it.colors ? `<div class="fmc">${FC.colors.map((c) => `<i data-c="${c}" class="${c === it.colors ? 'on' : ''}" style="background:var(${c})"></i>`).join('')}</div>`
      : `<button data-k="${k}" class="${it.armed ? 'armed' : ''}">${ic(it.i)}<span>${it.t}</span>${it.sub ? `<small>${it.sub}</small>` : ''}</button>`).join('');
    m.onclick = (e) => {
      e.stopPropagation();
      const c = e.target.closest('[data-c]'), b = e.target.closest('[data-k]');
      if (c) return close(list.find((it) => it.colors).pick(c.dataset.c));
      if (!b) return;
      const it = list[b.dataset.k];
      if (it.confirm && !it.armed) return draw(list.map((x) => x === it ? { ...x, t: '确认删除', sub: it.confirm, armed: 1 } : x));
      const nextList = it.act();
      Array.isArray(nextList) ? draw(nextList) : close();
    };
  };
  const close = () => { m.remove(); removeEventListener('pointerdown', out, true); };
  const out = (e) => !m.contains(e.target) && close();
  draw(items);
  const r = anchor.getBoundingClientRect();
  Object.assign(m.style, { top: Math.min(r.bottom + 6, innerHeight - m.offsetHeight - 12) + 'px', left: Math.max(12, Math.min(r.right - m.offsetWidth, innerWidth - m.offsetWidth - 12)) + 'px' });
  fcAnim(m, [{ opacity: 0, transform: 'translateY(-4px) scale(.98)' }, {}], 200);
  setTimeout(() => addEventListener('pointerdown', out, true));
}
// "移到" 的目标：每个卡包和它的子卡包（不含卡现在所在的那一个）
const fcTargets = (skip, go) => FC_DECKS.flatMap((p) => [p, ...p.kids]).filter((d) => d.id !== skip)
  .map((d) => ({ i: fcPack(d.id) === d ? 'pack' : 'chev', t: fcPath(d.id).join(' · '), act: () => go(d.id) }));
// 就地改名：名字变成可编辑，回车 / 失焦提交，Esc 还原
function fcRename(el, commit) {
  const old = el.textContent;
  el.contentEditable = 'plaintext-only'; el.focus();
  getSelection().selectAllChildren(el);
  el.onkeydown = (e) => { e.stopPropagation(); if (e.key === 'Enter') { e.preventDefault(); el.blur(); } if (e.key === 'Escape') { el.textContent = old; el.blur(); } };
  el.onblur = () => { el.contentEditable = 'false'; el.onblur = null; commit(el.textContent.trim()); };
}
const fcPackMenu = (p, el, redraw, more = []) => fcMenu(el, [
  { i: 'edit', t: '重命名', act: () => fcRename(document.querySelector(`[data-name="${p.id}"]`), (v) => { if (v) p.name = v; redraw(); }) },
  ...more,
  { colors: p.c, pick: (c) => { p.c = c; redraw(); } },
  { i: 'trash', t: '删除', confirm: `${fcIn(p).length} 张 → 收集盒`, act: () => { fcMove(fcIn(p).map((c) => c.id), 'inbox'); FC_DECKS.splice(FC_DECKS.indexOf(p), 1); redraw(true); } },
]);

/* ───────── 页内切换：网址跟着变，后退可用 ───────── */
let FCS = null, FC_EDITING = false;
const fcUrl = () => new URLSearchParams(location.search);
function fcGo(params, opts = {}) {
  history.pushState(null, '', '?' + new URLSearchParams({ s: 'cards', v: 'j', ...params }));
  fcRender(opts);
}
function fcRender(opts = {}) {
  document.querySelectorAll('.fcz, .fcmenu').forEach((e) => e.remove());
  FCS = null;
  const P = fcUrl(), m = P.get('m');
  if (m === 'study' || m === 'open') fcStudy(P, opts);
  else if (m === 'done') fcDone(opts.tally || { again: 3, wave: 5, tick: 11 }, opts.mins);
  else if (m === 'deck' && fcPack(P.get('d'))) fcDeck(fcPack(P.get('d')), P, opts.from);
  else fcHome(P);
}

/* ───────── 首页：左边今天 + 文件夹卡包 + 搜索，右边浮着当前卡包的卡 ─────────
   点文件夹 = 开始复习这一包（没有到期的就打开它）；左上角钮 = 进卡包；右上 "⋯" = 改。悬停 = 右边换成它的卡。 */
function fcHome(P = fcUrl()) {
  const main = $('main');
  main.innerHTML = `<div class="fch fhome"><header class="fhd"><h2>闪卡</h2><span class="fsp"></span>
      <label class="fsr">${ic('search')}<input placeholder="搜卡" value="${P.get('q') || ''}"></label><button class="fzb fadd">${ic('plus')}</button></header>
    <section class="today"></section><div class="fcols"><div class="fleft"><section class="fps"></section><section class="fhits"></section></div><section class="fstage"></section></div></div>`;
  const root = main.firstChild, input = root.querySelector('input'), stage = root.querySelector('.fstage');
  let peek = null, peekT = 0;
  const shown = () => FC_DECKS.filter((p) => !p.fixed || fcIn(p).length);
  const dueOf = (p) => fcIn(p).filter((c) => c.due).length;
  const draw = (anim) => {
    const due = shown().map((p) => ({ p, n: dueOf(p) })).filter((d) => d.n);
    const total = due.reduce((s, d) => s + d.n, 0);
    root.querySelector('.today').innerHTML = `<div class="big"><b>${total}</b><span>今天</span></div>
      <div class="mix"><div class="split">${due.map((d) => `<i style="flex:${d.n};background:var(${d.p.c})"></i>`).join('')}</div>
      <div class="legend">${due.map((d) => `<span><i style="background:var(${d.p.c})"></i>${d.p.name}<small>${d.n}</small></span>`).join('')}</div></div>
      <div class="meta">约 ${Math.ceil(total * 0.7)} 分钟<br>连续 ${FC_STREAK} 天</div>${total ? `<button class="go">${ic('play')}开始</button>` : ''}`;
    // 搜索：卡包名、子卡包名或卡里的字对上就留下；对上的卡列在下面
    const q = input.value.trim().toLowerCase(), hit = (s) => s.toLowerCase().includes(q);
    const cards = q ? FC_CARDS.filter((c) => hit(c.q) || hit(c.a)) : [];
    const packs = shown().filter((p) => !q || hit(p.name) || p.kids.some((k) => hit(k.name)) || cards.some((c) => fcPack(c.deck) === p));
    const ps = root.querySelector('.fps');
    const paint = () => (ps.innerHTML = packs.map(fcFolderHtml).join(''));
    anim ? fcFlip(ps, paint) : paint();
    const mark = (s) => q ? s.replace(new RegExp(q.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'gi'), (x) => `<mark>${x}</mark>`) : s;
    root.querySelector('.fhits').innerHTML = cards.slice(0, FC.hits).map((c) => `<button class="fhit" data-c="${c.id}" style="--rv:var(${fcPack(c.deck).c})">
      <i></i><b>${mark(c.q)}</b><span>${mark(c.a)}</span><small>${fcPath(c.deck).join(' · ')}</small><em class="st-${c.st}${c.due ? ' due' : ''}"></em></button>`).join('');
    if (!packs.includes(peek)) peek = null;
    show(peek || (P.get('peek') && fcPack(P.get('peek'))) || packs.slice().sort((a, b) => dueOf(b) - dueOf(a))[0], false);
  };
  // 右边：卡包名 + 到期 / 总数，下面它的卡散开浮着（到期的在前）；换卡包时卡从那个文件夹里飞出来
  function show(p, fly = true) {
    peek = p;
    root.querySelectorAll('.fp').forEach((e) => e.classList.toggle('on', e.dataset.id === `p:${p?.id}`));
    if (!p) return (stage.innerHTML = '');
    const all = fcIn(p), cs = all.slice().sort((a, b) => b.due - a.due).slice(0, FC.stageMax);
    stage.style.setProperty('--rv', `var(${p.c})`);
    stage.innerHTML = `<div class="fsh"><i class="tab"></i><b>${p.name}</b><span>${dueOf(p) ? `${dueOf(p)} 张到期 · ` : ''}共 ${all.length} 张</span></div>
      <div class="fsky">${cs.map((c, k) => { const [x, y, r] = FC.stageAt[k]; return `<div class="fo" style="left:${x}%;top:${y}%;--r:${r}deg;--bob:${(FC.bobS[0] + ((k * 0.37) % 1) * (FC.bobS[1] - FC.bobS[0])).toFixed(2)}s;--bd:${-k * 0.9}s" data-c="${c.id}">
        <div class="fo3"><div class="fof"><em class="st-${c.st}${c.due ? ' due' : ''}"></em><b class="${[...c.q].length <= FC.tileBig ? 'big' : ''}">${c.q}</b><small>${fcNext(c)}</small></div><div class="fob">${c.a}</div></div></div>`; }).join('')}</div>`;
    const from = fly && root.querySelector(`[data-id="p:${p.id}"]`)?.getBoundingClientRect();
    if (from) stage.querySelectorAll('.fo').forEach((e, k) => {
      const b = e.getBoundingClientRect(), dx = from.left + from.width / 2 - b.left - b.width / 2, dy = from.top + from.height * 0.3 - b.top - b.height / 2;
      fcAnim(e.firstElementChild, [{ opacity: 0, transform: `translate(${dx}px,${dy}px) rotate(0deg) scale(.35)` }, {}], FC.moveMs, { delay: k * FC.stagger * 1.5 });
    });
  }
  draw();
  input.addEventListener('input', () => { history.replaceState(null, '', '?' + new URLSearchParams({ s: 'cards', v: 'j', ...(input.value ? { q: input.value } : {}) })); draw(); });
  root.addEventListener('pointerover', (e) => {
    const f = e.target.closest('.fp'), p = f && fcPack(f.dataset.id.slice(2));
    clearTimeout(peekT);
    if (p && p !== peek) peekT = setTimeout(() => show(p), FC.peekMs);
  });
  root.addEventListener('click', (e) => {
    const t = e.target;
    if (t.closest('.today .go')) return fcGo({ m: 'study' }, { live: 1 });
    if (t.closest('.fadd')) return fcMenu(t.closest('.fadd'), [
      { i: 'edit', t: '新卡', act: () => fcEdit(null, (q, a) => { if (q) { FC_CARDS.push({ id: `c${++FC_N}`, deck: 'inbox', q, a, st: 'new', due: false, made: FC_N }); draw(true); } }) },
      { i: 'pack', t: '新卡包', act: () => fcNewPack(draw) },
    ]);
    const hitRow = t.closest('.fhit');
    if (hitRow) { const c = FC_CARDS.find((c) => c.id === hitRow.dataset.c); return fcGo({ m: 'deck', d: fcPack(c.deck).id, flip: c.id }); }
    const fo = t.closest('.fo');
    if (fo) return fo.classList.toggle('flip');
    const pack = t.closest('.fp');
    if (!pack || t.isContentEditable) return;
    const p = fcPack(pack.dataset.id.slice(2));
    if (t.closest('.fmb')) return fcPackMenu(p, t.closest('.fmb'), () => draw(true));
    if (t.closest('.fin') || !dueOf(p)) return fcGo({ m: 'deck', d: p.id }, { from: pack.querySelector('.ffr').getBoundingClientRect() });
    fcGo({ m: 'study', d: p.id }, { live: 1 });
  });
  if (P.get('menu')) root.querySelector(`[data-id="p:${P.get('menu')}"] .fmb`)?.click();
}
// 文件夹：后片（卡包色，带页签）→ 夹口露出的卡 → 前片（封面 + 名字 + 到期 / 总数 + 记住比例）
function fcFolderHtml(p) {
  const cs = fcIn(p), due = cs.filter((c) => c.due).length, peek = Math.max(1, Math.min(FC.peekMax, Math.ceil(cs.length / 4)));
  const cover = p.cov ? `<div class="fcv">${p.cov.includes('/') ? `<img src="${p.cov}" alt="" loading="lazy"${p.covAt ? ` style="object-position:${p.covAt}"` : ''}>` : photo(p.cov)}</div>` : `<div class="fcv gl"><svg viewBox="0 0 24 24">${GLYPH[p.id] || I[p.fixed ? 'inbox' : 'pack']}</svg></div>`;
  return `<div class="fp" data-id="p:${p.id}" style="--rv:var(${p.c})"><i class="fbk"></i>
    <div class="fpk">${Array.from({ length: peek }, (_, k) => `<i style="--k:${k}"></i>`).join('')}</div>
    <div class="ffr">${cover}<div class="fnm"><div class="dt" data-name="${p.id}">${p.name}</div>
      <div class="df">${due ? `<b>${due}</b>` : cs.length ? `<b class="done">${ic('tick')}</b>` : ''}<small>/ ${cs.length}</small><span class="keep"><i style="width:${fcKeep(cs)}%"></i></span></div></div>
      <button class="fin">${ic('enter')}</button>${p.fixed ? '' : `<button class="fmb">${ic('more')}</button>`}</div></div>`;
}
// 新卡包：空的一叠落进来，名字直接可写，颜色取还没用过的第一个；名字留空就收回去
function fcNewPack(draw) {
  const used = FC_DECKS.map((p) => p.c), p = { id: `p${Date.now()}`, name: '', c: FC.colors.find((c) => !used.includes(c)) || FC.colors[0], kids: [] };
  FC_DECKS.splice(FC_DECKS.length - 1, 0, p);
  draw(true);
  fcRename(document.querySelector(`[data-name="${p.id}"]`), (v) => { if (v) p.name = v; else FC_DECKS.splice(FC_DECKS.indexOf(p), 1); draw(true); });
}

/* ───────── 打开一个卡包：卡从包里滑出排成网格 ───────── */
function fcDeck(p, P, from) {
  const st = { f: P.get('f') || 'all', sort: 'due', sel: new Set(), sug: FC_SUGGEST.filter((s) => fcPack(s.deck) === p) };
  const main = $('main');
  main.innerHTML = `<div class="fch fdk"><header class="fhd"><button class="fzb back">${ic('chev')}</button><i class="tab"></i><h2 data-name="${p.id}"></h2><small class="cnt"></small><span class="fsp"></span>
      <span class="gox"></span><button class="fzb fnew">${ic('plus')}</button>${p.fixed ? '' : `<button class="fzb fmb">${ic('more')}</button>`}</header>
    <div class="fbar"><div class="fchips"></div><span class="fsp"></span><div class="fsw"><button data-s="due">${ic('again')}到期先后</button><button data-s="made">${ic('plus')}新建</button></div></div>
    <div class="fai"></div><div class="fgrid"></div><div class="fsel"></div></div>`;
  const root = main.firstChild, grid = root.querySelector('.fgrid');
  const head = () => {
    const cs = fcIn(p), due = cs.filter((c) => c.due).length;
    root.style.setProperty('--rv', `var(${p.c})`);
    root.querySelector('h2').textContent = p.name;
    root.querySelector('.cnt').textContent = cs.length;
    root.querySelector('.gox').innerHTML = due ? `<button class="go">${ic('play')}开始<small>${due}</small></button>` : '';
    root.querySelector('.fchips').innerHTML = FC_FILTERS.map(([k, t, f]) => `<button data-f="${k}" class="${k === st.f ? 'on' : ''}">${t}<small>${cs.filter(f).length}</small></button>`).join('');
    root.querySelectorAll('.fsw button').forEach((b) => b.classList.toggle('on', b.dataset.s === st.sort));
    root.querySelector('.fai').innerHTML = st.sug.length ? `<span class="fail">${ic('bolt')}<small>${st.sug.length}</small></span>` + st.sug.map((s, k) => `<div class="fsg" data-s="${k}">
      <b>${s.q}</b><span>${fcPath(s.deck).slice(-1)[0]} · ${s.src}</span><button class="fzb no">${ic('x')}</button><button class="fzb ok">${ic('tick')}</button></div>`).join('') : '';
    const n = st.sel.size;
    root.querySelector('.fsel').innerHTML = n ? `<b>${n}</b><button class="mv">${ic('move')}移到</button><button class="rm">${ic('trash')}删除</button><button class="fzb x">${ic('x')}</button>` : '';
    root.querySelector('.fsel').classList.toggle('on', !!n);
  };
  const cards = () => {
    const f = FC_FILTERS.find((x) => x[0] === st.f)[2], order = (c) => c.due ? -1 : c.st === 'new' ? 0 : parseInt(fcNext(c));
    return fcIn(p).filter(f).sort(st.sort === 'due' ? (a, b) => order(a) - order(b) : (a, b) => b.made - a.made);
  };
  // 网格：先放直接在包里的卡，再按子卡包分节（节头可改名、删）
  const paint = () => {
    const cs = cards();
    grid.innerHTML = [p, ...p.kids].map((d) => {
      const mine = cs.filter((c) => c.deck === d.id);
      if (d === p) return mine.length ? `<div class="fgs">${mine.map((c) => fcTile(c, st.sel)).join('')}</div>` : '';
      if (!mine.length && st.f !== 'all') return '';
      return `<h3 class="fsec" data-k="${d.id}"><span data-name="${d.id}">${d.name}</span><small>${mine.length}</small><button class="fmb">${ic('more')}</button></h3>
        <div class="fgs">${mine.map((c) => fcTile(c, st.sel)).join('')}</div>`;
    }).join('');
  };
  const redraw = (from) => { head(); fcFlip(grid, paint, from); };
  head(); paint();
  // 打开动画：每张卡从卡包的位置出发（叠着、略转），一张张滑到格子里
  if (from) {
    root.querySelectorAll('.fhd, .fbar, .fai, .fsec').forEach((e) => fcAnim(e, [{ opacity: 0 }, {}], FC.inMs, { delay: 120 }));
    fcFlip(grid, () => {}, (e, i) => ({ left: from.left, top: from.top, width: from.width, height: from.height, rot: ((i % 3) - 1) * FC.fanDeg, delay: Math.min(i, FC.staggerMax) * FC.stagger }));
  }
  const flip = P.get('flip');
  if (flip) grid.querySelector(`[data-id="${flip}"]`)?.classList.add('on');
  if (P.get('sel')) cards().slice(0, +P.get('sel')).forEach((c) => st.sel.add(c.id)), head(), paint();
  const del = (ids) => { fcDrop(ids); ids.forEach((id) => st.sel.delete(id)); redraw(); };
  const moveTo = (ids) => (to) => { fcMove(ids, to); ids.forEach((id) => st.sel.delete(id)); redraw(); };
  const tileOf = (el) => FC_CARDS.find((c) => c.id === el.closest('.ft').dataset.id);

  root.addEventListener('click', (e) => {
    const t = e.target, b = (s) => t.closest(s);
    if (FC_DRAGGED) return;
    if (b('.back')) return fcGo({});
    if (b('.go')) return fcGo({ m: 'study', d: p.id, from: 'deck' }, { live: 1 });
    if (b('.fhd .fmb')) return fcPackMenu(p, b('.fmb'), (gone) => gone ? fcGo({}) : head(), [{ i: 'plus', t: '新子卡包', act: () => fcNewKid() }]);
    if (b('.fchips button')) { st.f = b('.fchips button').dataset.f; return redraw(); }
    if (b('.fsw button')) { st.sort = b('.fsw button').dataset.s; return redraw(); }
    if (b('.fnew')) return fcBlank(grid, p, () => redraw());
    const sg = b('.fsg');
    if (sg) {
      const s = st.sug[sg.dataset.s];
      if (b('.no')) return fcAnim(sg, [{}, { opacity: 0, transform: 'scale(.94)' }], FC.inMs, { fill: 'forwards', easing: 'ease-in' }).finished.then(() => { st.sug.splice(st.sug.indexOf(s), 1); head(); });
      if (b('.ok')) {
        const r = sg.getBoundingClientRect(), c = { id: `c${++FC_N}`, deck: s.deck, q: s.q, a: s.a, st: 'new', due: false, made: FC_N };
        FC_CARDS.push(c); st.sug.splice(st.sug.indexOf(s), 1); st.f = 'all';
        return redraw((el) => el.dataset.id === c.id && { left: r.left, top: r.top, width: r.width, height: r.height, rot: -3 });
      }
      return;
    }
    const sec = b('.fsec .fmb');
    if (sec) {
      const k = p.kids.find((k) => k.id === b('.fsec').dataset.k), mine = FC_CARDS.filter((c) => c.deck === k.id);
      return fcMenu(sec, [{ i: 'edit', t: '重命名', act: () => fcRename(b('.fsec').querySelector('[data-name]'), (v) => { if (v) k.name = v; paint(); }) },
        { i: 'trash', t: '删除', confirm: `${mine.length} 张 → ${p.name}`, act: () => { fcMove(mine.map((c) => c.id), p.id); p.kids.splice(p.kids.indexOf(k), 1); redraw(); } }]);
    }
    const sel = root.querySelector('.fsel');
    if (b('.fsel .x')) { st.sel.clear(); return redraw(); }
    if (b('.fsel .rm')) return del([...st.sel]);
    if (b('.fsel .mv')) return fcMenu(b('.mv'), fcTargets(null, moveTo([...st.sel])));
    if (!b('.ft') || sel.contains(t)) return;
    const c = tileOf(t);
    if (b('.ft .fmb')) return fcMenu(b('.fmb'), [{ i: 'edit', t: '编辑', act: () => fcEditTile(c) },
      { i: 'move', t: '移到', act: () => fcTargets(c.deck, moveTo([c.id])) }, { i: 'trash', t: '删除', act: () => del([c.id]) }]);
    if (b('.fed')) return fcEditTile(c);
    if (b('.fck') || st.sel.size) { st.sel.has(c.id) ? st.sel.delete(c.id) : st.sel.add(c.id); b('.ft').classList.toggle('sel'); return head(); }
    b('.ft').classList.toggle('on');   // 点卡 = 翻面看答案，再点翻回来
  });
  const fcEditTile = (c) => fcEdit(c, (q, a) => { if (q) Object.assign(c, { q, a }); paint(); });
  const fcNewKid = () => {
    const k = { id: `k${Date.now()}`, name: '' };
    p.kids.push(k); st.f = 'all'; redraw();
    fcRename(grid.querySelector(`[data-name="${k.id}"]`), (v) => { if (v) k.name = v; else p.kids.splice(p.kids.indexOf(k), 1); paint(); });
  };
  fcCardDrag(grid, p, st, (ids, to) => moveTo(ids)(to));
}
function fcTile(c, sel) {
  return `<div class="ft${sel.has(c.id) ? ' sel' : ''}" data-id="${c.id}"><div class="ftin">
    <div class="ftf"><div class="tq ${[...c.q].length > FC.tileBig ? 'long' : ''}">${c.q}</div><div class="tf"><i class="st-${c.st}${c.due ? ' due' : ''}"></i>${fcNext(c)}</div></div>
    <div class="ftb"><p>${c.a}</p><button class="fzb fed">${ic('edit')}</button></div></div>
    <i class="fck">${ic('tick')}</i><button class="fmb">${ic('more')}</button></div>`;
}
// ＋ 新卡：一张空卡背面朝上落进网格最前面（直接放在包里，不进子卡包），翻过来就是问题 / 答案两栏；
//   回车从问题跳到答案，再回车收下；空着失焦就收回
function fcBlank(grid, p, done) {
  if (grid.querySelector('.ft.new')) return grid.querySelector('.ft.new [data-ph]').focus();
  const deck = p.id;
  let gs = grid.firstElementChild;
  if (!gs || !gs.matches('.fgs')) gs = grid.insertAdjacentElement('afterbegin', Object.assign(document.createElement('div'), { className: 'fgs' }));
  fcFlip(grid, () => gs.insertAdjacentHTML('afterbegin', `<div class="ft new on" data-id="new"><div class="ftin">
    <div class="ftf"><div class="tq" contenteditable="plaintext-only" data-ph="问题"></div><div class="ta" contenteditable="plaintext-only" data-ph="答案"></div><button class="fzb ok">${ic('tick')}</button></div>
    <div class="ftb"></div></div></div>`));
  const el = gs.firstChild, [q, a] = el.querySelectorAll('[data-ph]');
  requestAnimationFrame(() => requestAnimationFrame(() => { el.classList.remove('on'); q.focus(); }));
  const commit = () => {
    if (!el.isConnected) return;
    const qt = q.textContent.trim();
    if (qt) FC_CARDS.push({ id: `c${++FC_N}`, deck, q: qt, a: a.textContent.trim(), st: 'new', due: false, made: FC_N });
    el.remove(); done();
  };
  q.onkeydown = (e) => { e.stopPropagation(); if (e.key === 'Enter') { e.preventDefault(); a.focus(); } if (e.key === 'Escape') q.textContent = '', commit(); };
  a.onkeydown = (e) => { e.stopPropagation(); if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); commit(); } if (e.key === 'Escape') commit(); };
  el.querySelector('.ok').onclick = (e) => { e.stopPropagation(); commit(); };
  el.addEventListener('focusout', () => setTimeout(() => !el.contains(document.activeElement) && commit()));
}
// 拖卡到别的卡包：拖起来底下升起一排小卡包（各卡包和本包的子卡包），放上去就搬过去；拖的是已选中的卡就整批搬
let FC_DRAGGED = false;
function fcCardDrag(grid, p, st, move) {
  let s = null;
  grid.addEventListener('pointerdown', (e) => {
    const t = e.target.closest('.ft');
    if (!t || t.classList.contains('new') || e.target.closest('button') || e.button) return;
    s = { t, x: e.clientX, y: e.clientY, id: e.pointerId };
  });
  addEventListener('pointermove', (e) => {
    if (!s) return;
    const dx = e.clientX - s.x, dy = e.clientY - s.y;
    if (!s.ghost) {
      if (Math.hypot(dx, dy) < FC.dragPx) return;
      const r = s.t.getBoundingClientRect();
      s.ids = st.sel.has(s.t.dataset.id) ? [...st.sel] : [s.t.dataset.id];
      s.ghost = document.body.appendChild(Object.assign(s.t.cloneNode(true), { className: 'ft fghost' + (s.ids.length > 1 ? ' many' : '') }));
      Object.assign(s.ghost.style, { left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px' });
      if (s.ids.length > 1) s.ghost.insertAdjacentHTML('beforeend', `<b class="fgn">${s.ids.length}</b>`);
      s.ids.forEach((id) => grid.querySelector(`[data-id="${id}"]`)?.classList.add('lift'));
      const near = [...p.kids, ...FC_DECKS.filter((d) => d !== p)].filter((d) => !s.ids.every((id) => FC_CARDS.find((c) => c.id === id).deck === d.id));
      s.rail = document.body.appendChild(Object.assign(document.createElement('div'), { className: 'frail' }));
      s.rail.innerHTML = near.map((d) => { const pk = fcPack(d.id); return `<div class="fri" data-to="${d.id}" style="--rv:var(${pk.c})">${fcStack(FC_CARDS.filter((c) => c.deck === d.id || (pk === d && fcIn(pk).includes(c))).length).html}<b>${d.name}</b></div>`; }).join('');
      fcAnim(s.rail, [{ opacity: 0, transform: 'translate(-50%,24px)' }, {}], FC.inMs);
    }
    const over = document.elementFromPoint(e.clientX, e.clientY)?.closest('.fri');
    // 悬在目标上时卡缩小，让开底下的卡包
    s.ghost.style.transform = `translate(${dx}px,${dy}px) rotate(${Math.max(-6, Math.min(6, dx * 0.03))}deg) scale(${over ? FC.dropS : 1})`;
    s.rail.querySelectorAll('.fri').forEach((r) => r.classList.toggle('on', r === over));
    s.over = over;
  });
  addEventListener('pointerup', () => {
    if (!s) return;
    const d = s; s = null;
    if (!d.ghost) return;
    FC_DRAGGED = true; setTimeout(() => (FC_DRAGGED = false));
    d.rail.remove();
    if (d.over) { d.ghost.remove(); return move(d.ids, d.over.dataset.to); }
    grid.querySelectorAll('.lift').forEach((t) => t.classList.remove('lift'));
    fcAnim(d.ghost, [{ transform: d.ghost.style.transform }, { transform: 'none' }], FC.moveMs, { fill: 'forwards' }).finished.then(() => d.ghost.remove());
  });
}

/* ───────── 编辑：复用沉浸编辑页 pageJ，标题 = 问题，正文 = 答案 ───────── */
function fcEdit(c, after) {
  const sheet = c ? pageJ(false, { tt: c.q, bd: c.a }) : pageJ(true, 'blank');
  const h1 = sheet.querySelector('h1'), body = sheet.querySelector('.body');
  h1.contentEditable = body.contentEditable = 'plaintext-only';
  Object.assign(h1.dataset, { ph: '问题' }); Object.assign(body.dataset, { ph: '答案' });
  if (c) { h1.textContent = c.q; body.textContent = c.a; sheet.querySelector('.zpath').innerHTML = fcCrumbs(fcPath(c.deck)); }
  FC_EDITING = true;
  (c ? body : h1).focus();
  const close = () => {
    removeEventListener('keydown', esc, true);
    FC_EDITING = false;
    sheet.classList.add('out');
    sheet.addEventListener('animationend', () => sheet.remove(), { once: true });
    after(h1.textContent.trim(), body.innerText.trim());
  };
  const esc = (e) => { if (e.key === 'Escape') { e.stopPropagation(); close(); } };
  sheet.querySelector('.back').addEventListener('click', close);
  addEventListener('keydown', esc, true);
}

/* ───────── 复习：一张卡，答案盖着纸；‹ › 换卡；揭开后拖卡评分 ───────── */
function fcStudy(P, opts) {
  const d = P.get('d'), queue = (d && fcPack(d) ? fcIn(fcPack(d)) : FC_CARDS).filter((c) => c.due);
  const direct = !opts.live, t = P.get('t');   // 直接打开网址 = 样张：停在第 FC_START 张，前面的已评；&t=choice|multi|cloze|type|img 把这种题排到最前、从它开始
  if (t) queue.sort((a, b) => (fcKind(b) === t) - (fcKind(a) === t));
  const S = FCS = { queue, pos: direct && !t ? Math.min(FC_START, queue.length) - 1 : 0, rated: new Map(), ans: new Map(), t0: Date.now() };
  if (direct) queue.slice(0, S.pos).forEach((c) => S.rated.set(c.id, 'tick'));
  const root = S.root = document.body.appendChild(Object.assign(document.createElement('div'), { className: 'zen fcz' }));
  root.style.setProperty('--cover-tex', toothTile(FC.cover, FC.coverK));
  root.innerHTML = `<div class="zbar"><span class="zb back">${ic('chev')}</span><span class="zpath"></span><span class="sp"></span><span class="prog"></span></div>
    <div class="desk"></div><div class="fpile"></div>`;
  root.querySelector('.back').addEventListener('click', () => fcGo(P.get('from') === 'deck' ? { m: 'deck', d } : {}));   // 从哪儿来回哪儿去：卡包页进来的回卡包，其余回首页
  if (!queue.length) return fcFinish();
  if (t && P.get('ans')) S.ans.set(queue[0].id, FC_DEMO_ANS[t]);   // 样张：判完的样子（不自动飞走）
  fcShow(P.get('m') === 'open' || S.ans.has(queue[0]?.id) && S.pos === 0, 'none');
  if (P.get('drag')) { const c = root.querySelector('.fcard'); c.style.transform = fcPose(c, FC.rateX * 0.8, -12); }
}
const FC_DEMO_ANS = { choice: { picked: [1] }, multi: { picked: [0, 2] }, cloze: { v: ['1994', '营业税'] }, type: { mine: '旋钮的位置和灶眼的位置一一对上' }, qa: {}, img: {} };
// 判完：记下作答，卡换成揭开的样子（对的绿、错的珊瑚，亮出正确项），停一会儿自动评分；想改评用 ‹
function fcJudged(c, ans, ok) {
  const S = FCS, g = ok ? 'tick' : 'again';
  S.ans.set(c.id, ans);
  fcShow(true, 'none');
  S.root.querySelector(`.rate [data-g="${g}"]`).classList.add('on');
  S.busy = true;
  setTimeout(() => { S.busy = false; if (S.queue[S.pos] === c && !S.rated.has(c.id)) fcRate(g); }, FC_RM ? 0 : FC.judgeMs);
}
// 下一个要做的：pos 之后第一张没评的，没有就从头找，全评完就结束
const fcAhead = (S) => { const n = S.queue.length; for (let k = 1; k <= n; k++) { const i = (S.pos + k) % n; if (!S.rated.has(S.queue[i].id)) return i; } return -1; };
function fcShow(open, how) {
  const S = FCS, c = S.queue[S.pos], g = S.rated.get(c.id);
  fcCard(S.root, c, open || !!g);
  const n = S.queue.length;
  S.root.querySelector('.prog').innerHTML = n <= FC.dotsMax
    ? `<span class="fdots">${S.queue.map((q, i) => `<i class="${S.rated.has(q.id) ? 'done' : ''}${i === S.pos ? ' cur' : ''}"></i>`).join('')}</span>`
    : `${S.rated.size} / ${n}<i><b style="width:${(S.rated.size / n) * 100}%"></b></i>`;
  S.root.querySelector('.fpile').innerHTML = S.rated.size ? `${fcStack(S.rated.size).html}<small>${S.rated.size}</small>` : '';
  const desk = S.root.querySelector('.desk'), card = desk.querySelector('.fcard');
  desk.querySelector('.prev').classList.toggle('off', S.pos === 0);
  if (g) desk.querySelector(`.rate [data-g="${g}"]`).classList.add('on');
  // 进场：从后面那叠升上来（下一张）、从左边回来（上一张）
  const from = { rise: 'translateY(8px) scale(.97)', back: 'translateX(-56px) rotate(-2deg)', fwd: 'translateX(56px) rotate(2deg)' }[how];
  if (from) fcAnim(card, [{ transform: from, opacity: how === 'rise' ? 1 : 0 }, {}], how === 'rise' ? FC.riseMs : FC.navMs);
  desk.querySelector('.rate').addEventListener('click', (e) => { const b = e.target.closest('button'); if (b) fcRate(b.dataset.g); });
  desk.querySelector('.prev').addEventListener('click', () => fcNav(-1));
  desk.querySelector('.next').addEventListener('click', () => fcNav(1));
  card.querySelector('.fed').addEventListener('click', () => fcEdit(c, (q, a) => { if (q) Object.assign(c, { q, a }); fcShow(S.root.classList.contains('open'), 'none'); }));
  fcRateDrag(card);
}
// ‹ 上一张（已评的会亮出原来的评分，可以改评）；› 跳过，到下一张
function fcNav(dir) {
  const S = FCS;
  if (!S || S.busy) return;
  const to = dir < 0 ? S.pos - 1 : S.pos + 1 < S.queue.length ? S.pos + 1 : fcAhead(S);
  if (to < 0 || to === S.pos) return;
  S.busy = true;
  fcAnim(S.root.querySelector('.fcard'), [{}, { transform: `translateX(${dir * -56}px) rotate(${dir * -2}deg)`, opacity: 0 }], FC.navMs * 0.7, { easing: 'ease-in', fill: 'forwards' })
    .finished.then(() => { S.pos = to; S.busy = false; fcShow(false, dir < 0 ? 'back' : 'fwd'); });
}
// 评分：卡朝评分方向飞出，落到右下的已做堆；下一张从后面升上来
const FC_DIR = { again: [-1, 0], wave: [0, -1], tick: [1, 0] };
function fcRate(g, pose) {
  const S = FCS;
  if (!S || S.busy || !S.root.classList.contains('open')) return;
  S.busy = true;
  S.rated.set(S.queue[S.pos].id, g);
  const card = S.root.querySelector('.fcard'), pile = S.root.querySelector('.fpile').getBoundingClientRect(), r = card.getBoundingClientRect();
  const [ux, uy] = FC_DIR[g], p = pose || { x: 0, y: 0, rot: 0 };
  const px = p.x + pile.left + pile.width / 2 - (r.left + r.width / 2), py = p.y + pile.top + pile.height / 2 - (r.top + r.height / 2);
  card.style.transformOrigin = '50% 50%';
  fcAnim(card, [{ transform: `translate(${p.x}px,${p.y}px) rotate(${p.rot}deg)` },
    { transform: `translate(${p.x + ux * FC.flyOut}px,${p.y + uy * FC.flyOut}px) rotate(${p.rot + ux * 6}deg) scale(.9)`, offset: 0.35 },
    { transform: `translate(${px}px,${py}px) rotate(${4 + p.rot / 3}deg) scale(${FC.pileS})` }], FC.flyMs, { easing: 'cubic-bezier(.4,0,.2,1)', fill: 'forwards' })
    .finished.then(() => {
      S.busy = false;
      const i = fcAhead(S);
      if (i < 0) return fcFinish();
      S.pos = i; fcShow(false, 'rise');
    });
}
// 拖卡评分：卡绕底边中点跟手转；朝哪边拖，那边的字淡淡浮出来；过了阈值松手就评，否则弹回
function fcPose(card, dx, dy) {
  const g = Math.abs(dx) > -dy ? (dx > 0 ? 'tick' : 'again') : 'wave', k = g === 'wave' ? -dy / FC.rateY : Math.abs(dx) / FC.rateX;
  const rot = Math.max(-FC.tiltMax, Math.min(FC.tiltMax, dx * FC.tiltPerPx));
  card.querySelectorAll('.stamp').forEach((s) => (s.style.opacity = s.dataset.g === g ? Math.min(1, k) : 0));
  card.dataset.g = k >= 1 ? g : '';
  return `translate(${dx}px,${dy}px) rotate(${rot}deg)`;
}
function fcRateDrag(card) {
  let s = null;
  card.addEventListener('pointerdown', (e) => {
    if (!FCS.root.classList.contains('open') || e.target.closest('.peel, button, input') || FCS.busy) return;
    card.setPointerCapture(e.pointerId);
    card.classList.add('drag');
    s = { x: e.clientX, y: e.clientY, dx: 0, dy: 0 };
  });
  card.addEventListener('pointermove', (e) => {
    if (!s) return;
    s.dx = e.clientX - s.x; s.dy = Math.min(e.clientY - s.y, 40);
    card.style.transform = fcPose(card, s.dx, s.dy);
  });
  card.addEventListener('pointerup', () => {
    if (!s) return;
    const { dx, dy } = s, g = card.dataset.g; s = null;
    card.classList.remove('drag');
    if (g) return fcRate(g, { x: dx, y: dy, rot: Math.max(-FC.tiltMax, Math.min(FC.tiltMax, dx * FC.tiltPerPx)) });
    card.style.transform = '';
    card.querySelectorAll('.stamp').forEach((x) => (x.style.opacity = 0));
  });
}
function fcFinish() {
  const S = FCS, tally = { again: 0, wave: 0, tick: 0 };
  S.rated.forEach((g) => tally[g]++);
  history.pushState(null, '', '?s=cards&v=j&m=done');
  fcRender({ tally, mins: Math.max(1, Math.round((Date.now() - S.t0) / 60000)) });
}

// 画一张卡（问题、答案、封纸、评分、‹ ›、拖卡时浮出的三个字），算好封纸形状，绑上撕纸
function fcCard(root, c, revealed) {
  const h = Math.max(FC.cardH[0], Math.min(FC.cardH[1], innerHeight - FC.top - FC.rateRoom));
  const top = Math.max(FC.top, (innerHeight - h - FC.rateRoom) / 2);
  const tear = (fcUrl().get('reveal') || FC.reveal) === 'tear';
  const kind = fcKind(c), ans = FCS?.ans.get(c.id), zone = FC.qZoneKind[kind === 'multi' ? 'choice' : kind] || FC.qZone;
  const qh = Math.round(h * zone), pk = fcPack(c.deck), long = [...c.q.replace(/==/g, '')].length > FC.qBig || kind === 'img';
  root.classList.toggle('open', revealed);
  root.querySelector('.zpath').innerHTML = fcCrumbs(fcPath(c.deck));
  const desk = root.querySelector('.desk');
  Object.entries({ top, width: FC.cardW, '--ch': h, '--qh': qh, '--stub': FC.stubH }).forEach(([k, v]) => desk.style.setProperty(k, v + 'px'));
  desk.innerHTML = `<div class="under u2"></div><div class="under u1"></div>
    <article class="fcard k-${kind}${kind === 'multi' ? ' k-choice' : ''}${ans ? ' judged' : ''}${tear || c.t === 'choice' ? '' : ' flipm'}" style="--rv:var(${pk.c})">
      <div class="qz"><div class="cm"><i></i>${fcPath(c.deck).slice(-1)[0]}</div>${c.img ? `<div class="qimg">${photo(c.img)}</div>` : ''}<div class="q ${long ? 'long' : ''}"><span>${c.t === 'cloze' ? fcCloze(c.q, ans) : c.q}</span></div>${c.t === 'type' ? `<input class="fty" placeholder="写下你的答案" value="${ans?.mine || ''}">` : ''}</div>
      <div class="az">${fcAnswer(c, ans)}</div>
      ${c.t === 'choice' || !tear ? '' : `<div class="cover"><div class="core"></div><div class="stub"></div>${revealed ? '' : '<div class="peel"><div class="shade"></div><div class="paper"><div class="gloss"></div></div></div>'}</div>`}
      <button class="zb fed">${ic('edit')}</button>
      ${FC_RATES.map(([g, t]) => `<span class="stamp s-${g}" data-g="${g}">${ic(g)}${t}</span>`).join('')}
    </article>
    <button class="zb fnav prev">${ic('chev')}</button><button class="zb fnav next">${ic('chev')}</button>
    <div class="rate">${FC_RATES.map(([g, t, s]) => `<button data-g="${g}">${ic(g)}<span>${t}</span><small>${s}</small></button>`).join('')}</div>`;
  const card = desk.querySelector('.fcard'), peel = desk.querySelector('.peel');
  if (desk.querySelector('.cover')) fcShape(desk.querySelector('.cover'));
  // 揭开（撕开或翻过来）：作答题把写的字抄进对照栏
  const onOpen = () => {
    root.classList.add('open');
    const ty = card.querySelector('.fty');
    if (ty) { const mine = ty.value.trim(); FCS.ans.set(c.id, { mine }); card.querySelector('.mine').textContent = mine || '—'; ty.blur(); }
  };
  if (peel) fcTearable(peel, onOpen);
  // 空格、作答回车、填空空着回车都走这里；翻面模式下点卡也是
  FCS.reveal = () => {
    if (root.classList.contains('open') || c.t === 'choice') return;
    if (peel) return peel.dispatchEvent(new Event('tear'));
    if (FC_RM) return onOpen();
    const turn = (a, b, ease) => card.animate([{ transform: `perspective(1600px) rotateY(${a}deg)` }, { transform: `perspective(1600px) rotateY(${b}deg)` }], { duration: FC.turnMs / 2, easing: ease });
    turn(0, 90, 'cubic-bezier(.5,0,1,.6)').finished.then(() => { onOpen(); turn(-90, 0, 'cubic-bezier(0,.4,.3,1)'); });
  };
  if (!tear) card.addEventListener('click', (e) => !e.target.closest('button, input, .opt') && FCS.reveal());
  if (!ans) fcAsk(card, c);
}
// 答案区：问答 = 答案；选择 = 选项列表（不盖纸）；填空 = 整句、答案描线；作答 = 你写的 | 答案 并排
function fcAnswer(c, ans) {
  if (c.t === 'choice') {
    const multi = fcMulti(c), picked = new Set(ans?.picked || []);
    const row = (i) => { const [t, r] = c.opts[i], p = picked.has(i), st = !ans ? '' : r ? (p || !multi ? 'right' : 'right miss') : p ? 'wrong' : 'dim';   // miss = 对的但没选上
      return `<button class="opt ${st}" data-o="${i}"><i class="ob">${st.startsWith('right') ? ic('tick') : st === 'wrong' ? ic('x') : ''}</i><span>${t}</span></button>`; };
    return `<div class="opts${multi ? ' multi' : ''}">${fcOrder(c).map(row).join('')}</div>${multi && !ans ? '<button class="fok" disabled>确定</button>' : ''}`;
  }
  if (c.t === 'cloze') return `<p>${c.q.replace(/==(.+?)==/g, '<mark>$1</mark>')}</p>`;
  if (c.t === 'type') return `<div class="cmp"><div><small>你写的</small><p class="mine">${ans?.mine || '—'}</p></div><div><small>答案</small><p>${c.a}</p></div></div>`;
  return `<p>${c.a}</p>`;
}
// 填空：没答 = 每个空一个输入框（宽按答案字数）；判完 = 对的绿线，错的珊瑚线 + 划掉你写的
function fcCloze(q, ans) {
  let k = 0;
  return q.replace(/==(.+?)==/g, (_, w) => {
    const i = k++, v = ans?.v?.[i];
    if (!ans?.v) return `<input class="fbl" data-k="${i}" style="width:${[...w].length * 0.75 + 1.2}em">`;
    return v === w ? `<span class="bl ok">${w}</span>` : `<span class="bl bad"><s>${v || '　'}</s>${w}</span>`;
  });
}
// 作答：选择点一个就判（多个对的：点选后按"确定"）；填空回车判（一个都没填 = 撕开自评）；作答回车 = 撕开
function fcAsk(card, c) {
  if (c.t === 'choice') {
    const multi = fcMulti(c), picked = new Set(), ok = card.querySelector('.fok');
    const judge = () => fcJudged(c, { picked: [...picked] }, c.opts.every(([, r], i) => !!r === picked.has(i)));
    card.querySelector('.az').addEventListener('click', (e) => {
      if (e.target.closest('.fok')) return picked.size && judge();
      const o = e.target.closest('.opt');
      if (!o) return;
      const i = +o.dataset.o;
      if (!multi) { picked.add(i); return judge(); }
      picked.has(i) ? picked.delete(i) : picked.add(i);
      o.classList.toggle('sel', picked.has(i));
      ok.disabled = !picked.size;
    });
  }
  if (c.t === 'cloze') {
    const ins = [...card.querySelectorAll('.fbl')], words = [...c.q.matchAll(/==(.+?)==/g)].map((m) => m[1]);
    ins.forEach((el, k) => el.addEventListener('keydown', (e) => {
      if (e.key !== 'Enter') return;
      e.preventDefault();
      const v = ins.map((x) => x.value.trim());
      if (!v.some(Boolean)) return FCS.reveal();
      if (!el.value.trim() && k < ins.length - 1) return ins[k + 1].focus();
      fcJudged(c, { v }, v.every((x, i) => x === words[i]));
    }));
    if (FCS.root.isConnected && document.hasFocus()) ins[0]?.focus();
  }
  if (c.t === 'type') {
    const ty = card.querySelector('.fty');
    ty.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); FCS.reveal(); } });
  }
}

/* ───────── 结束：卡按评分落成三小堆 ───────── */
function fcDone(tally, mins) {
  const total = tally.again + tally.wave + tally.tick;
  const root = document.body.appendChild(Object.assign(document.createElement('div'), { className: 'zen fcz fdone' }));
  root.innerHTML = `<div class="fdw"><div class="fpiles">${FC_RATES.map(([g, t]) => { const { L, html } = fcStack(tally[g]);
    return `<div class="dpl" style="--th:${L * FC.layerPx}px"><div class="dps">${tally[g] ? html + `<div class="dtop">${ic(g)}</div>` : ''}</div><div class="dl">${ic(g)}${t}<b>${tally[g]}</b></div></div>`; }).join('')}</div>
    <div class="dmeta"><span><b>${total}</b> 张</span><span><b>${mins || 14}</b> 分钟</span><span>连续 <b>${FC_STREAK + 1}</b> 天</span></div>
    <button class="go">${ic('tick')}完成</button></div>`;
  root.querySelector('.go').addEventListener('click', () => fcGo({}));
  // 一层层落下：堆与堆错开，层与层错开
  root.querySelectorAll('.dps').forEach((p, k) => [...p.querySelectorAll('.fsk i, .dtop')].forEach((e, j) =>
    fcAnim(e, [{ opacity: 0, transform: `translateY(-90px) rotate(${(k - 1) * 8 + (j % 2 ? 3 : -3)}deg)` }, { opacity: 1 }], FC.landMs, { delay: k * FC.landGap + j * FC.landGap / 3 })));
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
      { duration: FC_RM ? 1 : FC.fallMs, easing: 'cubic-bezier(.45,0,.9,.6)', fill: 'forwards' }).finished.then(() => peel.remove());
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

// CSS 要用的数从 FC 写进变量（只此一份）
function fcVars() {
  const v = { '--fc-fw': FC.folderW + 'px', '--fc-fh': FC.folderH + 'px', '--fc-front': FC.frontK * 100 + '%', '--fc-cover': FC.coverK * 100 + '%', '--fc-open': FC.openDeg + 'deg', '--fc-rise': FC.peekRise + 'px', '--fc-sw': FC.stageCard + 'px', '--fc-bob': FC.bobPx + 'px',
    '--fc-pw': FC.packW + 'px', '--fc-ph': FC.packH + 'px', '--fc-layer': FC.layerPx + 'px', '--fc-fan': FC.fanDeg + 'deg', '--fc-lift': FC.fanLift + 'px',
    '--fc-tile': FC.tileW + 'px', '--fc-pile': FC.cardW * FC.pileS + 'px', '--fc-flip': FC.flipMs + 'ms', '--fc-spring': FC.spring };
  Object.entries(v).forEach(([k, x]) => document.body.style.setProperty(k, x));
}

SCREENS.cards = () => {
  fcIcons(); fcVars();
  addEventListener('popstate', () => fcRender());
  addEventListener('keydown', (e) => {
    if (!FCS || FC_EDITING || e.target.closest?.('input, [contenteditable="plaintext-only"]')) return;
    if (e.key === ' ') { e.preventDefault(); FCS.reveal?.(); }
    if (e.key === 'ArrowLeft') fcNav(-1);
    if (e.key === 'ArrowRight') fcNav(1);
    if (['1', '2', '3'].includes(e.key)) fcRate(FC_RATES[e.key - 1][0]);
  });
  fcRender();
};
