// 编辑页样张的入口：读主题（和白板实验室、Rust 同一份 assets/theme/default.toml）→ 填 CSS 变量 →
// 装上侧边栏、聊天栏、小白板、编辑页。打开方式：node lab/serve.mjs，然后 http://localhost:8642/editor.html
import { clearText } from '../text.js';
import { Theme } from '../theme.js';
import { parse } from '../toml.js';
import { Board } from './board.js';
import { mountChat } from './chat.js';
import { stage } from './demo.js';
import { toggleMenu } from './menu.js';
import { Page } from './page.js';
import { mountSidebar } from './sidebar.js';
import { applyTheme } from './vars.js';

const theme = new Theme(parse(await (await fetch('assets/theme/default.toml')).text()));
applyTheme(theme);

const app = { theme };
mountSidebar(document.querySelector('#side'), (id, b) => {
  if (id === 'settings') toggleMenu(document.querySelector('#menu'), b);
});
mountChat(document.querySelector('#chat'));
app.board = new Board(document.querySelector('#board > canvas'), app);
app.page = new Page(document.querySelector('#page'), app);
app.open = (id) => app.page.open(app.board.data.nodes[id]);

// 画布里的字不会自己触发网络字体加载：显式加载卡片用到的字体，加载完丢掉排版缓存重画白板。
const fonts = [...new Set([theme.t.node.card.title.font, theme.t.node.card.body.font])];
Promise.all(fonts.flatMap((f) => [400, 600].map((w) => document.fonts.load(`${w} 16px ${f}`, '字Aa').catch(() => {})))).then(() => {
  clearText();
  app.board.scene.epoch++;
  app.board.dirty();
});
stage(app, new URLSearchParams(location.search));
