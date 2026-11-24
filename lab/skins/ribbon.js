// 书签丝带：从上边靠右垂下一条带燕尾缺口的丝带（填 accent），长度是 band。
import { polyline } from '../geom.js';

const on = (b) => b.band >= 1;
const width = (b) => b.band * 0.34;

export default {
  area: (a, b) => (on(b) ? [a[0], a[1], a[2] - width(b) - b.pad * 0.4, a[3]] : a),
  over(p, b, s) {
    if (!on(b)) return;
    const x1 = b.rect[2] - b.pad;
    const x0 = x1 - width(b);
    const [y0, y1] = [b.rect[1] - 3 * b.k, b.rect[1] + b.band];
    const c = polyline([[x0, y0], [x1, y0], [x1, y1], [(x0 + x1) / 2, y1 - width(b) * 0.45], [x0, y1]], true);
    p.fill(c, s.accent);
    p.line(c, s.stroke.color, s.stroke.width * b.k * 0.8, { sub: 90 });
  },
};
