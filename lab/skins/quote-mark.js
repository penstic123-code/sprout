// 引文框：左上角一个大引号（字号 = band），左边一条竖线，内容往右下让开。
import { polyline } from '../geom.js';

const on = (b) => b.band >= 1;
const MARK = '“';

export default {
  area: (a, b) => (on(b) ? [a[0] + b.pad * 0.9, a[1] + b.band * 0.5, a[2], a[3]] : a),
  over(p, b, s) {
    if (!on(b)) return;
    const [x0, y0, , y1] = b.rect;
    const ts = { ...s.title, size: s.band, line_height: 1, color: s.accent };
    p.text(MARK, ts, x0 + b.pad * 0.6, y0 + b.pad * 0.2, b.band, { maxLines: 1 });
    p.line(polyline([[x0 + b.pad * 0.9, y0 + b.band * 0.95], [x0 + b.pad * 0.9, y1 - b.pad]]), s.accent, s.stroke.width * b.k, { sub: 125 });
  },
};
