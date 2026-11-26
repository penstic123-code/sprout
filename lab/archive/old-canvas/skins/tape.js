// 胶带：一条半透明的小矩形横跨上边中间。每种皮肤都带着它，颜色透明就是没有
// （样式字段 tape，和 kb-theme 的 TapeStyle 同一个字段）。
import { roundRect } from '../geom.js';

export default {
  over(p, b, s) {
    if (s.tape.color[3] <= 0.01) return;
    const [tw, th] = [(s.tape.size[0] * b.k) / 2, (s.tape.size[1] * b.k) / 2];
    const cx = (b.rect[0] + b.rect[2]) / 2;
    p.fill(roundRect(cx - tw, b.rect[1] - th, cx + tw, b.rect[1] + th, 0), s.tape.color);
  },
};
