// 本地静态服务器：浏览器不允许 file:// 页面加载 ES 模块和读 .toml，所以要从 http 打开。
// 用法：node serve.mjs，然后打开 http://localhost:8642
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('.', import.meta.url));
// 主题和 Rust 共用仓库里的 assets/：以 assets/ 开头的路径从仓库根目录读；docs/ 也是（对照页要读参考图）。
const repo = fileURLToPath(new URL('..', import.meta.url));
const types = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.toml': 'text/plain', '.css': 'text/css', '.png': 'image/png', '.jpg': 'image/jpeg', '.ttf': 'font/ttf' };
const port = Number(process.env.PORT ?? 8642);

createServer(async (req, res) => {
  const path = normalize(decodeURIComponent(new URL(req.url, 'http://x').pathname)).replace(/^([/\\])+/, '');
  try {
    if (path.includes('..')) throw 0;
    const file = path || 'index.html';
    const body = await readFile(join(/^(assets|docs)[/\\]/.test(file) ? repo : root, file));
    res.writeHead(200, { 'content-type': `${types[extname(file)] ?? 'application/octet-stream'}; charset=utf-8`, 'cache-control': 'no-store' });
    res.end(body);
  } catch {
    res.writeHead(404).end();
  }
}).listen(port, () => console.log(`http://localhost:${port}`));
