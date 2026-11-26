// 主题（design/visual.md 5.1、5.2、5.2a）：几层 TOML 深合并（后者盖前者）→ 换 $token →
// 按（级别、功能、皮肤、色板、状态）算出一个节点的最终样式。和 kb-theme 的规则一一对应。

import { parseColor } from './color.js';

const isTable = (v) => v && typeof v === 'object' && !Array.isArray(v);

// 表逐层深合并；其余值整个替换。不改输入。
export function merge(base, top) {
  const out = { ...base };
  for (const [k, v] of Object.entries(top ?? {})) out[k] = isTable(v) && isTable(out[k]) ? merge(out[k], v) : v;
  return out;
}

// "$名字" 换成 [tokens] 里的值，可以连环引用。
function subst(v, tokens) {
  if (typeof v === 'string' && v.startsWith('$')) {
    if (!(v.slice(1) in tokens)) throw new Error(`没有这个 token: ${v}`);
    return subst(tokens[v.slice(1)], tokens);
  }
  if (Array.isArray(v)) return v.map((x) => subst(x, tokens));
  if (isTable(v)) return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, subst(x, tokens)]));
  return v;
}

// 颜色字符串变成 [r,g,b,a]；"@bg" / "@line" / "@mid" 取节点色板里的一格。
function colors(v, palette) {
  if (typeof v === 'string' && v[0] === '@') return parseColor(palette[v.slice(1)]);
  if (typeof v === 'string' && v[0] === '#') return parseColor(v);
  if (Array.isArray(v)) return v.map((x) => colors(x, palette));
  if (isTable(v)) return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, colors(x, palette)]));
  return v;
}

let versions = 0;

export class Theme {
  constructor(tree) {
    this.tree = tree; // 未换 token 的原文，导出用
    this.version = ++versions;
    const { tokens = {}, ...rest } = tree;
    this.t = subst(rest, tokens);
    this.palettes = Object.keys(this.t.palette);
    this.cache = new Map();
  }

  get global() { return this.t.global; }
  get view() { return this.t.view; }
  get lod() { return this.t.lod; }
  get pencil() { return this.t.pencil; }
  get ui() { return this.t.ui; }
  get map() { return this.t.map; }

  // 皮肤的选择也是分层的：功能的默认皮肤 → 实例覆盖。
  skinOf(kind, instanceSkin) {
    const name = instanceSkin ?? this.t.kind[kind]?.skin ?? 'card';
    return this.t.skin_alias?.[name] ?? name;
  }

  skin(name) {
    return this.t.skin[name] ?? this.t.skin.card;
  }

  kindName(kind) {
    return this.t.kind[kind]?.name ?? kind;
  }

  transition(name) {
    return this.t.motion[name] ?? this.t.motion.default;
  }

  // rel 是四种关系名或语义关系的类型（supports……）；没有单独一段的语义类型用 [edge.semantic]。
  edge(rel) {
    return this.edgeCache?.[rel] ?? ((this.edgeCache ??= {})[rel] = colors(this.t.edge[rel] ?? this.t.edge.semantic, {}));
  }

  color(s) {
    return colors(s, {});
  }

  // 第 slot 槽的地名样子（[map.label.<槽>]），颜色取色板 tint；faded = 同样子但全透明（淡入淡出的起止）。
  // 同样的参数返回同一个对象（过渡靠它判断目标变没变）。没写这一槽就是 null。
  mapLabel(slot, tint, faded = false) {
    const key = `map|${slot}|${tint}|${faded}`;
    if (!this.cache.has(key)) {
      const patch = this.t.map.label[slot];
      const s = patch ? colors(patch, this.t.palette[tint] ?? Object.values(this.t.palette)[0]) : null;
      this.cache.set(key, s && faded ? { ...s, opacity: 0 } : s);
    }
    return this.cache.get(key);
  }

  // 层的顺序：全局 [node.<lod>] → [skin.<皮肤>.<lod>] → [kind.<功能>.<lod>] → 各个状态。
  // 同样的参数返回同一个对象，过渡系统靠"目标对象换了没有"判断要不要开始过渡。
  // status：节点状态（draft……），[status.<名>] 盖在功能之后、交互状态之前（同 Rust 的 Theme::look）。
  nodeStyle(lod, kind, skin, tint, states, status) {
    const key = `${lod}|${kind}|${skin}|${tint}|${states}|${status}`;
    let s = this.cache.get(key);
    if (!s) {
      const t = this.t;
      let patch = t.node[lod];
      for (const layer of [t.skin[skin]?.[lod], t.kind[kind]?.[lod], t.status?.[status], ...states.map((x) => t.state[x])]) {
        patch = merge(patch, layer);
      }
      s = colors(patch, t.palette[tint] ?? Object.values(t.palette)[0]);
      this.cache.set(key, s);
    }
    return s;
  }
}
