// 数据模型：把 {cards, pivots, edges} 变成一棵树。卡和枢纽都是"节点"，枢纽有下属。
// 最顶上加一个虚拟的根"全部"，没有上级的枢纽和卡都挂在它下面。
// 这里只管结构和关系的查询，不管位置（layout.js）也不管画（draw.js）。

export const ROOT = '';

export function buildModel(data) {
  const nodes = new Map();
  nodes.set(ROOT, { id: ROOT, pivot: true, title: '全部', parent: null, children: [], depth: 0 });
  for (const p of data.pivots) nodes.set(p.id, { id: p.id, pivot: true, title: p.name, parent: p.parent ?? ROOT, centre: p.centre, children: [] });
  for (const c of data.cards) nodes.set(c.id, { id: c.id, pivot: false, title: c.title, parent: c.pivot ?? ROOT, hub: !!c.hub });
  for (const n of nodes.values()) if (n.id !== ROOT) nodes.get(n.parent).children.push(n.id);

  const m = { nodes, edges: [], adj: new Map(), proposals: [] };
  // 深度、所属大分支（决定纸色）、下属卡总数。先序遍历，根的直接下属各是一个大分支。
  const walk = (id, depth, branch) => {
    const n = nodes.get(id);
    n.depth = depth;
    n.branch = branch;
    n.count = n.pivot ? 0 : 1;
    if (n.pivot) n.children.forEach((c, i) => (n.count += walk(c, depth + 1, depth === 0 ? i : branch)));
    return n.count;
  };
  walk(ROOT, 0, 0);
  for (const e of data.edges) addEdge(m, { ...e });
  m.proposals = deriveProposals(m);
  return m;
}

export function addEdge(m, e) {
  e.i = m.edges.length;
  m.edges.push(e);
  for (const id of [e.a, e.b]) (m.adj.get(id) ?? m.adj.set(id, []).get(id)).push(e);
  return e;
}

// id 在 pivot 下面时，返回它所在的那个 pivot 的直接下属（可能就是它自己）；不在下面返回 null。
export function childUnder(m, id, pivot) {
  const depth = m.nodes.get(pivot).depth;
  let n = m.nodes.get(id);
  while (n && n.depth > depth + 1) n = m.nodes.get(n.parent);
  return n && n.depth === depth + 1 && n.parent === pivot ? n.id : null;
}

// pivot 的各个下属之间的亲近：两边子树之间关系的权重和。确认的算满，建议的打折。
export function affinity(m, pivot) {
  const kids = m.nodes.get(pivot).children;
  const aff = new Map(kids.map((k) => [k, new Map()]));
  const seen = new Set();
  const visit = (id) => {
    const n = m.nodes.get(id);
    if (n.pivot) return n.children.forEach(visit);
    for (const e of m.adj.get(id) ?? []) {
      if (seen.has(e.i)) continue;
      seen.add(e.i);
      const a = childUnder(m, e.a, pivot);
      const b = childUnder(m, e.b, pivot);
      if (!a || !b || a === b) continue;
      const w = (e.weight ?? 1) * (e.status === 'suggested' ? 0.4 : 1);
      aff.get(a).set(b, (aff.get(a).get(b) ?? 0) + w);
      aff.get(b).set(a, (aff.get(b).get(a) ?? 0) + w);
    }
  };
  // 指向枢纽本身的关系（随意连线可以连框）也算。
  kids.forEach(visit);
  return aff;
}

// 提议的新框：整理时会给出。样张里用一条简单规则从数据里找几处——
// 没有中心卡的小题里，被组里最多卡连着的那张和它的邻居。真规则在 kb-graph（space.md「枢纽怎么来」）。
function deriveProposals(m) {
  const out = [];
  let k = 0;
  for (const n of m.nodes.values()) {
    if (!n.pivot || n.centre || n.children.length < 20 || n.children.some((c) => m.nodes.get(c).pivot)) continue;
    if (k++ % 5) continue;
    const inside = new Set(n.children);
    let best = null;
    for (const c of n.children) {
      const nb = [...new Set((m.adj.get(c) ?? []).map((e) => (e.a === c ? e.b : e.a)).filter((x) => inside.has(x) && x !== c))];
      if (!best || nb.length > best.nb.length) best = { c, nb };
    }
    if (best && best.nb.length >= 4) {
      out.push({ id: `prop-${n.id}`, parent: n.id, cards: [best.c, ...best.nb.slice(0, 6)], name: m.nodes.get(best.c).title });
    }
  }
  return out;
}

// 确认提议：新建一个枢纽，把那几张卡收进去。
export function acceptProposal(m, prop) {
  const parent = m.nodes.get(prop.parent);
  const id = `${prop.parent}.new${m.nodes.size}`;
  const p = { id, pivot: true, title: prop.name, parent: prop.parent, children: [...prop.cards], depth: parent.depth + 1, branch: parent.branch, count: prop.cards.length };
  m.nodes.set(id, p);
  const taken = new Set(prop.cards);
  parent.children = parent.children.filter((c) => !taken.has(c)).concat(id);
  for (const c of prop.cards) Object.assign(m.nodes.get(c), { parent: id, depth: p.depth + 1 });
  m.proposals = m.proposals.filter((x) => x !== prop);
  return p;
}

// 从根到 id 的路径（含两端）。
export function pathTo(m, id) {
  const out = [];
  for (let n = m.nodes.get(id); n; n = m.nodes.get(n.parent)) out.unshift(n.id);
  return out;
}
