// 截图用的摆拍：网址参数把页面摆到某个状态，走的都是真实的代码路径（打开、切一半、加笔迹、在上面插字、删段）。
//   ?side=1 侧边栏展开  ?open=1 打开第 1 张卡  ?t=0.45 冻结在过渡 45% 处  ?half=1 一半
//   ?ink=1 几笔示例笔迹  ?toggle=1 画完再切铺满 / 一半（字重新折行，笔迹跟着字）  ?insert=1 再在上面插一段  ?del=1 删掉挂着荧光笔的那段  ?md=1 显示 Markdown
const frame = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));

export async function stage(app, q) {
  await document.fonts.ready;
  await frame();
  await arrange(app, q);
  await frame();
  document.body.dataset.ready = '1'; // 截图脚本等这个
}

async function arrange(app, q) {
  if (q.get('side')) document.body.classList.add('side-open');
  if (!q.get('open')) return;
  const page = app.page;
  if (q.get('half')) page.wide = 'half';
  if (q.get('t')) {
    const t0 = performance.now();
    // 过渡的起点按 t0 记下（第一帧才记），再把时钟拨到 t 处、只画那一帧。
    page.clock = () => t0;
    app.open(Number(q.get('open')));
    await frame();
    page.clock = () => t0 + app.theme.transition('page').ms * Number(q.get('t'));
    page.frozen = true;
    page.tick();
    return;
  }
  app.open(Number(q.get('open')));
  await page.settled();
  await frame();
  if (q.get('ink')) sampleInk(page);
  if (q.get('insert')) {
    const h2 = page.body.querySelector('h2');
    const p = document.createElement('p');
    p.innerHTML = '补一句：比较也要平行，写 <i>reading is more fun than watching TV</i>，不要写 than to watch TV。两边都是动名词，读者一眼就能对上。';
    h2.before(p);
    page.changed(page.body);
  }
  if (q.get('del')) {
    page.body.querySelector('blockquote').remove();
    page.changed(page.body);
  }
  if (q.get('toggle')) {
    page.go(page.mode === 'half' ? 'full' : 'half');
    await page.settled();
  }
  if (q.get('md')) page.showMarkdown(true);
}

// 几笔示例：圈出一个粗体词、给错句划线、在页边打个勾、荧光笔涂一句引用。点按页面坐标给，交给 Ink.add 挂锚。
function sampleInk(page) {
  const ink = page.ink;
  const s = page.ink.sheet.getBoundingClientRect();
  const box = (el) => {
    const r = el.getBoundingClientRect();
    return { x0: r.left - s.left, y0: r.top - s.top, x1: r.right - s.left, y1: r.bottom - s.top };
  };
  const wob = (i, k) => Math.sin(i * 1.7 + k) * 0.8 + Math.sin(i * 0.53 + k * 2) * 1.2;
  const bolds = page.body.querySelectorAll('b');
  // 圈：略歪的椭圆，首尾交叠一点，像随手圈的。
  const a = box(bolds[0]);
  const [cx, cy, rx, ry] = [(a.x0 + a.x1) / 2, (a.y0 + a.y1) / 2, (a.x1 - a.x0) / 2 + 10, (a.y1 - a.y0) / 2 + 5];
  ink.add('pen', Array.from({ length: 46 }, (_, i) => {
    const t = -0.4 + (i / 45) * (Math.PI * 2 + 0.7);
    return [cx + Math.cos(t) * rx + wob(i, 1), cy + Math.sin(t) * ry * (1 + i / 300) + wob(i, 2) * 0.6, 0.55 + 0.4 * Math.sin(i / 14)];
  }));
  // 错句下面划两道。
  const b = box(bolds[1]);
  for (const k of [0, 1]) {
    ink.add('pen', Array.from({ length: 20 }, (_, i) => [b.x0 - 2 + (i / 19) * (b.x1 - b.x0 + 4), b.y1 + 1 + k * 4 + wob(i, 3 + k) * 0.4, 0.7]));
  }
  // 页边的勾：挨着第一条列表项。
  const li = box(page.body.querySelector('li'));
  const x = li.x0 - 54;
  ink.add('pen', [[x, li.y0 + 12, 0.5], [x + 5, li.y0 + 18, 0.8], [x + 9, li.y0 + 23, 0.9], [x + 16, li.y0 + 10, 0.8], [x + 24, li.y0 - 2, 0.5]]);
  // 荧光笔涂引用那句。
  const qb = box(page.body.querySelector('blockquote'));
  ink.add('highlighter', Array.from({ length: 16 }, (_, i) => [qb.x0 + 16 + (i / 15) * Math.min(330, qb.x1 - qb.x0 - 30), (qb.y0 + qb.y1) / 2 + 2 + wob(i, 5) * 0.5, 0.8]));
  ink.draw();
}
