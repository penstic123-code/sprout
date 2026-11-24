// 拍立得：四周白边，下边特别宽（band），照片窗口里放图片或正文，标题写在宽下边里当图注。
import { roundRect } from '../geom.js';

const win = (b) => [b.rect[0] + b.pad, b.rect[1] + b.pad, b.rect[2] - b.pad, b.rect[3] - b.band];
const on = (b) => b.band >= 1;

export default {
  claims: (b) => (on(b) ? ['title'] : []),
  area: (a, b) => (on(b) ? win(b) : a),
  inside(p, b, s, c) {
    if (!on(b)) return;
    const [x0, y0, x1, y1] = win(b);
    p.fill(roundRect(x0, y0, x1, y1, b.k * 2), s.fill2);
    const lh = s.title.size * s.title.line_height * b.k;
    p.text(c.content.title, s.title, (x0 + x1) / 2, y1 + (b.band - lh) / 2, x1 - x0, { align: 'center', maxLines: 1 });
  },
};
