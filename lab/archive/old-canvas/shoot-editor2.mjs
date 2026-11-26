// 编辑页样张二（editor2.html）的截图：本地服务器 + 无头 Chrome / Edge（不开窗口），两种窗口 × 六个状态。
// 用法：node lab/shoot-editor2.mjs [输出目录]   默认 shots/editor-lab2。DevTools 协议走法同 shoot-refs.mjs。

import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const out = process.argv[2] ?? 'shots/editor-lab2';
mkdirSync(out, { recursive: true });
const sizes = [[1280, 800], [1920, 1080]];
// 名字 → 网址参数；-lower 是同一页往下翻，看下半截。
const states = { full: 's=full', 'full-lower': 's=full&y=620', half: 's=half', search: 's=search', settings: 's=settings', 'settings-lower': 's=settings&y=560' };
const PORT = 8661;
const DBG = 9300 + Math.floor(Math.random() * 600);
const browser = ['C:/Program Files/Google/Chrome/Application/chrome.exe', 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'].find(existsSync);
const server = spawn(process.execPath, [fileURLToPath(new URL('./serve.mjs', import.meta.url))], { env: { ...process.env, PORT }, stdio: 'ignore' });
const chrome = spawn(browser, ['--headless=new', `--remote-debugging-port=${DBG}`, `--user-data-dir=${mkdtempSync(join(tmpdir(), 'ed2-shot-'))}`, '--hide-scrollbars', '--no-first-run', 'about:blank'], { stdio: 'ignore' });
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
    await send('Page.navigate', { url: `http://localhost:${PORT}/editor2.html?${q}` });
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
