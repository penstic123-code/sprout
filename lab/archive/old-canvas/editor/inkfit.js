// 笔迹的几何（规则，不画），照搬 kb-scene/src/ink/fit.rs 和 follow.rs 的算法：
// 拖动时按间距取点，抬笔时平滑 + 简化，画的时候 Catmull-Rom 连成曲线。点是 [x, y, 压力]。

export function push(points, p, gap) {
  const q = points.at(-1);
  if (!q || Math.hypot(p[0] - q[0], p[1] - q[1]) >= gap) points.push(p);
}

export function finish(points, smooth, tolerance) {
  const n = points.length;
  const avg = points.map((p, i) => {
    if (i === 0 || i === n - 1) return p;
    const w = Math.min(smooth, i, n - 1 - i);
    const win = points.slice(i - w, i + w + 1);
    return [0, 1, 2].map((j) => win.reduce((s, q) => s + q[j], 0) / win.length);
  });
  const keep = new Array(n).fill(false);
  if (n) keep[0] = keep[n - 1] = true;
  rdp(avg, 0, n - 1, tolerance, keep);
  return avg.filter((_, i) => keep[i]);
}

function rdp(p, a, b, tol, keep) {
  if (b <= a + 1) return;
  let [far, d] = [a, -1];
  for (let i = a + 1; i < b; i++) {
    const di = segDist(p[i], p[a], p[b]);
    if (di > d) [far, d] = [i, di];
  }
  if (d > tol) {
    keep[far] = true;
    rdp(p, a, far, tol, keep);
    rdp(p, far, b, tol, keep);
  }
}

export function segDist(p, a, b) {
  const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
  const len2 = dx * dx + dy * dy;
  const t = len2 > 0 ? Math.max(0, Math.min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2)) : 0;
  return Math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy);
}

export function curve(points, step) {
  const n = points.length;
  if (n < 3 || step <= 0) return points.slice();
  const at = (i) => points[Math.max(0, Math.min(n - 1, i))];
  const out = [];
  for (let i = 0; i < n - 1; i++) {
    const [p0, p1, p2, p3] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
    const steps = Math.max(1, Math.ceil(Math.hypot(p2[0] - p1[0], p2[1] - p1[1]) / step));
    for (let s = 0; s < steps; s++) {
      const t = s / steps;
      const c = (j) => 0.5 * (2 * p1[j] + (p2[j] - p0[j]) * t + (2 * p0[j] - 5 * p1[j] + 4 * p2[j] - p3[j]) * t * t + (3 * p1[j] - p0[j] - 3 * p2[j] + p3[j]) * t * t * t);
      out.push([c(0), c(1), p1[2] + (p2[2] - p1[2]) * t]);
    }
  }
  out.push(points[n - 1]);
  return out;
}

// 点在多边形里（奇偶规则），套索用。
export function inside(poly, [x, y]) {
  let odd = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [a, b] = [poly[i], poly[j]];
    if (a[1] > y !== b[1] > y && x < ((b[0] - a[0]) * (y - a[1])) / (b[1] - a[1]) + a[0]) odd = !odd;
  }
  return odd;
}

export function bounds(points) {
  return points.reduce((b, p) => [Math.min(b[0], p[0]), Math.min(b[1], p[1]), Math.max(b[2], p[0]), Math.max(b[3], p[1])], [Infinity, Infinity, -Infinity, -Infinity]);
}
