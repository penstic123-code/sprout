// 侧边栏"设置"弹出的小菜单：样张里只有一项——按住哪个键用鼠标画。选项来自 SETTINGS.drawKeys。
import { SETTINGS } from './settings.js';

export function toggleMenu(el, anchor) {
  if (!el.hidden) return void (el.hidden = true);
  const r = anchor.getBoundingClientRect();
  const seg = SETTINGS.drawKeys.map(([k, label]) => `<button data-k="${k}" class="${k === SETTINGS.drawKey ? 'on' : ''}">${label}</button>`).join('');
  el.innerHTML = `<label>按住画</label><div class="seg">${seg}</div>`;
  el.onclick = (e) => {
    const k = e.target.dataset?.k;
    if (!k) return;
    SETTINGS.drawKey = k;
    for (const b of el.querySelectorAll('button')) b.classList.toggle('on', b.dataset.k === k);
  };
  el.hidden = false;
  Object.assign(el.style, { left: `${r.right + 8}px`, top: `${r.bottom - el.offsetHeight}px` });
}
