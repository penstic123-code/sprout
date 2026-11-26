// 一张卡（功能 → 皮肤 → 装饰），画成 SVG。皮肤、装饰、小图标、颜色全查主题：
// [kind.<功能>] skin / doodle，[skin.<皮肤>] decor / card 覆盖，[node.card] 默认值。
// 这里只管"按什么顺序摆"：底 → 色带 → 墨线框 → 字（荧光笔压在字下）→ 小图标 → 胶带 / 闪光。
// 为什么卡片是白的：负责人说纯色方块难看；参考图里颜色只是点缀，主体是白纸上的一圈墨线。

import { rectD } from './ink.js';

// c = { kind, tint, title, body, items, tag, code, count, important, selected, id }
export function card(pen, x, y, w, c) {
  const t = pen.t;
  const kind = t.kind[c.kind] ?? {};
  const skinName = kind.skin ?? 'card';
  const skin = t.skin[skinName] ?? t.skin.card;
  const st = { ...t.node.card, ...(skin.card ?? {}), ...(kind.card ?? {}) };
  const stroke = { ...t.node.card.stroke, ...(skin.card?.stroke ?? {}), ...(kind.card?.stroke ?? {}) };
  const decor = skin.decor ?? [];
  const pal = pen.pal(c.tint ?? 'fog');
  const col = (v) => (typeof v === 'string' && v[0] === '@' ? pal[v.slice(1)] : v);
  const pad = st.padding;
    // 字号随卡宽轻微变化，线宽不变（线宽是笔的事）；便签是一张固定大小的纸，字不缩。
  const k = skinName === 'sticky' ? 1 : w / 220;
  const titleSize = (skin.card?.title?.size ?? t.node.card.title.size) * k ** 0.35;
  const lw = c.selected ? pen.tk.w_bold : stroke.width;
  let inner = '';
  let cy = y + pad;
  const textW = w - pad * 2 - (kind.doodle && skinName !== 'cover' ? st.doodle_size * 0.9 : 0);

  if (skinName === 'pill') {
    const [s, pw] = pen.pill(x, y, c.title, { fill: col(st.fill), size: 16, lw: c.selected ? pen.tk.w_bold : 1.8 });
    return [s, 16 * 1.9, pw];
  }

  // 封面：上面一块线描插画（墨线 + 一小块 @mid + 实心墨），下面大标题。
  if (skinName === 'cover') {
    const ih = w * 0.62;
    const is = ih * 0.86;
    inner += pen.doodle('cup', x + w / 2 - is / 2, y + ih * 0.12, is, { tint: pal.mid });
    inner += pen.sparkles(x + w * 0.12, y + ih * 0.2, 14 * k) + pen.doodle('sparkle', x + w * 0.8, y + ih * 0.42, 12 * k, { w: 1.3 });
    cy = y + ih + 4;
  }
  // 引文：左上角两枚实心墨引号，正文用手写体。
  if (skinName === 'quote-frame') {
    inner += pen.doodle('quote', x + pad - 2, y + pad - 4, 30 * k);
    cy += 26 * k;
  }

  // 标题：手写；card 皮肤在字下压一笔荧光笔。
  const titleFont = st.title?.font ?? pen.hand;
  if (c.title && skinName !== 'quote-frame') {
    const [ts, th] = pen.para(x + pad, cy - 3, c.title, textW, { size: titleSize, font: titleFont, color: st.title?.color, lh: 1.3, lines: 2 });
    if (decor.includes('highlight')) {
      const lw2 = Math.min(textW, pen.measure(c.title, titleSize, titleFont));
      inner += pen.highlight(x + pad - 2, cy + titleSize * 0.62 + th - titleSize * 1.3, lw2 + 4, titleSize * 0.5, pal.mid);
    }
    if (skinName === 'header-band') cy = y + st.band + 8;
    inner += skinName === 'header-band' ? pen.para(x + pad, y + 5, c.title, textW, { size: titleSize, font: titleFont, lh: 1.3, lines: 1 })[0] : ts;
    if (skinName !== 'header-band') cy += th + 4;
  }
  if (skinName === 'quote-frame' && c.body) {
    const [bs, bh] = pen.para(x + pad, cy, c.body, w - pad * 2, { size: 16 * k, font: pen.hand, lh: 1.45, lines: 3 });
    inner += bs;
    cy += bh + 6;
    if (c.title) {
      inner += pen.text(x + w - pad, cy + 10, `—— ${c.title}`, { size: 12 * k, color: pen.tk.ink2, anchor: 'end' });
      cy += 18;
    }
  }
  // 清单：手画小方框，做完的打一个越出框的勾。
  for (const [i, it] of (c.items ?? []).entries()) {
    const bx = x + pad;
    const by = cy + 4;
    inner += pen.line(rectD(bx, by, 12, 12, 2), { w: 1.4 });
    if (it.done) inner += pen.line(`M${bx + 2} ${by + 6}L${bx + 5.5} ${by + 10}L${bx + 15} ${by - 3}`, { w: 1.7 });
    inner += pen.text(bx + 20, by + 11, it.text, { size: 13 * k, color: it.done ? pen.tk.ink3 : pen.tk.ink2 });
    cy += 22 * k;
    void i;
  }
  if (c.code) {
    for (const [i, l] of c.code.entries()) {
      inner += pen.text(x + pad, cy + 14 + i * 18, String(i + 1), { size: 11, color: pen.tk.ink3, font: t.global.font_mono });
      inner += pen.text(x + pad + 18, cy + 14 + i * 18, l, { size: 12.5, font: t.global.font_mono });
    }
    cy += c.code.length * 18 + 6;
  }
  if (c.body && skinName !== 'quote-frame') {
    const font = skinName === 'sticky' ? pen.hand : pen.body;
    const [bs, bh] = pen.para(x + pad, cy, c.body, skinName === 'sticky' ? w - pad * 2 : textW + (cy > y + 50 ? st.doodle_size * 0.9 : 0), { size: (skinName === 'sticky' ? 15 : 12.5) * k, font, color: skinName === 'sticky' ? pen.inkC : pen.tk.ink2, lines: 4 });
    inner += bs;
    cy += bh + 4;
  }
  if (c.tag) {
    const [ps, pw] = pen.pill(x + pad, cy + 4, c.tag, { fill: pal.bg, size: 11.5, lw: 1.2 });
    inner += ps;
    void pw;
    cy += 30;
  }
  const h = Math.max(cy - y + pad - 4, skinName === 'sticky' ? w * 0.78 : 64);

  // 底和框
  let s = '';
  const r = st.radius;
  if (decor.includes('backs')) {
    // 卡组：后面叠两张白纸，各歪一点，墨线细一档。
    s += `<g transform="rotate(4 ${x + w / 2} ${y + h / 2})">${pen.box(x + 6, y + 5, w, h, { r, lw: 1.4 })}</g>`;
    s += `<g transform="rotate(-2.5 ${x + w / 2} ${y + h / 2})">${pen.box(x + 3, y + 2, w, h, { r, lw: 1.4 })}</g>`;
  }
  const fill = col(st.fill);
  if (stroke.width > 0) s += pen.box(x, y, w, h, { r, fill, lw, dash: stroke.dash?.length ? stroke.dash.map((v) => v * 1.6) : null });
  else s += `<path d="${rectD(x, y, w, h, r)}" fill="${fill}"/>`;
  if (decor.includes('band')) {
    s += `<path d="M${x + 2} ${y + r}A${r - 2} ${r - 2} 0 0 1 ${x + r} ${y + 2}H${x + w - r}A${r - 2} ${r - 2} 0 0 1 ${x + w - 2} ${y + r}V${y + st.band}H${x + 2}Z" fill="${pal.mid}"/>`;
    s += pen.line(`M${x + 1} ${y + st.band}H${x + w - 1}`, { w: 1.5 });
  }
  s += inner;
  if (kind.doodle && decor.includes('doodle')) s += pen.doodle(kind.doodle, x + w - pad - st.doodle_size + 4, y + (skinName === 'header-band' ? st.band + 8 : pad - 2), st.doodle_size, { tint: pal.mid });
  if (c.count) {
    // 卡组的张数：右上角一颗实心墨圆点，白字。
    s += `<circle cx="${x + w - 4}" cy="${y + 4}" r="13" fill="${pen.inkC}"/>${pen.text(x + w - 4, y + 9, c.count, { size: 13, anchor: 'middle', color: '#fff', weight: 700 })}`;
  }
  if (st.tape?.color && skinName === 'sticky') s += pen.tape(x + w / 2, y + 2, st.tape.size[0], st.tape.size[1], { color: st.tape.color, angle: -5 + (c.id % 3) * 3, stripes: pal.line });
  if (c.important || decor.includes('sparkle')) s += c.important ? pen.sparkles(x + w - 10, y - 22, 15) : '';
  // 贴纸类微歪：正负按 id 定，缩放拖动时不变。
  const tilt = (st.tilt ?? 0) * (c.id % 2 ? 1 : -1);
  return [tilt ? `<g transform="rotate(${tilt} ${x + w / 2} ${y + h / 2})">${s}</g>` : s, h, w];
}
