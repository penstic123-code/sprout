// j 的个人页（s=me&v=j），从右上角圆钮"我"打开。画进 #main（导航和对话栏留着）；样式在 v3-me.css，只用 material.css 的 body.vj 令牌。
// 只摆状态，三块：记录（总张数、连续天数、按天的格子、各区域张数）、AI 用量（本月，对话 / 每日整理分开）、备份与同步。
// 唯二的按钮：右上"设置"（进 s=settings）、备份块里的"现在备份"。版面宽同收集盒（两列 340 + 28），各屏左右对齐。
(() => {
  // ── 数（搬进主题 / 设置）──
  const ME = {
    weeks: 52,              // 格子显示近一年；一列一周、周一在上，格子宽度由版面宽平分（不另定格子大小）
    levels: [1, 3, 5, 7],   // 一天记了几张算第 1–4 档深浅（0 张 = 内嵌色）
    today: new Date(2026, 10, 25),
    streak: 37,             // 样例：连续记录天数，格子里最后这些天都不为空
    seed: 11,               // 样例格子的固定种子，截图可复现
  };
  // 区域：名字和颜色跟白板的框、收集盒的去处一致
  const REGIONS = [['读书', '--v-violet', 312], ['工作', '--v-teal', 274], ['写作', '--v-lime', 186], ['灵感', '--v-coral', 158], ['课程', '--v-sky', 131], ['健康', '--v-green', 96]];
  const TOTAL = 1284, MONTH = 86;   // 全部卡片里还有没归区域的（收集盒、已归档），所以大于各区域之和
  // AI：本月，按任务分；次数、token 是样例，花费由下面按天的样例加出来
  const AI = [['对话', 412, '1.9M'], ['每日整理', 25, '0.8M']];
  // 同步：每台设备最后一次出现；手机只往中转文件夹里放记录（见 docs/design/sync.md）
  const DEVICES = [['pc', '书房台式', '本机'], ['laptop', '笔记本', '2 小时前'], ['phone', '手机', '今天 18:40']];
  const BACKUP = { last: '昨天 22:55', kept: 23, via: '坚果云' };

  const icons = () => Object.assign(I, {
    pc: '<rect x="3.5" y="4.5" width="17" height="11.5" rx="2"/><path d="M9 20h6M12 16v4"/>',
    laptop: '<rect x="5" y="5.5" width="14" height="10" rx="1.5"/><path d="M3 19h18"/>',
    phone: '<rect x="7" y="3.5" width="10" height="17" rx="2.5"/><path d="M11 17.5h2"/>',
  });

  const rnd = (x) => () => ((x = (x * 16807) % 2147483647) / 2147483647);
  // 本月每天的花费（样例）：[对话, 每日整理]；整理每晚一次、花费稳定，对话随用量起伏；今天以后为空
  const SPEND = ((r) => Array.from({ length: 30 }, (_, i) => (i < ME.today.getDate() ? [0.15 + r() * 0.95, 0.3 + r() * 0.08] : null)))(rnd(ME.seed * 7919));

  // 近 ME.weeks 周每天记了几张（样例）：连续天里至少 1 张，之前约三成的天空着
  function days() {
    const r = rnd(ME.seed * 7919);
    const mon = new Date(ME.today); mon.setDate(mon.getDate() - (mon.getDay() + 6) % 7 - (ME.weeks - 1) * 7);
    return Array.from({ length: ME.weeks * 7 }, (_, i) => {
      const d = new Date(mon); d.setDate(d.getDate() + i);
      const ago = Math.round((ME.today - d) / 864e5), v = r();
      const n = ago < 0 ? -1 : ago < ME.streak ? 1 + Math.floor(v * v * 9) : v < 0.3 ? 0 : Math.floor(v * v * 10);
      return { d, n, ago };
    });
  }
  const level = (n) => ME.levels.filter((t) => n >= t).length;

  function heat() {
    const ds = days();
    const months = ds.filter((x) => x.d.getDate() === 1).map((x) => `<span style="grid-column:${Math.floor(ds.indexOf(x) / 7) + 1}">${x.d.getMonth() + 1} 月</span>`).join('');
    const cells = ds.map((x) => x.n < 0 ? '<i class="me-fu"></i>'
      : `<i class="${x.ago ? '' : 'me-now'}" data-l="${level(x.n)}" title="${x.d.getMonth() + 1} 月 ${x.d.getDate()} 日 · ${x.n} 张"></i>`).join('');
    return `<div class="me-heat" style="--wk:${ME.weeks}"><div class="me-mo">${months}</div><div class="me-grid">${cells}</div></div>`;
  }

  const num = (v, unit, label, cls = '') => `<div class="me-num ${cls}"><b>${v}<small>${unit}</small></b><span>${label}</span></div>`;
  const tab = (c) => `<i class="me-tab" style="background:var(${c})"></i>`;

  function record() {
    const sum = REGIONS.reduce((s, g) => s + g[2], 0);
    const seg = REGIONS.map(([, c, n]) => `<i style="flex:${n};background:var(${c})"></i>`).join('');
    const legend = REGIONS.map(([t, c, n]) => `<span>${tab(c)}${t}<small>${n}</small></span>`).join('');
    return `<section class="me-c me-rec">
      <div class="me-nums">${num(TOTAL.toLocaleString('en'), '张', '全部卡片', 'me-big')}${num(ME.streak, '天', '连续记录')}${num(MONTH, '张', '本月')}</div>
      ${heat()}
      <div class="me-split" title="${sum}">${seg}</div><div class="me-legend">${legend}</div></section>`;
  }

  // 按天的柱：一天一根，整理（浅）垫底、对话（深）叠上；柱高按本月最高的一天归一，柱区高度由卡里剩下的地方定
  function ai() {
    const sum = [0, 1].map((k) => SPEND.reduce((s, d) => s + (d ? d[k] : 0), 0));
    const top = Math.max(...SPEND.filter(Boolean).map((d) => d[0] + d[1]));
    const bars = SPEND.map((d) => (d ? `<span><i style="flex:${1 - (d[0] + d[1]) / top}"></i>${[0, 1].map((k) => `<i class="d${k}" style="flex:${d[k] / top}"></i>`).join('')}</span>` : '<span class="me-fu"></span>')).join('');
    const rows = AI.map(([t, n, tk], i) => `<div class="me-row"><i class="me-dot d${i}"></i><b>${t}</b><span>${n} 次 · ${tk} token</span><em>¥${sum[i].toFixed(2)}</em></div>`).join('');
    return `<section class="me-c"><h3>AI<small>${ME.today.getMonth() + 1} 月</small></h3>
      ${num('¥' + (sum[0] + sum[1]).toFixed(2), '', '本月花费')}<div class="me-bars">${bars}</div>${rows}</section>`;
  }

  function sync() {
    const dev = DEVICES.map(([k, t, w]) => `<div class="me-row">${ic(k)}<b>${t}</b><em>${w}</em></div>`).join('');
    return `<section class="me-c"><h3>备份与同步<small>${BACKUP.via}</small></h3>
      <div class="me-row">${ic('db')}<b>上次备份</b><em>${BACKUP.last}</em></div>
      <div class="me-row me-sub"><b>保留</b><em>${BACKUP.kept} 份</em></div>
      <div class="me-hr"></div>${dev}
      <button class="me-btn me-bk">${ic('db')}<span>现在备份</span></button></section>`;
  }

  SCREENS.me = () => {
    icons();
    $('main').innerHTML = `<div class="me-pg">
      <header class="me-hd"><h2>我</h2><span class="me-sp"></span><button class="me-btn me-set">${ic('set')}<span>设置</span></button></header>
      ${record()}<div class="me-two">${ai()}${sync()}</div></div>`;
    $('main').querySelector('.me-set').addEventListener('click', () => (location.search = '?s=settings&v=j'));
  };
})();
