// 嵌套空间样张的入口：读主题和假库、建空间状态、接上控件和鼠标，按需重画（静止时不刷新）。
// 假库优先用 data/pivots-10k.json（另一个包产出），没有就用 gen-pivots.mjs 生成的 data/pivots-sample.json。

import { Camera } from '../camera.js';
import { drawPaper } from '../paper.js';
import { css } from '../color.js';
import { clearText } from '../text.js';
import { Theme, merge } from '../theme.js';
import { parse } from '../toml.js';
import { Drawer } from './draw.js';
import { routeSet } from './edges.js';
import { bindInput } from './input.js';
import { clearLayouts, layoutOf, addToLayout, dropFromLayout } from './layout.js';
import { buildModel, addEdge, acceptProposal, pathTo } from './model.js';
import { Controls } from './panel.js';
import { LOOK, settings } from './settings.js';
import { Space } from './view.js';

const canvas = document.querySelector('canvas');
const ctx = canvas.getContext('2d');
const readToml = async (name) => parse(await (await fetch(name === 'default' ? 'assets/theme/default.toml' : `assets/theme/styles/${name}.toml`)).text());
const base = await readToml('default');

async function loadData() {
  for (const f of ['data/pivots-10k.json', 'data/pivots-sample.json']) {
    const r = await fetch(f);
    if (r.ok) return { data: await r.json(), file: f };
  }
  throw new Error('没有假库：先运行 node lab/gen-pivots.mjs');
}
const { data, file } = await loadData();

const cam = new Camera();
const m = buildModel(data);
const app = {
  m, cam, file,
  theme: new Theme(base),
  space: new Space(m, cam),
  hover: null,
  drag: null,
  fly: null,
  undoStack: [],
};

// ── 画 ──
let raf = 0;
let last = 0;
let dpr = 1;
let routes = { sig: '', data: null };
let frames = [];
let crumbSig = '';
const status = document.querySelector('#status');
app.dirty = () => (raf ||= requestAnimationFrame(frame));

const onScreen = (r) => {
  const [x, y] = cam.toScreen(r.x, r.y);
  return x + r.w * cam.zoom > 0 && y + r.h * cam.zoom > 0 && x < cam.w && y < cam.h;
};

function frame(now) {
  raf = 0;
  const dt = last ? Math.min(100, now - last) : 16;
  last = now;
  const flying = stepFly(now);
  const { busy } = app.space.update(dt, onScreen, !flying);
  const items = app.space.items();
  // 连线的代表元素只在可见结构变了时重算（一万多条关系，不每帧扫）。
  const sig = `${app.space.version}|${items.list.length}|${settings.view}|${m.edges.length}`;
  if (routes.sig !== sig) {
    const visible = new Set(items.list.filter((it) => it.alpha > 0.05).map((it) => it.key));
    routes = { sig, data: routeSet(m, app.space.root, visible) };
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  // 纸面干净：默认不铺底纹（负责人要亮、干净）；选铅笔笔触时才用主题的纸纹。
  if (settings.stroke === 'pencil') drawPaper(ctx, app.theme, cam);
  else {
    ctx.fillStyle = css(app.theme.color(app.theme.global.background));
    ctx.fillRect(0, 0, cam.w, cam.h);
  }
  app.drawer = new Drawer(ctx, app.theme, cam, m, app.space);
  app.screens = app.drawer.all(items, routes.data, app.hover, { proposals: m.proposals, drag: app.drag });
  const names = app.space.stack.map((id) => m.nodes.get(id).title);
  if (names.join('›') !== crumbSig) {
    crumbSig = names.join('›');
    controls.path(names);
  }
  frames = frames.filter((t) => now - t < 1000).concat(now);
  status.textContent = `${items.list.length} · ${frames.length} fps`;
  if (busy || flying) app.dirty();
  else last = 0;
}

// ── 相机飞行：进入、返回、看全部时平滑移过去（缩放按对数插值） ──
function fitCam(b, margin = 70) {
  const c = new Camera();
  Object.assign(c, { w: cam.w, h: cam.h });
  c.fit([b.x, b.y, b.x + b.w, b.y + b.h], margin, document.body.classList.contains('panel-open') ? 300 : 0);
  return { x: c.x, y: c.y, z: c.zoom };
}
function flyCam(to) {
  app.fly = { from: { x: cam.x, y: cam.y, z: cam.zoom }, to, t0: performance.now() };
  app.dirty();
}
function stepFly(now) {
  const f = app.fly;
  if (!f) return false;
  const t = settings.anim > 0 ? Math.min(1, (now - f.t0) / (settings.anim * 1.2)) : 1;
  const e = 1 - (1 - t) ** 3;
  const z = Math.exp(Math.log(f.from.z) + (Math.log(f.to.z) - Math.log(f.from.z)) * e);
  // 位置按屏幕上的进度插值，缩放中心不乱晃。
  const k = (1 / z - 1 / f.from.z) / (1 / f.to.z - 1 / f.from.z || 1);
  const p = Number.isFinite(k) && Math.abs(f.to.z - f.from.z) > 1e-9 ? k : e;
  cam.x = f.from.x + (f.to.x - f.from.x) * p;
  cam.y = f.from.y + (f.to.y - f.from.y) * p;
  cam.zoom = z;
  if (t >= 1) app.fly = null;
  return true;
}

// ── 动作 ──
// 看全部：框视图放下当前空间的全部内容；树很高时按宽放下、竖着对准根，往下滚着看。
const fitView = () => {
  if (settings.view !== 'tree') return fitCam(app.space.contentBounds());
  const { bounds, root } = app.space.treeBounds();
  const c = fitCam(bounds);
  const wide = fitCam({ ...bounds, h: 1 });
  return c.z * 2 < wide.z ? { x: wide.x, y: root.y + root.h / 2, z: Math.min(wide.z, 1) } : c;
};
app.fitAll = () => flyCam(fitView());
app.enterNode = (id) => {
  const path = pathTo(m, id);
  const at = path.indexOf(app.space.root);
  if (at < 0) return;
  app.fly = null;
  for (const p of path.slice(at + 1)) app.space.enter(p);
  app.fitAll();
};
app.back = () => {
  if (app.space.pop()) app.fitAll();
};
app.popTo = (i) => {
  while (app.space.stack.length > i + 1) app.space.pop();
  app.fitAll();
};
app.setView = (v) => {
  settings.view = v;
  controls.sync();
  app.space.changed();
  app.fitAll();
};
// 随意连线：写成用户确认的关系，不选类型；可以撤销。
app.connect = (a, b) => {
  const id = (key) => key.replace(/^frame:/, '');
  app.undoStack.push(addEdge(m, { a: id(a), b: id(b), status: 'confirmed', kind: 'semantic', weight: 1, user: true }));
  app.space.changed();
};
app.undo = () => {
  const e = app.undoStack.pop();
  if (!e) return;
  e.status = 'rejected'; // 样张里撤销 = 不再画，和被拒绝的关系一样
  app.space.changed();
  app.dirty();
};
app.decide = (prop, yes) => {
  if (yes) {
    dropFromLayout(prop.parent, prop.cards);
    const p = acceptProposal(m, prop);
    addToLayout(m, prop.parent, p.id);
    app.space.relaid();
  } else m.proposals = m.proposals.filter((x) => x !== prop);
  app.space.changed();
  app.dirty();
};
// 设置面板改了数：排布相关的要重算排布（样张里简单地全部重排）。
app.tuned = (k) => {
  if (k === 'spacing' || k === 'frame') {
    clearLayouts();
    app.space.relaid();
  }
  app.dirty();
};
app.setTheme = async (name) => {
  app.theme = new Theme(name === 'default' ? base : merge(base, await readToml(name)));
  loadFonts();
  app.dirty();
};

// 画布里的网络字体要显式加载，加载完丢掉排版缓存重画；断网就用系统字体。
function loadFonts() {
  const t = app.theme.t.node.card;
  const fonts = [t.title.font, t.body.font, app.theme.tree.tokens?.font_hand].filter((f) => f && !f.startsWith('$'));
  Promise.all(fonts.map((f) => document.fonts.load(`600 16px ${f}`, '字Aa1').catch(() => {}))).then(() => {
    clearText();
    app.fonts = true;
    app.dirty();
  });
}

function resize() {
  dpr = devicePixelRatio || 1;
  canvas.width = innerWidth * dpr;
  canvas.height = innerHeight * dpr;
  Object.assign(cam, { w: innerWidth, h: innerHeight });
  app.dirty();
}

const controls = new Controls(app);
bindInput(canvas, app);
addEventListener('resize', resize);
resize();
loadFonts();
{
  const b = app.space.contentBounds();
  cam.fit([b.x, b.y, b.x + b.w, b.y + b.h], 70, 0);
}
app.dirty();

// 截图脚本用（scripts 里的无头浏览器调这些）。
window.lab = {
  app, settings, m, LOOK,
  ready: () => !raf && !app.fly && app.fonts,
  find: (name) => [...m.nodes.values()].find((n) => n.title === name)?.id,
  look: (v) => { settings.look = v; controls.sync(); app.dirty(); },
  view: (v) => app.setView(v),
  enter: (id) => { app.enterNode(id); },
  camera: (x, y, zoom) => { app.fly = null; Object.assign(cam, { x, y, zoom }); app.dirty(); },
  zoomBy: (f) => { app.fly = null; cam.zoom *= f; app.space.maybePop(); app.dirty(); },
  // 量一帧要多久（毫秒）：强制重画 n 次取平均。
  bench: (n = 20) => {
    const t0 = performance.now();
    for (let i = 0; i < n; i++) frame(performance.now());
    return (performance.now() - t0) / n;
  },
  centreOn: (id, zoom) => {
    const L = layoutOf(m, app.space.root).items.get(id);
    app.fly = null;
    Object.assign(cam, { x: L.x + L.w / 2, y: L.y + L.h / 2, zoom });
    app.dirty();
  },
};
