// 色块页眉：顶部一条 band 高的色带（fill2，跟着上边圆角），标题写在色带里。
import { Contour, polyline } from '../geom.js';

const on = (b) => b.band >= 1;

export default {
  claims: (b) => (on(b) ? ['title'] : []),
  area: (a, b) => (on(b) ? [a[0], b.rect[1] + b.band, a[2], a[3]] : a),
  inside(p, b, s, c) {
    if (!on(b)) return;
    const [x0, y0, x1] = b.rect;
    const [r, y] = [b.r, y0 + b.band];
    const shape = new Contour().move(x0, y).line(x0, y0 + r).arc(x0 + r, y0 + r, r, Math.PI, Math.PI * 1.5);
    shape.line(x1 - r, y0).arc(x1 - r, y0 + r, r, -Math.PI / 2, 0).line(x1, y);
    p.fill(shape.close(), s.fill2);
    p.line(polyline([[x0, y], [x1, y]]), s.stroke.color, s.stroke.width * b.k * 0.8, { sub: 120 });
    const lh = s.title.size * s.title.line_height * b.k;
    p.text(c.content.title, s.title, x0 + b.pad, y0 + (b.band - lh) / 2, x1 - x0 - b.pad * 2, { maxLines: 1 });
  },
};
