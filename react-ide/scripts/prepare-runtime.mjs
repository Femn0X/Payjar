import { cp, mkdir, rm, access } from 'node:fs/promises'

const source = new URL('../../bindings/wasm/dist-npm/', import.meta.url)
const target = new URL('../src/generated/payjar-sdk/', import.meta.url)
try {
  await access(new URL('pkg-web/payjar_wasm_bg.wasm', source))
} catch {
  throw new Error('Build the real WASM SDK first; see react-ide/README.md. No fallback interpreter is provided.')
}
await rm(target, { recursive: true, force: true })
await mkdir(target, { recursive: true })
for (const name of ['browser.js', 'engine.js', 'index.d.ts', 'pkg-web']) {
  await cp(new URL(name, source), new URL(name, target), { recursive: true })
}
await cp(new URL('index.d.ts', source), new URL('browser.d.ts', target))
console.log('Prepared Payjar Rust WASM runtime for Vite')
