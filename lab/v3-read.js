// j 的阅读屏（s=read&v=j）。样式在 v3-read.css，只用 material.css 的 body.vj 令牌；规矩见 docs/design/reading.md 第 2 节。
//   默认：书架，画进 #main。书脊立成一排（按最近读的排，最左是刚读的）；刚读的那本默认转过来露出封面、进度和"继续读"。
//         动效只动 transform / opacity：书脊各自 translateX 让位，转身是一个立方块绕书脊右棱 rotateY(-90°)。
//   &m=book：阅读页，沉浸（复用编辑页的 .zen / .zbar / .zb / .zpath）。左书右白板；切到铺满时白板滑出去。
//         在字上拖 = 原生选字；在空白处拖 = 框一块。松手后旁边出"摘"：点它 → 飞进收集盒；把选区拖到右边白板 = 在落点放一张摘录卡。
//         摘过的字下面一笔朱红细线（首尾收细），框过的四角是裁切线。卡底的出处点回去：书滚到那里，那一笔重新写一遍。
//   &m=excerpt：截图用 —— 阅读页上一段选好的字和它的"摘"。
(() => {
  // ── 数（搬进主题当设置）──
  const SH = {
    per100: 10,          // 书脊宽：每 100 页多少 px
    spineMin: 24, spineMax: 60,
    coverK: 0.68,        // 封面宽 = 书高 × 这个
    gap: 6,              // 书和书之间
    lift: 14,            // 悬停时书脊往上抽出
    ms: 420,             // 转身、让位
    perspective: 1800,
  };
  const RD = {
    mark: '#D4472A',     // 朱红：摘过的那一笔、框过的四角（[reader.mark]）
    split: 0.5,          // 一半：书占左边这么宽
    pageW: 580,          // 纸宽：一半时（窗口窄了再缩）
    fillW: 760,          // 纸宽：铺满时
    zoom: [1, 1.2, 1.4], // 缩放钮轮流切
    margin: 0.11,        // 纸的左右页边 = 纸宽 × 这个（css 里 11cqi）
    cardW: 240,          // 白板上摘录卡宽
    dragPx: 4,           // 拖过这么远才算框 / 拖
    flyMs: 520,          // 飞进收集盒
    writeMs: 650,        // 那一笔从头写到尾（[motion] excerpt_flash）
  };

  // ── 样例数据（按最近读的排）。tx = 封面纹理：marble 大理石纹、linen 布纹、photo 照片 ──
  const BOOKS = [
    { t: '置身事内', a: '兰小欢', n: 312, p: 37, at: '今天', h: 340, bg: '#9C3B2A', fg: '#F4ECE2' },
    { t: '设计心理学', a: '唐纳德·诺曼', n: 288, p: 142, at: '昨天', h: 318, bg: '#2F5D73', fg: '#EAF1F4' },
    { t: '城市的胜利', a: '爱德华·格莱泽', n: 356, p: 88, at: '11 月 21 日', h: 352, bg: '#3E4A3B', fg: '#EEF0E8', tx: 'photo' },
    { t: '原则', a: '瑞·达利欧', n: 576, p: 301, at: '11 月 20 日', h: 372, bg: '#E6E0D2', fg: '#2B2824', tx: 'linen' },
    { t: '长安的荔枝', a: '马伯庸', n: 212, p: 212, at: '11 月 12 日', h: 300, bg: '#C49A4E', fg: '#2B2824', tx: 'marble' },
    { t: '万历十五年', a: '黄仁宇', n: 300, p: 120, at: '10 月 30 日', h: 330, bg: '#2B2824', fg: '#D9C08A' },
    { t: '被讨厌的勇气', a: '岸见一郎', n: 240, p: 60, at: '10 月 18 日', h: 306, bg: '#B9AFC9', fg: '#2B2824' },
    { t: '乡土中国', a: '费孝通', n: 160, p: 0, at: '刚导入', h: 292, bg: '#7E98A6', fg: '#1F2A31', tx: 'marble' },
  ];
  const sw = (b) => Math.round(Math.min(SH.spineMax, Math.max(SH.spineMin, (b.n / 100) * SH.per100)));
  const cw = (b) => Math.round(b.h * SH.coverK);
  const MARBLE = `url('data:image/svg+xml,${encodeURIComponent("<svg xmlns='http://www.w3.org/2000/svg' width='240' height='360'><filter id='f'><feTurbulence type='fractalNoise' baseFrequency='.008 .035' numOctaves='4' seed='7'/><feColorMatrix values='0 0 0 0 1 0 0 0 0 1 0 0 0 0 1 0 0 0 -1.6 .8'/></filter><rect width='100%' height='100%' filter='url(#f)'/></svg>").replace(/'/g, '%27')}')`;   // 单引号：它要进 style 属性（双引号里）
  const tex = (b) => b.tx === 'marble' ? `${MARBLE} 0 0/240px 360px` : b.tx === 'linen' ? 'repeating-linear-gradient(0deg,rgba(43,40,36,.05) 0 1px,transparent 1px 3px),repeating-linear-gradient(90deg,rgba(43,40,36,.04) 0 1px,transparent 1px 3px)' : 'none';

  function icons() {
    Object.assign(I, {
      book: I.book || '<path d="M5 5.5c0-1.1.9-2 2-2h11v15H7c-1.1 0-2 .9-2 2z"/><path d="M5 20.5c0-1.1.9-2 2-2h11v2"/>',
      toc: '<path d="M9 7h10M9 12h10M9 17h10M5 7h.01M5 12h.01M5 17h.01"/>',
      zin: '<circle cx="11" cy="11" r="6"/><path d="M20 20l-4.6-4.6M8.5 11h5M11 8.5v5"/>',
      half: '<rect x="3.5" y="4.5" width="17" height="15" rx="3"/><path d="M12 4.5v15"/>',
    });
  }
  const el = (tag, cls, html = '') => Object.assign(document.createElement(tag), { className: cls, innerHTML: html });

  /* ───────── 书架 ───────── */
  function cover(b) {
    const img = b.tx === 'photo' ? `<div class="rd-ph">${photo('street')}</div>` : '';
    return `${img}<div class="rd-ct"><b>${b.t}</b><small>${b.a}</small></div>`;
  }
  const spine = (b, i) => `<div class="rd-sb" data-i="${i}" style="--s:${sw(b)}px;--c:${cw(b)}px;--h:${b.h}px;--bg:${b.bg};--fg:${b.fg};--tx:${tex(b)}">
    <div class="rd-bx"><div class="rd-sp${b.tx === 'photo' ? ' ph' : ''}">${b.tx === 'photo' ? `<div class="rd-ph">${photo('street')}</div>` : ''}<b>${b.t}</b><small>${b.a}</small></div><div class="rd-cv">${cover(b)}</div></div></div>`;

  function shelf() {
    const hmax = Math.max(...BOOKS.map((b) => b.h));
    $('main').innerHTML = `<div class="rd-shelf" style="--ms:${SH.ms}ms;--lift:${-SH.lift}px;--hmax:${hmax}px;--persp:${SH.perspective}px">
      <header class="rd-hd"><h2>阅读</h2><span>${BOOKS.length} 本</span></header>
      <div class="rd-stage"><div class="rd-row">${BOOKS.map(spine).join('')}</div><div class="rd-info"></div></div></div>`;
    const stage = $('main').querySelector('.rd-stage'), info = stage.querySelector('.rd-info');
    const els = [...stage.querySelectorAll('.rd-sb')];
    let open = 0;
    // 每本书一个 x（只用 translateX 摆），整排在台面上居中；打开的那本占封面宽，盒子左移一个书脊宽，封面正好落在空位上
    const lay = () => {
      const w = BOOKS.reduce((s, b, i) => s + (i === open ? cw(b) : sw(b)) + SH.gap, -SH.gap);
      let x = Math.round((stage.clientWidth - w) / 2);
      els.forEach((e, i) => {
        const b = BOOKS[i], on = i === open;
        e.style.setProperty('--x', `${on ? x - sw(b) : x}px`);
        e.classList.toggle('on', on);
        if (on) info.style.setProperty('--x', `${x}px`), info.style.width = `${cw(b)}px`;
        x += (on ? cw(b) : sw(b)) + SH.gap;
      });
    };
    const fill = () => {
      const b = BOOKS[open], done = b.p >= b.n, pct = Math.round((b.p / b.n) * 100);
      info.innerHTML = `<div class="rd-pr"><i><b style="width:${pct}%"></b></i><span>${done ? '读完' : b.p ? `${b.p} / ${b.n}` : '未读'}</span></div>
        <div class="rd-pm"><span>${b.at}</span><button class="rd-go">${ic('book')}<span>${done ? '重读' : b.p ? '继续读' : '开始读'}</span></button></div>`;
      info.classList.remove('show'); void info.offsetWidth; info.classList.add('show');
    };
    const read = () => (location.search = '?s=read&v=j&m=book');
    stage.addEventListener('click', (e) => {
      if (e.target.closest('.rd-go')) return read();
      const s = e.target.closest('.rd-sb');
      if (!s) return;
      if (+s.dataset.i === open) return read();
      open = +s.dataset.i; lay(); fill();
    });
    addEventListener('resize', lay);
    lay(); fill();
  }

  /* ───────── 阅读页 ───────── */
  // 假 PDF：几页中文（自己写的转述，不照抄原书）+ 一张图
  const BARS = [2.7, 3.15, 2.69, 4.13, 4.29, 3.25, 3.75, 5.2, 6.5, 7.26, 8.41];
  const chart = () => `<svg viewBox="0 0 440 190">${[0, 2, 4, 6, 8].map((v) => `<line x1="34" x2="436" y1="${166 - v * 18}" y2="${166 - v * 18}" stroke="currentColor" stroke-opacity="${v ? .12 : .5}"/><text x="26" y="${170 - v * 18}" text-anchor="end">${v}</text>`).join('')}
    ${BARS.map((v, i) => `<rect x="${44 + i * 36}" y="${166 - v * 18}" width="22" height="${v * 18}" fill="currentColor" fill-opacity="${i === 10 ? .78 : .42}"/>${i % 2 ? '' : `<text x="${55 + i * 36}" y="184" text-anchor="middle">${2010 + i}</text>`}`).join('')}</svg>`;
  const PAGES = [
    [36, `<p>分税制改革以后，中央拿走了税收的大头，地方的开支却一样没少：修路、办学、招商、养人，处处要钱。预算内的钱不够花，地方政府只能在预算外想办法。</p>
      <p>办法很多，最后撑起大局的只有一个——土地。</p>
      <h2>二、土地财政</h2>
      <p>城市的土地归国家所有，农村的土地归集体所有。农地要变成可以盖楼、建厂的建设用地，先要由政府征收，再由政府出让给开发商或企业。征收按农业用途补偿，出让按城市用途定价，一收一出之间，差出来的就是地方手里最大的一笔活钱。</p>
      <p>这笔钱不进一般预算，单独记在政府性基金里，用起来比税收灵活得多。</p>`],
    [37, `<p>地方政府手里最值钱的资产是土地。<span class="rd-ul" data-x="x1">土地出让收入在不少城市占到本级财政收入的三到四成</span>，有些年份甚至超过一半。十年里，这笔收入涨了三倍。</p>
      <figure class="rd-fig">${chart()}<figcaption>图 3-2　全国土地出让收入（万亿元），2010—2020</figcaption></figure>
      <p>钱拿到手之后，大部分又投回了城市本身：修路、架桥、通地铁、建园区。<span class="rd-pick">基础设施越完善，周边的地就越值钱，下一轮出让也就越贵。</span></p>
      <p>这套循环常被叫作"土地财政"。它让很多城市在很短的时间里建起了大量基础设施，也把地方财政和房地产市场牢牢拴在了一起。</p>`],
    [38, `<p>土地不只能卖，还能抵押。地方政府把土地注入自己设立的城投公司，城投公司拿着土地向银行贷款、发行债券，再把钱投进基础设施。这就是"土地金融"。</p>
      <p>土地财政靠的是一次性的出让收入，土地金融靠的是对未来地价的预期。只要地价一直涨，借来的钱就还得上；一旦地价停下来，账就难算了。</p>
      <p>城投债为什么最难算，原因也在这里：它的背后是地方政府若隐若现的担保，而担保的底气，又是土地。</p>`],
  ];
  const page = ([p, html]) => `<div class="rd-pg" data-p="${p}"><div class="rd-in"><div class="rd-rh"><span>置身事内</span><span>第三章　政府投融资与债务</span></div>${html}<div class="rd-pn">${p}</div></div></div>`;
  const TOC = [['第一章　地方政府的权力与事务', 1], ['第二章　财税与政府行为', 17], ['第三章　政府投融资与债务', 33], ['第四章　工业化中的政府角色', 61]];
  const SRC = (p) => `<div class="rd-src">${ic('book')}<span>置身事内 · p.${p}</span></div>`;

  function reader(fake) {
    const ul = `url("data:image/svg+xml,${encodeURIComponent(`<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 4' preserveAspectRatio='none'><path d='M0 2.6C14 1.8 86 1.4 100 2.2C86 3 14 3.4 0 2.6Z' fill='${RD.mark}'/></svg>`)}")`;
    const root = document.body.appendChild(el('div', 'zen rd-z'));
    Object.entries({ '--rd-mark': RD.mark, '--rd-ul': ul, '--split': RD.split, '--pw-half': RD.pageW + 'px', '--pw-fill': RD.fillW + 'px', '--zm': 1, '--rd-write': RD.writeMs + 'ms' })
      .forEach(([k, v]) => root.style.setProperty(k, v));
    root.innerHTML = `<div class="rd-book"><div class="rd-pages">${PAGES.map(page).join('')}</div></div>
      <div class="rd-board"><div class="rd-world"><div class="rd-tray" style="left:40px;top:64px;width:552px;height:520px"><div class="rd-rn"><i></i>置身事内<small>3 · 在收集盒</small></div></div>
        <div class="rd-c" style="left:64px;top:96px"><div class="rd-tt">土地财政是发动机</div><div class="rd-bd">地方靠卖地融资，投进基建，地价上涨又回到财政。</div></div></div></div>
      <div class="zbar"><span class="zb back">${ic('chev')}</span><span class="zpath"><span>阅读</span>${ic('chev')}<span>置身事内</span></span><span class="rd-now">37 / 312</span>
        <span class="rd-tools"><span class="rd-tw"><span class="zb rd-tocb">${ic('toc')}</span></span><span class="zb rd-zb">${ic('zin')}</span><span class="zb rd-fb">${ic('exp')}</span></span>
        <span class="sp"></span><span class="rd-ib"><i></i>收集盒<b>7</b></span></div>`;
    const $$ = (s) => root.querySelector(s);
    const book = $$('.rd-book'), pages = $$('.rd-pages'), board = $$('.rd-board'), world = $$('.rd-world');
    let pend = null, zi = 0, seq = 2, pan = { x: 0, y: 0 };

    // ── 白板：平移 + 摆卡 ──
    const setPan = () => (world.style.transform = `translate(${pan.x}px,${pan.y}px)`);
    pan.x = Math.round((board.clientWidth - 552) / 2 - 40); setPan();
    const count = (d) => { const s = $$('.rd-rn small'); s.textContent = +s.textContent + d; };
    function place(card, x, y) { Object.assign(card.style, { left: x + 'px', top: y + 'px' }); world.append(card); return card; }
    function excerptCard(p) {   // 摘录卡：字 = 引文，框 = 那一块的截图；底下一行出处可以点回去
      const c = el('div', `rd-c ${p.kind === 'text' ? 'rd-q' : 'rd-im'}`, p.kind === 'text' ? `<div class="rd-qt">${p.range.toString()}</div>${SRC(p.page)}` : SRC(p.page));
      if (p.kind === 'box') c.prepend(shot(p.pg, p.el));
      c.dataset.x = p.id;
      return c;
    }
    function shot(pg, fr) {
      const r = { x: fr.offsetLeft, y: fr.offsetTop, w: fr.offsetWidth, h: fr.offsetHeight }, s = RD.cardW / r.w;
      const box = el('div', 'rd-shot'), c = pg.cloneNode(true);
      c.querySelectorAll('.rd-fr').forEach((e) => e.remove());
      c.classList.add('rd-clone');
      Object.assign(c.style, { width: pg.offsetWidth + 'px', transform: `scale(${s}) translate(${-r.x}px,${-r.y}px)` });
      box.style.height = Math.round(r.h * s) + 'px';
      box.append(c);
      return box;
    }
    board.addEventListener('pointerdown', (e) => {
      if (e.target.closest('.rd-src')) return;
      const card = e.target.closest('.rd-c'), x0 = e.clientX, y0 = e.clientY;
      const start = card ? { x: card.offsetLeft, y: card.offsetTop } : { ...pan };
      board.setPointerCapture(e.pointerId);
      board.classList.add('grabbing');
      const move = (m) => {
        const dx = m.clientX - x0, dy = m.clientY - y0;
        if (card) Object.assign(card.style, { left: start.x + dx + 'px', top: start.y + dy + 'px' });
        else { pan = { x: start.x + dx, y: start.y + dy }; setPan(); }
      };
      board.addEventListener('pointermove', move);
      board.addEventListener('pointerup', () => { board.removeEventListener('pointermove', move); board.classList.remove('grabbing'); }, { once: true });
    });
    board.addEventListener('wheel', (e) => { pan.x -= e.deltaX; pan.y -= e.deltaY; setPan(); e.preventDefault(); }, { passive: false });

    // ── 书上的标记 ──
    function wrap(range, id) {   // 把选区里的每段字各包一层 .rd-ul（选区可以跨段）
      const top = range.commonAncestorContainer.nodeType === 3 ? range.commonAncestorContainer.parentNode : range.commonAncestorContainer;
      const w = document.createTreeWalker(top, NodeFilter.SHOW_TEXT), nodes = [];
      while (w.nextNode()) if (range.intersectsNode(w.currentNode) && w.currentNode.data.trim()) nodes.push(w.currentNode);
      const spans = nodes.map((n) => {
        const s = n === range.startContainer ? range.startOffset : 0, e = n === range.endContainer ? range.endOffset : n.length;
        if (e <= s) return null;
        const mid = n.splitText(s); mid.splitText(e - s);
        const sp = el('span', 'rd-ul'); sp.dataset.x = id;
        mid.replaceWith(sp); sp.append(mid);
        return sp;
      }).filter(Boolean);
      return spans;
    }
    const flash = (els) => els.forEach((e) => { e.classList.remove('fl'); void e.offsetWidth; e.classList.add('fl'); });
    function mark(p) {
      if (p.kind === 'box') { p.el.classList.replace('rd-live', 'rd-kept'); p.el.dataset.x = p.id; flash([p.el]); }
      else { flash(wrap(p.range, p.id)); getSelection().removeAllRanges(); }
      p.fake?.classList.remove('rd-sel');
    }
    function frameAt(pg, r) {   // 框存成页面的比例（像 PDF 的页坐标），缩放后照样对得上
      const f = el('div', 'rd-fr rd-live');
      Object.assign(f.style, { left: (r.x / pg.offsetWidth) * 100 + '%', top: (r.y / pg.offsetHeight) * 100 + '%', width: (r.w / pg.offsetWidth) * 100 + '%', height: (r.h / pg.offsetHeight) * 100 + '%' });
      pg.append(f);
      return f;
    }

    // ── 选区 → "摘" ──
    const rectsOf = (p) => p.kind === 'box' ? [p.el.getBoundingClientRect()] : [...p.range.getClientRects()];
    const inside = (p, e) => rectsOf(p).some((r) => e.clientX >= r.left - 2 && e.clientX <= r.right + 2 && e.clientY >= r.top - 2 && e.clientY <= r.bottom + 2);
    function setPend(p) {
      pend = { ...p, id: 'x' + ++seq, page: +p.pg.dataset.p };
      // "摘"放在页边空白里、对着选区最后一行（框就放在框的右下角外），不盖住字
      const rs = rectsOf(pend), last = rs[rs.length - 1], base = pages.getBoundingClientRect(), pr = p.pg.getBoundingClientRect();
      const x = p.kind === 'box' ? last.right + 8 : pr.right - pr.width * RD.margin / 2 - 17, y = p.kind === 'box' ? last.bottom - 34 : (last.top + last.bottom) / 2 - 17;
      const b = el('div', 'rd-zhai', '摘');
      Object.assign(b.style, { left: x - base.left + 'px', top: y - base.top + 'px' });
      pages.append(b);
      b.addEventListener('click', collect);
      pend.btn = b;
    }
    function clearPend() {
      if (!pend) return;
      pend.btn.remove();
      if (pend.kind === 'box') pend.el.remove();
      pend.fake?.classList.remove('rd-sel');
      pend = null;
    }
    function collect() {   // 点"摘"：一张小纸片飞进收集盒，书上留下标记
      const p = pend; pend = null; p.btn.remove();
      const from = rectsOf(p)[0], to = $$('.rd-ib').getBoundingClientRect();
      const chip = root.appendChild(el('div', 'rd-chip', p.kind === 'text' ? p.range.toString() : '框选 · p.' + p.page));
      Object.assign(chip.style, { left: from.left + 'px', top: from.top + 'px' });
      const dx = to.left + to.width / 2 - from.left - chip.offsetWidth / 2, dy = to.top + to.height / 2 - from.top - chip.offsetHeight / 2;
      mark(p);
      chip.animate([{ transform: 'none', opacity: 1 }, { transform: `translate(${dx}px,${dy}px) scale(.25)`, opacity: .3 }], { duration: RD.flyMs, easing: 'cubic-bezier(.5,0,.2,1)' })
        .finished.then(() => {
          chip.remove();
          const n = $$('.rd-ib b'); n.textContent = +n.textContent + 1;
          n.animate([{}, { transform: 'scale(1.35)', color: 'var(--v-sun)' }, {}], { duration: 420 });
        });
    }
    function dragOut(e) {   // 把选区拖出来：一张摘录卡跟着手，落在白板上就放在落点
      const p = pend; p.btn.style.visibility = 'hidden';
      const ghost = root.appendChild(excerptCard(p)); ghost.classList.add('rd-ghost');
      const gx = 24, gy = 18;
      const follow = (m) => {
        Object.assign(ghost.style, { left: m.clientX - gx + 'px', top: m.clientY - gy + 'px' });
        ghost.classList.toggle('over', m.clientX > board.getBoundingClientRect().left && !root.classList.contains('fill'));
      };
      follow(e);
      addEventListener('mousemove', follow);
      addEventListener('mouseup', (u) => {
        removeEventListener('mousemove', follow);
        const ok = ghost.classList.contains('over'), b = board.getBoundingClientRect();
        ghost.remove();
        if (!ok) { p.btn.style.visibility = ''; return; }
        pend = null; p.btn.remove();
        const card = place(excerptCard(p), u.clientX - b.left - pan.x - gx, u.clientY - b.top - pan.y - gy);
        card.animate([{ transform: 'scale(1.03)', boxShadow: 'var(--edge),var(--e2)' }, {}], { duration: 260, easing: 'ease-out' });
        mark(p); count(1);
      }, { once: true });
    }
    book.addEventListener('mousedown', (e) => {
      if (e.button || e.target.closest('.rd-zhai')) return;
      if (pend && inside(pend, e)) { e.preventDefault(); return dragOut(e); }
      clearPend();
      const pg = e.target.closest('.rd-pg');
      if (!pg || e.target.closest('p,h2')) return;   // 在字上：交给原生选字，松手再看
      e.preventDefault();   // 空白处：框一块
      const o = pg.getBoundingClientRect(), x0 = e.clientX - o.left, y0 = e.clientY - o.top;
      const f = frameAt(pg, { x: x0, y: y0, w: 0, h: 0 });
      const move = (m) => {
        const x1 = m.clientX - o.left, y1 = m.clientY - o.top, r = { x: Math.min(x0, x1), y: Math.min(y0, y1), w: Math.abs(x1 - x0), h: Math.abs(y1 - y0) };
        Object.assign(f.style, { left: (r.x / o.width) * 100 + '%', top: (r.y / o.height) * 100 + '%', width: (r.w / o.width) * 100 + '%', height: (r.h / o.height) * 100 + '%' });
      };
      addEventListener('mousemove', move);
      addEventListener('mouseup', () => {
        removeEventListener('mousemove', move);
        if (f.offsetWidth < RD.dragPx * 4 || f.offsetHeight < RD.dragPx * 4) f.remove();
        else setPend({ kind: 'box', el: f, pg });
      }, { once: true });
    });
    book.addEventListener('mouseup', () => {
      const s = getSelection();
      if (pend || s.isCollapsed || !book.contains(s.anchorNode)) return;
      const range = s.getRangeAt(0), pg = (range.startContainer.parentElement || range.startContainer).closest('.rd-pg');
      if (pg && range.toString().trim()) setPend({ kind: 'text', range, pg });
    });
    addEventListener('keydown', (e) => e.key === 'Enter' && pend && collect());

    // ── 回跳：书滚到那里，标记落在视野上三分之一，那一笔重新写一遍 ──
    root.addEventListener('click', (e) => {
      const src = e.target.closest('.rd-c .rd-src');
      if (!src) return;
      const id = src.closest('.rd-c').dataset.x, marks = [...book.querySelectorAll(`[data-x="${id}"]`)];
      if (!marks.length) return;
      const top = marks[0].getBoundingClientRect().top - book.getBoundingClientRect().top + book.scrollTop - book.clientHeight / 3;
      book.scrollTo({ top, behavior: 'smooth' });
      setTimeout(() => flash(marks), 320);
    });

    // ── 顶栏：返回、页码、目录、缩放、一半 / 铺满 ──
    $$('.back').addEventListener('click', () => (location.search = '?s=read&v=j'));
    const now = $$('.rd-now');
    book.addEventListener('scroll', () => {
      const line = book.getBoundingClientRect().top + book.clientHeight / 3;
      const pg = [...book.querySelectorAll('.rd-pg')].filter((p) => p.getBoundingClientRect().top < line).pop();
      if (pg) now.textContent = `${pg.dataset.p} / 312`;
    });
    $$('.rd-zb').addEventListener('click', () => { clearPend(); zi = (zi + 1) % RD.zoom.length; root.style.setProperty('--zm', RD.zoom[zi]); });
    $$('.rd-fb').addEventListener('click', (e) => {
      clearPend();
      const fill = root.classList.toggle('fill');
      e.currentTarget.innerHTML = ic(fill ? 'half' : 'exp');
    });
    $$('.rd-tocb').addEventListener('click', () => {
      const old = $$('.rd-toc');
      if (old) return old.remove();
      const t = $$('.rd-tw').appendChild(el('div', 'rd-toc', TOC.map(([n, p]) => `<div class="${p === 33 ? 'on' : ''}"><span>${n}</span><small>${p}</small></div>`).join('')));
      t.addEventListener('click', (e) => { e.stopPropagation(); t.remove(); });
    });

    // ── 初始：已有的两条摘录（p.37 一句字、那张图）在白板上各有一张卡；书停在 p.37 ──
    const p37 = $$('.rd-pg[data-p="37"]'), fig = p37.querySelector('.rd-fig'), pad = 10;
    const fr = frameAt(p37, { x: fig.offsetLeft - pad, y: fig.offsetTop - pad, w: fig.offsetWidth + pad * 2, h: fig.offsetHeight + pad * 2 });
    fr.classList.replace('rd-live', 'rd-kept'); fr.dataset.x = 'x2';
    const r1 = document.createRange(); r1.selectNodeContents(p37.querySelector('[data-x="x1"]'));
    place(excerptCard({ kind: 'text', range: r1, page: 37, id: 'x1' }), 64, 248);
    place(excerptCard({ kind: 'box', pg: p37, el: fr, page: 37, id: 'x2' }), 328, 96);
    book.scrollTop = p37.offsetTop - 76;
    if (fake) {   // 截图：一段选好的字 + "摘"
      const s = p37.querySelector('.rd-pick'), r = document.createRange();
      s.classList.add('rd-sel'); r.selectNodeContents(s);
      setPend({ kind: 'text', range: r, pg: p37, fake: s });
    }
  }

  SCREENS.read = () => {
    icons();
    const m = Q.get('m');
    if (m === 'book' || m === 'excerpt') reader(m === 'excerpt');
    else shelf();
  };
})();
