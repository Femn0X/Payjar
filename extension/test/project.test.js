'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const path = require('node:path');
const os = require('node:os');
const { within, findProjectRoot, commandArgs, findExecutable } = require('../project');
const manifest = require('../package.json');

test('manifest references existing language assets and a valid entry point', async () => {
    const root = path.join(__dirname, '..');
    for (const file of [manifest.main, manifest.icon, ...manifest.contributes.languages.flatMap(x => [x.configuration, x.icon.light, x.icon.dark]), ...manifest.contributes.grammars.map(x => x.path)]) {
        assert.ok((await fs.stat(path.resolve(root, file))).isFile());
        if (file.endsWith('.json')) JSON.parse(await fs.readFile(path.resolve(root, file), 'utf8'));
    }
    assert.ok(manifest.contributes.languages[0].extensions.includes('.pj'));
    assert.ok(manifest.contributes.snippets.some(x => x.language === 'payjar'));
    const snippets = JSON.parse(await fs.readFile(path.join(root, 'snippets/payjar.json'), 'utf8'));
    assert.ok(snippets['Payjar entry point']);
    assert.ok(manifest.contributes.commands.some(x => x.command === 'payjar.testProject'));
    const png = await fs.readFile(path.join(root, manifest.icon));
    assert.deepEqual([...png.subarray(0, 8)], [137, 80, 78, 71, 13, 10, 26, 10]);
    assert.ok(png.readUInt32BE(16) >= 128 && png.readUInt32BE(20) >= 128);
    const grammar = require('../payjar.tmLanguage.json');
    const words = grammar.repository.keywords.patterns.map(x => new RegExp(x.match));
    for (const word of ['async', 'await', 'try', 'except', 'finally', 'throw', 'break', 'continue']) {
        assert.ok(words.some(pattern => pattern.test(word)), word);
    }
    assert.ok(new RegExp(grammar.repository.types.match).test('Complex'));
});

test('project lookup finds nearest config and stays inside workspace', async () => {
    const temp = await fs.mkdtemp(path.join(os.tmpdir(), 'payjar-extension-'));
    try {
        const workspace = path.join(temp, 'workspace');
        const project = path.join(workspace, 'project');
        const src = path.join(project, 'src');
        await fs.mkdir(src, { recursive: true });
        await fs.writeFile(path.join(temp, 'config.toml'), '');
        assert.equal(await findProjectRoot(src, workspace), undefined);
        await fs.writeFile(path.join(workspace, 'config.toml'), '');
        assert.equal(await findProjectRoot(src, workspace), workspace);
        await fs.writeFile(path.join(project, 'config.toml'), '');
        assert.equal(await findProjectRoot(src, workspace), project);
        assert.equal(within(workspace, path.join(temp, 'workspace-other')), false);
    } finally { await fs.rm(temp, { recursive: true, force: true }); }
});

test('native CLI commands have separate validated arguments', () => {
    for (const command of ['run', 'check', 'build', 'test', 'cli']) assert.deepEqual(commandArgs(command), [command]);
    assert.deepEqual(commandArgs('run', 'my-app'), ['run', '--bin', 'my-app']);
    assert.throws(() => commandArgs('run', 'app; other'));
    assert.throws(() => commandArgs('check', 'app'));
    assert.throws(() => commandArgs('unknown'));
});

test('finds Cargo debug/release binaries, respects overrides and falls back to PATH', async () => {
    const temp = await fs.mkdtemp(path.join(os.tmpdir(), 'payjar-cli-'));
    try {
        const workspace = path.join(temp, 'workspace with spaces');
        const checkout = path.join(workspace, 'Payjar');
        const nested = path.join(checkout, 'examples');
        const binDir = path.join(temp, 'bin');
        const suffix = process.platform === 'win32' ? '.exe' : '';
        const name = 'Payjar' + suffix;
        await fs.mkdir(nested, { recursive: true });
        await fs.mkdir(binDir);
        const opts = { start: nested, boundary: workspace, env: { PATH: binDir } };
        assert.equal(await findExecutable(opts), undefined);
        assert.equal(await findExecutable({ ...opts, configured: 'custom-pjc' }), 'custom-pjc');
        const installed = path.join(binDir, 'PJC' + suffix);
        await fs.writeFile(installed, '', { mode: 0o755 });
        assert.equal(await findExecutable(opts), installed);
        await fs.writeFile(path.join(checkout, 'Cargo.toml'), '[package]\nname = "Payjar"\nversion = "1.0.0"\n[dependencies]\n');
        const debug = path.join(checkout, 'target', 'debug', name);
        const release = path.join(checkout, 'target', 'release', name);
        await fs.mkdir(path.dirname(debug), { recursive: true });
        await fs.mkdir(path.dirname(release), { recursive: true });
        await fs.writeFile(debug, '', { mode: 0o755 });
        assert.equal(await findExecutable(opts), debug);
        await fs.writeFile(release, '', { mode: 0o755 });
        await fs.utimes(debug, new Date(1000), new Date(1000));
        await fs.utimes(release, new Date(2000), new Date(2000));
        assert.equal(await findExecutable(opts), release);
        assert.equal(await findExecutable({ ...opts, boundary: nested }), installed);
        await fs.writeFile(path.join(checkout, 'Cargo.toml'), '[package]\nname = "Other"\n');
        assert.equal(await findExecutable(opts), installed);
    } finally { await fs.rm(temp, { recursive: true, force: true }); }
});
