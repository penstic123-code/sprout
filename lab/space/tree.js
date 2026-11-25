// 树状图（space.md 新规则 5）：同一份数据，从左往右长。根在左，一层一列，同层上下排开。
// 只排当前空间的两层（和框视图一样只两层）。同层的先后按框视图里的上下位置，切换时卡不交叉乱飞。
// 结果是当前空间坐标里的矩形：key 和框视图一致（节点 id），切视图时逐个插值。

import { LOOK } from './settings.js';

// frameY：id → 框视图里的中心 y（排序用）；centre：框视图内容的中心，树放在它周围。
export function treeLayout(m, root, frameY, centre) {
  const { col, row, deep } = LOOK.tree;
  const size = (id, k) => {
    const n = m.nodes.get(id);
    const [w, h] = n.pivot || n.hub ? LOOK.pivotCard : LOOK.card;
    return [w * k, h * k];
  };
  const byY = (ids) => [...ids].sort((a, b) => (frameY.get(a) ?? 0) - (frameY.get(b) ?? 0));
  const out = new Map();
  const links = []; // [父 key, 子 key]
  let y = 0;
  const kids = byY(m.nodes.get(root).children);
  for (const c of kids) {
    const sub = m.nodes.get(c).pivot ? byY(m.nodes.get(c).children) : [];
    const top = y;
    for (const g of sub) {
      const [w, h] = size(g, deep);
      out.set(g, { x: col * 2, y: y + (row * deep - h) / 2, w, h, k: deep });
      links.push([c, g]);
      y += row * deep;
    }
    const span = Math.max(row, y - top);
    const [w, h] = size(c, 1);
    out.set(c, { x: col, y: top + (span - h) / 2, w, h, k: 1 });
    links.push([root, c]);
    y = top + span + row * 0.25;
  }
  const [w, h] = LOOK.pivotCard;
  out.set(root, { x: 0, y: (y - h) / 2, w, h, k: 1 });
  // 整棵树挪到框视图内容的中心附近。
  const dx = centre[0] - col - w / 2;
  const dy = centre[1] - y / 2;
  for (const r of out.values()) [r.x, r.y] = [r.x + dx, r.y + dy];
  return { rects: out, links };
}
