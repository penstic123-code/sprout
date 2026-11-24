// 文件夹：主体往下让出 band，左上方凸起一个圆角标签页（填 fill2），标题写在标签页里。
import { Contour } from '../geom.js';

const on = (b) => b.band >= 1;

// 沿上边从左往右走时插入的标签页轮廓；起点是主体上边左端圆角结束处。
function tab(c, b) {
  const [Y, th] = [b.rect[1], b.band];
  const tx0 = b.rect[0] + b.r;
  const tx1 = tx0 + b.w * 0.46;
  const tr = Math.min(b.r, th / 2);
  c.line(tx0, Y - th + tr).arc(tx0 + tr, Y - th + tr, tr, Math.PI, Math.PI * 1.5);
  c.line(tx1 - tr, Y - th).arc(tx1 - tr, Y - th + tr, tr, -Math.PI / 2, 0);
  c.line(tx1, Y);
  return [tx0, tx1];
}

export default {
  claims: (b) => (on(b) ? ['title'] : []),
  rect: (r, b) => (on(b) ? [r[0], r[1] + b.band, r[2], r[3]] : r),
  top(c, b) {
    if (on(b)) tab(c, b);
  },
  inside(p, b, s, c) {
    if (!on(b)) return;
    const shape = new Contour().move(b.rect[0] + b.r, b.rect[1]);
    const [tx0, tx1] = tab(shape, b);
    p.fill(shape.close(), s.fill2);
    const lh = s.title.size * s.title.line_height * b.k;
    p.text(c.content.title, s.title, tx0 + b.pad * 0.6, b.rect[1] - b.band + (b.band - lh) / 2, tx1 - tx0 - b.pad, { maxLines: 1 });
  },
};
