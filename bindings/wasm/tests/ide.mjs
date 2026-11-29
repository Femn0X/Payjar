import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { chromium } from 'playwright';
import { fileURLToPath } from 'node:url';

const cwd = fileURLToPath(new URL('../../../react-ide/', import.meta.url));
const url = 'http://127.0.0.1:4173';
const server = spawn(process.execPath, ['node_modules/vite/bin/vite.js', 'preview', '--host', '127.0.0.1', '--port', '4173', '--strictPort'], { cwd, stdio: 'inherit' });
let browser;
try {
  for (let attempt = 0; ; attempt++) {
    try { if ((await fetch(url)).ok) break; } catch {}
    if (attempt === 99 || server.exitCode !== null) throw new Error('IDE preview did not start');
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  browser = await chromium.launch({headless: true});
  const page = await browser.newPage();
  // Monaco may use a CDN; runtime tests must not rely on external assets.
  await page.route('**/*', route => route.request().url().startsWith(url) ? route.continue() : route.abort());
  await page.goto(url);
  const run = page.getByRole('button', {name:'Run Code', exact:false});
  const terminal = page.getByRole('log');
  await run.click();
  await terminal.getByText('Hello, World!', {exact:true}).waitFor();
  await terminal.getByText('6 squared is 36', {exact:true}).waitFor();

  async function workspace(files) {
    await page.evaluate(files => localStorage.setItem('payjar-ide-workspace-v1', JSON.stringify(files)), files);
    await page.reload();
    await run.waitFor();
  }
  await workspace({'main.pj':'public class main(@self) { println(readln("Name: ")); println(math.sum(9007199254740993, 1)); }'});
  await page.getByRole('textbox', {name:'Program input'}).fill('Ada');
  await run.click();
  await terminal.getByText('Name: Ada', {exact:true}).waitFor();
  await terminal.getByText('9007199254740994', {exact:true}).waitFor();

  await workspace({'main.pj':'import "../bad.pj"; public class main(@self) {}'});
  await run.click();
  await terminal.getByText('Execution failed', {exact:true}).waitFor();
  assert.match(await terminal.innerText(), /escapes workspace root/);

  await workspace({'main.pj':'public class main(@self) { while 1 { pass; } }'});
  await run.click();
  const stop = page.getByRole('button', {name:'Stop', exact:true});
  await stop.waitFor();
  await stop.click();
  await terminal.getByText('Execution stopped.', {exact:true}).waitFor();

  await workspace({'main.pj':'public class main(@self) { println(42); }'});
  await run.click();
  await terminal.getByText('42', {exact:true}).waitFor();
  console.log('Production IDE Rust WASM workspace, input, errors, cancellation and recovery passed');
} finally {
  if (browser) await browser.close();
  server.kill();
}
