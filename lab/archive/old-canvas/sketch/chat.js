// 样张 (b)：聊天栏。标题、几条消息（用户气泡是白纸墨线框带小尾巴）、工具行、
// 嵌在聊天里的白板预览（胶带贴着，像贴进手账的一张小图）、待确认的提议、输入框和实心墨发送键。

import { card } from './card.js';

export const CHAT = [420, 660];

export function chat(pen) {
  const t = pen.t;
  const ink2 = pen.tk.ink2;
  let s = '';
  // 标题 + 两枚手画图标
  s += pen.text(24, 46, '英语写作的结构', { size: 22, font: pen.hand });
  s += pen.doodle('plus', 334, 28, 22) + pen.doodle('gear', 372, 28, 22);
  s += pen.line('M18 66C140 64 280 67 404 65', { w: 1.3 });

  // 用户气泡：右对齐的白底墨线框，右下一个小尾巴。
  const bx = 150;
  const bw = 248;
  s += pen.box(bx, 88, bw, 44, { r: 14, lw: 1.7 });
  s += `<path d="M${bx + bw - 30} 131L${bx + bw - 12} 146L${bx + bw - 16} 131Z" fill="#fff"/>` + pen.line(`M${bx + bw - 30} 132L${bx + bw - 12} 146L${bx + bw - 16} 132`, { w: 1.6 });
  s += pen.text(bx + 16, 116, '帮我把英语写作的笔记理一理', { size: 14 });

  // AI 回复：正文黑体；重点词下压荧光笔。
  s += pen.doodle('sparkle', 20, 170, 18, { w: 1.5 });
  s += pen.highlight(46 + pen.measure('按', 14), 177, pen.measure('句子、段落、结构、用词', 14), 9, t.palette.oat.mid);
  s += pen.text(46, 186, '按句子、段落、结构、用词四块排好了，', { size: 14 });
  s += pen.text(46, 210, '每块下面放了对应的卡片。', { size: 14 });
  // 工具行：手写小字 + 一个小勾
  s += pen.doodle('checkbox', 46, 226, 16, { w: 1.4, tint: t.palette.sage.mid }) + pen.text(68, 240, '已整理 18 张卡 · 建了 4 个枢纽', { size: 14, font: pen.hand, color: ink2 });

  // 白板预览：墨线框，里面缩小的几张卡，左上角一截胶带。
  const [px, py, pw, ph] = [24, 262, 372, 148];
  s += pen.box(px, py, pw, ph, { r: 14, lw: 1.6 });
  s += `<g transform="translate(${px + 18} ${py + 22}) scale(0.7)">`;
  const mini = [['topic', '句子', 'sage', 0, 0, 0], ['concept', '平行结构', 'sage', 0, 50, 160, '并列成分同形'], ['topic', '段落', 'clay', 196, 0, 0], ['definition', '主题句', 'oat', 196, 50, 150, '一段的第一句'], ['note', '每天写一段', 'oat', 372, 30, 118, '']];
  for (const [kind, title, tint, x, y, w, body] of mini) s += card(pen, x, y, w, { kind, title, body, tint, id: x + y + 1 })[0];
  s += `${pen.arrow([166, 110], [190, 124], { bend: -0.3, head: 8 })}${pen.arrow([348, 120], [368, 100], { bend: 0.3, head: 8 })}</g>`;
  s += pen.tape(px + 40, py + 2, 58, 16, { angle: -8, stripes: t.palette.fog.line, color: t.palette.fog.bg + 'D0' });

  // 待确认的提议：一行手写 + 实心墨的"收下"和一个空心的"不要"。
  s += pen.text(24, 452, '「平行结构」支持「主谓宾要靠近」', { size: 14 });
  s += pen.solid(24, 468, 78, 32, 16, '收下', { size: 15, font: pen.hand });
  s += pen.box(112, 468, 70, 32, { r: 16, lw: 1.5 }) + pen.text(147, 489, '不要', { size: 15, font: pen.hand, anchor: 'middle' });
  

  // 输入框：墨线圆角框，手写的提示字，右边实心墨圆发送键（白色手画箭头）。
  s += pen.box(18, 572, 384, 60, { r: 18, lw: 1.8 });
  s += pen.text(38, 608, '问点什么，或者记一句', { size: 16, font: pen.hand, color: pen.tk.ink3 });
  s += `<circle cx="370" cy="602" r="20" fill="${pen.inkC}"/>` + pen.doodle('up', 358, 590, 24, { color: '#fff', w: 2 });
  return s;
}
