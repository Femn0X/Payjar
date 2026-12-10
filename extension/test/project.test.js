'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const path = require('node:path');
const os = require('node:os');
const { within, findProjectRoot, commandArgs } = require('../project');
const manifest = require('../package.json');

test('manifest references existing language assets and a valid entry point', async () => {
    const root = path.join(__dirname, '..');
    for (const file of [manifest.main, ...manifest.contributes.languages.map(x => x.configuration), ...manifest.contributes.grammars.map(x => x.path)]) {
        assert.ok((await fs.stat(path.resolve(root, file))).isFile());
        if (file.endsWith('.json')) JSON.parse(await fs.readFile(path.resolve(root, file), 'utf8'));
    }
    assert.ok(manifest.contributes.languages[0].extensions.includes('.pj'));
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
