// 一个节点：当前样式（已过渡好的）+ 皮肤 + 内容 → 绘制指令。点、标签、卡片都走这同一段代码，
// 区别全在样式数值里（尺寸、圆角、band 从 0 长出来……），所以级别之间的过渡是原地的数值变化。
// 主体永远是标准圆角矩形（圆角超过短边一半就是胶囊或圆），装饰在上面加东西。

import { roundRect } from './geom.js';
import { css } from './color.js';
import { ALWAYS, DECOR } from './skins/index.js';
import { layout } from './slots.js';

// 节点占的矩形尺寸（像素）。k = 一个尺寸单位的像素数。
export const nodeSize = (s, k) => [s.size[0] * k, s.size[1] * k];

export function paintNode(p, s, skin, node, kindName) {
  const k = p.k;
  const [w, h] = nodeSize(s, k);
  // b：这个节点的几何，所有装饰共用。坐标原点在节点中心。
  const b = { w, h, k, pad: s.padding * k, band: Math.max(0, s.band * k) };
  const decors = [...ALWAYS, ...(skin.decor ?? []).map((d) => DECOR[d]).filter(Boolean)];
  let rect = [-w / 2, -h / 2, w / 2, h / 2];
  for (const d of decors) if (d.rect) rect = d.rect(rect, b, s);
  b.rect = rect;
  b.r = Math.max(0, Math.min(s.radius * k, (rect[2] - rect[0]) / 2, (rect[3] - rect[1]) / 2));

  const body = roundRect(...rect, b.r, {
    top: (c) => decors.forEach((d) => d.top?.(c, b, s)),
    bottom: (c) => decors.forEach((d) => d.bottom?.(c, b, s)),
  });
  const c = { content: node.c, kindName, id: node.id };
  const shadow = s.shadow.color[3] > 0.01 && { shadowBlur: s.shadow.blur * k, shadowOffsetY: s.shadow.dy * k, shadowColor: css(s.shadow.color) };

  decors.forEach((d) => d.under?.(p, b, s, c));
  p.fill(body, s.fill, s.fill_mode, { shadow, offset: p.theme.global.misregister });
  decors.forEach((d) => d.inside?.(p, b, s, c));
  p.line(body, s.stroke.color, s.stroke.width * k, { dash: s.stroke.dash });
  decors.forEach((d) => d.over?.(p, b, s, c));

  // 圆角会吃掉角上的空间：内容区按圆角的 29%（1 - 1/√2）往里缩，圆和胶囊里的字也不会出界。
  const inset = b.r * 0.29;
  let area = [rect[0] + inset, rect[1] + inset, rect[2] - inset, rect[3] - inset];
  for (const d of decors) if (d.area) area = d.area(area, b, s);
  const claimed = new Set(decors.flatMap((d) => d.claims?.(b) ?? []));
  layout(p, s, skin, node.c, kindName, area, claimed);
}
