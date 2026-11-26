// j 的设置页（s=settings&v=j，导航右上第三枚圆钮进来）。画进 #main，导航和对话栏留着；样式在 v3-settings.css。
// 一列居中：左边小节名，右边选项，小节之间一条细线。改了立即生效，没有"保存"按钮（程序里只写 settings.toml）。
// 选项只有四种控件：样张块（字体 / 桌面 / 画笔，当前那块拿起来）、分段、拨钮、"名字 …… 值"（值点开一张小纸条）。
// 导出也在这里：选导什么、导到哪、一个按钮；按下后同一处换成进度条，做完换成"打开文件夹"。&m=exporting 给截图用。
(() => {
  const EXPORT_TOTAL = 1290;         // 1,284 张笔记 + 6 块白板（演示数）
  const EXPORT_STEP = 37, EXPORT_TICK = 60;   // 演示进度：每 60ms 走 37 份

  const FONTS = [['Lab Kai', '霞鹜文楷'], ['PB Serif', '思源宋体'], ['Noto SC', '思源黑体'], ['Xiaolai', '小赖']];
  const PAGES = [['cool', '冷灰'], ['warm', '暖灰'], ['paper', '暖纸']];
  // 画笔：每种用自己的笔法画一小段样条（不画图标）；[名字, 线宽, 不透明度, 颜色]
  const BRUSHES = [['钢笔', 1.8, 1, 'var(--ink)'], ['铅笔', 1.2, .55, 'var(--ink)'], ['马克笔', 4.5, 1, 'var(--ink)'], ['荧光笔', 11, .45, 'var(--v-sun)']];
  const INKS = ['var(--ink)', 'var(--v-violet)', 'var(--v-teal)', 'var(--v-coral)', 'var(--v-sun)', 'var(--v-sky)', 'var(--v-lime)'];
  // 改了立即生效的几项：样张里直接改 body 上的令牌
  const APPLY = {
    page: (v) => document.body.style.setProperty('--page', `var(--page-${v})`),
    font: (v) => document.body.style.setProperty('--font', `'${v}', sans-serif`),
  };

  const chev = '<svg class="ico st-chev" viewBox="0 0 24 24"><path d="M7 10l5 5 5-5"/></svg>';
  const tiles = (k, items, on) => `<div class="st-tiles" data-k="${k}">${items.map(([v, inner], i) => `<button class="st-tile${i === on ? ' on' : ''}" data-v="${v}">${inner}</button>`).join('')}</div>`;
  const seg = (opts, on) => `<div class="st-seg">${opts.map((o, i) => `<button class="${i === on ? 'on' : ''}">${o}</button>`).join('')}</div>`;
  const tg = (on) => `<button class="st-tg${on ? ' on' : ''}"></button>`;
  const pick = (v, opts) => `<button class="st-pick" data-o="${opts.join('|')}"><span>${v}</span>${chev}</button>`;
  const btn = (icon, t, cls = '') => `<button class="st-btn ${cls}">${icon}<span>${t}</span></button>`;
  const row = (name, ...ctl) => `<div class="st-r"><span class="st-n">${name}</span><span class="sp"></span>${ctl.join('')}</div>`;
  const val = (t, dot) => `<span class="st-v">${dot ? `<i style="background:var(${dot})"></i>` : ''}${t}</span>`;
  const sec = (name, body) => `<section class="st-s"><h3>${name}</h3><div class="st-c">${body}</div></section>`;
  const svg = (d, cls = 'ico') => `<svg class="${cls}" viewBox="0 0 24 24">${d}</svg>`;
  const I_UP = svg('<path d="M12 15V4M7.5 8.5L12 4l4.5 4.5M5 14v4.5c0 .8.7 1.5 1.5 1.5h11c.8 0 1.5-.7 1.5-1.5V14"/>');
  const I_DIR = svg('<path d="M3.5 7.5c0-1.1.9-2 2-2h4l2 2h7c1.1 0 2 .9 2 2v8c0 1.1-.9 2-2 2h-13c-1.1 0-2-.9-2-2z"/>');

  // 小桌面：一块桌面色，上面一张白卡、一张便签（看得出卡和桌面的反差）
  const desk = (p) => `<span class="st-desk" style="background:var(--page-${p})"><i></i><i></i></span>`;
  const stroke = ([, w, a, c]) => `<svg class="st-stroke" viewBox="0 0 120 36"><path d="M8 24 C30 6 46 30 66 17 S100 10 112 20" fill="none" stroke="${c}" stroke-width="${w}" stroke-linecap="round" opacity="${a}"/></svg>`;

  // 小节在画页时才拼：ic / photo 等在 v3.html 的主脚本里，本文件加载时还没定义
  function sections() {
    const font = sec('字体',
      `<div class="st-sub">标题</div>${tiles('font-t', [...FONTS.map(([f, n]) => [f, `<b style="font-family:'${f}'">置身事内</b><small>${n}</small>`]), ['add', `${ic('plus')}<small>字体文件</small>`]], 0)}
       <div class="st-sub">正文</div>${tiles('font', FONTS.map(([f, n]) => [f, `<span style="font-family:'${f}'">想清楚再写</span><small>${n}</small>`]), 0)}
       ${row('字号', seg(['小', '中', '大'], 1))}`);
    const look = sec('外观',
      `${tiles('page', PAGES.map(([p, n]) => [p, `${desk(p)}<small>${n}</small>`]), 0)}
       ${row('便签', `<span class="st-inks" data-k="sticky">${['var(--v-sun)', 'var(--v-lime)', 'var(--sticky-pink)'].map((c, i) => `<button class="${i ? '' : 'on'}" style="background:${c}"></button>`).join('')}</span>`)}`);
    const pen = sec('画笔',
      `${tiles('brush', BRUSHES.map((b) => [b[0], `${stroke(b)}<small>${b[0]}</small>`]), 0)}
       ${row('墨色', `<span class="st-inks">${INKS.map((c, i) => `<button class="${i ? '' : 'on'}" style="background:${c}"></button>`).join('')}</span>`)}
       ${row('没有手写笔时', pick('按住 Alt 画', ['按住 Alt 画', '按住空格画', '不画']))}`);
    const ai = sec('AI',
      `${row('聊天', pick('Claude Sonnet', ['Claude Opus', 'Claude Sonnet', 'Claude Haiku']))}
       ${row('每日整理', pick('Claude Haiku', ['Claude Sonnet', 'Claude Haiku']))}
       ${row('整理时间', pick('每天 23:00', ['每天 21:00', '每天 22:00', '每天 23:00', '每天 00:00']))}
       ${row('建卡时连线', tg(true))}
       ${row('密钥', val('已存在本机'), '<button class="st-link">更换</button>')}`);
    const sync = sec('备份与同步',
      `${row('每天自动备份', tg(true))}
       ${row('上次备份', val('今天 22:58'), btn(ic('db'), '现在备份'))}
       ${row('保留', val('7 天 · 4 周 · 12 月'))}
       ${row('备份位置', pick('本机', ['本机', '移动硬盘 E:', '选文件夹…']))}
       <div class="st-gap"></div>
       ${row('多设备同步', tg(true))}
       ${row('中转文件夹', pick('坚果云 / Brain', ['坚果云 / Brain', 'OneDrive / Brain', '选文件夹…']))}
       ${row('上次同步', val('2 分钟前 · 2 台设备', '--v-teal'))}`);
    const exp = sec('导出',
      `${row('笔记', val('1,284 张 · Markdown + 附件'), '<button class="st-ck on"></button>')}
       ${row('白板', val('6 块 · JSON Canvas'), '<button class="st-ck on"></button>')}
       ${row('导出到', pick('D:\\导出\\Brain', ['D:\\导出\\Brain', '选文件夹…']))}
       <div class="st-act" data-x="idle">${btn(I_UP, '导出', 'st-go')}
         <span class="st-run"><span class="st-track"><i></i></span><span class="st-num"><b>0</b> / ${EXPORT_TOTAL.toLocaleString()}</span><button class="st-x">${ic('x')}</button></span>
         <span class="st-done">${val('已导出 · 刚才', '--v-teal')}${btn(I_DIR, '打开文件夹')}</span></div>`);

    return font + look + pen + ai + sync + exp;
  }
  // 导出进度：同一处三态 idle → run → done；× 停下回到 idle
  let timer = 0;
  function exportAt(act, n) {
    act.dataset.x = n >= EXPORT_TOTAL ? 'done' : 'run';
    act.querySelector('.st-num b').textContent = n.toLocaleString();
    act.querySelector('.st-track i').style.width = `${(n / EXPORT_TOTAL) * 100}%`;
  }
  function runExport(act, from = 0) {
    let n = from;
    exportAt(act, n);
    timer = setInterval(() => { n = Math.min(EXPORT_TOTAL, n + EXPORT_STEP); exportAt(act, n); if (n >= EXPORT_TOTAL) clearInterval(timer); }, EXPORT_TICK);
  }

  // 值点开：一张小纸条列表，点一项就换上（再点别处收起）
  function menu(b) {
    document.querySelector('.st-menu')?.remove();
    const r = b.getBoundingClientRect();
    document.body.insertAdjacentHTML('beforeend', `<div class="st-menu" style="right:${innerWidth - r.right}px;top:${r.bottom + 6}px">${b.dataset.o.split('|').map((o) => `<button class="${o === b.textContent.trim() ? 'on' : ''}">${o}</button>`).join('')}</div>`);
    document.querySelector('.st-menu').addEventListener('click', (e) => {
      const o = e.target.closest('button');
      if (o) { b.querySelector('span').textContent = o.textContent; e.currentTarget.remove(); }
    });
  }

  SCREENS.settings = () => {
    $('main').innerHTML = `<div class="st-pg"><header class="st-hd"><h2>设置</h2></header>${sections()}</div>`;
    const pg = $('main').querySelector('.st-pg');
    pg.addEventListener('click', (e) => {
      const t = e.target.closest('button');
      document.querySelector('.st-menu')?.remove();
      if (!t) return;
      const box = t.parentElement;
      if (t.matches('.st-tile, .st-seg button, .st-inks button')) {
        if (t.dataset.v === 'add') return;
        box.querySelectorAll('.on').forEach((x) => x.classList.remove('on'));
        t.classList.add('on');
        APPLY[box.dataset.k]?.(t.dataset.v);
      } else if (t.matches('.st-tg, .st-ck')) t.classList.toggle('on');
      else if (t.matches('.st-pick')) { e.stopPropagation(); menu(t); }
      else if (t.matches('.st-go')) runExport(t.closest('.st-act'));
      else if (t.matches('.st-x')) { clearInterval(timer); t.closest('.st-act').dataset.x = 'idle'; }
    });
    if (Q.get('m') === 'exporting') {
      exportAt(pg.querySelector('.st-act'), 520);
      pg.scrollTop = pg.scrollHeight;
    }
  };

  // 导航右上第三枚圆钮（设置）进来；只在 j 生效
  addEventListener('click', (e) => {
    const b = PJ && e.target.closest('#side .rb');
    if (b && b === document.querySelectorAll('#side .rb')[2]) location.search = '?s=settings&v=j';
  });
  addEventListener('click', (e) => { if (!e.target.closest('.st-menu, .st-pick')) document.querySelector('.st-menu')?.remove(); });
})();
