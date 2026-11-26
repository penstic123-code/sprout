// 样张 (a)：白板一角。十几张不同功能的卡、一个展开的枢纽框、几条关系线、一句手写批注、工具条。
// 只摆位置；样子全由 card.js / draw.js 按主题画。

import { card } from './card.js';
import { rectD } from './ink.js';

export const BOARD = [1100, 720];

export function board(pen) {
  const t = pen.t;
  let s = '';
  const at = {};
  const put = (name, x, y, w, c) => {
    const [svg, h, ww] = card(pen, x, y, w, { id: Object.keys(at).length + 1, ...c });
    at[name] = { x, y, w: ww ?? w, h };
    s += svg;
  };
  const ink2 = pen.tk.ink2;

  // 页面标题：手写大字 + 一笔绿色荧光笔（excalidraw 标题下的那条线）。
  s += pen.highlight(36, 52, 128, 12, t.palette.sage.mid);
  s += pen.text(40, 58, '英语写作', { size: 32, font: pen.hand });
  s += pen.text(186, 56, '18 张卡 · 4 个枢纽', { size: 13, color: ink2 });

  // 展开的枢纽框：手画虚线圆角框，名字是跨在边线上的彩色胶囊。
  const fr = t.frame;
  const [fx, fy, fw, fh] = [756, 116, 316, 460];
  s += pen.box(fx, fy, fw, fh, { r: fr.radius, fill: null, lw: fr.stroke.width * 1.2, dash: fr.dash });
  s += pen.pill(fx + 22, fy - 16, '练习', { fill: t.palette.rose.mid, size: fr.label.size, font: pen.hand })[0];

  // 左边三列
  put('group1', 40, 108, 0, { kind: 'topic', title: '句子', tint: 'sage' });
  put('concept', 40, 160, 214, { kind: 'concept', title: '平行结构', body: '并列的成分用同样的语法形式，读起来有节奏。', tag: '句子', tint: 'sage' });
  put('quote', 40, 352, 214, { kind: 'quote', title: 'Strunk', body: 'Omit needless words. 去掉多余的词。', tint: 'fog' });
  put('formula', 40, 520, 214, { kind: 'formula', title: '句长', code: ['短句 ≤ 12 词', '长短交替'], tint: 'fog' });

  put('group2', 290, 108, 0, { kind: 'topic', title: '段落', tint: 'clay' });
  put('stack', 290, 166, 200, { kind: 'group', title: '段落的结构', body: '主题句、展开、过渡', count: '12', tint: 'clay' });
  put('definition', 290, 312, 200, { kind: 'definition', title: '主题句', body: '一段的第一句，说清这段要讲什么。', tint: 'oat' });
  put('cover', 290, 470, 168, { kind: 'image', title: '咖啡馆写作', tint: 'clay' });

  put('group3', 522, 108, 0, { kind: 'topic', title: '用词', tint: 'oat' });
  put('idea', 522, 166, 200, { kind: 'idea', title: '先写再改', body: '初稿只管写完，改的时候再挑词。', tint: 'lilac', important: true });
  put('source', 522, 330, 200, { kind: 'source', title: '《风格的要素》', body: 'Strunk & White，第二章', tint: 'fog' });
  put('task', 522, 470, 200, { kind: 'task', title: '改写十个被动句', body: '周五前', tint: 'rose', selected: true });

  // 框里的三张
  put('sticky', fx + 26, fy + 40, 150, { kind: 'note', title: '每天写一段', body: '写完拍照发群里', tint: 'oat' });
  put('todo', fx + 92, fy + 196, 200, { kind: 'todo', title: '本周练习', items: [{ text: '仿写三段', done: true }, { text: '背 20 个连接词' }, { text: '改一篇旧文' }], tint: 'sage' });
  put('question', fx + 30, fy + 352, 200, { kind: 'question', title: '要不要背范文？', body: '背了会不会变成套话', tint: 'clay' });

  // 关系线：手画弧线 + 两笔箭头，小字手写；矛盾用那一点红。
  const R = (n) => at[n];
  const right = (n, f = 0.5) => [R(n).x + R(n).w + 6, R(n).y + R(n).h * f];
  const left = (n, f = 0.5) => [R(n).x - 6, R(n).y + R(n).h * f];
  const top = (n, f = 0.5) => [R(n).x + R(n).w * f, R(n).y - 8];
  const bottom = (n, f = 0.5) => [R(n).x + R(n).w * f, R(n).y + R(n).h + 6];
  s += pen.arrow(right('concept', 0.4), left('stack', 0.6), { bend: -0.18, note: '支持', noteDy: -14 });
  s += pen.arrow(right('idea', 0.75), left('sticky', 0.5), { bend: 0.15, note: '引出', noteDy: -16 });
  s += pen.arrow(bottom('quote', 0.5), top('formula', 0.5), { bend: 0.0, head: 9 });
  s += pen.arrow(left('question', 0.4), right('task', 0.5), { bend: -0.12, color: t.palette.clay.line ? pen.tk.red : pen.tk.red, dash: [7, 5], note: '矛盾', noteColor: pen.tk.red, noteDy: 18 });
  s += pen.arrow(bottom('definition', 0.5), [R('cover').x + R('cover').w * 0.6, R('cover').y - 8], { bend: 0.25, head: 9 });

  // 手写批注：一条绕弯的小箭头指向卡，旁边一句话（sketchnote 的样子）。
  s += pen.line('M600 616C572 628 540 622 528 604C520 592 526 580 538 586', { w: 1.5 });
  s += pen.line('M531 578L538 586L528 590', { w: 1.5 });
  s += pen.text(612, 622, '这周先做这个！', { size: 17, font: pen.hand });
  s += pen.sparkles(736, 600, 12);

  // 工具条：右上搜索 + 两个图标按钮，左下画笔条（选中的那个是实心墨块）。
  s += pen.box(780, 30, 200, 36, { r: 18, lw: 1.6 }) + pen.doodle('search', 792, 39, 18) + pen.text(818, 53, '搜索', { size: 14, font: pen.hand, color: pen.tk.ink3 });
  s += pen.doodle('focus' in t.doodle ? 'focus' : 'recall', 996, 37, 22) + pen.doodle('map', 1036, 37, 22);
  s += pen.box(24, 660, 196, 44, { r: 14, lw: 1.6 });
  s += pen.solid(30, 666, 32, 32, 9);
  s += pen.doodle('pointer', 35, 671, 22, { color: '#fff', w: 1.6 });
  ['pen', 'marker', 'eraser', 'lasso'].forEach((n, i) => (s += pen.doodle(n, 76 + i * 36, 671, 22)));
  void rectD;
  return s;
}
