// 够用的 TOML：表头 [a.b]、键值、点号键、字符串、数字、布尔、数组（可跨行）、内联表、注释。
// 不支持日期、多行字符串和 [[数组表]]——主题文件用不到。Rust 那边用正式的 toml crate，
// 这里只要求同一份文件两边读出来的结构一样。

export function parse(text) {
  const root = {};
  let cur = root;
  let i = 0;
  const n = text.length;

  const fail = (msg) => {
    throw new Error(`TOML 第 ${text.slice(0, i).split('\n').length} 行：${msg}`);
  };
  const ws = () => { while (text[i] === ' ' || text[i] === '\t') i++; };
  // 跳过空白、换行和注释（数组、内联表里可以跨行）。
  const blank = () => {
    for (;;) {
      ws();
      if (text[i] === '#') while (i < n && text[i] !== '\n') i++;
      if (text[i] === '\n' || text[i] === '\r') i++;
      else return;
    }
  };

  const str = () => {
    const q = text[i++];
    let out = '';
    while (i < n && text[i] !== q) {
      let c = text[i++];
      if (q === '"' && c === '\\') {
        c = text[i++];
        if (c === 'u') { out += String.fromCharCode(parseInt(text.slice(i, i + 4), 16)); i += 4; continue; }
        c = { n: '\n', t: '\t', r: '\r', '"': '"', '\\': '\\' }[c] ?? c;
      }
      out += c;
    }
    if (text[i++] !== q) fail('字符串没有结束');
    return out;
  };

  const key = () => {
    const parts = [];
    for (;;) {
      ws();
      if (text[i] === '"' || text[i] === "'") parts.push(str());
      else {
        const m = /^[A-Za-z0-9_-]+/.exec(text.slice(i, i + 80));
        if (!m) fail('缺键名');
        parts.push(m[0]);
        i += m[0].length;
      }
      ws();
      if (text[i] !== '.') return parts;
      i++;
    }
  };

  const value = () => {
    ws();
    const c = text[i];
    if (c === '"' || c === "'") return str();
    if (c === '[') {
      i++;
      const arr = [];
      for (;;) {
        blank();
        if (text[i] === ']') { i++; return arr; }
        arr.push(value());
        blank();
        if (text[i] === ',') i++;
      }
    }
    if (c === '{') {
      i++;
      const obj = {};
      for (;;) {
        blank();
        if (text[i] === '}') { i++; return obj; }
        const k = key();
        if (text[i++] !== '=') fail('缺等号');
        put(obj, k, value());
        blank();
        if (text[i] === ',') i++;
      }
    }
    const rest = text.slice(i, i + 40);
    const b = /^(true|false)\b/.exec(rest);
    if (b) { i += b[0].length; return b[0] === 'true'; }
    const m = /^[+-]?\d[\d_]*(\.\d+)?([eE][+-]?\d+)?/.exec(rest);
    if (!m) fail('看不懂的值');
    i += m[0].length;
    return Number(m[0].replaceAll('_', ''));
  };

  const table = (obj, parts) => {
    for (const p of parts) obj = obj[p] ??= {};
    return obj;
  };
  const put = (obj, parts, v) => { table(obj, parts.slice(0, -1))[parts.at(-1)] = v; };

  for (;;) {
    blank();
    if (i >= n) return root;
    if (text[i] === '[') {
      i++;
      cur = table(root, key());
      if (text[i++] !== ']') fail('表头没有结束');
    } else {
      const k = key();
      if (text[i++] !== '=') fail('缺等号');
      put(cur, k, value());
    }
  }
}

const isTable = (v) => v && typeof v === 'object' && !Array.isArray(v);
const bareKey = (k) => (/^[A-Za-z0-9_-]+$/.test(k) ? k : JSON.stringify(k));

function scalar(v) {
  if (typeof v === 'string') return JSON.stringify(v);
  if (typeof v === 'number') return String(Math.round(v * 10000) / 10000);
  if (typeof v === 'boolean') return String(v);
  if (Array.isArray(v)) return `[${v.map(scalar).join(', ')}]`;
  return `{ ${Object.entries(v).map(([k, x]) => `${bareKey(k)} = ${scalar(x)}`).join(', ')} }`;
}

// 写回 TOML，排法和手写的主题文件一样：顶层表一个表头；值全是表的顶层表（node、kind、skin……）
// 每个子表一个 [a.b] 表头；再往下一律写成内联表。
export function stringify(tree) {
  const out = [];
  const section = (name, obj) => {
    out.push(`\n[${name}]`);
    for (const [k, v] of Object.entries(obj)) out.push(`${bareKey(k)} = ${scalar(v)}`);
  };
  for (const [k, v] of Object.entries(tree)) {
    if (!isTable(v)) { out.unshift(`${bareKey(k)} = ${scalar(v)}`); continue; }
    const groups = Object.values(v).every(isTable) && !['motion'].includes(k);
    if (groups) for (const [k2, v2] of Object.entries(v)) section(`${bareKey(k)}.${bareKey(k2)}`, v2);
    else section(bareKey(k), v);
  }
  return out.join('\n').trim() + '\n';
}
