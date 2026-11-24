// 入口：读主题、建两个视图（白板、样式墙）、接上鼠标和面板，按需重画（静止时不刷新）。

import { Camera } from './camera.js';
import { makeBoard, makeWall } from './data.js';
import { ICON } from './icons.js';
import { KINDS } from './kinds.js';
import { Panel } from './panel.js';
import { Scene } from './scene.js';
import { clearText } from './text.js';
import { Theme, merge } from './theme.js';
import { THEMES } from './themes/list.js';
import { parse, stringify } from './toml.js';

const canvas = document.querySelector('canvas');
const ctx = canvas.getContext('2d');
const scene = new Scene();
const read = async (name) => parse(await (await fetch(`themes/${name}.toml`)).text());

const base = await read('default');
const app = {
  themes: THEMES,
  themeName: 'default',
  kinds: Object.keys(KINDS),
  palettes: Object.keys(base.palette),
  layers: base, // 默认 + 当前风格
  edits: {}, // 面板里改的，盖在最上面
  theme: new Theme(base),
  view: 'board',
  hover: null,
  selected: null,
};

const board = makeBoard();
const wall = makeWall(Object.keys(base.skin));
const views = {
  board: { data: board, cam: new Camera() },
  wall: { data: wall, cam: new Camera() },
};
const current = () => views[app.view];

// ── 主题 ──
app.setTheme = async (name) => {
  app.themeName = name;
  app.layers = name === 'default' ? base : merge(base, await read(name));
  app.edits = {};
  rebuild();
};

app.edit = (path, value) => {
  const keys = path.split('.');
  let o = app.edits;
  for (const k of keys.slice(0, -1)) o = o[k] ??= {};
  o[keys.at(-1)] = value;
  rebuild(false);
};

// 校验不过就继续用旧主题，角落亮一个小标记（plan.md 5.5）。
function rebuild(full = true) {
  try {
    app.theme = new Theme(merge(app.layers, app.edits));
    document.body.classList.remove('bad');
  } catch (e) {
    console.warn(e);
    document.body.classList.add('bad');
    return;
  }
  if (full) panel.refresh(app.theme);
  loadFonts();
  dirty();
}

// 画布里用到的网络字体要先显式加载，加载完丢掉排版缓存重画。断网时直接用后备的系统字体。
function loadFonts() {
  const fonts = new Set();
  const walk = (v) => {
    for (const [k, x] of Object.entries(v)) {
      if (typeof x === 'string' && k.startsWith('font')) fonts.add(x);
      else if (x && typeof x === 'object') walk(x);
    }
  };
  walk(app.theme.t);
  const loads = [...fonts].flatMap((f) => [400, 700].map((w) => document.fonts.load(`${w} 16px ${f}`, '字Aa1').catch(() => {})));
  Promise.all(loads).then(() => {
    clearText();
    scene.epoch++;
    dirty();
  });
}

app.skins = () => Object.entries(app.theme.t.skin).map(([id, s]) => [id, s.name ?? id]);
app.setInstanceSkin = (node, skin) => {
  node.skin = skin;
  dirty();
};
app.copy = () => navigator.clipboard.writeText(stringify(app.theme.tree));
app.download = () => {
  const a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob([stringify(app.theme.tree)], { type: 'text/plain' }));
  a.download = `${app.themeName}.toml`;
  a.click();
  URL.revokeObjectURL(a.href);
};
app.togglePanel = (open) => {
  document.body.classList.toggle('panel-open', open);
};

const panel = new Panel(document.querySelector('#panel'), app);

// ── 工具条 ──
const tools = document.querySelector('#tools');
const tool = (icon, title, onclick) => {
  const b = Object.assign(document.createElement('button'), { className: 'icon', title, innerHTML: icon, onclick });
  tools.append(b);
  return b;
};
const viewButtons = {
  board: tool(ICON.board, '白板', () => setView('board')),
  wall: tool(ICON.wall, '样式墙', () => setView('wall')),
};
tool(ICON.fit, '看全部', () => {
  fit(app.view);
  dirty();
});
tool(ICON.sliders, '面板', () => app.togglePanel(!document.body.classList.contains('panel-open')));

function setView(v) {
  app.view = v;
  app.hover = app.selected = null;
  panel.showSelection(null, app.theme);
  for (const [k, b] of Object.entries(viewButtons)) b.classList.toggle('on', k === v);
  dirty();
}

function fit(v) {
  const { cam, data } = views[v];
  if (v === 'wall') cam.fit(data.bounds, 60, document.body.classList.contains('panel-open') ? 320 : 0);
  else {
    const first = data.nodes[0];
    Object.assign(cam, { x: first.x, y: first.y, zoom: app.theme.view.zoom_start });
  }
}

// ── 画布 ──
let dpr = 1;
function resize() {
  dpr = devicePixelRatio || 1;
  canvas.width = innerWidth * dpr;
  canvas.height = innerHeight * dpr;
  for (const v of Object.values(views)) Object.assign(v.cam, { w: innerWidth, h: innerHeight });
  dirty();
}

let raf = 0;
let lastZoom = -1e9;
let frames = [];
const status = document.querySelector('#status');
function dirty() {
  raf ||= requestAnimationFrame(frame);
}
function frame(now) {
  raf = 0;
  const { cam, data } = current();
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  const settling = now - lastZoom < 140;
  const busy = scene.draw(ctx, app.theme, cam, data, { hover: app.hover, selected: app.selected, settling }, now);
  if (busy) dirty();
  if (settling) setTimeout(dirty, 150);
  frames = frames.filter((t) => now - t < 1000).concat(now);
  status.textContent = `${Math.round(cam.zoom * 100)}%  ·  ${data.lod ?? scene.lod}  ·  ${frames.length} fps`;
}

canvas.addEventListener('wheel', (e) => {
  e.preventDefault();
  current().cam.zoomAt(e.offsetX, e.offsetY, Math.exp((-e.deltaY / 100) * app.theme.view.wheel), app.theme.view);
  lastZoom = performance.now();
  dirty();
}, { passive: false });

let drag = null;
canvas.addEventListener('pointerdown', (e) => {
  drag = { x: e.clientX, y: e.clientY, moved: 0 };
  canvas.setPointerCapture(e.pointerId);
});
canvas.addEventListener('pointermove', (e) => {
  if (drag) {
    const [dx, dy] = [e.clientX - drag.x, e.clientY - drag.y];
    drag.moved += Math.abs(dx) + Math.abs(dy);
    Object.assign(drag, { x: e.clientX, y: e.clientY });
    current().cam.pan(dx, dy);
    canvas.classList.toggle('dragging', drag.moved > 3);
    dirty();
    return;
  }
  const id = scene.hit(e.offsetX, e.offsetY)?.id ?? null;
  if (id !== app.hover) {
    app.hover = id;
    dirty();
  }
});
canvas.addEventListener('pointerup', (e) => {
  if (drag && drag.moved <= 3) {
    const node = scene.hit(e.offsetX, e.offsetY);
    app.selected = node?.id ?? null;
    panel.showSelection(node, app.theme);
    dirty();
  }
  drag = null;
  canvas.classList.remove('dragging');
});
canvas.addEventListener('pointerleave', () => {
  app.hover = null;
  dirty();
});
addEventListener('resize', resize);

// 截图检查用：?theme=ink&view=wall&zoom=0.8&panel=0
const q = new URLSearchParams(location.search);
resize();
app.togglePanel(q.get('panel') !== '0');
fit('board');
fit('wall');
setView(q.get('view') ?? 'board');
if (q.get('zoom')) views[app.view].cam.zoom = Number(q.get('zoom'));
await app.setTheme(q.get('theme') ?? 'default');
