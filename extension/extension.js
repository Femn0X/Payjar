'use strict';
const vscode = require('vscode');
const path = require('node:path');
const { within, findProjectRoot, commandArgs, findExecutable } = require('./project');

async function selectContext() {
    const document = vscode.window.activeTextEditor?.document;
    const active = document && vscode.workspace.getWorkspaceFolder(document.uri);
    if (active) return { folder: active, start: path.dirname(document.uri.fsPath) };
    const folders = vscode.workspace.workspaceFolders || [];
    if (!folders.length) return undefined;
    const folder = folders.length === 1 ? folders[0] : await vscode.window.showWorkspaceFolderPick();
    return folder && { folder, start: folder.uri.fsPath };
}

async function saveProject(root) {
    const dirty = vscode.workspace.textDocuments.filter(doc =>
        doc.isDirty && !doc.isUntitled && within(root, doc.uri.fsPath));
    if (!dirty.length) return true;
    const choice = await vscode.window.showWarningMessage(
        'Save modified project files before running Payjar?', { modal: true }, 'Save and Continue');
    if (choice !== 'Save and Continue') return false;
    for (const doc of dirty) if (!(await doc.save())) return false;
    return true;
}

async function execute(command, named = false) {
    if (!vscode.workspace.isTrusted) {
        vscode.window.showWarningMessage('Trust this workspace before executing Payjar commands.');
        return;
    }
    const selected = await selectContext();
    if (!selected) {
        if (!vscode.workspace.workspaceFolders?.length) vscode.window.showWarningMessage('Open a Payjar project folder first.');
        return;
    }
    const { folder, start } = selected;
    const root = command === 'cli' ? folder.uri.fsPath : await findProjectRoot(start, folder.uri.fsPath);
    if (!root) {
        vscode.window.showWarningMessage('No config.toml found in this workspace. Open a Payjar project or initialize one with PJC init.');
        return;
    }
    let target;
    if (named) {
        target = await vscode.window.showInputBox({
            prompt: 'Enter the binary target name from config.toml',
            validateInput: value => /^[A-Za-z0-9_-]+$/.test(value) ? undefined : 'Use letters, digits, underscores or hyphens.'
        });
        if (target === undefined) return;
    }
    if (command !== 'cli' && !(await saveProject(root))) return;
    const configured = vscode.workspace.getConfiguration('payjar', folder.uri).get('executable', '');
    const executable = await findExecutable({ configured, start: command === 'cli' ? start : root, boundary: folder.uri.fsPath });
    if (!executable) {
        vscode.window.showErrorMessage('Payjar CLI not found. Run cargo build in the Payjar source checkout, install Payjar/PJC on PATH, or set payjar.executable to a downloaded binary.');
        return;
    }
    const args = commandArgs(command, target);
    // ProcessExecution passes arguments separately, not through a shell.
    const task = new vscode.Task(
        { type: 'payjar', command, ...(target ? { target } : {}) },
        folder, 'Payjar ' + args.join(' '), 'Payjar',
        new vscode.ProcessExecution(executable, args, { cwd: root }), []);
    task.presentationOptions = { reveal: vscode.TaskRevealKind.Always, panel: vscode.TaskPanelKind.Dedicated, clear: true };
    await vscode.tasks.executeTask(task);
}

function activate(context) {
    const commands = {
        runCode: ['run'], checkProject: ['check'], buildProject: ['build'],
        testProject: ['test'], runTarget: ['run', true], repl: ['cli']
    };
    for (const [id, args] of Object.entries(commands)) {
        context.subscriptions.push(vscode.commands.registerCommand('payjar.' + id, async () => {
            try { await execute(...args); }
            catch (error) { vscode.window.showErrorMessage('Payjar: ' + (error.message || String(error))); }
        }));
    }
}
module.exports = { activate };
