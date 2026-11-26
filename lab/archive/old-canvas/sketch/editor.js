// 样张 (c)：编辑页。手写大标题压荧光笔、日期印章、带实心墨数字圆点的小标题、手画圆点的列表、
// 一段荧光笔高亮、页边一句手写批注带弯箭头、右上角一枚回形针、顶上手画图标的工具条。

export const EDITOR = [620, 660];

export function editor(pen) {
  const t = pen.t;
  const ink2 = pen.tk.ink2;
  let s = '';
  // 纸：白页墨线框，右上角回形针别着。
  s += pen.box(20, 20, 580, 620, { r: 16, lw: 1.8 });
  s += pen.doodle('clip', 520, 4, 46, { w: 2 });
  // 手账件只撒一点：左下角一截和纸胶带。
  s += pen.tape(52, 628, 70, 18, { angle: 38, stripes: t.palette.rose.line, color: t.palette.rose.bg + 'D8' });

  // 工具条：手画图标，选中的那个是实心墨块。
  const tools = ['bold', 'list', 'marker', 'image', 'pen'];
  tools.forEach((n, i) => {
    const x = 44 + i * 40;
    if (i === 2) s += pen.solid(x - 5, 39, 32, 32, 9) + pen.doodle(n, x, 44, 22, { color: '#fff', w: 1.6 });
    else s += pen.doodle(n, x, 44, 22);
  });
  s += pen.line('M40 86C200 84 400 87 580 85', { w: 1.2 });

  // 大标题 + 荧光笔 + 日期印章
  s += pen.highlight(44, 130, 214, 14, t.palette.sage.mid);
  s += pen.text(48, 138, '怎么写好一段', { size: 34, font: pen.hand });
  s += pen.stamp(516, 136, 40, '11·24', t.palette.fog.line);
  s += pen.text(48, 168, '读书笔记 · 英语写作', { size: 13, color: ink2 });

  // 小标题：实心墨数字圆点 + 手写
  const head = (n, y, text) => `<circle cx="60" cy="${y - 7}" r="13" fill="${pen.inkC}"/>${pen.text(60, y - 2, n, { size: 14, anchor: 'middle', color: '#fff', weight: 700 })}${pen.text(84, y, text, { size: 22, font: pen.hand })}`;
  s += head('1', 220, '主题句先行');
  s += pen.para(84, 232, '每段的第一句就说清这段要讲什么，后面的句子都替它作证。', 380, { size: 14.5, color: pen.inkC, lh: 1.7 })[0];

  s += head('2', 330, '展开的三种办法');
  const items = ['举一个具体的例子', '给出数据或引用', '和反面的情况对比'];
  items.forEach((it, i) => {
    const y = 360 + i * 30;
    s += `<circle cx="92" cy="${y - 5}" r="3.2" fill="${pen.inkC}"/>`;
    if (i === 1) s += pen.highlight(104, y - 15, pen.measure(it, 14.5, pen.body) + 4, 18, t.palette.oat.mid);
    s += pen.text(106, y, it, { size: 14.5 });
  });

  // 页边批注：手写一句 + 弯箭头指回高亮的那行。
  s += pen.text(380, 420, '老师说这个', { size: 17, font: pen.hand, color: t.palette.clay.line });
  s += pen.text(380, 442, '最容易拿分！', { size: 17, font: pen.hand, color: t.palette.clay.line });
  s += pen.arrow([374, 414], [246, 392], { bend: 0.3, w: 1.5, head: 9, color: t.palette.clay.line });

  s += head('3', 500, '过渡');
  s += pen.para(84, 512, 'However, therefore, in addition —— 连接词放在句首，读者就知道下一步往哪走。', 470, { size: 14.5, color: pen.inkC, lh: 1.7 })[0];
  // 页脚的小涂鸦
  s += pen.doodle('pencil', 540, 588, 28, { tint: t.palette.oat.mid }) + pen.sparkles(508, 584, 10);
  return s;
}
