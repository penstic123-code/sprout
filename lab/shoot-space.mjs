// 嵌套空间样张的截图：起本地服务器 + 无头 Chrome（不开窗口），按场景调 window.lab 摆好再截图。
// 用法：node lab/shoot-space.mjs <输出目录>   需要本机装了 Chrome 或 Edge。
// 只用 Node 自带的 WebSocket 走 DevTools 协议，不装任何包。

import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const out = process.argv[2] ?? 'shots/space-lab';
mkdirSync(out, { recursive: true });
const PORT = 8650;
const DBG = 9300 + Math.floor(Math.random() * 600); // 每次换一个口子：上一次的浏览器可能还没退干净
const browser = ['C:/Program Files/Google/Chrome/Application/chrome.exe', 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'].find(existsSync);
const server = spawn(process.execPath, [fileURLToPath(new URL('./serve.mjs', import.meta.url))], { env: { ...process.env, PORT }, stdio: 'ignore' });
const chrome = spawn(browser, ['--headless=new', `--remote-debugging-port=${DBG}`, `--user-data-dir=${mkdtempSync(join(tmpdir(), 'space-shot-'))}`, '--hide-scrollbars', '--no-first-run', '--enable-gpu', '--use-angle=d3d11', '--ignore-gpu-blocklist', 'about:blank'], { stdio: 'ignore' });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

let ws;
for (let i = 0; i < 50 && !ws; i++) {
  await wait(200);
  try {
    const pages = await (await fetch(`http://127.0.0.1:${DBG}/json/list`)).json();
    const page = pages.find((p) => p.type === 'page');
    if (page) ws = new WebSocket(page.webSocketDebuggerUrl);
  } catch {}
}
await new Promise((r) => ws.addEventListener('open', r));
let seq = 0;
const pending = new Map();
ws.addEventListener('message', (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) pending.get(msg.id)(msg);
});
const send = (method, params = {}) => new Promise((r) => {
  const id = ++seq;
  pending.set(id, r);
  ws.send(JSON.stringify({ id, method, params }));
});
const evaluate = async (expr) => (await send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true })).result?.result?.value;
const settle = async () => {
  for (let i = 0; i < 100; i++) {
    await wait(120);
    if (await evaluate('window.lab?.ready()')) break;
  }
  await wait(250);
};
// 排查用：SPACE_EVAL 设成一段表达式时，每个场景只打印它的值，不截图。
const probe = process.env.SPACE_EVAL;
const only = process.env.SPACE_ONLY;
const shot = async (name, ms) => {
  if (ms) await wait(ms);
  else await settle();
  if (probe) return console.log(name, JSON.stringify(await evaluate(probe)));
  const { result } = await send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(join(out, `${name}.png`), Buffer.from(result.data, 'base64'));
  console.log(name);
};

// 场景：[名字, 摆放的脚本]。脚本在页面里跑，lab 是 main.js 暴露的接口。
const P = (name) => `lab.find(${JSON.stringify(name)})`;
const OPEN = (name, f) => `{ const id = ${P(name)}; const s = lab.app.space.xf('', id).s; lab.centreOn(id, ${f} * lab.settings.readable / (lab.app.space.fontIn(id) * s)); }`;
const scenes = [
  ['1-overview-B', `lab.look('B')`],
  ['2-overview-A', `lab.look('A')`],
  ['3-zoom-closed', OPEN('投资理财', 0.8)],
  ['4-zoom-open', OPEN('投资理财', 1.3)],
  // 展开动画进行到一半（散开中）：动画放慢，不等静止就截。
  ['5-opening', `lab.settings.anim = 3000; ${OPEN('投资理财', 1.3)}`, 1500],
  ['6-inside-L1', `lab.enter(${P('资产配置')})`],
  ['7-inside-leaf', `lab.enter(lab.app.m.nodes.get(${P('资产配置')}).children.find(c => lab.app.m.nodes.get(c).children?.length > 5))`],
  ['8-proposal', `lab.enter(lab.app.m.proposals[0].parent)`],
  ['9-tree', `lab.enter(${P('投资理财')}); lab.view('tree')`],
  ['10-tree-L1', `lab.view('tree'); lab.enter(${P('资产配置')})`],
  // 随意连线和批注：连两张卡、给一条线写一句，悬停显出四个连接点。
  ['11-connect-note', `{ const leaf = lab.app.m.proposals[1].parent; lab.enter(leaf); const k = lab.app.m.nodes.get(leaf).children;
    const r = (id) => lab.app.space.frameItems(false).map.get(id).rect; const near = k.filter((c) => c !== k[3]).sort((a, b) => Math.hypot(r(a).x - r(k[3]).x, r(a).y - r(k[3]).y) - Math.hypot(r(b).x - r(k[3]).x, r(b).y - r(k[3]).y))[0]; lab.app.connect(k[3], near); lab.app.m.edges.at(-1).note = '其实是一回事'; lab.app.hover = k[3]; lab.centreOn(k[3], 1.4); }`],
  // 确认提议后：那几张卡收进一个新框（框里的新枢纽卡）。
  ['12-accepted', `{ const p = lab.app.m.proposals[0]; lab.enter(p.parent); lab.app.decide(p, true); lab.app.fitAll(); }`],
];

for (const [w, h] of process.env.SPACE_SIZE ? [process.env.SPACE_SIZE.split('x').map(Number)] : [[1280, 800], [1920, 1080]]) {
  await send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
  for (const [name, js, ms] of scenes) {
    if (only && !name.startsWith(only)) continue;
    await send('Page.navigate', { url: `http://localhost:${PORT}/space.html` });
    await settle();
    await evaluate(`lab.settings.anim = 0; ${js}`);
    await shot(`${name}-${w}`, ms);
  }
}
ws.close();
chrome.kill();
server.kill();
process.exit(0);
