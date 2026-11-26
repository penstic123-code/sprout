// 线描手账的画笔：一组小图元（墨线框、胶囊、手画箭头、小图标、手写字、胶带、荧光笔、闪光……），
// 产出 SVG 片段字符串。每个图元只管"怎么画"，数值（墨色、线宽、圆角、字体、[pencil]、[doodle.*]）全从主题读。
// 场景文件（board / chat / editor / closeup）只摆位置，不碰颜色和笔触。

import { wrap } from '../text.js';
import { circleD, ink, rectD } from './ink.js';

export class Pen {
  constructor(t, tokens) {
    this.t = t;
    this.tk = tokens;
    this.pc = t.pencil;
    this.seed = 1;
    this.inkC = t.node.card.stroke.color;
  }

  // 每个图元一个新种子：同一页面每次画出来一样（截图可比），不同元素线条各不相同。
  next() {
    return (this.seed = (this.seed * 1103515245 + 12345) >>> 0);
  }

  pal(name) {
    return this.t.palette[name];
  }

  // ── 线 ──
  line(d, { w = this.t.node.card.stroke.width, color = this.inkC, dash = null, xf, pc = this.pc } = {}) {
    return `<path d="${ink(d, w, this.next(), pc, { dash, xf })}" fill="${color}"/>`;
  }

  // 墨线圆角框：先铺底色（标准几何，不抖），再一笔墨线。fill 为 null 时只画线。
  box(x, y, w, h, { r = this.t.node.card.radius, fill = this.tk.card, lw, dash, color } = {}) {
    const d = rectD(x, y, w, h, r);
    return `${fill ? `<path d="${d}" fill="${fill}"/>` : ''}${this.line(d, { w: lw, dash, color })}`;
  }

  // 彩色胶囊 + 墨线 + 手写字（分组名、标签、框名）。返回 [svg, 宽]。
  pill(x, y, text, { fill, size = 15, h = size * 1.9, font = this.hand, lw = 1.6, color } = {}) {
    const tw = this.measure(text, size, font) + size * 1.4;
    return [`${this.box(x, y, tw, h, { r: h / 2, fill, lw, color })}${this.text(x + tw / 2, y + h / 2 + size * 0.36, text, { size, font, anchor: 'middle' })}`, tw];
  }

  // 实心墨块（选中、主按钮、重要标签）：墨色底 + 白字，边缘也是手画的。
  solid(x, y, w, h, r, text = '', { size = 13, font = this.body } = {}) {
    const d = rectD(x, y, w, h, r);
    return `<path d="${d}" fill="${this.inkC}"/>${this.line(d, { w: 1.4 })}${text ? this.text(x + w / 2, y + h / 2 + size * 0.36, text, { size, font, anchor: 'middle', color: '#fff' }) : ''}`;
  }

  // 手画箭头：从 a 到 b 的一条弧（bend 是弯曲比例，正负决定往哪边弯），末端两笔张开的箭头。
  arrow(a, b, { bend = this.t.edge.curve ?? 0.2, w = 1.7, color = this.inkC, dash = null, head = 11, note = '', noteAt = 0.5, noteDy = -8, noteColor } = {}) {
    const mx = (a[0] + b[0]) / 2;
    const my = (a[1] + b[1]) / 2;
    const dx = b[0] - a[0];
    const dy = b[1] - a[1];
    const c = [mx - dy * bend, my + dx * bend];
    let s = this.line(`M${a[0]} ${a[1]}Q${c[0]} ${c[1]} ${b[0]} ${b[1]}`, { w, color, dash });
    // 箭头方向取曲线末端的切线；两笔各自一笔画，长短略不同，像手点上去的。
    const ang = Math.atan2(b[1] - c[1], b[0] - c[0]);
    for (const [sgn, k] of [[1, 1], [-1, 0.85]]) {
      const t = ang + Math.PI + sgn * 0.5;
      s += this.line(`M${b[0] + Math.cos(t) * head * k} ${b[1] + Math.sin(t) * head * k}L${b[0]} ${b[1]}`, { w, color });
    }
    if (note) {
      const u = noteAt;
      const px = (1 - u) ** 2 * a[0] + 2 * (1 - u) * u * c[0] + u * u * b[0];
      const py = (1 - u) ** 2 * a[1] + 2 * (1 - u) * u * c[1] + u * u * b[1];
      s += this.text(px, py + noteDy, note, { size: 15, font: this.hand, anchor: 'middle', color: noteColor ?? this.tk.ink2 });
    }
    return s;
  }

  // 一枚线描小图标（[doodle.<名>]），左上角 (x, y)，边长 size。tint 填所在卡片的 @mid。
  // 线宽随图大小变（参考图里大插画的线更粗）；抖动和收笔出头按比例缩小，小图标才不会糊。
  doodle(name, x, y, size, { tint = null, w = 1.2 + size * 0.015, color = this.inkC } = {}) {
    const dd = this.t.doodle[name];
    if (!dd) return '';
    const k = size / 24;
    const f = Math.min(1, size / 64);
    const pc = { ...this.pc, overshoot: this.pc.overshoot * f, jitter: this.pc.jitter * f };
    const xf = [k, x, y];
    const tr = `transform="translate(${x} ${y}) scale(${k})"`;
    let s = '';
    if (tint) for (const d of dd.tint ?? []) s += `<path ${tr} d="${d}" fill="${tint}"/>`;
    for (const d of dd.paper ?? []) s += `<path ${tr} d="${d}" fill="${this.tk.card}"/>`;
    for (const d of dd.solid ?? []) s += `<path ${tr} d="${d}" fill="${color}"/>`;
    for (const d of dd.knock ?? []) s += `<path ${tr} d="${d}" fill="${this.tk.card}"/>`;
    for (const d of dd.ink ?? []) s += this.line(d, { w, color, xf, pc });
    return s;
  }

  sparkles(x, y, size = 14) {
    return this.doodle('sparkle', x, y, size, { w: 1.4 }) + this.doodle('sparkle', x + size * 1.2, y + size * 0.95, Math.max(10, size * 0.62), { w: 1.2 });
  }

  // 荧光笔：压在字下面的一笔淡彩，略斜、两头不齐（手划过去的）。
  highlight(x, y, w, h, color) {
    const s = this.next() % 7;
    return `<path d="M${x - 3} ${y + 2 + s * 0.2}L${x + w + 4} ${y - 1}L${x + w + 2} ${y + h - 1}L${x - 2} ${y + h + 1}Z" fill="${color}"/>`;
  }

  // 胶带：半透明的一截，两端剪成锯齿；stripes 时加几道斜纹（和纸胶带）。
  tape(cx, cy, w, h, { color = '#FFFFFFC8', angle = -4, stripes = null } = {}) {
    const zig = (x0, dir) => Array.from({ length: 5 }, (_, i) => `${x0 + (i % 2 ? dir * 2.5 : 0)} ${-h / 2 + (i * h) / 4}`);
    const pts = [...zig(-w / 2, -1), ...zig(w / 2, 1).reverse()];
    let s = `<g transform="translate(${cx} ${cy}) rotate(${angle})"><path d="M${pts.join('L')}Z" fill="${color}" stroke="#0000000F" stroke-width="0.6"/>`;
    if (stripes) for (let i = -w / 2 + 6; i < w / 2 - 4; i += 9) s += `<path d="M${i} ${h / 2}L${i + 6} ${-h / 2}" stroke="${stripes}" stroke-width="2.4" opacity=".55"/>`;
    return `${s}</g>`;
  }

  // 印章：两圈墨线 + 中间一行字，淡一点、歪一点。
  stamp(cx, cy, r, text, color) {
    return `<g opacity=".75" transform="rotate(-12 ${cx} ${cy})">${this.doodle('stamp', cx - r, cy - r, r * 2, { w: 1.4, color })}${this.text(cx, cy + 5, text, { size: r * 0.34, font: this.hand, anchor: 'middle', color })}</g>`;
  }

  // ── 字 ──
  get hand() {
    return this.t.node.card.title.font;
  }
  get body() {
    return this.t.global.font;
  }
  measure(text, size, font) {
    this.m ??= new OffscreenCanvas(1, 1).getContext('2d');
    this.m.font = `400 ${size}px ${font}`;
    return this.m.measureText(text).width;
  }
  text(x, y, str, { size = 14, font = this.body, color = this.inkC, anchor = 'start', weight = 400 } = {}) {
    const esc = String(str).replace(/&/g, '&amp;').replace(/</g, '&lt;');
    return `<text x="${x}" y="${y}" font-family="${font.replace(/"/g, "'")}" font-size="${size}" font-weight="${weight}" fill="${color}" text-anchor="${anchor}">${esc}</text>`;
  }
  // 折行的一段字，返回 [svg, 用掉的高度]。
  para(x, y, str, w, { size = 13, font = this.body, color, lh = 1.6, lines = 6 } = {}) {
    const ls = wrap(str, { font, weight: 400, size }, w, lines);
    return [ls.map((l, i) => this.text(x, y + size + i * size * lh, l, { size, font, color })).join(''), ls.length * size * lh];
  }
}

export const svgDoc = (w, h, body, bg) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="100%"><rect width="${w}" height="${h}" fill="${bg}"/>${body}</svg>`;
export { circleD, rectD };
