// 统一过渡（plan.md 5.7）：每个元素一个稳定 key，每帧给出目标值，这里把当前值按主题里的过渡推向目标。
// 悬停、选中、换级别、换皮肤都只是"目标变了"，没有单独的动画代码。对应 kb-motion。

const EASE = {
  linear: (t) => t,
  out_quad: (t) => 1 - (1 - t) ** 2,
  out_cubic: (t) => 1 - (1 - t) ** 3,
  in_out_cubic: (t) => (t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2),
};

// 逐个数字插值；颜色是数组，一样处理。字符串、长度不同的数组不渐变，过半时直接换。
export function blend(a, b, k) {
  if (typeof a === 'number' && typeof b === 'number') return a + (b - a) * k;
  if (Array.isArray(a) && Array.isArray(b) && a.length === b.length) return a.map((x, i) => blend(x, b[i], k));
  if (a && b && typeof a === 'object' && typeof b === 'object' && !Array.isArray(a)) {
    const out = {};
    for (const key in b) out[key] = key in a ? blend(a[key], b[key], k) : b[key];
    return out;
  }
  return k < 0.5 ? a : b;
}

const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;

export class Motion {
  items = new Map();
  frame = 0;
  active = false; // 这一帧还有过渡在跑，需要再画一帧

  begin() {
    this.frame++;
    this.active = false;
  }

  // tr = { ms, ease }。上一帧没出现过的元素（刚进视口）直接到位，不从陈旧的值过渡。
  value(key, target, tr, now) {
    let it = this.items.get(key);
    if (!it || it.seen < this.frame - 1) {
      it = { from: target, to: target, cur: target, t0: now, ms: 0, ease: EASE.linear };
      this.items.set(key, it);
    }
    it.seen = this.frame;
    if (it.to !== target) Object.assign(it, { from: it.cur, to: target, t0: now, ms: reduced ? 0 : tr.ms, ease: EASE[tr.ease] ?? EASE.linear });
    if (it.cur === it.to) return it.cur;
    const t = it.ms > 0 ? (now - it.t0) / it.ms : 1;
    it.cur = t >= 1 ? it.to : blend(it.from, it.to, it.ease(t));
    if (t < 1) this.active = true;
    return it.cur;
  }
}
