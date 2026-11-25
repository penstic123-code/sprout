// 右边的小白板：几张"英语写作"的卡，画法完全复用实验室的 Scene（同一份主题、同一套铅笔笔触）。
// 拖动平移、滚轮缩放、悬停；双击卡片交给 onOpen（编辑页从这张卡的位置长出来）。
import { Camera } from '../camera.js';
import { content } from '../data.js';
import { KINDS } from '../kinds.js';
import { Scene } from '../scene.js';

const CARDS = [
  // [kind, 标题, 正文, x, y, 色板]
  ['topic', '句子', null, 0, -250, 1],
  ['note', '平行结构', '并列的意思写成同样的语法形式，读起来有节奏。', -270, 10, 0],
  ['note', '主谓一致', '主语和谓语在单复数上对得上。', 10, 40, 0],
  ['question', '为什么从句总写得很长？', '可能是一句里塞了两件事。', 300, -20, 3],
  ['definition', '句子节奏', '长短句交替，重音落在句尾。', -170, 280, 2],
  ['quote', '关于简洁', '删掉不必要的词。', 170, 290, 4],
];
const EDGES = [[0, 1], [0, 2], [0, 3], [1, 4], [2, 5]];

function makeData() {
  const nodes = CARDS.map(([kind, title, body, x, y, tint], id) => {
    const c = { ...content(kind, id + 7), title };
    if (body && KINDS[kind].includes('body')) c.body = body;
    if (kind === 'topic') c.count = '5 张卡';
    if (kind === 'definition') c.sub = 'sentence rhythm';
    return { id, kind, x, y, tint, c };
  });
  // lod 固定在卡片级：样张只看卡，不走地图层级。
  return { nodes, edges: EDGES.map(([from, to]) => ({ from, to, rel: 'contains' })), labels: [], lod: 'card' };
}

export class Board {
  scene = new Scene();
  cam = new Camera();
  data = makeData();
  hover = null;

  constructor(canvas, app) {
    Object.assign(this, { canvas, app, ctx: canvas.getContext('2d') });
    this.cam.zoom = 0.95;
    this.cam.x = 10;
    this.cam.y = 30;
    new ResizeObserver(() => this.resize()).observe(canvas);
    this.listen();
  }

  resize() {
    const r = this.canvas.getBoundingClientRect();
    this.dpr = devicePixelRatio || 1;
    Object.assign(this.canvas, { width: r.width * this.dpr, height: r.height * this.dpr });
    Object.assign(this.cam, { w: r.width, h: r.height });
    this.dirty();
  }

  dirty() {
    this.raf ||= requestAnimationFrame((now) => {
      this.raf = 0;
      this.ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
      const busy = this.scene.draw(this.ctx, this.app.theme, this.cam, this.data, { hover: this.hover, selected: null }, now);
      if (busy) this.dirty();
    });
  }

  // 一张卡此刻在屏幕上的框（白板这一侧的坐标）和圆角：编辑页长出来、缩回去的起止。
  cardLook(id) {
    const it = this.scene.visible.find((v) => v.n.id === id);
    if (!it) return null;
    return { rect: it.rect, radius: it.s.radius * it.k };
  }

  listen() {
    const c = this.canvas;
    let drag = null;
    c.addEventListener('wheel', (e) => {
      e.preventDefault();
      this.cam.zoomAt(e.offsetX, e.offsetY, Math.exp((-e.deltaY / 100) * this.app.theme.view.wheel), this.app.theme.view);
      this.dirty();
    }, { passive: false });
    c.addEventListener('pointerdown', (e) => {
      drag = { x: e.clientX, y: e.clientY };
      c.setPointerCapture(e.pointerId);
    });
    c.addEventListener('pointermove', (e) => {
      if (drag) {
        this.cam.pan(e.clientX - drag.x, e.clientY - drag.y);
        Object.assign(drag, { x: e.clientX, y: e.clientY });
        return this.dirty();
      }
      const id = this.scene.hit(e.offsetX, e.offsetY)?.id ?? null;
      if (id !== this.hover) {
        this.hover = id;
        this.dirty();
      }
    });
    c.addEventListener('pointerup', () => (drag = null));
    c.addEventListener('dblclick', (e) => {
      const n = this.scene.hit(e.offsetX, e.offsetY);
      if (n) this.app.open(n.id);
    });
  }
}
