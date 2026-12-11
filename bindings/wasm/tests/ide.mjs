import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { chromium } from 'playwright';
import { fileURLToPath } from 'node:url';

const cwd = fileURLToPath(new URL('../../../react-ide/', import.meta.url));
const url = 'http://127.0.0.1:4173';
const server = spawn(process.execPath, ['node_modules/vite/bin/vite.js', 'preview', '--host', '127.0.0.1', '--port', '4173', '--strictPort'], { cwd, stdio: 'inherit' });
let browser;
let project;
try {
  for (let attempt = 0; ; attempt++) {
    try { if ((await fetch(url)).ok) break; } catch {}
    if (attempt === 99 || server.exitCode !== null) throw new Error('IDE preview did not start');
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  browser = await chromium.launch({headless: true});
  const page = await browser.newPage();
  // Privacy regression: ordinary Studio use must not contact a third party.
  const externalRequests = [];
  await page.context().route('**/*', route => {
    const target = new URL(route.request().url());
    if (target.origin === url || target.protocol === 'blob:' || target.protocol === 'data:') return route.continue();
    externalRequests.push(target.href);
    return route.abort();
  });
  await page.goto(url);
  await page.locator('.monaco-editor').first().waitFor({state:'visible'});
  await page.locator('.monaco-editor .view-lines').first().waitFor({state:'visible'});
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

  // First check the actual Rust loop grammar with a terminating program.
  await workspace({'main.pj':'public class main(@self) { let n:Int = 0; while (n < 3) { n = n + 1; } println(n); }'});
  await run.click();
  await terminal.getByText('3', {exact:true}).waitFor();

  // Match must work in the production WASM IDE, not just syntax highlighting.
  await workspace({'main.pj':'public class main(@self) { let x:Int = 2; let label:String = match x { 0 => "zero", 1 | 2 => "small", _ => "other", }; println(label); match x { 2 => { println("matched"); } _ => {} } }'});
  await run.click();
  await terminal.getByText('small', {exact:true}).waitFor();
  await terminal.getByText('matched', {exact:true}).waitFor();

  await workspace({'main.pj':'public class main(@self) { let a:String = "a"; let re:Int = -1; match a { "a" => re = 1, _ => re = 0, } println(re); a = "b"; match a { "a" => re = 1, _ => re = 0 } println(re); }'});
  await run.click();
  await terminal.getByText('1', {exact:true}).waitFor();
  await terminal.getByText('0', {exact:true}).waitFor();

  // Typed match initializers and conditional bindings use the shared WASM runtime.
  await workspace({'main.pj':'public class main(@self) { let re:Int = match 2 { 2 => 0, _ => 9 }; if (let x:Int == re) { println(x); } else { println("wrong"); } if (let text:String = re) { println("wrong"); } else if (let number:Int = re) { println("typed match"); } }'});
  await run.click();
  await terminal.getByText('0', {exact:true}).waitFor();
  await terminal.getByText('typed match', {exact:true}).waitFor();

  await workspace({'main.pj':'public class main(@self) { let re:Int = match 1 { _ => "wrong" }; }'});
  await run.click();
  await terminal.getByText('Execution failed', {exact:true}).waitFor();
  assert.match(await terminal.innerText(), /match result does not match declared type/);

  // An empty, valid loop runs until the real worker is terminated.
  await workspace({'main.pj':'public class main(@self) { while (1) {} }'});
  await run.click();
  const stop = page.getByRole('button', {name:'Stop', exact:true});
  await page.getByText('Executing main.pj with Rust WASM…', {exact:true}).waitFor();
  await stop.click();
  await terminal.getByText('Execution stopped.', {exact:true}).waitFor();

  await workspace({'main.pj':'public class main(@self) { println(42); }'});
  await run.click();
  await terminal.getByText('42', {exact:true}).waitFor();
  // Export a real installed pjpm dependency and open that bundle in Studio.
  project = mkdtempSync(join(tmpdir(), 'payjar-ide-bundle-'));
  mkdirSync(join(project, 'src'));
  writeFileSync(join(project, 'src/main.pj'), 'import Demo; public class main(@self) { println(answer()); }');
  const installed = join(project, '.pjpm/packages/Demo/1.0.0');
  mkdirSync(installed, {recursive:true});
  writeFileSync(join(installed, 'init.pj'), 'package Demo; func answer() -> Int { return 73; }');
  const record = {name:'Demo', version:'1.0.0', commit:'a'.repeat(40), path:'Demo', sha256:'b'.repeat(64)};
  writeFileSync(join(installed, '.pjpm-source.json'), JSON.stringify(record));
  writeFileSync(join(project, 'pjpm.lock'), JSON.stringify({lock_version:1, packages:[record], project_dependencies:{Demo:'1.0.0'}}));
  writeFileSync(join(project, 'config.toml'), '[dependencies]\nDemo="1.0.0"\n');
  execFileSync('python3', [fileURLToPath(new URL('../../../pjpm.py', import.meta.url)), 'export-workspace', 'src/main.pj', '-o', 'bundle.json'], {cwd:project, stdio:'inherit'});
  await page.locator('#workspace-import').setInputFiles(join(project, 'bundle.json'));
  // Wait for persistent UI state, not the transient autosave notification.
  await page.locator('.breadcrumbs strong').filter({hasText: /^src\/main\.pj$/}).waitFor();
  await page.locator('button[title="Demo/init.pj"]').waitFor();
  await run.click();
  await terminal.getByText('73', {exact:true}).waitFor();
  // Delete every local source file, including the last one, without restoring
  // the starter workspace on reload. Confirm the bundled policy is available.
  page.once('dialog', dialog => dialog.accept());
  await page.getByRole('button', {name:'Delete local workspace'}).click();
  await page.waitForFunction(() => localStorage.getItem('payjar-ide-workspace-v1') === '{}');
  await page.reload();
  await page.getByText('Create or import a file to start coding.').waitFor();
  assert.equal(await page.evaluate(() => localStorage.getItem('payjar-ide-workspace-v1')), '{}');
  await page.getByRole('link', {name:'Privacy policy / Datenschutzerklärung'}).click();
  await page.getByRole('heading', {name:'Datenschutzerklärung / Privacy policy'}).waitFor();
  assert.deepEqual(externalRequests, [], 'Studio made third-party requests');
  console.log('Production IDE runtime, local Monaco, privacy, workspace deletion and pjpm bundle passed');
} finally {
  if (browser) await browser.close();
  server.kill();
  if (project) rmSync(project, {recursive:true, force:true});
}
