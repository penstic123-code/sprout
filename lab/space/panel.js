// 页面上的控件：顶部面包屑、右上角几个图标按钮、可收起的设置面板。
// 面板只列可调数字（settings.js 的 TUNE）、收起样子 A / B、风格；不写说明文字。

import { ICON } from '../icons.js';
import { THEMES } from '../styles.js';
import { TUNE, settings } from './settings.js';

const el = (tag, { dataset, ...props } = {}, ...kids) => {
  const node = Object.assign(document.createElement(tag), props);
  Object.assign(node.dataset, dataset);
  node.append(...kids);
  return node;
};

const TREE = '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="9.5" width="5" height="5" rx="1"/><rect x="15" y="3.5" width="6" height="4" rx="1"/><rect x="15" y="10" width="6" height="4" rx="1"/><rect x="15" y="16.5" width="6" height="4" rx="1"/><path d="M8 12h3.5M11.5 5.5v13M11.5 5.5H15M11.5 12H15M11.5 18.5H15"/></svg>';
const FRAMES = '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="18" height="15" rx="2.5"/><path d="M3 9h6V5"/><rect x="6.5" y="12" width="4.5" height="4" rx="1"/><rect x="13" y="12" width="4.5" height="4" rx="1"/></svg>';

export class Controls {
  constructor(app) {
    this.app = app;
    this.crumbs = document.querySelector('#crumbs');
    const tools = document.querySelector('#tools');
    const btn = (icon, title, onclick) => tools.appendChild(el('button', { className: 'icon', title, innerHTML: icon, onclick }));
    this.views = { frame: btn(FRAMES, '框', () => app.setView('frame')), tree: btn(TREE, '树', () => app.setView('tree')) };
    btn(ICON.fit, '看全部', () => app.fitAll());
    btn(ICON.sliders, '设置', () => document.body.classList.toggle('panel-open'));
    this.panel();
    this.sync();
  }

  panel() {
    const app = this.app;
    const box = document.querySelector('#panel');
    const rows = Object.entries(TUNE).map(([k, [, min, max, step, name]]) => {
      const out = el('output', { textContent: settings[k] });
      const input = el('input', { type: 'range', min, max, step, value: settings[k] });
      input.oninput = () => {
        settings[k] = Number(input.value);
        out.textContent = input.value;
        app.tuned(k);
      };
      return el('label', { className: 'row' }, el('span', { textContent: name }), input, out);
    });
    const look = el('div', { className: 'seg' }, ...['A', 'B'].map((v) => el('button', { textContent: v, dataset: { look: v }, onclick: () => { settings.look = v; this.sync(); app.dirty(); } })));
    const stroke = el('div', { className: 'seg' }, ...[['crisp', '墨线'], ['pencil', '铅笔']].map(([v, t]) => el('button', { textContent: t, dataset: { stroke: v }, onclick: () => { settings.stroke = v; this.sync(); app.dirty(); } })));
    const style = el('select', {}, ...THEMES.map(([id, name]) => el('option', { value: id, textContent: name })));
    style.onchange = () => app.setTheme(style.value);
    box.append(...rows, el('label', { className: 'row' }, el('span', { textContent: '收起样子' }), look), el('label', { className: 'row' }, el('span', { textContent: '线条' }), stroke), el('label', { className: 'row' }, el('span', { textContent: '风格' }), style));
  }

  sync() {
    for (const [k, b] of Object.entries(this.views)) b.classList.toggle('on', settings.view === k);
    for (const b of document.querySelectorAll('[data-look]')) b.classList.toggle('on', b.dataset.look === settings.look);
    for (const b of document.querySelectorAll('[data-stroke]')) b.classList.toggle('on', b.dataset.stroke === settings.stroke);
  }

  // 面包屑：根 › … › 当前空间；点哪一节回到哪一层。只有一层时不显示。
  path(names) {
    this.crumbs.replaceChildren(...names.flatMap((name, i) => {
      const last = i === names.length - 1;
      const a = el('button', { className: last ? 'here' : '', textContent: name, onclick: () => !last && this.app.popTo(i) });
      return i ? [el('span', { className: 'sep', textContent: '›' }), a] : [a];
    }));
    this.crumbs.hidden = names.length < 2;
  }
}
