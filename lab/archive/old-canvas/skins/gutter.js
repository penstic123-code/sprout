// 代码卡：左边一条 band 宽的行号栏（fill2），分隔线 + 行号，行距和正文一样。
import { Contour, polyline } from '../geom.js';
import { shown } from '../slots.js';

const on = (b) => b.band >= 1;

export default {
  area: (a, b) => (on(b) ? [b.rect[0] + b.band, a[1], a[2], a[3]] : a),
  inside(p, b, s) {
    if (!on(b)) return;
    const [x0, y0, , y1] = b.rect;
    const [r, x] = [Math.min(b.r, b.band), x0 + b.band];
    const strip = new Contour().move(x, y0).line(x, y1).line(x0 + r, y1).arc(x0 + r, y1 - r, r, Math.PI / 2, Math.PI);
    strip.line(x0, y0 + r).arc(x0 + r, y0 + r, r, Math.PI, Math.PI * 1.5);
    p.fill(strip.close(), s.fill2);
    p.line(polyline([[x, y0], [x, y1]]), s.stroke.color, s.stroke.width * b.k * 0.6, { sub: 130 });
    if (!shown(s.body)) return;
    const lh = s.body.size * s.body.line_height * b.k;
    const ts = { ...s.tag, line_height: (s.body.size * s.body.line_height) / s.tag.size };
    for (let i = 0, y = y0 + b.r * 0.29 + b.pad; y + lh < y1 - b.pad * 0.5; i++, y += lh) {
      p.text(String(i + 1), ts, x0 + b.band / 2, y, b.band, { align: 'center', maxLines: 1 });
    }
  },
};
