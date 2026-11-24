// 圆形徽章：外圈里再套一圈（内圈填 fill2、描 accent），间距 band，内容排在内圈里。
import { roundRect } from '../geom.js';

const on = (b) => b.band >= 1;

export default {
  area: (a, b) => (on(b) ? [a[0] + b.band, a[1] + b.band, a[2] - b.band, a[3] - b.band] : a),
  inside(p, b, s) {
    if (!on(b)) return;
    const [x0, y0, x1, y1] = b.rect;
    const inner = roundRect(x0 + b.band, y0 + b.band, x1 - b.band, y1 - b.band, b.r - b.band);
    p.fill(inner, s.fill2);
    p.line(inner, s.accent, s.stroke.width * b.k * 0.8, { sub: 100 });
  },
};
