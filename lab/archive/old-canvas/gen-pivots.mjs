// 假库生成器：给嵌套空间样张（space.html）一个上万张卡的层级库。
// 格式和另一个包产出的 lab/data/pivots-10k.json 相同（见 docs/design/space.md），
// 所以那份到了以后页面直接换用，不改代码。用法：node lab/gen-pivots.mjs [卡数]
// 种子固定：每次生成同一份，截图可比。

import { mkdirSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

let s = 20261124;
const rnd = () => ((s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 4294967296);
const pick = (a) => a[Math.floor(rnd() * a.length)];
const target = Number(process.argv[2] ?? 10000);

// 三层主题：领域 → 方向 → 小题。小题名由方向的词和修饰词拼出来，读着像真的分类。
const DOMAINS = {
  学习方法: ['记忆', '笔记', '专注', '阅读', '复习', '提问'],
  身体健康: ['睡眠', '饮食', '运动', '体态', '压力', '作息'],
  投资理财: ['资产配置', '指数基金', '现金流', '保险', '税务', '风险'],
  写作表达: ['结构', '开头', '论证', '修改', '叙事', '风格'],
  编程工程: ['架构', '测试', '并发', '渲染', '数据库', '调试'],
  历史人文: ['宋代', '工业革命', '丝绸之路', '城市', '制度', '人物'],
  心理认知: ['习惯', '动机', '偏差', '情绪', '决策', '注意力'],
  产品设计: ['用户研究', '交互', '视觉', '原型', '指标', '定价'],
};
const MODS = ['基础', '方法', '误区', '案例', '工具', '原理', '实践', '对比', '进阶', '问题'];
const FORMS = [
  (a, b) => `${a}的${b}`, (a, b) => `为什么${a}会影响${b}`, (a, b) => `${a}：一个例子`, (a, b) => `${a}和${b}的关系`,
  (a, b) => `关于${a}的笔记`, (a, b) => `${b}里的${a}`, (a, b) => `${a}的常见误区`, (a, b) => `怎样改进${a}`,
  (a, b) => `${a}清单`, (a, b) => `${a}与${b}对照`, (a, b) => `读书摘录：${a}`, (a, b) => `${a}的三个原则`,
];
const WORDS = ['时间', '反馈', '节奏', '成本', '边界', '目标', '证据', '框架', '信号', '复利', '阈值', '惯性', '回路', '样本', '约束', '取舍'];
const KINDS = ['supports', 'supports', 'extends', 'example', 'depends_on', 'causes', 'uses', 'contradicts', 'reference', 'semantic'];

const cards = [];
const pivots = [];
const edges = [];
const seen = new Set();
const link = (a, b, extra = {}) => {
  if (a === b) return;
  const k = a < b ? `${a}|${b}` : `${b}|${a}`;
  if (seen.has(k)) return;
  seen.add(k);
  edges.push({ a, b, status: rnd() < 0.14 ? 'suggested' : 'confirmed', kind: pick(KINDS), weight: +(0.4 + rnd() * 0.6).toFixed(2), ...extra });
};

const domains = Object.entries(DOMAINS);
const leaves = domains.length * 6 * 6;
const perLeaf = Math.round((target - 40) / leaves);
let n = 0;
const card = (title, pivot, hub = false) => {
  const id = `c${n++}`;
  cards.push({ id, title, pivot, hub });
  return id;
};

domains.forEach(([dName, dirs], di) => {
  const d = `p${di}`;
  pivots.push({ id: d, name: dName, parent: null, centre: null, level: 0 });
  const dCards = [];
  dirs.forEach((dir, ri) => {
    const r = `${d}.${ri}`;
    pivots.push({ id: r, name: dir, parent: d, centre: null, level: 1 });
    const rCards = [];
    const mods = [...MODS].sort(() => rnd() - 0.5).slice(0, 6);
    mods.forEach((m, li) => {
      const l = `${r}.${li}`;
      const leaf = { id: l, name: `${dir}${m}`, parent: r, centre: null, level: 2 };
      pivots.push(leaf);
      // 小题里再分几个小团：团内连得密，团间稀，排布时能看出"有关系的靠近"。
      const ids = [];
      const count = perLeaf + Math.floor((rnd() - 0.5) * perLeaf * 0.5);
      for (let i = 0; i < count; i++) ids.push(card(pick(FORMS)(i % 5 ? pick(WORDS) : dir + m, i % 3 ? dir : pick(WORDS)), l));
      const group = 5 + Math.floor(rnd() * 4);
      ids.forEach((id, i) => {
        const g0 = i - (i % group);
        for (let k = 0; k < 2; k++) if (rnd() < 0.75) link(id, ids[g0 + Math.floor(rnd() * group)] ?? ids[g0]);
        if (rnd() < 0.12) link(id, pick(ids));
      });
      // 一半的小题有中心卡：被组里多数卡连着，名字就是小题名。
      if (rnd() < 0.5) {
        const c = ids[0];
        cards[Number(c.slice(1))].title = `${dir}${m}`;
        leaf.centre = c;
        for (const id of ids) if (rnd() < 0.35) link(c, id);
      }
      rCards.push(...ids);
    });
    for (let i = 0; i < rCards.length / 12; i++) link(pick(rCards), pick(rCards));
    dCards.push(...rCards);
  });
  for (let i = 0; i < dCards.length / 60; i++) link(pick(dCards), pick(dCards));
  // 连接多但没有下属的卡（空的枢纽）：挂在领域下，连着各个方向的卡。
  const hub = card(`${dName}总览`, `${d}.0`, true);
  for (let i = 0; i < 24; i++) link(hub, pick(dCards));
});

// 跨领域的杂音连接和没归类的卡。
for (let i = 0; i < n / 50; i++) link(`c${Math.floor(rnd() * n)}`, `c${Math.floor(rnd() * n)}`, { status: 'suggested' });
for (let i = 0; i < 30; i++) {
  const id = card(`随手记 ${i + 1}：${pick(WORDS)}`, null);
  link(id, `c${Math.floor(rnd() * (n - 31))}`);
}

const out = fileURLToPath(new URL('./data/pivots-sample.json', import.meta.url));
mkdirSync(fileURLToPath(new URL('./data/', import.meta.url)), { recursive: true });
writeFileSync(out, JSON.stringify({ cards, pivots, edges }));
console.log(`${cards.length} 卡 · ${pivots.length} 枢纽 · ${edges.length} 关系 → ${out}`);
