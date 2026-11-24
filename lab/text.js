// 文字排版：按尺寸单位量宽度、折行、超出最大行数时末尾加省略号。
// 结果只和（文字、字体、宽度、行数）有关，和缩放无关，所以缓存后缩放时不用重排。

const cache = new Map();
let measure;

export const fontOf = (ts, px) => `${Math.round(ts.weight)} ${px}px ${ts.font}`;

// 中文逐字可断，西文按词断。
const CLOSING = /^[，。、；：！？）》」』”’,.;:!?)]/;
const tokens = (s) => s.match(/[⺀-鿿＀-￯]|[^\s⺀-鿿＀-￯]+\s*|\s+/g) ?? [];

export function wrap(str, ts, maxW, maxLines) {
  const key = `${str}|${ts.font}|${ts.weight}|${ts.size}|${maxW | 0}|${maxLines}`;
  let lines = cache.get(key);
  if (lines) return lines;
  measure ??= new OffscreenCanvas(1, 1).getContext('2d');
  measure.font = fontOf(ts, ts.size);
  const w = (s) => measure.measureText(s).width;
  lines = [];
  for (const para of String(str).split('\n')) {
    let line = '';
    for (const t of tokens(para)) {
      // 句号逗号这类标点不放到行首，挤在上一行末尾（中文排版的避头规则）。
      if (line && w(line + t) > maxW && !CLOSING.test(t)) {
        lines.push(line.trimEnd());
        line = t.trimStart();
      } else line += t;
    }
    lines.push(line);
  }
  if (lines.length > maxLines) {
    lines = lines.slice(0, maxLines);
    let last = lines.at(-1);
    while (last && w(last + '…') > maxW) last = last.slice(0, -1);
    lines[lines.length - 1] = last + '…';
  }
  if (cache.size > 5000) cache.clear();
  cache.set(key, lines);
  return lines;
}

export function clearText() {
  cache.clear();
}
