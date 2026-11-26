// 卡片实验台（?s=board&v=j&lab=1）：主人自己在浏览器里调卡的样子。样式在 v3-bench.css。
// 只写 body 上的 CSS 变量，白板上每张卡都跟着变；不另写一份卡的 CSS。变量的用处在 material.css（--sh-k / --sp-k / --edge-k / --chroma）
// 和 v3-edit.css（--corner-k）；圆角直接写 --r-card，纸温写 --face。值等于默认时把变量删掉，好让风格试样（look-*）用它自己的值。
// 值存在本机浏览器（localStorage），"记下"把当前值抄成一小段字并复制，"复原"回默认。
(() => {
  if (Q.get('lab') !== '1' || !PJ) return;

  // 每个滑杆：名字、范围、默认、怎么写进 CSS（返回 [变量, 值]）
  const BENCH = {
    KEY: 'pb-bench',
    WARM: ['#E9F0FF', '#FFEBD0'],   // 纸温往冷 / 往暖混的目标色
    WARM_MAX: 45,                   // 拉到头时混进去多少（%）
    LOOKS: { '': '无', paper: '纸', dark: '深', desk: '桌', soft: '柔' },
    SLIDERS: [
      { k: 'r', name: '圆角', min: 0, max: 32, step: 1, def: 16, unit: 'px', css: (v) => ['--r-card', `${v}px`] },
      { k: 'corner', name: '角形', min: 1, max: 3, step: 0.1, def: 1, css: (v) => ['--corner-k', v] },   // 1 = 圆弧，2 ≈ 苹果的连续曲率角
      { k: 'sh', name: '影深', min: 0, max: 2, step: 0.05, def: 1, css: (v) => ['--sh-k', v] },
      { k: 'sp', name: '影散', min: 0.3, max: 2, step: 0.05, def: 1, css: (v) => ['--sp-k', v] },
      { k: 'edge', name: '棱', min: 0, max: 3, step: 0.1, def: 1, css: (v) => ['--edge-k', v] },
      { k: 'warm', name: '纸温', min: -1, max: 1, step: 0.05, def: 0, css: (v, base) => ['--face', `color-mix(in oklab, ${base}, ${BENCH.WARM[v > 0 ? 1 : 0]} ${Math.abs(v) * BENCH.WARM_MAX}%)`] },
      { k: 'chroma', name: '色浓', min: 0, max: 1.6, step: 0.05, def: 1, css: (v) => ['--chroma', v] },
    ],
  };
  const body = document.body, bs = body.style;
  const load = () => { try { return JSON.parse(localStorage.getItem(BENCH.KEY)) || {}; } catch { return {}; } };
  const save = () => { try { localStorage.setItem(BENCH.KEY, JSON.stringify(val)); } catch {} };
  const val = Object.assign(Object.fromEntries(BENCH.SLIDERS.map((s) => [s.k, s.def])), { look: Q.get('look') || '' }, load());
  if (Q.get('look')) val.look = Q.get('look');   // 网址里写了风格就听网址的
  const shapeOk = CSS.supports('corner-shape', 'superellipse(2)');

  // 纸温要在"当前风格的纸色"上混，所以先删掉自己写的 --face 再读一次
  const baseFace = () => { bs.removeProperty('--face'); return getComputedStyle(body).getPropertyValue('--face').trim() || '#FBFCFD'; };
  function apply() {
    for (const k of Object.keys(BENCH.LOOKS)) if (k) body.classList.toggle('look-' + k, val.look === k);
    const base = baseFace();
    for (const s of BENCH.SLIDERS) {
      const [name, v] = s.css(val[s.k], base);
      if (val[s.k] === s.def) bs.removeProperty(name); else bs.setProperty(name, v);
    }
    dispatchEvent(new Event('pb-cam'));   // 选中框的圆角跟着重画
  }
  const fmt = (s) => `${+(+val[s.k]).toFixed(2)}${s.unit || ''}`;
  const note = () => [...BENCH.SLIDERS.map((s) => `${s.name} ${fmt(s)}`), `风格 ${BENCH.LOOKS[val.look]}`].join(' · ');

  const el = Object.assign(document.createElement('div'), { className: 'bench' });
  el.innerHTML = `<div class="bn-hd"><b>实验台</b><button class="bn-fold" aria-label="收起"><svg viewBox="0 0 24 24"><path d="M6 9l6 6 6-6"/></svg></button></div>
    <div class="bn-body">
      ${BENCH.SLIDERS.map((s) => `<label class="bn-row"><span>${s.name}</span><input type="range" data-k="${s.k}" min="${s.min}" max="${s.max}" step="${s.step}"><em data-v="${s.k}"></em></label>${s.k === 'corner' && !shapeOk ? '<div class="bn-warn">这个浏览器画不出连续曲率角</div>' : ''}`).join('')}
      <div class="bn-row"><span>风格</span><div class="bn-seg">${Object.entries(BENCH.LOOKS).map(([k, n]) => `<button data-look="${k}">${n}</button>`).join('')}</div></div>
      <div class="bn-btns"><button data-a="note">记下</button><button data-a="reset">复原</button></div>
      <pre class="bn-note" hidden></pre>
    </div>`;
  const sync = () => {
    el.querySelectorAll('input[data-k]').forEach((i) => (i.value = val[i.dataset.k]));
    BENCH.SLIDERS.forEach((s) => (el.querySelector(`[data-v="${s.k}"]`).textContent = fmt(s)));
    el.querySelectorAll('[data-look]').forEach((b) => b.classList.toggle('on', b.dataset.look === val.look));
  };
  el.addEventListener('input', (e) => {
    const k = e.target.dataset.k;
    if (!k) return;
    val[k] = +e.target.value;
    apply(); sync(); save();
  });
  el.addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (!b) return;
    if (b.classList.contains('bn-fold')) { el.classList.toggle('folded'); val.folded = el.classList.contains('folded'); return save(); }
    if ('look' in b.dataset) val.look = b.dataset.look;
    if (b.dataset.a === 'reset') { BENCH.SLIDERS.forEach((s) => (val[s.k] = s.def)); val.look = ''; }
    if (b.dataset.a === 'note') {
      const pre = el.querySelector('.bn-note');
      pre.textContent = note(); pre.hidden = false;
      navigator.clipboard?.writeText(pre.textContent).catch(() => {});
      return;
    }
    apply(); sync(); save();
  });
  // 白板的平移、缩放、点空白清选中都不该从面板上开始
  for (const t of ['pointerdown', 'wheel', 'dblclick', 'keydown']) el.addEventListener(t, (e) => e.stopPropagation());
  el.classList.toggle('folded', !!val.folded);
  body.append(el);
  apply(); sync();
})();
