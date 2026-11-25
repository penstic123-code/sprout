// 编辑页（design/editor.md「编辑页」）：双击卡片，卡片原地长成一整页（铺满白板侧，左边聊天还在）；
// 按键切成一半（另一半露出白板）；关掉缩回那张卡。过渡只有一个：页面的框、圆角、底色、内容透明度
// 一起交给 ../motion.js 推向目标（主题 [motion.page]），和白板上的过渡同一套。
import { css } from '../color.js';
import { Motion } from '../motion.js';
import { toHtml, toMarkdown, shortcut } from './doc.js';
import { ICON } from './icons.js';
import { Ink } from './ink.js';
import { noteOf } from './notes.js';
import { SETTINGS, matches } from './settings.js';

const TOOLS = ['pen', 'highlighter', 'eraser', 'lasso'];

export class Page {
  motion = new Motion();
  clock = () => performance.now();
  frozen = false; // 截图时把时钟停在过渡中途，只画这一帧
  mode = 'closed'; // closed / full / half
  wide = 'full'; // 打开时用哪种

  constructor(el, app) {
    this.el = el;
    this.app = app;
    const q = (s) => el.querySelector(s);
    Object.assign(this, { crumbs: q('.crumbs'), tools: q('.tools'), title: q('.title'), body: q('.body'), links: q('.links'), md: q('.md') });
    this.ink = new Ink({ app, scroll: q('.scroll'), sheet: q('.sheet'), canvas: q('.ink'), title: this.title, body: this.body });
    this.buildTools();
    for (const ed of [this.title, this.body]) ed.addEventListener('input', () => this.changed(ed));
    new ResizeObserver(() => this.ink.layout()).observe(q('.sheet'));
    new ResizeObserver(() => this.mode !== 'closed' && this.go(this.mode)).observe(el.parentElement);
    addEventListener('keydown', (e) => {
      if (this.mode === 'closed') return;
      if (matches(e, SETTINGS.halfKey)) e.preventDefault(), this.go(this.mode === 'half' ? 'full' : 'half');
      else if (matches(e, SETTINGS.closeKey)) this.close();
    });
  }

  buildTools() {
    const btn = (icon, label, onclick) => {
      const b = Object.assign(document.createElement('button'), { innerHTML: ICON[icon], onclick });
      b.setAttribute('aria-label', label);
      this.tools.append(b);
      return b;
    };
    const names = { pen: '笔', highlighter: '荧光笔', eraser: '橡皮', lasso: '套索' };
    this.toolButtons = Object.fromEntries(TOOLS.map((t) => [t, btn(t, names[t], () => this.setTool(t))]));
    this.tools.append(Object.assign(document.createElement('i'), { className: 'sep' }));
    this.mdButton = btn('code', 'Markdown', () => this.showMarkdown(this.md.hidden));
    this.halfButton = btn('half', '一半', () => this.go(this.mode === 'half' ? 'full' : 'half'));
    btn('close', '关闭', () => this.close());
    this.setTool('pen');
  }

  setTool(t) {
    this.ink.tool = t;
    for (const [k, b] of Object.entries(this.toolButtons)) b.classList.toggle('on', k === t);
  }

  showMarkdown(on) {
    this.md.hidden = !on;
    this.mdButton.classList.toggle('on', on);
    this.md.textContent = toMarkdown(this.title, this.body);
  }

  // 改动：打字的快捷写法 → 读回 Markdown（唯一来源）→ 笔迹按块的新位置重画。
  changed(ed) {
    if (ed === this.body) shortcut(this.body);
    this.markdown = toMarkdown(this.title, this.body);
    if (!this.md.hidden) this.md.textContent = this.markdown;
    this.ink.layout();
  }

  fill(node) {
    const n = noteOf(node);
    const { title, html } = toHtml(n.md);
    this.title.textContent = title;
    this.body.innerHTML = html;
    this.crumbs.innerHTML = n.crumbs.map((c) => `<span>${c}</span>`).join('<b>›</b>');
    const chips = n.relations.map(([r, t]) => `<span class="chip"><em>${r}</em>${t}</span>`).join('');
    const backs = n.backlinks.map(([t, s]) => `<span class="back"><b>${t}</b>${s.replace(/\[\[(.+?)\]\]/g, '$1')}</span>`).join('');
    this.links.innerHTML = `<div><h4>关系</h4><div class="row">${chips}</div></div>` + (backs ? `<div><h4>反向链接</h4>${backs}</div>` : '');
    this.ink.strokes = [];
    this.markdown = n.md;
  }

  // ── 框的目标 ──
  look(mode) {
    const theme = this.app.theme;
    const page = theme.color(theme.ui.page.fill);
    if (mode === 'closed') {
      const c = this.app.board.cardLook(this.node.id) ?? this.cardAt;
      this.cardAt = c;
      const [x0, y0, x1, y1] = c.rect;
      return { x: x0, y: y0, w: x1 - x0, h: y1 - y0, r: c.radius, fill: page, a: 0, c: 0 };
    }
    const { clientWidth: W, clientHeight: H } = this.el.parentElement;
    if (mode === 'full') return { x: 0, y: 0, w: W, h: H, r: 0, fill: page, a: 1, c: 1 };
    const g = theme.ui.board_bar.padding; // 一半时页面浮在白板上，离边一点空隙
    return { x: W / 2, y: g, w: W / 2 - g, h: H - g * 2, r: theme.ui.page.radius, fill: page, a: 1, c: 1 };
  }

  open(node) {
    this.node = node;
    this.fill(node);
    this.el.hidden = false;
    this.motion.begin();
    this.motion.value('page', this.look('closed'), this.app.theme.transition('page'), this.clock());
    this.go(this.wide);
  }

  // 过渡跑完（截图等它）。
  async settled() {
    while (this.raf || this.motion.active) await new Promise((r) => requestAnimationFrame(r));
  }

  close() {
    if (this.mode !== 'closed') this.go('closed');
  }

  go(mode) {
    if (mode !== 'closed') this.wide = mode;
    this.mode = mode;
    this.target = this.look(mode);
    // 内容按打开后的大小排版，长大、缩回时只是被框裁着，不跟着一帧帧重排。
    const inner = mode === 'closed' ? this.inner : this.target;
    this.inner = inner;
    this.el.style.setProperty('--inner-w', `${inner.w}px`);
    this.el.style.setProperty('--inner-h', `${inner.h}px`);
    this.halfButton.innerHTML = ICON[mode === 'half' ? 'full' : 'half'];
    this.halfButton.classList.toggle('on', mode === 'half');
    this.tick();
  }

  tick() {
    this.raf ||= requestAnimationFrame(() => {
      this.raf = 0;
      this.motion.begin();
      const s = this.motion.value('page', this.target, this.app.theme.transition('page'), this.clock());
      this.apply(s);
      if (this.motion.active && !this.frozen) this.tick();
      else if (this.mode === 'closed') this.el.hidden = true;
    });
  }

  apply(s) {
    const st = this.el.style;
    Object.assign(st, { left: `${s.x}px`, top: `${s.y}px`, width: `${s.w}px`, height: `${s.h}px`, borderRadius: `${s.r}px` });
    // 底先变实、内容后显出来：长到一大半时才看得见字，不和底下的白板叠在一起。
    const a = Math.min(1, s.a * 2.5);
    st.background = css(s.fill, a);
    st.borderColor = css(this.app.theme.color(this.app.theme.ui.page.stroke.color), a);
    st.boxShadow = a > 0.99 && this.mode === 'half' ? '' : 'none';
    st.setProperty('--content', Math.max(0, (s.c - 0.7) / 0.3));
  }
}
