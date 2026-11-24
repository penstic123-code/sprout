// 索引卡：标题下一条醒目的页眉线（accent），下面是浅色横线，行距和正文行高一样，字正好压在线上。
import { polyline } from '../geom.js';
import { shown } from '../slots.js';

export default {
  inside(p, b, s) {
    if (!shown(s.body)) return;
    const [x0, , x1, y1] = b.rect;
    const lh = s.body.size * s.body.line_height * b.k;
    const gap = b.pad * 0.45;
    const top = b.rect[1] + b.r * 0.29 + b.pad + s.title.size * s.title.line_height * b.k + gap;
    const w = s.stroke.width * b.k;
    p.line(polyline([[x0, top - gap / 2], [x1, top - gap / 2]]), s.accent, w, { sub: 80 });
    for (let y = top + lh, i = 0; y < y1 - b.pad * 0.5; y += lh, i++) {
      p.line(polyline([[x0 + b.pad * 0.5, y], [x1 - b.pad * 0.5, y]]), s.fill2, w * 0.7, { sub: 81 + i });
    }
  },
};
