const test = require("node:test");
const assert = require("node:assert/strict");
const {nodeModuleRoot} = require("../src/payjar/bridge/node.cjs");

test("canonical Windows drive paths are compatible with Node resolution", () => {
    assert.equal(nodeModuleRoot("\\\\?\\C:\\Users\\runner\\package cache", "win32"),
                 "C:\\Users\\runner\\package cache");
    assert.equal(nodeModuleRoot("D:\\project\\node_modules", "win32"),
                 "D:\\project\\node_modules");
});

test("canonical Windows UNC paths retain server and share", () => {
    assert.equal(nodeModuleRoot("\\\\?\\UNC\\server\\share\\cache", "win32"),
                 "\\\\server\\share\\cache");
    assert.equal(nodeModuleRoot("\\\\server\\share\\cache", "win32"),
                 "\\\\server\\share\\cache");
});

test("POSIX paths remain untouched and other device namespaces fail clearly", () => {
    assert.equal(nodeModuleRoot("/tmp/project/node_modules", "linux"),
                 "/tmp/project/node_modules");
    assert.throws(() => nodeModuleRoot("\\\\?\\Volume{example}\\cache", "win32"),
                  /unsupported Windows namespace/);
});
