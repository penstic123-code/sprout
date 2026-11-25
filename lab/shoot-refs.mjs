// 对照页的截图：起本地服务器 + 无头 Chrome / Edge（不开窗口），每种窗口宽度截整页和四块样张各一张。
// 用法：node lab/shoot-refs.mjs <输出目录> [宽度,宽度]   默认 1280,1920。
// DevTools 协议的走法同 shoot-space.mjs（只用 Node 自带的 WebSocket，不装包）。

import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const out = process.argv[2] ?? 'shots/sketch/tmp';
const widths = (process.argv[3] ?? '1280,1920').split(',').map(Number);
mkdirSync(out, { recursive: true });
const PORT = 8660;
const DBG = 9300 + Math.floor(Math.random() * 600);
const browser = ['C:/Program Files/Google/Chrome/Application/chrome.exe', 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'].find(existsSync);
const server = spawn(process.execPath, [fileURLToPath(new URL('./serve.mjs', import.meta.url))], { env: { ...process.env, PORT }, stdio: 'ignore' });
const chrome = spawn(browser, ['--headless=new', `--remote-debugging-port=${DBG}`, `--user-data-dir=${mkdtempSync(join(tmpdir(), 'refs-shot-'))}`, '--hide-scrollbars', '--no-first-run', 'about:blank'], { stdio: 'ignore' });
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
const evaluate = async (e) => (await send('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true })).result?.result?.value;
const png = (name, data) => writeFileSync(join(out, `${name}.png`), Buffer.from(data, 'base64'));

for (const w of widths) {
  await send('Emulation.setDeviceMetricsOverride', { width: w, height: 900, deviceScaleFactor: 1, mobile: false });
  await send('Page.navigate', { url: `http://localhost:${PORT}/compare-refs.html` });
  for (let i = 0; i < 100 && !(await evaluate('document.body?.dataset.ready')); i++) await wait(150);
  const err = await evaluate('window.__err');
  if (err) console.log(err);
  await wait(300);
  const H = await evaluate('document.documentElement.scrollHeight');
  png(`page-${w}`, (await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { x: 0, y: 0, width: w, height: H, scale: 1 } })).result.data);
  for (const id of ['a', 'b', 'c', 'd']) {
    const r = await evaluate(`(() => { const b = document.getElementById('${id}').getBoundingClientRect(); return { x: b.x, y: b.y + scrollY, width: b.width, height: b.height }; })()`);
    png(`${id}-${w}`, (await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { ...r, scale: 1 } })).result.data);
  }
  // 看细节用：REFS_ZOOM="a,0,0,500,300" 把第 a 块"我们的"样张左上 500×300 放大两倍另存一张。
  if (process.env.REFS_ZOOM) {
    const [id, x, y, cw, ch] = process.env.REFS_ZOOM.split(',');
    const r = await evaluate(`(() => { const b = document.querySelector('#${id} .ours').getBoundingClientRect(); return { x: b.x, y: b.y + scrollY }; })()`);
    png(`zoom-${id}-${w}`, (await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { x: r.x + +x, y: r.y + +y, width: +cw, height: +ch, scale: 2 } })).result.data);
  }
  console.log('shot', w);
}
ws.close();
chrome.kill();
server.kill();
process.exit(0);
