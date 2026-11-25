// 侧边栏和编辑页用的图标：和 ../icons.js 同一套画法（24 网格、1.6 线宽、圆头），白板图标直接借用那边的。
import { ICON as BASE } from '../icons.js';

const svg = (d) => `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;

export const ICON = {
  board: BASE.board,
  chats: svg('<path d="M5 5.5h11a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-6l-4 3v-3H5a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2z"/><path d="M18 9.5h1a2 2 0 0 1 2 2v5.5"/>'),
  search: svg('<circle cx="10.5" cy="10.5" r="6"/><path d="M15 15l5 5"/>'),
  organize: svg('<path d="M12 3.5l1.6 4.4 4.4 1.6-4.4 1.6L12 15.5l-1.6-4.4L6 9.5l4.4-1.6z"/><path d="M18.5 15l.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z"/>'),
  recall: svg('<rect x="4" y="6" width="12" height="14" rx="2"/><path d="M8 3.5h9.5a2.5 2.5 0 0 1 2.5 2.5v11"/><path d="M8 12.5l2 2 3.5-4"/>'),
  settings: svg('<circle cx="12" cy="12" r="3"/><path d="M12 3v2.5M12 18.5V21M3 12h2.5M18.5 12H21M5.6 5.6l1.8 1.8M16.6 16.6l1.8 1.8M5.6 18.4l1.8-1.8M16.6 7.4l1.8-1.8"/>'),
  pen: svg('<path d="M4 20l1.2-4.6L15.5 5.1a2 2 0 0 1 2.8 0l.6.6a2 2 0 0 1 0 2.8L8.6 18.8z"/><path d="M13.5 7l3.5 3.5"/>'),
  highlighter: svg('<path d="M9 14l-2.5 2.5V19h3L12 16.5"/><path d="M9 14l7.5-7.5 3 3L12 16.5z"/><path d="M4 21h7"/>'),
  eraser: svg('<path d="M8.5 19.5L4 15a1.8 1.8 0 0 1 0-2.6l8.4-8.4a1.8 1.8 0 0 1 2.6 0l5 5a1.8 1.8 0 0 1 0 2.6L12.2 19.5z"/><path d="M8.5 9l6.5 6.5M8.5 19.5H20"/>'),
  lasso: svg('<path d="M7.5 15.5C4.8 14.4 3.5 12.4 3.5 10.5c0-3.6 3.8-6 8.5-6s8.5 2.4 8.5 6-3.8 6-8.5 6c-.9 0-1.8-.1-2.6-.3" stroke-dasharray="2.6 2.6"/><path d="M8.5 15.5c0 1.5-1 2.5-2.2 3.4M8.5 15.5a1.6 1.6 0 1 0-1-1.5"/>'),
  half: svg('<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><path d="M12 4.5v15"/>'),
  full: svg('<rect x="3.5" y="4.5" width="17" height="15" rx="2"/>'),
  code: svg('<path d="M8.5 7.5L4 12l4.5 4.5M15.5 7.5L20 12l-4.5 4.5"/>'),
  close: svg('<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>'),
};
