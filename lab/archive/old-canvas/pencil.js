// 铅笔笔触，和 kb-scene/src/pencil.rs 同一个算法，只是写成 JS：
// 把一条取好样的标准轮廓画成 1–3 遍细线。每遍有固定的小错位、更淡的颜色；
// 沿法线有细小抖动；线宽沿线平滑变化；尖角处出头（在 geom.sample 里做）；
// 颗粒是一张平铺的噪声纹理，乘在线条的透明度上。
// 偏移、抖动、出头、颗粒都按屏幕像素；种子取元素 id，所以缩放、拖动时不闪。
// 全部为 0（passes ≤ 1）时调用方直接画干净的标准线。
//
// 移植注意：这里的整数哈希是 32 位的（JS 没有快速的 64 位整数）。Rust 版用 splitmix64，
// 结果的观感一样，数值不逐位相同；要像素级一致，Rust 换成下面这个 hash32 即可。

export function hash(x) {
  x = (x ^ (x >>> 16)) >>> 0;
  x = Math.imul(x, 0x7feb352d);
  x = (x ^ (x >>> 15)) >>> 0;
  x = Math.imul(x, 0x846ca68b);
  return (x ^ (x >>> 16)) >>> 0;
}

// -1..1 的随机数。
export const signed = (seed) => hash(seed) / 2147483648 - 1;

// x 处的一维平滑噪声，-1..1：整数格点上取随机值，中间用 smoothstep 连接。
export function smooth(seed, x) {
  const i = Math.floor(x);
  const f = x - i;
  const a = signed(seed ^ hash(i | 0));
  const b = signed(seed ^ hash((i + 1) | 0));
  return a + (b - a) * f * f * (3 - 2 * f);
}

// 首尾相接的噪声：闭合轮廓绕一圈回到起点时值接得上。把 [0, len) 和 [-len, 0) 两段交叉淡化。
export function looped(seed, x, len) {
  const t = len > 0 ? x / len : 0;
  return smooth(seed, x) * (1 - t) + smooth(seed, x - len) * t;
}

export const isClean = (pc) => pc.passes <= 1 && pc.jitter === 0 && pc.width_var === 0 && pc.overshoot === 0;

// 一条取样线 → 每遍一个实心带状多边形 { path, alpha }。width 是屏幕像素。
export function strokeRun(run, pc, width, seed) {
  const out = [];
  const passes = Math.max(1, Math.round(pc.passes));
  for (let pass = 0; pass < passes; pass++) {
    const ps = hash((seed ^ hash(pass)) >>> 0);
    // 第一遍在原位，后面几遍各自错开一点。
    const sx = pass ? signed(ps) * pc.offset : 0;
    const sy = pass ? signed(ps + 1) * pc.offset : 0;
    const wave = (k, s, wl) => {
      const x = s / Math.max(wl, 1e-6);
      return run.closed ? looped(ps + k, x, run.len / Math.max(wl, 1e-6)) : smooth(ps + k, x);
    };
    const side = (sign) =>
      run.pts.map((q) => {
        const j = wave(2, q.s, pc.jitter_wavelength) * pc.jitter;
        const hw = (width / 2) * (1 + pc.width_var * wave(3, q.s, pc.width_wavelength));
        const d = j + sign * hw;
        return [q.x + sx + q.nx * d, q.y + sy + q.ny * d];
      });
    const outer = side(1);
    const inner = side(-1).reverse();
    const path = new Path2D();
    const ring = (pts) => {
      path.moveTo(...pts[0]);
      for (let i = 1; i < pts.length; i++) path.lineTo(...pts[i]);
      path.closePath();
    };
    if (run.closed) {
      ring(outer); // 内圈反向，非零规则下中间是空的
      ring(inner);
    } else ring(outer.concat(inner));
    out.push({ path, alpha: pc.fade ** pass });
  }
  return out;
}

// 颗粒纹理：每个像素一个透明度，细颗粒和 2 像素的小团块叠加，平铺无缝。
// grain = 0 没有颗粒，1 时最淡处透明。按颜色着色后作为描边的填充图案。
const SIZE = 128;
const grainCache = new Map();
const masks = new Map();

function grainMask(amount) {
  const key = amount.toFixed(2);
  if (!masks.has(key)) masks.set(key, makeMask(amount));
  return masks.get(key);
}

function makeMask(amount) {
  const c = new OffscreenCanvas(SIZE, SIZE);
  const g = c.getContext('2d');
  const img = g.createImageData(SIZE, SIZE);
  const cell = (x, y) => hash(((x & (SIZE - 1)) * 7919 + (y & (SIZE - 1)) * 104729) >>> 0) / 4294967296;
  for (let y = 0; y < SIZE; y++) {
    for (let x = 0; x < SIZE; x++) {
      const fine = cell(x, y);
      const blob = (cell(x >> 1, (y >> 1) + 999) + cell((x + 1) >> 1, ((y + 1) >> 1) + 999)) / 2;
      const v = 1 - amount * Math.min(1, (0.55 * fine + 0.45 * blob) * 1.35);
      img.data.set([255, 255, 255, Math.max(0, v) * 255], (y * SIZE + x) * 4);
    }
  }
  g.putImageData(img, 0, 0);
  return c;
}

export function grainPattern(ctx, rgba, amount) {
  const key = `${rgba.map((v) => Math.round(v * 100)).join(',')}|${amount.toFixed(2)}`;
  let p = grainCache.get(key);
  if (!p) {
    const c = new OffscreenCanvas(SIZE, SIZE);
    const g = c.getContext('2d');
    g.drawImage(grainMask(amount), 0, 0);
    g.globalCompositeOperation = 'source-in';
    g.fillStyle = `rgba(${rgba[0] | 0},${rgba[1] | 0},${rgba[2] | 0},${rgba[3]})`;
    g.fillRect(0, 0, SIZE, SIZE);
    p = ctx.createPattern(c, 'repeat');
    if (grainCache.size > 300) grainCache.clear();
    grainCache.set(key, p);
  }
  return p;
}
