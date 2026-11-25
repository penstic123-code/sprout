// 树状图（space.md 新规则 5）：同一份数据，从左往右长。根在左，一层一列，同层上下排开。
// 只排当前空间的两层（和框视图一样只两层）。同层的先后按框视图里的上下位置，切换时卡不交叉乱飞。
// 结果是当前空间坐标里的矩形：key 和框视图一致（节点 id），切视图时逐个插值。

import { LOOK } from './settings.js';

// frameY：id → 框视图里的中心 y（排序用）；centre：框视图内容的中心，树放在它周围。
export function treeLayout(m, root, frameY, centre) {
  const { col, gap, group, deep } = LOOK.tree;
  const size = (id, k) => {
    const n = m.nodes.get(id);
    const [w, h] = n.pivot || n.hub ? LOOK.pivotCard : LOOK.card;
    return [w * k, h * k];
  };
  // B 样子后面叠的纸往上冒出这么多：两种样子都留出来，切换时卡不挪。
  const lift = (id, w) => (m.nodes.get(id).children?.length ? w * 0.025 * LOOK.stack : 0);
  const byY = (ids) => [...ids].sort((a, b) => (frameY.get(a) ?? 0) - (frameY.get(b) ?? 0));
  const out = new Map();
  const links = []; // [父 key, 子 key]
  let y = 0;
  const kids = byY(m.nodes.get(root).children);
  for (const c of kids) {
    const sub = m.nodes.get(c).pivot ? byY(m.nodes.get(c).children) : [];
    const top = y;
    // 每张卡占 纸冒出的高度 + 卡高 + 空，上下两张永远不碰。
    for (const g of sub) {
      const [w, h] = size(g, deep);
      const up = lift(g, w);
      out.set(g, { x: col * 2, y: y + up, w, h, k: deep });
      links.push([c, g]);
      y += up + h + gap;
    }
    const [w, h] = size(c, 1);
    const up = lift(c, w);
    const span = Math.max(up + h + gap, y - top);
    // 父卡对着它那一列下属的中间。
    out.set(c, { x: col, y: top + (up + span - gap - h) / 2, w, h, k: 1 });
    links.push([root, c]);
    y = top + span + group;
  }
  const [w, h] = LOOK.pivotCard;
  out.set(root, { x: 0, y: (y - h) / 2, w, h, k: 1 });
  // 整棵树挪到框视图内容的中心附近。
  const dx = centre[0] - col - w / 2;
  const dy = centre[1] - y / 2;
  for (const r of out.values()) [r.x, r.y] = [r.x + dx, r.y + dy];
  return { rects: out, links };
}
