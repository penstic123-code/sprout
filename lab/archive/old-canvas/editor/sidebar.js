// 侧边导航（design/editor.md「侧边导航」）：一张表，一行一个入口；加入口 = 加一行。
// 平时只显示图标，鼠标移上去展开文字（纯 CSS，见 editor.css #side）。pending 是"有待处理"的小圆点。
import { ICON } from './icons.js';

export const ENTRIES = [
  { id: 'board', label: '白板' },
  { id: 'chats', label: '会话' },
  { id: 'search', label: '搜索' },
  { id: 'organize', label: '整理', pending: true },
  { id: 'recall', label: '回忆' },
  { id: 'gap' },
  { id: 'settings', label: '设置' },
];

export function mountSidebar(el, onPick, current = 'board') {
  const buttons = {};
  for (const e of ENTRIES) {
    if (e.id === 'gap') {
      el.append(Object.assign(document.createElement('div'), { className: 'gap' }));
      continue;
    }
    const b = document.createElement('button');
    b.innerHTML = `${ICON[e.id]}<span>${e.label}</span>${e.pending ? '<i></i>' : ''}`;
    b.setAttribute('aria-label', e.label);
    b.classList.toggle('on', e.id === current);
    b.onclick = () => onPick(e.id, b);
    el.append((buttons[e.id] = b));
  }
  return buttons;
}
