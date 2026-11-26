// 样张 (d)：同一张卡的三种大小（缩远、正常、凑近），看线和字在每一档是不是都还"像手画的"。
// 上排是普通的概念卡（白纸 + 荧光笔 + 线描小图标），下排是封面卡（线描插画 + 闪光）。
// 线宽是笔的事，按屏幕像素不变；卡片尺寸和字号跟着缩放。

import { card } from './card.js';

export const CLOSEUP = [760, 540];

export function closeup(pen) {
  let s = '';
  const c = { kind: 'concept', title: '平行结构', body: '并列的成分用同样的语法形式，读起来有节奏。', tag: '句子', tint: 'sage', id: 3 };
  const cv = { kind: 'image', title: '咖啡喝起来', tint: 'clay', id: 4 };
  [[24, 140], [190, 220], [436, 300]].forEach(([x, w]) => (s += card(pen, x, 30, w, c)[0]));
  [[24, 140], [190, 200], [436, 280]].forEach(([x, w], i) => (s += card(pen, x, 270, w, { ...cv, important: i === 2 })[0]));
  return s;
}
