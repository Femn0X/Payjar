import { chromium } from 'playwright';
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
const files = new Map([
  ['/payjar_wasm.js', ['../pkg-web/payjar_wasm.js', 'text/javascript']],
  ['/payjar_wasm_bg.wasm', ['../pkg-web/payjar_wasm_bg.wasm', 'application/wasm']],
  ['/smoke.mjs', ['./smoke.mjs', 'text/javascript']],
  ['/hello.pj', ['../../../examples/hello.pj', 'text/plain']],
]);
const server = createServer(async (req, res) => {
  try {
    if (req.url === '/') {
      res.writeHead(200, {'Content-Type': 'text/html'});
      res.end('<!doctype html><title>Payjar WASM test</title>');
      return;
    }
    const asset = files.get(req.url);
    if (!asset) { res.writeHead(404); res.end(); return; }
    const data = await readFile(new URL(asset[0], import.meta.url));
    res.writeHead(200, {'Content-Type': asset[1], 'X-Content-Type-Options': 'nosniff'});
    res.end(data);
  } catch (error) {
    console.error('Test asset read failed', error);
    res.writeHead(500, {'Content-Type': 'text/plain; charset=utf-8', 'X-Content-Type-Options': 'nosniff'});
    res.end('Test asset read failed');
  }
});
await new Promise((resolve, reject) => {
  server.once('error', reject);
  server.listen(0, '127.0.0.1', resolve);
});
let browser;
try {
  browser = await chromium.launch({headless: true});
  const page = await browser.newPage();
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await page.evaluate(async () => {
    const { default: init, PayjarEngine } = await import('/payjar_wasm.js');
    const { smoke } = await import('/smoke.mjs');
    await init();
    const example = await fetch('/hello.pj');
    if (!example.ok) throw new Error('example failed to load');
    smoke(PayjarEngine, await example.text());
  });
  console.log('Payjar Chromium WASM execution, state and error recovery passed');
} finally {
  if (browser) await browser.close();
  await new Promise(resolve => server.close(resolve));
}
