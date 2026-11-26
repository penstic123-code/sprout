// 视觉方向 v3（v3.html）的截图：本地服务器 + 无头 Chrome / Edge（不开窗口），两种窗口 × 六屏 × 三个方向。
// 用法：node lab/shoot-v3.mjs [输出目录] [只拍含此字样的名字]   默认 lab/out/v3。DevTools 协议走法同 shoot-refs.mjs。

import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const out = process.argv[2] ?? 'lab/out/v3';
const only = process.argv[3] ?? '';
mkdirSync(out, { recursive: true });
const sizes = [[1280, 800], [1920, 1080]];
// 名字 → 网址参数：方向-屏；c 另拍一张曲线束连线做对照。
const screens = ['board', 'far', 'page', 'search', 'settings', 'plan'];
const states = {};
for (const v of ['a', 'b', 'c']) for (const s of screens) states[`${v}-${s}`] = `s=${s}&v=${v}`;
states['c-board-curve'] = 's=board&v=c&l=curve';
states['d-board'] = 's=board&v=d';
states['e-board'] = 's=board&v=e';
states['f-board'] = 's=board&v=f';
states['g-board'] = 's=board&v=g';
states['g-board-cream'] = 's=board&v=g&paper=cream';
states['h-board'] = 's=board&v=h';
states['i-board'] = 's=board&v=i';
states['i-board-warm'] = 's=board&v=i&page=warm';
states['j-board'] = 's=board&v=j';
states['j-page'] = 's=page&v=j';
states['j-board-chatoff'] = 's=board&v=j&chat=off';
states['j-board-pick'] = 's=board&v=j&pick=1';
states['j-board-hist'] = 's=board&v=j&hist=1';
states['j-plan'] = 's=plan&v=j';
states['j-plan-week'] = 's=plan&v=j&m=week';
states['j-cards'] = 's=cards&v=j';
states['j-cards-study'] = 's=cards&v=j&m=study';
states['j-cards-open'] = 's=cards&v=j&m=open';
states['j-inbox'] = 's=inbox&v=j';
states['j-home'] = 's=home&v=j';
states['j-read'] = 's=read&v=j';
states['j-read-book'] = 's=read&v=j&m=book';
states['j-read-excerpt'] = 's=read&v=j&m=excerpt';
states['j-me'] = 's=me&v=j';
states['j-search'] = 's=search&v=j';
states['j-settings'] = 's=settings&v=j';
states['j-settings-exporting'] = 's=settings&v=j&m=exporting';
states['j-inbox-last'] = 's=inbox&v=j&last=1';
states['j-inbox-topic'] = 's=inbox&v=j&g=topic';
states['j-inbox-drop'] = 's=inbox&v=j&m=drop';
states['j-inbox-importing'] = 's=inbox&v=j&m=importing';
states['j-inbox-open2'] = 's=inbox&v=j&open=1';
states['j-board-tray'] = 's=board&v=j&tray=1';
states['j-board-sel'] = 's=board&v=j&sel=小屋改造';
states['j-board-more'] = 's=board&v=j&sel=read&more=1';
states['j-bench'] = 's=board&v=j&lab=1';
states['j-bench-sel'] = 's=board&v=j&lab=1&sel=土地财政是发动机';
states['j-bench-more'] = 's=board&v=j&lab=1&sel=土地财政是发动机&more=1';
states['j-bar-color'] = 's=board&v=j&sel=土地财政是发动机&bar=c';
states['j-bar-frame'] = 's=board&v=j&sel=read&bar=sk';
states['j-focus'] = 's=board&v=j&focus=土地财政是发动机';
states['j-board-sub'] = 's=board&v=j&sub=hut';
states['j-cards-search'] = 's=cards&v=j&q=麻烦';
states['j-cards-menu'] = 's=cards&v=j&menu=read';
states['j-cards-deck'] = 's=cards&v=j&m=deck&d=jp&flip=c27';
states['j-cards-sel'] = 's=cards&v=j&m=deck&d=read&sel=3';
states['j-cards-drag'] = 's=cards&v=j&m=open&drag=r';
states['j-cards-done'] = 's=cards&v=j&m=done';
states['look-paper-cards'] = 's=cards&v=j&look=paper';
states['look-paper-study'] = 's=cards&v=j&m=study&t=choice&ans=1&look=paper';
states['look-paper-board'] = 's=board&v=j&look=paper';
states['look-paper-home'] = 's=home&v=j&look=paper';
states['look-dark-cards'] = 's=cards&v=j&look=dark';
states['look-dark-study'] = 's=cards&v=j&m=study&t=choice&ans=1&look=dark';
states['look-dark-board'] = 's=board&v=j&look=dark';
states['look-dark-home'] = 's=home&v=j&look=dark';
states['look-desk-cards'] = 's=cards&v=j&look=desk';
states['look-desk-study'] = 's=cards&v=j&m=study&t=choice&ans=1&look=desk';
states['look-desk-board'] = 's=board&v=j&look=desk';
states['look-desk-home'] = 's=home&v=j&look=desk';
states['look-soft-cards'] = 's=cards&v=j&look=soft';
states['look-soft-study'] = 's=cards&v=j&m=study&t=choice&ans=1&look=soft';
states['look-soft-board'] = 's=board&v=j&look=soft';
states['look-soft-home'] = 's=home&v=j&look=soft';
states['look-sketch-board'] = 's=board&v=j&look=sketch';
states['look-sketch-sel'] = 's=board&v=j&sel=小屋改造&look=sketch';
states['look-sketch-far'] = 's=far&v=j&look=sketch';
states['look-quiet-board'] = 's=board&v=j&look=quiet';
states['look-quiet-sel'] = 's=board&v=j&sel=小屋改造&look=quiet';
states['look-quiet-far-z40'] = 's=far&v=j&z=.4&look=quiet';
states['look-quiet-sans'] = 's=board&v=j&look=quiet.sans';
states['look-quiet-clean'] = 's=board&v=j&look=quiet.clean';
states['look-quiet-clean-kinds'] = 's=board&v=j&look=quiet.clean&kinds=1&chat=off';
states['look-quiet-kinds'] = 's=board&v=j&look=quiet&kinds=1&chat=off';
states['look-quiet-replay'] = 's=board&v=j&look=quiet&replay=1&rt=1150';
states['j-kind-choice'] = 's=cards&v=j&m=study&t=choice';
states['j-kind-choice-ans'] = 's=cards&v=j&m=study&t=choice&ans=1';
states['j-kind-multi'] = 's=cards&v=j&m=study&t=multi';
states['j-kind-multi-ans'] = 's=cards&v=j&m=study&t=multi&ans=1';
states['j-kind-cloze'] = 's=cards&v=j&m=study&t=cloze';
states['j-kind-cloze-ans'] = 's=cards&v=j&m=study&t=cloze&ans=1';
states['j-kind-type'] = 's=cards&v=j&m=study&t=type';
states['j-kind-type-ans'] = 's=cards&v=j&m=study&t=type&ans=1';
states['j-kind-img'] = 's=cards&v=j&m=study&t=img';
states['j-new'] = 's=new&v=j';
states['j-far'] = 's=far&v=j';
states['j-far-z40'] = 's=far&v=j&z=.4';
states['j-far-z30'] = 's=far&v=j&z=.32';
states['j-far-z20'] = 's=far&v=j&z=.2';
const PORT = 8662;
const DBG = 9300 + Math.floor(Math.random() * 600);
const browser = ['C:/Program Files/Google/Chrome/Application/chrome.exe', 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'].find(existsSync);
const server = spawn(process.execPath, [fileURLToPath(new URL('./serve.mjs', import.meta.url))], { env: { ...process.env, PORT }, stdio: 'ignore' });
const chrome = spawn(browser, ['--headless=new', `--remote-debugging-port=${DBG}`, `--user-data-dir=${mkdtempSync(join(tmpdir(), 'v3-shot-'))}`, '--hide-scrollbars', '--no-first-run', 'about:blank'], { stdio: 'ignore' });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

let ws;
for (let i = 0; i < 50 && !ws; i++) {
  await wait(200);
  try {
    const page = (await (await fetch(`http://127.0.0.1:${DBG}/json/list`)).json()).find((p) => p.type === 'page');
    if (page) ws = new WebSocket(page.webSocketDebuggerUrl);
  } catch {}
}
await new Promise((r) => ws.addEventListener('open', r));
let seq = 0;
const pending = new Map();
ws.addEventListener('message', (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) pending.get(m.id)(m);
});
const send = (method, params = {}) => new Promise((r) => {
  const id = ++seq;
  pending.set(id, r);
  ws.send(JSON.stringify({ id, method, params }));
});
const evaluate = async (e) => (await send('Runtime.evaluate', { expression: e, returnByValue: true })).result?.result?.value;

for (const [w, h] of sizes) {
  await send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
  for (const [s, q] of Object.entries(states)) {
    if (only && !s.includes(only)) continue;
    await send('Page.navigate', { url: `http://localhost:${PORT}/v3.html?${q}` });
    await wait(300);
    for (let i = 0; i < 100 && !(await evaluate('document.body?.dataset.ready')); i++) await wait(100);
    await wait(200);
    const shot = await send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(join(out, `${w}x${h}-${s}.png`), Buffer.from(shot.result.data, 'base64'));
  }
}
ws.close();
chrome.kill();
server.kill();
