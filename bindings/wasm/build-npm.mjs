import { cp, mkdir, readFile, writeFile, rm } from 'node:fs/promises';
const root = new URL('./', import.meta.url);
const dist = new URL('dist-npm/', root);
await rm(dist, { recursive: true, force: true });
await mkdir(dist, { recursive: true });
await cp(new URL('npm/', root), dist, { recursive: true });
await cp(new URL('../../LICENSE', root), new URL('LICENSE', dist));
for (const [target, type] of [['pkg-web', 'module'], ['pkg-node', 'commonjs']]) {
  const destination = new URL(target + '/', dist);
  await mkdir(destination, { recursive: true });
  for (const name of ['payjar_wasm.js', 'payjar_wasm.d.ts', 'payjar_wasm_bg.wasm', 'payjar_wasm_bg.wasm.d.ts']) {
    await cp(new URL(target + '/' + name, root), new URL(name, destination));
  }
  // Generated Node glue is CommonJS even though the public API is ESM.
  await writeFile(new URL('package.json', destination), JSON.stringify({ type }));
}
const manifest = JSON.parse(await readFile(new URL('package.json', dist), 'utf8'));
console.log('Prepared private package', manifest.name, manifest.version);
