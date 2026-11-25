// 对照页：读 default.toml + styles/sketch.toml（同 Rust 的风格合并规则），把四块样张画进页面，
// 和左边的参考图并排看。?style=<名> 换别的风格对比（默认 sketch）。
// 截图脚本等 body[data-ready]。

import { Pen, svgDoc } from './sketch/draw.js';
import { board, BOARD } from './sketch/board.js';
import { chat, CHAT } from './sketch/chat.js';
import { closeup, CLOSEUP } from './sketch/closeup.js';
import { editor, EDITOR } from './sketch/editor.js';
import { merge, Theme } from './theme.js';
import { parse } from './toml.js';

const style = new URLSearchParams(location.search).get('style') ?? 'sketch';
const read = async (p) => parse(await (await fetch(p)).text());
const tree = merge(await read('assets/theme/default.toml'), await read(`assets/theme/styles/${style}.toml`));
const theme = new Theme(tree);
// token 也要换成最终值（可以连环引用 $别的 token），图元里直接用。
const tokens = {};
const res = (v) => (typeof v === 'string' && v.startsWith('$') ? res(tree.tokens[v.slice(1)]) : v);
for (const k of Object.keys(tree.tokens)) tokens[k] = res(tree.tokens[k]);

await Promise.all([document.fonts.load(`400 16px 'PB Hand'`, '英语写作'), document.fonts.ready]);

const PANELS = { board: [board, BOARD], chat: [chat, CHAT], editor: [editor, EDITOR], closeup: [closeup, CLOSEUP] };
for (const el of document.querySelectorAll('[data-panel]')) {
  const [fn, [w, h]] = PANELS[el.dataset.panel];
  el.innerHTML = svgDoc(w, h, fn(new Pen(theme.t, tokens)), tokens.paper);
}
document.body.setAttribute('data-ready', '1');
