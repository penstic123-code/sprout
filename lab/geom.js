// 标准几何：轮廓 = 一串首尾相接的直线段和圆弧。填充和铅笔描边都从同一份轮廓来，
// 所以底色和线条严丝合缝。取样规则和 kb-scene/src/outline.rs 一样：每个点带位置、
// 朝外的法线、沿线走过的长度 s（单位是形状自己的尺寸单位，缩放时纹路跟着形状走）。

const TAU = Math.PI * 2;

export class Contour {
  segs = [];
  closed = false;

  move(x, y) {
    this.start = this.at = [x, y];
    return this;
  }

  line(x, y) {
    if (Math.hypot(x - this.at[0], y - this.at[1]) > 1e-6) this.segs.push({ a: this.at, b: [x, y] });
    this.at = [x, y];
    return this;
  }

  // 角度按屏幕坐标（y 向下），a1 > a0 是顺时针。
  arc(cx, cy, r, a0, a1) {
    if (r <= 0) return this;
    this.line(cx + r * Math.cos(a0), cy + r * Math.sin(a0));
    this.segs.push({ c: [cx, cy], r, a0, a1 });
    this.at = [cx + r * Math.cos(a1), cy + r * Math.sin(a1)];
    return this;
  }

  close() {
    this.line(...this.start);
    this.closed = true;
    return this;
  }

  toPath(p = new Path2D()) {
    p.moveTo(...this.start);
    for (const s of this.segs) {
      if (s.b) p.lineTo(...s.b);
      else p.arc(s.c[0], s.c[1], s.r, s.a0, s.a1, s.a1 < s.a0);
    }
    if (this.closed) p.closePath();
    return p;
  }
}

// 圆角矩形，顺时针，从上边左端开始。圆角超过短边一半时取一半——胶囊和圆都是它的特例。
// top / bottom 是装饰的钩子：走到上边（从左往右）、下边（从右往左）时插进自己的几何（标签页、缺口、尾巴）。
export function roundRect(x0, y0, x1, y1, r, hooks = {}) {
  r = Math.max(0, Math.min(r, (x1 - x0) / 2, (y1 - y0) / 2));
  const c = new Contour().move(x0 + r, y0);
  hooks.top?.(c);
  c.line(x1 - r, y0).arc(x1 - r, y0 + r, r, -TAU / 4, 0);
  c.line(x1, y1 - r).arc(x1 - r, y1 - r, r, 0, TAU / 4);
  hooks.bottom?.(c);
  c.line(x0 + r, y1).arc(x0 + r, y1 - r, r, TAU / 4, TAU / 2);
  c.line(x0, y0 + r).arc(x0 + r, y0 + r, r, TAU / 2, (TAU * 3) / 4);
  return c.close();
}

export const polyline = (pts, closed = false) => {
  const c = new Contour().move(...pts[0]);
  for (const p of pts.slice(1)) c.line(...p);
  if (closed) c.close();
  return c;
};

// 一段的取样点（含两端）和两端的切线。
function segSamples(seg, step) {
  if (seg.b) {
    const [dx, dy] = [seg.b[0] - seg.a[0], seg.b[1] - seg.a[1]];
    const len = Math.hypot(dx, dy);
    const [tx, ty] = [dx / len, dy / len];
    const count = Math.max(1, Math.ceil(len / step));
    const pts = [];
    for (let i = 0; i <= count; i++) pts.push({ x: seg.a[0] + dx * (i / count), y: seg.a[1] + dy * (i / count), nx: ty, ny: -tx, d: (len * i) / count });
    return { pts, len, t0: [tx, ty], t1: [tx, ty] };
  }
  const dir = Math.sign(seg.a1 - seg.a0);
  const len = seg.r * Math.abs(seg.a1 - seg.a0);
  const count = Math.max(1, Math.ceil(len / step));
  const pts = [];
  for (let i = 0; i <= count; i++) {
    const a = seg.a0 + ((seg.a1 - seg.a0) * i) / count;
    const [cx, sy] = [Math.cos(a), Math.sin(a)];
    pts.push({ x: seg.c[0] + seg.r * cx, y: seg.c[1] + seg.r * sy, nx: cx * dir, ny: sy * dir, d: (len * i) / count });
  }
  const tan = (a) => [-Math.sin(a) * dir, Math.cos(a) * dir];
  return { pts, len, t0: tan(seg.a0), t1: tan(seg.a1) };
}

const sharp = (t1, t0) => t1[0] * t0[0] + t1[1] * t0[1] < 0.9;

// 轮廓 → 若干条取样线 { pts, closed, len }。step 是屏幕像素，unit 是一个尺寸单位的像素数。
// over > 0 时在尖角处断开，每条线两端各沿切线伸出 over 像素（铅笔的"出头"）。
export function sample(contour, step, unit, over = 0) {
  let segs = contour.segs.map((s) => segSamples(s, step));
  const n = segs.length;
  const cornerAt = (i) => sharp(segs[(i - 1 + n) % n].t1, segs[i].t0);
  const split = over > 0 && segs.some((_, i) => (i > 0 || contour.closed) && cornerAt(i));
  if (split && contour.closed) {
    const j = segs.findIndex((_, i) => cornerAt(i));
    segs = [...segs.slice(j), ...segs.slice(0, j)];
  }
  const runs = [];
  let run = null;
  segs.forEach((seg, i) => {
    if (!run || (split && sharp(segs[i - 1].t1, seg.t0))) {
      run = { pts: [], closed: false, len: 0, t0: seg.t0 };
      runs.push(run);
    }
    const base = run.len;
    for (const p of run.pts.length ? seg.pts.slice(1) : seg.pts) run.pts.push({ ...p, s: (base + p.d) / unit });
    run.len += seg.len;
    run.t1 = seg.t1;
  });
  for (const r of runs) {
    r.len /= unit;
    if (!split && contour.closed) {
      r.closed = true;
      r.pts.pop(); // 闭合线不重复首点
    } else if (over > 0) {
      const [a, b] = [r.pts[0], r.pts.at(-1)];
      r.pts.unshift({ ...a, x: a.x - r.t0[0] * over, y: a.y - r.t0[1] * over, s: a.s - over / unit });
      r.pts.push({ ...b, x: b.x + r.t1[0] * over, y: b.y + r.t1[1] * over, s: b.s + over / unit });
    }
  }
  return runs;
}

// 虚线：按沿线长度（尺寸单位）把取样线切成几段开放的线。
export function dash(runs, pattern) {
  const period = pattern.reduce((a, b) => a + b, 0);
  if (!pattern.length || period <= 0) return runs;
  const out = [];
  for (const r of runs) {
    let cur = null;
    for (const p of r.pts) {
      let m = ((p.s % period) + period) % period;
      let on = true;
      for (const seg of pattern) {
        if (m < seg) break;
        m -= seg;
        on = !on;
      }
      if (on) (cur ??= (out.push({ pts: [], closed: false }), out.at(-1))).pts.push(p);
      else cur = null;
    }
  }
  return out.filter((r) => r.pts.length > 1);
}
