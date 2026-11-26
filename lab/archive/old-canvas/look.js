// 观感对比页：同一块样板（树、枢纽框、关系线、聊天栏、工具条、侧边栏占位），换新旧两份主题看。
// ?base=old 用改版前冻结的 look/old-default.toml，默认用 assets/theme/default.toml；?zoom=0.45 / 1 / 1.6。
// 界面部分的颜色、圆角、尺寸都从主题 [ui.*] 读进 CSS 变量，所以比的是两份主题数据，不是两套页面。

import { Camera } from './camera.js';
import { css } from './color.js';
import { content } from './data.js';
import { Scene } from './scene.js';
import { clearText } from './text.js';
import { Theme } from './theme.js';
import { parse } from './toml.js';

const q = new URLSearchParams(location.search);
const old = q.get('base') === 'old';
const theme = new Theme(parse(await (await fetch(old ? 'look/old-default.toml' : 'assets/theme/default.toml')).text()));
const t = theme.t;
const col = (s) => css(theme.color(s));

// ── 界面变量 ──
const ui = t.ui;
const vars = {
  '--paper': col(t.global.background), '--ink': col(ui.button.title.color), '--ink2': col(ui.chat_status.title.color),
  '--line': col(ui.panel.stroke.color), '--side': col(ui.chat.fill), '--card': col(ui.input.fill), '--fill': col(ui.ink_bar.fill),
  '--bubble': col(ui.chat_bubble.fill), '--accent': col(ui.state.selected.fill), '--send-bg': col(ui.chat_send.fill),
  '--icon': col(ui.icon.stroke.color), '--font': t.global.font,
  '--chat-w': `${ui.chat.size[0]}px`, '--chat-pad': `${ui.chat.padding}px`, '--head-h': `${ui.chat_head.size[1]}px`,
  '--head-size': `${ui.chat_head.title.size}px`, '--head-weight': ui.chat_head.title.weight,
  '--bubble-w': `${ui.chat_bubble.size[0]}px`, '--bubble-r': `${ui.chat_bubble.radius}px`, '--panel-r': `${ui.chat_canvas.radius}px`,
  '--btn-r': `${ui.icon_button.radius}px`, '--input-h': `${ui.input.size[1]}px`, '--input-r': `${ui.input.radius}px`,
  '--input-pad': `${ui.input.padding}px`, '--send': `${ui.chat_send.size[0]}px`, '--bar-r': `${ui.ink_bar.radius}px`,
  '--bar-border': ui.ink_bar.stroke.width ? `1px solid ${col(ui.ink_bar.stroke.color)}` : '0',
  '--ib-border': ui.icon_button.stroke.width ? `1px solid ${col(ui.icon_button.stroke.color)}` : '0',
};
for (const [k, v] of Object.entries(vars)) document.documentElement.style.setProperty(k, v);

// 图标：24 网格、线宽取 [ui.icon]，圆头（同 kb-ui 的 Icon）。
const W = ui.icon.stroke.width;
const svg = (d) => `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="${W}" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;
const ICONS = {
  map: '<path d="M4 6l5-2 6 2 5-2v14l-5 2-6-2-5 2z M9 4v14 M15 6v14"/>', chat: '<path d="M5 5h14v10H10l-4 4v-4H5z"/>',
  search: '<circle cx="11" cy="11" r="6"/><path d="M20 20l-4.5-4.5"/>', inbox: '<path d="M4 13l3-8h10l3 8v6H4z M4 13h5l1 2h4l1-2h5"/>',
  recall: '<path d="M12 7v5l3 2"/><circle cx="12" cy="12" r="8"/>', gear: '<circle cx="12" cy="12" r="3"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M5.6 18.4l2.1-2.1M16.3 7.7l2.1-2.1"/>',
  plus: '<path d="M12 5v14M5 12h14"/>', check: '<path d="M5 12.5l4.5 4.5L19 7"/>', up: '<path d="M12 18V6M7 11l5-5 5 5"/>',
  focus: '<circle cx="12" cy="12" r="3"/><path d="M4 8V4h4M20 8V4h-4M4 16v4h4M20 16v4h-4"/>', fit: '<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/>',
  pointer: '<path d="M6 4l12 7-5 1.5L10.5 18z"/>', pen: '<path d="M5 19l1-4L16 5l3 3L9 18z"/>', marker: '<path d="M7 17l-2 3h5l1-2 M9 15l8-9 3 3-8 9z"/>',
  eraser: '<path d="M8 19h11 M5 15l8-9 6 6-6 7H9z"/>', lasso: '<ellipse cx="12" cy="10" rx="7" ry="5"/><path d="M8 14c-1 2 0 5 2 5"/>',
};
document.querySelector('#side').innerHTML = ['map', 'chat', 'search', 'inbox', 'recall', 'gear'].map((i, n) => `<i class="ib${n === 0 ? ' on' : ''}" data-i="${i}"></i>`).join('');
for (const el of document.querySelectorAll('[data-i]')) el.innerHTML = svg(ICONS[el.dataset.i]);

// ── 样板：英语写作这棵树（同演示库），右边一个展开的枢纽框 ──
const nodes = [];
const edges = [];
const add = (kind, title, x, y, tint, extra = {}) => {
  const id = nodes.length;
  const c = content(kind, id * 3 + 1);
  c.title = title;
  nodes.push({ id, kind, region: 0, x, y, tint, c, status: 'confirmed', ...extra });
  return id;
};
const root = add('topic', '英语写作', 0, -300, 0);
const branches = [['句子', 'sage', ['主谓宾要靠近', '平行结构', '少用被动']], ['段落', 'clay', ['主题句', '过渡词']], ['文章结构', 'fog', ['引言怎么写', '结论不要重复']], ['用词', 'oat', ['具体胜过抽象', '近义词辨析']]];
const kinds = ['note', 'question', 'concept', 'quote', 'image', 'definition', 'todo', 'formula', 'note'];
let k = 0;
branches.forEach(([name, tint, leaves], i) => {
  const bx = (i - 1.5) * 760;
  const b = add('concept', name, bx, 0, ['sage', 'clay', 'fog', 'oat'].indexOf(tint) + 1);
  edges.push({ from: root, to: b, rel: 'contains' });
  leaves.forEach((title, j) => {
    const l = add(kinds[k++ % kinds.length], title, bx + (j % 2 ? 230 : -230), 300 + Math.floor(j / 2) * 330 + (j % 2) * 60, ['sage', 'clay', 'fog', 'oat'].indexOf(tint) + 1);
    edges.push({ from: b, to: l, rel: 'contains' });
  });
});
edges.push({ from: 4, to: 3, rel: 'supports' }, { from: 7, to: 10, rel: 'depends_on' }, { from: 9, to: 13, rel: 'contradicts' }, { from: 14, to: 6, rel: 'example' });
// 枢纽框里的三张卡（框是 [frame] 的事，这里只按 visual-language.md 的数字画一个样子）。
const fx = 1850;
const inFrame = [add('note', '每天写一段', fx - 120, 260, 5), add('concept', '先写再改', fx + 140, 230, 5), add('question', '要不要背范文？', fx + 10, 470, 5)];
edges.push({ from: inFrame[0], to: inFrame[1], rel: 'causes' });
const frame = { name: '练习', x0: fx - 270, y0: 120, x1: fx + 290, y1: 610, tint: 'rose' };
const board = { nodes, edges, regions: [{ id: 0, name: '英语写作', tint: 0 }], labels: [] };

// 框：大圆角、很淡的彩底、一条细墨线，名字是左上角的一枚标签（形式四）。
class LookScene extends Scene {
  edges(ctx, th, cam, b, at, lod) {
    if (b === board) paintFrame(ctx, th, cam);
    super.edges(ctx, th, cam, b, at, lod);
  }
}
function paintFrame(ctx, th, cam) {
  const p = th.t.palette[frame.tint];
  const [x0, y0] = cam.toScreen(frame.x0, frame.y0);
  const [x1, y1] = cam.toScreen(frame.x1, frame.y1);
  const r = (old ? 12 : th.tree.tokens.r_l) * cam.zoom;
  ctx.save();
  ctx.beginPath();
  ctx.roundRect(x0, y0, x1 - x0, y1 - y0, r);
  ctx.fillStyle = css(th.color(p.bg), old ? 0.6 : 0.55);
  ctx.fill();
  ctx.strokeStyle = col(old ? p.line : th.t.node.card.stroke.color);
  ctx.lineWidth = old ? 1.3 : th.tree.tokens.w_hair * 1.2;
  ctx.stroke();
  // 名字标签：屏幕字号固定，跨在框的左上角边线上。
  const fs = 15;
  ctx.font = `400 ${fs}px ${t.node.card.title.font}`;
  const w = ctx.measureText(frame.name).width + 24;
  ctx.beginPath();
  ctx.roundRect(x0 + 16, y0 - 14, w, 28, 14);
  ctx.fillStyle = col(p.mid);
  ctx.fill();
  ctx.stroke();
  ctx.fillStyle = col(t.node.card.title.color);
  ctx.textBaseline = 'middle';
  ctx.fillText(frame.name, x0 + 28, y0 + 1);
  ctx.restore();
}

// ── 画 ──
function draw(canvas, scene, cam, zoom) {
  const dpr = devicePixelRatio || 1;
  const { width, height } = canvas.getBoundingClientRect();
  canvas.width = width * dpr;
  canvas.height = height * dpr;
  Object.assign(cam, { w: width, h: height, zoom });
  const ctx = canvas.getContext('2d');
  const go = (now) => {
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    if (scene.draw(ctx, theme, cam, board, { hover: null, selected: null, settling: false }, now)) requestAnimationFrame(go);
  };
  requestAnimationFrame(go);
}
const main = { scene: new LookScene(), cam: Object.assign(new Camera(), { x: Number(q.get('x') ?? 250), y: Number(q.get('y') ?? 180) }) };
const mini = { scene: new LookScene(), cam: Object.assign(new Camera(), { x: 300, y: 150 }) };
const fonts = [t.node.card.title.font, t.global.font].map((f) => document.fonts.load(`400 16px ${f}`, '英语写作Aa'));
await Promise.all(fonts).catch(() => {});
clearText();
draw(document.querySelector('#c'), main.scene, main.cam, Number(q.get('zoom') ?? 0.45));
draw(document.querySelector('#mini'), mini.scene, mini.cam, 0.1);
// 截图脚本等这个标记：动画都停了再截。
setTimeout(() => document.body.setAttribute('data-ready', '1'), 1500);
