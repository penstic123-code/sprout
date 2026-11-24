// 假数据：白板（约 2000 个节点、40 个簇）和样式墙（行 = 功能，列 = 皮肤）。
// 固定种子，每次打开都一样。节点只带功能、内容和色板序号；长相全由主题决定。

import { hash } from './pencil.js';
import { KINDS } from './kinds.js';

const TOPICS = ['深度学习', '概率论', '线性代数', '认知心理', '写作', '城市史', '植物学', '经济学', '宋词', '天文', '设计', '音乐理论', '烹饪', '哲学', '编译原理', '地质', '摄影', '博弈论', '神经科学', '园艺'];
const TERMS = ['梯度', '注意力', '贝叶斯', '特征值', '记忆宫殿', '叙事弧', '光合作用', '边际效用', '格律', '红移', '留白', '和声', '美拉德反应', '现象学', '语法树', '板块漂移', '景深', '纳什均衡', '突触', '扦插'];
const EN = ['gradient', 'attention', 'Bayes', 'eigenvalue', 'method of loci', 'story arc', 'photosynthesis', 'marginal utility', 'meter', 'redshift', 'negative space', 'harmony', 'Maillard', 'phenomenology', 'syntax tree', 'plate drift', 'depth of field', 'Nash equilibrium', 'synapse', 'cutting'];
const BODIES = ['通过反复调整连接权重来学习。', '先写下最朴素的版本，再看哪里不对。', '把一件事讲给外行听，讲不清的地方就是没懂。', '函数在某点上升最快的方向。', '每天只记，不整理；整理留给晚上。', '同一个现象，换个尺度看就是另一回事。', '这里和上周读到的那条能连起来。'];
const QUESTIONS = ['为什么梯度会消失？', '这个结论在小样本下还成立吗？', '两者的因果方向是哪边？', '有没有反例？', '它和熵是什么关系？'];
const QUOTES = ['反向传播只是链式法则的一次高效应用。', '简单的东西，往往最难做到。', '地图不是疆域。', '写作是思考的延续。'];
const SOURCES = ['《深度学习》第 6 章', '读书笔记', '讲座记录', '一封旧信'];
const FORMULAS = ['w ← w − η · ∂L/∂w', 'P(A|B) = P(B|A)P(A)/P(B)', 'Av = λv', 'E = mc²', 'H = −Σ p log p'];
const TODOS = ['推导一次反向传播', '手算两层网络', '调学习率做实验', '整理本周摘录', '重读第三章'];

const rnd = (i) => hash(i >>> 0) / 4294967296;
const pick = (arr, i) => arr[Math.floor(rnd(i) * arr.length)];

// 某个功能的一份内容：只填它声明过的槽。
export function content(kind, i) {
  const t = pick(TERMS, i + 1);
  const all = {
    title: kind === 'question' ? pick(QUESTIONS, i + 2) : kind === 'quote' ? `关于${t}` : kind === 'image' ? `${t}示意图` : kind === 'todo' ? '本周练习' : t,
    body: kind === 'quote' ? pick(QUOTES, i + 3) : pick(BODIES, i + 3),
    items: [0, 1, 2].map((j) => ({ text: pick(TODOS, i * 3 + j), done: j === 0 })),
    image: true,
    source: pick(SOURCES, i + 4),
    formula: pick(FORMULAS, i + 5),
    sub: EN[TERMS.indexOf(t)],
    count: `${3 + Math.floor(rnd(i + 6) * 30)} 张卡`,
    mark: '?',
  };
  return Object.fromEntries(KINDS[kind].map((slot) => [slot, all[slot]]));
}

const KIND_NAMES = Object.keys(KINDS);

export function makeBoard() {
  const nodes = [];
  const edges = [];
  const [CLUSTERS, PER, COLS, GAP] = [40, 50, 8, 5600];
  for (let c = 0; c < CLUSTERS; c++) {
    const [cx, cy] = [(c % COLS) * GAP + (rnd(c * 7) - 0.5) * 1200, Math.floor(c / COLS) * GAP + (rnd(c * 7 + 1) - 0.5) * 1200];
    const first = nodes.length;
    for (let j = 0; j < PER; j++) {
      const id = nodes.length;
      // 叶序排列：簇中心是主题，往外一圈圈排开，彼此不重叠。
      const r = 330 * Math.sqrt(j);
      const a = j * 2.39996;
      const kind = j === 0 ? 'topic' : KIND_NAMES.filter((k) => k !== 'topic')[Math.floor(rnd(id * 13) * (KIND_NAMES.length - 1))];
      const node = { id, kind, region: c, x: cx + r * Math.cos(a), y: cy + r * Math.sin(a), tint: (c + Math.floor(rnd(id * 5) * 3)) % 6, c: content(kind, id) };
      if (j === 0) node.c.title = TOPICS[c % TOPICS.length];
      nodes.push(node);
      if (j > 0) {
        // 父节点：离簇中心更近的节点里离自己最近的那个，连线短、像一棵往外长的树。
        const r0 = Math.hypot(node.x - cx, node.y - cy);
        let parent = first;
        let best = Infinity;
        for (let q = first + 1; q < id; q++) {
          const o = nodes[q];
          const d = Math.hypot(o.x - node.x, o.y - node.y);
          if (d < best && Math.hypot(o.x - cx, o.y - cy) < r0 - 100) [best, parent] = [d, q];
        }
        if (j < 7) parent = first;
        edges.push({ from: parent, to: id, rel: 'contains' });
      }
    }
  }
  for (let i = 0; i < 60; i++) {
    const [a, b] = [Math.floor(rnd(i * 31) * CLUSTERS) * PER, Math.floor(rnd(i * 37) * CLUSTERS) * PER];
    // 引用和几种语义关系轮着来，连线样式（[edge.<名>]）都能看到。
    const rels = ['reference', 'supports', 'contradicts', 'depends_on', 'example', 'causes'];
    if (a !== b) edges.push({ from: a, to: b, rel: rels[i % rels.length] });
  }
  // 每簇一个区域，和中心主题同名（地图层级里它就是区域本身，map.js）。
  const regions = Array.from({ length: CLUSTERS }, (_, c) => ({ id: c, name: TOPICS[c % TOPICS.length], tint: c % 6 }));
  return { nodes, edges, regions, labels: [] };
}

// 样式墙：每格一个节点，实例皮肤 = 这一列的皮肤；行列标题是世界坐标里的文字。
export function makeWall(skins) {
  const [CW, CH] = [320, 290];
  const nodes = [];
  const labels = [];
  KIND_NAMES.forEach((kind, r) => {
    labels.push({ kind, x: -CW * 0.62, y: r * CH, align: 'right' });
    skins.forEach((skin, col) => {
      nodes.push({ id: 100000 + r * 100 + col, kind, skin, x: col * CW, y: r * CH, tint: (r + col) % 6, c: content(kind, r * 7 + col) });
    });
  });
  skins.forEach((skin, col) => labels.push({ skin, x: col * CW, y: -CH * 0.68, align: 'center' }));
  return { nodes, edges: [], labels, lod: 'card', bounds: [-CW * 1.6, -CH, (skins.length - 0.5) * CW, (KIND_NAMES.length - 0.5) * CH] };
}
