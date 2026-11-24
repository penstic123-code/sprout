// 票根：右边一段 band 宽的存根，上下各一个半圆缺口，中间一条打孔虚线。存根里写功能名和数量。
import { polyline } from '../geom.js';

const on = (b) => b.band >= 1;
const at = (b) => b.rect[2] - b.band;
const notch = (b) => Math.min(b.band * 0.14, (b.rect[3] - b.rect[1]) * 0.12);

export default {
  claims: (b) => (on(b) ? ['tag', 'count'] : []),
  top(c, b) {
    if (on(b)) c.line(at(b) - notch(b), b.rect[1]).arc(at(b), b.rect[1], notch(b), Math.PI, 0);
  },
  bottom(c, b) {
    if (on(b)) c.line(at(b) + notch(b), b.rect[3]).arc(at(b), b.rect[3], notch(b), 0, -Math.PI);
  },
  area: (a, b) => (on(b) ? [a[0], a[1], at(b) - notch(b), a[3]] : a),
  inside(p, b, s, c) {
    if (!on(b)) return;
    const [x, r] = [at(b), notch(b)];
    p.line(polyline([[x, b.rect[1] + r * 1.6], [x, b.rect[3] - r * 1.6]]), s.stroke.color, s.stroke.width * b.k * 0.8, { dash: [3, 3], sub: 85 });
    const lh = s.tag.size * s.tag.line_height * b.k;
    const cy = (b.rect[1] + b.rect[3]) / 2;
    const w = b.band - b.pad * 0.6;
    p.text(c.kindName, s.tag, x + b.band / 2, cy - lh, w, { align: 'center', maxLines: 1 });
    p.text(c.content.count ?? `No.${c.id}`, { ...s.tag, color: s.body.color }, x + b.band / 2, cy, w, { align: 'center', maxLines: 1 });
  },
};
