// 正文的所见即所得（design/editor.md「正文所见即所得」）：Markdown 是唯一来源。
// 打开时 Markdown → 排好的块（每块一个稳定 id，笔迹挂在 id 上）；每次改动从块读回 Markdown。
// 支持：二、三级标题，无序 / 有序列表，引用，段落；行内粗体、斜体、行内代码、[[双链]]。

let next = 1;
const newId = () => `b${next++}`;

const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
const inline = (s) =>
  esc(s)
    .replace(/\*\*(.+?)\*\*/g, '<b>$1</b>')
    .replace(/\*(.+?)\*/g, '<i>$1</i>')
    .replace(/`(.+?)`/g, '<code>$1</code>')
    .replace(/\[\[(.+?)\]\]/g, '<a>$1</a>');

const block = (tag, text) => `<${tag} data-id="${newId()}">${inline(text)}</${tag}>`;

// Markdown → { title, html }。第一行 "# " 是页标题，单独放。
export function toHtml(md) {
  const lines = md.split('\n');
  let title = '';
  const out = [];
  let para = [];
  let list = null; // { tag, items }
  const flush = () => {
    if (para.length) out.push(block('p', para.join(' ')));
    if (list) out.push(`<${list.tag}>${list.items.map((t) => block('li', t)).join('')}</${list.tag}>`);
    para = [];
    list = null;
  };
  for (const raw of lines) {
    const line = raw.trimEnd();
    let m;
    if (!title && (m = line.match(/^# (.*)/))) title = m[1];
    else if ((m = line.match(/^(#{2,3}) (.*)/))) flush(), out.push(block(m[1].length === 2 ? 'h2' : 'h3', m[2]));
    else if ((m = line.match(/^> ?(.*)/))) flush(), out.push(block('blockquote', m[1]));
    else if ((m = line.match(/^(?:([-*])|\d+\.) (.*)/))) {
      const tag = m[1] ? 'ul' : 'ol';
      if (para.length || list?.tag !== tag) flush();
      (list ??= { tag, items: [] }).items.push(m[2]);
    } else if (!line) flush();
    else {
      if (list) flush();
      para.push(line);
    }
  }
  flush();
  return { title, html: out.join('') };
}

// 排好的块 → Markdown。浏览器回车生成的 <div> 当段落。
export function toMarkdown(titleEl, bodyEl) {
  const parts = [`# ${text(titleEl)}`];
  for (const el of bodyEl.children) {
    const t = el.tagName;
    if (t === 'UL' || t === 'OL') parts.push([...el.children].map((li, i) => `${t === 'UL' ? '-' : `${i + 1}.`} ${text(li)}`).join('\n'));
    else if (t === 'H2') parts.push(`## ${text(el)}`);
    else if (t === 'H3') parts.push(`### ${text(el)}`);
    else if (t === 'BLOCKQUOTE') parts.push(`> ${text(el)}`);
    else if (text(el)) parts.push(text(el));
  }
  return parts.join('\n\n') + '\n';
}

function text(node) {
  let s = '';
  for (const c of node.childNodes) {
    if (c.nodeType === 3) s += c.textContent.replace(/ /g, ' ');
    else if (c.nodeType !== 1) continue;
    else if (c.tagName === 'B' || c.tagName === 'STRONG') s += `**${text(c)}**`;
    else if (c.tagName === 'I' || c.tagName === 'EM') s += `*${text(c)}*`;
    else if (c.tagName === 'CODE') s += `\`${text(c)}\``;
    else if (c.tagName === 'A') s += `[[${text(c)}]]`;
    else if (c.tagName !== 'BR') s += text(c);
  }
  return s;
}

// 块 = 正文的直接子元素（列表除外）和每个列表项。回车会把上一块连 id 一起复制，
// 所以重复的、缺的都补新 id；原来那块（先出现的）保住 id，挂在它上面的笔迹不动。
export function blocks(bodyEl) {
  const seen = new Set();
  const out = [];
  for (const el of bodyEl.children) {
    const items = el.tagName === 'UL' || el.tagName === 'OL' ? [...el.children] : [el];
    if (items[0] !== el) delete el.dataset.id;
    for (const b of items) {
      if (!b.dataset.id || seen.has(b.dataset.id)) b.dataset.id = newId();
      seen.add(b.dataset.id);
      out.push(b);
    }
  }
  return out;
}

// 打字时的 Markdown 快捷写法：段首打 "## " "- " "1. " "> " 就变成对应的块，符号随即消失。
const RULES = [[/^###\s/, 'h3'], [/^##\s/, 'h2'], [/^[-*]\s/, 'ul'], [/^1\.\s/, 'ol'], [/^>\s/, 'blockquote']];

export function shortcut(bodyEl) {
  const sel = getSelection();
  let el = sel.anchorNode;
  while (el && el.parentNode !== bodyEl) el = el.parentNode;
  if (!el || !['P', 'DIV'].includes(el.tagName)) return false;
  const t = el.textContent.replace(/ /g, ' ');
  const rule = RULES.find(([re]) => re.test(t));
  if (!rule) return false;
  const rest = t.replace(rule[0], '');
  const tag = rule[1];
  const inner = document.createElement(tag === 'ul' || tag === 'ol' ? 'li' : tag);
  inner.dataset.id = el.dataset.id || newId();
  inner.textContent = rest;
  if (!rest) inner.append(document.createElement('br'));
  let outer = inner;
  if (inner.tagName === 'LI') (outer = document.createElement(tag)).append(inner);
  el.replaceWith(outer);
  sel.collapse(inner, inner.childNodes.length && rest ? 1 : 0);
  return true;
}
