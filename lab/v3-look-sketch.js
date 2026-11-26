// 风格试样：手绘涂鸦（&look=sketch）。只在 body 有 look-sketch 时动。
// 这里只管"画"：给白板上的卡、区域、连线、假照片补一层手画的墨线和马克笔色块。哪种元素用什么颜色、多粗，都在 v3-look-sketch.css。
// 画法（全部按元素自己的序号播种，重画不会跳）：
//   - 方框 = 一笔画完的圆角方，四条边各带一点弧，起笔和收笔在左上角互相越过一小段；
//   - 马克笔色块 = 同一个方，往右下错开几像素、边更歪，用 multiply 叠在墨线上，所以"涂出了线"；
//   - 连线末端补一个两笔的箭头；假照片改成白底墨线，挑一两块上色、一两块排线。
(() => {
  if (!document.body.classList.contains('look-sketch')) return;
  const NS = 'http://www.w3.org/2000/svg';
  const rng = (seed) => () => { seed = (seed + 0x6D2B79F5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  const f1 = (n) => n.toFixed(1);

  // 滤镜和排线：整页一份
  document.body.insertAdjacentHTML('beforeend', `<svg id="sk-defs" width="0" height="0" style="position:absolute"><defs>
    <filter id="sk-wob" x="-5%" y="-5%" width="110%" height="110%"><feTurbulence type="fractalNoise" baseFrequency=".022" numOctaves="2" seed="7"/><feDisplacementMap in="SourceGraphic" scale="5" xChannelSelector="R" yChannelSelector="G"/></filter>
    <filter id="sk-wob-s" x="-5%" y="-5%" width="110%" height="110%"><feTurbulence type="fractalNoise" baseFrequency=".05" numOctaves="2" seed="3"/><feDisplacementMap in="SourceGraphic" scale="2.2" xChannelSelector="R" yChannelSelector="G"/></filter>
    <pattern id="sk-hatch" width="7" height="7" patternUnits="userSpaceOnUse" patternTransform="rotate(-38)"><path d="M0 2 H7" stroke="#1B1A18" stroke-width=".9"/></pattern>
    <pattern id="sk-hatch2" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(52)"><path d="M0 2 H5" stroke="#1B1A18" stroke-width=".8"/></pattern>
  </defs></svg>`);

  // 一笔画的方：r 圆角，j 抖动幅度，over 起收笔越过的长度；dx/dy 整体错开
  function rect(w, h, r, R, { j = 1.6, over = 6, dx = 0, dy = 0, close = false } = {}) {
    r = Math.min(r, w / 3, h / 3);
    const J = (k = 1) => (R() - .5) * 2 * j * k;
    const P = (x, y) => `${f1(x + dx)} ${f1(y + dy)}`;
    // 一条边：三次曲线，两个控制点各往法线方向偏一点
    const edge = (x0, y0, x1, y1) => {
      const nx = -(y1 - y0), ny = x1 - x0, l = Math.hypot(nx, ny) || 1, b = Math.min(2.6, l / 90) * j / 1.6;
      const a = (R() - .5) * 2 * b, c = (R() - .5) * 2 * b;
      return `C${P(x0 + (x1 - x0) * .33 + nx / l * a, y0 + (y1 - y0) * .33 + ny / l * a)} ${P(x0 + (x1 - x0) * .67 + nx / l * c, y0 + (y1 - y0) * .67 + ny / l * c)} ${P(x1, y1)}`;
    };
    const tl = [J(), J()], tr = [w + J(), J()], br = [w + J(), h + J()], bl = [J(), h + J()];
    const o1 = close ? 0 : over * (.6 + R() * .8), o2 = close ? 0 : over * (.6 + R() * .8);
    let d = close ? `M${P(tl[0] + r, tl[1])}` : `M${P(tl[0] - o1, tl[1] + J(.6))} L${P(tl[0] + r, tl[1])}`;
    d += edge(tl[0] + r, tl[1], tr[0] - r, tr[1]) + `Q${P(tr[0], tr[1])} ${P(tr[0], tr[1] + r)}`;
    d += edge(tr[0], tr[1] + r, br[0], br[1] - r) + `Q${P(br[0], br[1])} ${P(br[0] - r, br[1])}`;
    d += edge(br[0] - r, br[1], bl[0] + r, bl[1]) + `Q${P(bl[0], bl[1])} ${P(bl[0], bl[1] - r)}`;
    if (close) return d + edge(bl[0], bl[1] - r, tl[0], tl[1] + r) + `Q${P(tl[0], tl[1])} ${P(tl[0] + r, tl[1])}Z`;
    const ex = tl[0] + J(.8) + 1;
    return d + edge(bl[0], bl[1] - r, ex, tl[1] + r * .4) + `L${P(ex + J(.5), tl[1] - o2)}`;
  }
  // 马克笔来回涂的一块：几道斜着的粗笔画，盖住 w×h，两头不齐
  function scribble(w, h, R, { step = 13, slant = .22, pad = 4 } = {}) {
    const n = Math.max(2, Math.round(h / step));
    let d = '';
    for (let i = 0; i < n; i++) {
      const y = pad + (h - pad * 2) * (i + .5) / n, k = (R() - .5) * 6;
      const x0 = pad + R() * 16 - 5, x1 = w - pad - R() * 16 + 7, s = (x1 - x0) * slant * .12;
      d += `${i ? 'L' : 'M'}${f1(i % 2 ? x1 : x0)} ${f1(y + (i % 2 ? -s : s) + k * .3)} L${f1(i % 2 ? x0 : x1)} ${f1(y + (i % 2 ? s : -s) + k * .3)}`;
    }
    return d;
  }
  const star = (x, y, s) => `M${f1(x)} ${f1(y - s)} Q${f1(x + s * .12)} ${f1(y - s * .15)} ${f1(x + s)} ${f1(y)} Q${f1(x + s * .12)} ${f1(y + s * .15)} ${f1(x)} ${f1(y + s)} Q${f1(x - s * .12)} ${f1(y + s * .15)} ${f1(x - s)} ${f1(y)} Q${f1(x - s * .12)} ${f1(y - s * .15)} ${f1(x)} ${f1(y - s)}Z`;

  const seedOf = (el, salt) => { let s = salt; for (const c of (el.style.left + el.style.top + el.dataset.i)) s = (s * 31 + c.charCodeAt(0)) | 0; return s; };
  const layer = (el) => {
    let s = el.querySelector(':scope > svg.sk-o');
    if (!s) { s = document.createElementNS(NS, 'svg'); s.setAttribute('class', 'sk-o'); el.prepend(s); }
    return s;
  };

  function drawCard(el) {
    const w = el.offsetWidth, h = el.offsetHeight;
    if (!w || el.dataset.sk === w + 'x' + h + el.className) return;
    el.dataset.sk = w + 'x' + h + el.className;
    const R = rng(seedOf(el, 11)), folder = el.classList.contains('folder'), sticky = el.classList.contains('sticky');
    let g = '';
    if (folder) {   // 后面露出两张纸的边 + 一枚涂了色的页签
      g += `<path class="sk-paper sk-ink sk-thin" d="${rect(w, h, 9, R, { dx: 9, dy: 8, close: true })}"/><path class="sk-paper sk-ink sk-thin" d="${rect(w, h, 9, R, { dx: 4.5, dy: 4, close: true })}"/>`;
      g += `<path class="sk-mk" d="M20 2 L24 -11 L84 -12 L90 3Z" transform="translate(3 2)"/><path class="sk-ink" d="M17 3 Q19 -12 26 -12.5 L80 -13.5 Q87 -13 90 4"/>`;
    }
    g += `<path class="sk-paper" d="${rect(w, h, 9, rng(seedOf(el, 5)), { close: true, j: 1.2 })}"/>`;
    if (sticky) g += `<path class="sk-mk sk-wash" d="${scribble(w, h, R, { step: 15.5 })}" transform="translate(2 2)" style="stroke-width:17px"/>`;
    g += `<path class="sk-ink" d="${rect(w, h, 9, R)}"${R() < .5 ? ` transform="translate(${w} 0) scale(-1 1)"` : ''}/>`;
    if (sticky) g += `<path class="sk-ink sk-thin sk-acc" d="${star(w - 20, 22, 8)}"/><path class="sk-ink sk-thin" d="${star(w - 7, 9, 4)}"/>`;
    layer(el).innerHTML = g;
  }
  function drawFrame(el) {
    const w = el.offsetWidth, h = el.offsetHeight;
    if (!w || el.dataset.sk === w + 'x' + h) return;
    el.dataset.sk = w + 'x' + h;
    const R = rng(seedOf(el, 23));
    // 平时：一圈铅笔线。最远一档（lod3）区域缩成一张卡：一块错开的马克笔色垫在白纸后面 + 墨线（CSS 按档位显隐）
    layer(el).innerHTML = `<path class="sk-mk" d="${rect(w, h, 16, R, { close: true, j: 4, dx: w * .04, dy: w * .035 })}"/>
      <path class="sk-paper" d="${rect(w, h, 16, rng(seedOf(el, 3)), { close: true })}"/>
      <path class="sk-ink sk-pencil" d="${rect(w, h, 16, R, { j: 2.4, over: 12 })}"/>`;
  }
  // 连线：末端的圆点换成两笔画的箭头
  function drawLines(svg) {
    if (svg.dataset.sk) return;
    svg.dataset.sk = 1;
    const R = rng(77);
    let add = '';
    svg.querySelectorAll('path.ln').forEach((p) => {
      const L = p.getTotalLength();
      if (L < 30) return;
      const a = p.getPointAtLength(L), b = p.getPointAtLength(L - 6), t = Math.atan2(a.y - b.y, a.x - b.x);
      const wing = (s) => { const k = t + Math.PI + s * (.48 + R() * .16), l = 12 + R() * 4; return `${f1(a.x + Math.cos(k) * l)} ${f1(a.y + Math.sin(k) * l)}`; };
      add += `<path class="ln sk-arr" d="M${wing(1)} L${f1(a.x)} ${f1(a.y)} L${wing(-1)}"/>`;
      const e = p.nextElementSibling?.nextElementSibling;
      if (e?.classList.contains('dt')) e.classList.add('sk-end');
    });
    svg.insertAdjacentHTML('beforeend', add);
  }
  // 假照片：白底墨线；按原图的颜色认出几样东西，上色或排线
  const MARK = { '#FFF0C8': 'sun', '#2F7440': 'leaf', '#337A35': 'leaf', '#C2462A': 'red', '#22524A': 'blue' };
  const HATCH = { '#244536': 'sk-hatch', '#4E2F1C': 'sk-hatch', '#45474B': 'sk-hatch', '#6C6258': 'sk-hatch2', '#1F1B18': 'sk-hatch2' };
  function drawPhoto(svg) {
    if (svg.dataset.sk) return;
    svg.dataset.sk = 1;
    svg.classList.add('sk-ph');
    let mk = '';
    svg.querySelectorAll('[fill]').forEach((n) => {
      const c = n.getAttribute('fill');
      if (HATCH[c]) n.style.fill = `url(#${HATCH[c]})`;
      if (!MARK[c]) return;
      const shapes = n.tagName === 'g' ? [...n.children] : [n];
      mk += `<g class="sk-mk sk-${MARK[c]}" transform="translate(5 4)">${shapes.map((s) => s.outerHTML.replace(/ (fill|opacity|style)="[^"]*"/g, '')).join('')}</g>`;
    });
    svg.insertAdjacentHTML('beforeend', mk);
  }

  const ro = new ResizeObserver((es) => es.forEach((e) => (e.target.classList.contains('fr') ? drawFrame : drawCard)(e.target)));
  function scan() {
    const world = document.getElementById('world');
    if (!world) return;
    world.querySelectorAll(':scope > .dk').forEach((el) => { if (!el.dataset.sk) ro.observe(el); drawCard(el); });
    world.querySelectorAll(':scope > .fr').forEach((el) => { if (!el.dataset.sk) ro.observe(el); drawFrame(el); });
    world.querySelectorAll(':scope > #lines').forEach(drawLines);
    world.querySelectorAll('.ph2 > svg, .cov > svg').forEach(drawPhoto);
    world.querySelectorAll('.dk svg.keep').forEach((s) => s.classList.add('sk-mini'));
  }
  let queued = false;
  new MutationObserver(() => { if (!queued) { queued = true; requestAnimationFrame(() => { queued = false; scan(); }); } })
    .observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['class'] });
  scan();
})();
