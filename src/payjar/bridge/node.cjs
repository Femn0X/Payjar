// Persistent Node worker; keep ordinary console output off the protocol.
const path = require("node:path");
const {createRequire} = require("node:module");
const {pathToFileURL} = require("node:url");
const readline = require("node:readline");
const util = require("node:util");
// Rust canonicalize() returns verbatim paths on Windows. Node's module
// resolver expects ordinary drive or UNC paths, and otherwise can interpret
// the drive letter as a directory. Only translate at the Node boundary;
// the Rust host retains canonical-path containment checks.
function nodeModuleRoot(root, platform = process.platform) {
    if (platform !== "win32" || !root.startsWith("\\\\?\\")) return root;
    const rest = root.slice(4);
    if (/^UNC\\/i.test(rest)) return "\\\\" + rest.slice(4);
    if (/^[A-Za-z]:\\/.test(rest)) return rest;
    throw Error("unsupported Windows namespace for Node package root");
}

if (require.main !== module) {
    module.exports = {nodeModuleRoot};
    return;
}

const write = process.stdout.write.bind(process.stdout);
process.stdout.write = process.stderr.write.bind(process.stderr);
const load = createRequire(path.join(nodeModuleRoot(process.argv[2]), "package.json"));
const objects = new Map(), identities = new WeakMap();
let nextId = 1;
function encode(v) {
    if (v == null) return null;
    if (typeof v === "string" || typeof v === "boolean") return v;
    if (typeof v === "bigint" || (typeof v === "number" && Number.isSafeInteger(v))) {
        const n = BigInt(v);
        if (n < -(1n << 63n) || n >= (1n << 63n)) throw Error("integer outside Payjar i64 range");
        return {int: n.toString()};
    }
    if (typeof v === "number" && Number.isFinite(v)) return v;
    if (typeof v !== "object" && typeof v !== "function") throw Error("unsupported JavaScript value");
    if (!identities.has(v)) {
        identities.set(v, nextId);
        objects.set(nextId++, v);
    }
    return {ref: identities.get(v)};
}
function decode(v) {
    if (Array.isArray(v)) return v.map(decode);
    if (v && typeof v === "object") {
        if ("ref" in v) {
            if (!objects.has(v.ref)) throw Error("invalid remote handle");
            return objects.get(v.ref);
        }
        if ("int" in v) {
            const n = BigInt(v.int);
            return n >= BigInt(Number.MIN_SAFE_INTEGER) && n <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(n) : n;
        }
        if ("map" in v) return Object.fromEntries(Object.entries(v.map).map(([k,x]) => [k,decode(x)]));
        throw Error("invalid bridge value");
    }
    return v;
}
async function invoke(fn, receiver, args) {
    if (typeof fn !== "function") throw Error("value is not callable");
    if (/^class\s/.test(Function.prototype.toString.call(fn))) return Reflect.construct(fn, args);
    return await Reflect.apply(fn, receiver, args);
}
async function execute(q) {
    if (q.op === "import") {
        let v;
        try { v = load(q.module); }
        catch (e) {
            if (e.code !== "ERR_REQUIRE_ESM") throw e;
            v = await import(pathToFileURL(load.resolve(q.module)).href);
        }
        return encode(v);
    }
    if (!objects.has(q.object)) throw Error("invalid remote handle");
    const o = objects.get(q.object);
    switch (q.op) {
        case "get": {
            if (!(q.name in o)) throw Error("attribute not found: " + q.name);
            const v = o[q.name];
            // Retain class constructors; other extracted methods retain receiver.
            return encode(typeof v === "function" && !/^class\s/.test(Function.prototype.toString.call(v)) ? v.bind(o) : v);
        }
        case "set": if (!Reflect.set(o,q.name,decode(q.value))) throw Error("attribute is read-only"); return null;
        case "call": return encode(await invoke(o, undefined, decode(q.args)));
        case "member_call": return encode(await invoke(o[q.name], o, decode(q.args)));
        case "index": return encode(o[decode(q.key)]);
        case "index_set": if (!Reflect.set(o,decode(q.key),decode(q.value))) throw Error("index is read-only"); return null;
        case "iter": return encode(typeof o[Symbol.iterator] === "function" ? o[Symbol.iterator]() : Object.keys(o)[Symbol.iterator]());
        case "next": { const n = await o.next(); return n.done ? {done:true} : {done:false,value:encode(n.value)}; }
        case "len": return encode(o.length ?? o.size ?? Object.keys(o).length);
        case "display": return util.inspect(o, {depth: 4, maxArrayLength: 100, colors:false});
        default: throw Error("unknown bridge operation");
    }
}
(async () => {
    for await (const line of readline.createInterface({input:process.stdin, crlfDelay:Infinity})) {
        let q = {};
        let reply;
        try {
            q = JSON.parse(line);
            if (q.op === "shutdown") break;
            reply = {id:q.id,result:await execute(q)};
        } catch(e) { reply = {id:q.id,error:String(e)}; }
        write("PJBRIDGE " + JSON.stringify(reply) + "\n");
    }
    process.exit(0);
})().catch(e => { console.error(e); process.exit(1); });
