// 调节面板：滑块、色块、下拉，改了马上生效；导出当前设置为 TOML。
// 控件清单是下面的数据表；面板只把控件和主题路径接起来，改值交给 app.edit。

import { hex } from './color.js';
import { parseColor } from './color.js';
import { ICON } from './icons.js';

// [路径, 名字, 最小, 最大, 步长]
const SLIDERS = [
  ['铅笔', [
    ['pencil.passes', '遍数', 1, 3, 1],
    ['pencil.offset', '错位', 0, 2, 0.05],
    ['pencil.fade', '淡出', 0, 1, 0.05],
    ['pencil.jitter', '抖动', 0, 0.5, 0.01],
    ['pencil.width_var', '粗细', 0, 0.6, 0.01],
    ['pencil.overshoot', '出头', 0, 8, 0.5],
    ['pencil.grain', '颗粒', 0, 1, 0.05],
  ]],
  ['形状', [
    ['tokens.r_card', '圆角', 0, 24, 1],
    ['node.card.stroke.width', '线宽', 0, 3, 0.1],
  ]],
  ['缩放', [
    ['lod.dot_to_label', '点 → 标签', 0.05, 1, 0.01],
    ['lod.label_to_card', '标签 → 卡片', 0.1, 1.5, 0.01],
    ['lod.hysteresis', '迟滞', 0, 0.2, 0.005],
  ]],
  ['动效', [
    ['motion.lod.ms', '换级', 0, 800, 10],
    ['motion.hover.ms', '悬停', 0, 500, 10],
  ]],
];

const TOKEN_COLORS = [['paper', '纸'], ['ink', '字'], ['ink2', '次字'], ['card', '卡纸'], ['red', '点缀']];
const SLOTS = ['bg', 'mid', 'line'];

const get = (tree, path) => path.split('.').reduce((o, k) => o?.[k], tree);
const el = (tag, attrs = {}, ...kids) => {
  const e = Object.assign(document.createElement(tag), attrs);
  e.append(...kids);
  return e;
};

export class Panel {
  updaters = [];

  constructor(root, app) {
    this.app = app;
    this.root = root;
    const head = el('div', { className: 'head' });
    this.select = el('select', { onchange: () => app.setTheme(this.select.value) });
    for (const [file, name] of app.themes) this.select.append(el('option', { value: file, textContent: name }));
    const hide = el('button', { className: 'icon', title: '收起', innerHTML: ICON.close, onclick: () => app.togglePanel(false) });
    head.append(this.select, hide);

    const body = el('div', { className: 'body' });
    for (const [title, items] of SLIDERS) body.append(this.group(title, items.map((i) => this.slider(...i))));
    body.append(this.group('颜色', [this.colors()]));
    body.append(this.group('皮肤', app.kinds.map((k) => this.kindSkin(k))));
    this.sel = this.group('选中', []);
    this.sel.hidden = true;
    body.append(this.sel);

    const foot = el('div', { className: 'foot' });
    foot.append(
      this.button(ICON.copy, '复制', () => app.copy()),
      this.button(ICON.download, '下载', () => app.download()),
      this.button(ICON.reset, '还原', () => app.setTheme(this.select.value)),
    );
    root.append(head, body, foot);
  }

  button(icon, label, onclick) {
    return el('button', { innerHTML: `${icon}<span>${label}</span>`, onclick });
  }

  group(title, rows) {
    return el('section', {}, el('h3', { textContent: title }), ...rows);
  }

  slider(path, name, min, max, step) {
    const out = el('output');
    const input = el('input', { type: 'range', min, max, step });
    input.oninput = () => {
      out.textContent = input.value;
      this.app.edit(path, Number(input.value));
    };
    this.updaters.push((tree) => {
      input.value = get(tree, path) ?? min;
      out.textContent = input.value;
    });
    return el('label', { className: 'row' }, el('span', { textContent: name }), input, out);
  }

  // 色块：<input type=color> 只认 #rrggbb，原来的透明度保留下来接在后面。
  swatch(path, title) {
    const input = el('input', { type: 'color', title });
    input.oninput = () => this.app.edit(path, input.value + (this.alpha[path] ?? ''));
    this.updaters.push((tree) => {
      const v = get(tree, path);
      if (typeof v !== 'string' || v[0] !== '#') return;
      input.value = hex(parseColor(v));
      this.alpha[path] = v.length > 7 ? v.slice(7) : '';
    });
    return input;
  }

  colors() {
    this.alpha = {};
    const wrap = el('div', { className: 'swatches' });
    const tokens = el('div', { className: 'line' });
    for (const [k, name] of TOKEN_COLORS) tokens.append(this.swatch(`tokens.${k}`, name));
    wrap.append(tokens);
    for (const pal of this.app.palettes) {
      const line = el('div', { className: 'line' });
      for (const slot of SLOTS) line.append(this.swatch(`palette.${pal}.${slot}`, `${pal} ${slot}`));
      wrap.append(line);
    }
    return wrap;
  }

  skinSelect(value, onchange, withDefault) {
    const s = el('select', { onchange: () => onchange(s.value) });
    if (withDefault) s.append(el('option', { value: '', textContent: '跟随功能' }));
    for (const [id, name] of this.app.skins()) s.append(el('option', { value: id, textContent: name }));
    s.value = value;
    return s;
  }

  kindSkin(kind) {
    const label = el('span');
    const s = this.skinSelect('', (v) => this.app.edit(`kind.${kind}.skin`, v));
    this.updaters.push((tree, theme) => {
      label.textContent = theme.kindName(kind);
      s.value = get(tree, `kind.${kind}.skin`);
    });
    return el('label', { className: 'row' }, label, s);
  }

  // 主题换了（切风格、还原）：把所有控件的值从主题读回来。
  refresh(theme) {
    this.select.value = this.app.themeName;
    for (const u of this.updaters) u(theme.tree, theme);
    const p = theme.ui.panel;
    const c = (v) => theme.color(v);
    const css = (v) => `rgba(${c(v).slice(0, 3).join(',')},${c(v)[3]})`;
    Object.entries({ fill: css(p.fill), ink: css(p.ink), ink2: css(p.ink2), line: css(p.line), accent: css(p.accent), radius: `${p.radius}px`, font: p.font })
      .forEach(([k, v]) => document.documentElement.style.setProperty(`--${k}`, v));
  }

  // 选中的卡片：可以单独换皮肤（实例覆盖）。
  showSelection(node, theme) {
    this.sel.hidden = !node;
    this.sel.replaceChildren(el('h3', { textContent: '选中' }));
    if (!node) return;
    const s = this.skinSelect(node.skin ?? '', (v) => this.app.setInstanceSkin(node, v || undefined), true);
    this.sel.append(el('label', { className: 'row' }, el('span', { textContent: theme.kindName(node.kind) }), s));
  }
}
