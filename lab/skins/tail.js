// 对话气泡：主体往上让出 band，下边靠左伸出一个三角小尾巴。
const on = (b) => b.band >= 1;

export default {
  rect: (r, b) => (on(b) ? [r[0], r[1], r[2], r[3] - b.band] : r),
  bottom(c, b) {
    if (!on(b)) return;
    const [x0, Y] = [b.rect[0], b.rect[3]];
    const tx = x0 + b.w * 0.32;
    c.line(tx, Y).line(x0 + b.w * 0.18, Y + b.band).line(tx - b.band * 1.1, Y);
  },
};
