// 叠放卡组：后面露出两张往右上错开的卡（填 fill2），代表一组。错开的距离是 band。
import { roundRect } from '../geom.js';

const on = (b) => b.band >= 0.5;

export default {
  rect: (r, b) => (on(b) ? [r[0], r[1] + b.band * 2, r[2] - b.band * 2, r[3]] : r),
  under(p, b, s) {
    if (!on(b)) return;
    for (const i of [2, 1]) {
      const [dx, dy] = [b.band * i, -b.band * i];
      const c = roundRect(b.rect[0] + dx, b.rect[1] + dy, b.rect[2] + dx, b.rect[3] + dy, b.r);
      p.fill(c, s.fill2);
      p.line(c, s.stroke.color, s.stroke.width * b.k * 0.8, { sub: 110 + i });
    }
  },
};
