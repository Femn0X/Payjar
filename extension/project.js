'use strict';
const fs = require('node:fs/promises');
const path = require('node:path');

function within(root, candidate) {
    const relative = path.relative(root, candidate);
    return relative === '' || (!path.isAbsolute(relative) && relative !== '..' && !relative.startsWith('..' + path.sep));
}

async function findProjectRoot(start, boundary) {
    let dir = path.resolve(start);
    boundary = path.resolve(boundary);
    while (within(boundary, dir)) {
        try {
            if ((await fs.stat(path.join(dir, 'config.toml'))).isFile()) return dir;
        } catch (error) {
            if (error.code !== 'ENOENT' && error.code !== 'ENOTDIR') throw error;
        }
        const parent = path.dirname(dir);
        if (parent === dir || dir === boundary) break;
        dir = parent;
    }
    return undefined;
}

function commandArgs(command, target) {
    if (!['run', 'check', 'build', 'test', 'cli'].includes(command)) throw new Error('Unsupported Payjar command');
    if (target === undefined) return [command];
    if (command !== 'run' || !/^[A-Za-z0-9_-]+$/.test(target)) throw new Error('Invalid binary target');
    return [command, '--bin', target];
}

// Discover only native Payjar binaries; never run a command to probe it.
async function executableInfo(file, platform = process.platform) {
    try {
        const stat = await fs.stat(file);
        if (!stat.isFile()) return undefined;
        if (platform !== 'win32') await fs.access(file, require('node:fs').constants.X_OK);
        return stat;
    } catch (error) {
        if (['ENOENT', 'ENOTDIR', 'EACCES', 'EPERM'].includes(error.code)) return undefined;
        throw error;
    }
}

async function isPayjarCargoRoot(dir) {
    try {
        const content = await fs.readFile(path.join(dir, 'Cargo.toml'), 'utf8');
        const packageTable = content.match(/^\s*\[package\]\s*(?:#.*)?\r?\n([\s\S]*?)(?=^\s*\[|(?![\s\S]))/m);
        return !!packageTable && /^\s*name\s*=\s*["']Payjar["']\s*(?:#.*)?$/mi.test(packageTable[1]);
    } catch (error) {
        if (['ENOENT', 'ENOTDIR'].includes(error.code)) return false;
        throw error;
    }
}

async function findExecutable({ configured = '', start, boundary, env = process.env, platform = process.platform }) {
    configured = configured.trim();
    if (configured) return configured;
    const suffix = platform === 'win32' ? '.exe' : '';
    let dir = path.resolve(start);
    boundary = path.resolve(boundary);
    while (within(boundary, dir)) {
        if (await isPayjarCargoRoot(dir)) {
            const candidates = [];
            // Prefer the most recently built executable if both profiles exist.
            for (const profile of ['debug', 'release']) {
                const file = path.join(dir, 'target', profile, 'Payjar' + suffix);
                const stat = await executableInfo(file, platform);
                if (stat) candidates.push({ file, modified: stat.mtimeMs });
            }
            candidates.sort((a, b) => b.modified - a.modified);
            if (candidates.length) return candidates[0].file;
        }
        const parent = path.dirname(dir);
        if (parent === dir || dir === boundary) break;
        dir = parent;
    }
    const pathValue = Object.entries(env).find(([key]) => key.toLowerCase() === 'path')?.[1] || '';
    // Ignore relative PATH entries, including the empty entry (current directory).
    for (const directory of pathValue.split(path.delimiter)) {
        if (!path.isAbsolute(directory)) continue;
        for (const name of ['Payjar', 'PJC']) {
            const file = path.join(directory, name + suffix);
            if (await executableInfo(file, platform)) return file;
        }
    }
    return undefined;
}

module.exports = { within, findProjectRoot, commandArgs, findExecutable };
