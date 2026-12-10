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

module.exports = { within, findProjectRoot, commandArgs };
