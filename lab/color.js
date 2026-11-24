// 颜色：主题里写 "#rrggbb" 或 "#rrggbbaa"，算好后是 [r, g, b, a]（a 是 0–1），
// 这样过渡时和别的数字一样逐个插值。

export function parseColor(s) {
  const h = s.slice(1);
  const v = (j) => parseInt(h.slice(j, j + 2), 16);
  return [v(0), v(2), v(4), h.length >= 8 ? v(6) / 255 : 1];
}

export const css = (c, alpha = 1) =>
  `rgba(${c[0] | 0},${c[1] | 0},${c[2] | 0},${Math.max(0, Math.min(1, c[3] * alpha)).toFixed(3)})`;

export const hex = (c) => '#' + c.slice(0, 3).map((x) => Math.round(x).toString(16).padStart(2, '0')).join('');
