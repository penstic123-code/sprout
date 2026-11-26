// 纸张质感研究页（paper.html）的截图：本地服务器 + 无头 Chrome / Edge（不开窗口）。
// 用法：node lab/shoot-paper.mjs [输出文件] [页面] [宽] [高]   默认 lab/out/paper/paper.png、paper.html、1630×975。
// 别的单页对照（如 fonts-compare.html）也用它拍。DevTools 协议走法同 shoot-v3.mjs。

import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const out = process.argv[2] ?? 'lab/out/paper/paper.png';
const pageName = process.argv[3] ?? 'paper.html';
const W = Number(process.argv[4] ?? 1630), Hh = Number(process.argv[5] ?? 975);
mkdirSync(dirname(out), { recursive: true });
const PORT = 8663;
const DBG = 9300 + Math.floor(Math.random() * 600);
const browser = ['C:/Program Files/Google/Chrome/Application/chrome.exe', 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'].find(existsSync);
const server = spawn(process.execPath, [fileURLToPath(new URL('./serve.mjs', import.meta.url))], { env: { ...process.env, PORT }, stdio: 'ignore' });
const chrome = spawn(browser, ['--headless=new', `--remote-debugging-port=${DBG}`, `--user-data-dir=${mkdtempSync(join(tmpdir(), 'paper-shot-'))}`, '--hide-scrollbars', '--no-first-run', 'about:blank'], { stdio: 'ignore' });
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

await send('Emulation.setDeviceMetricsOverride', { width: W, height: Hh, deviceScaleFactor: 1, mobile: false });
await send('Page.navigate', { url: `http://localhost:${PORT}/${pageName}` });
await wait(300);
for (let i = 0; i < 100 && !(await evaluate('document.body?.dataset.ready')); i++) await wait(100);
await wait(300);
const shot = await send('Page.captureScreenshot', { format: 'png' });
writeFileSync(out, Buffer.from(shot.result.data, 'base64'));
ws.close();
chrome.kill();
server.kill();
