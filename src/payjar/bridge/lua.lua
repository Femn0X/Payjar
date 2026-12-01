-- Lua 5.3+ worker. dkjson is provisioned by PJPM with LuaRocks.
local root = arg[1]
local version = _VERSION:match("%d+%.%d+")
package.path = root.."/share/lua/"..version.."/?.lua;"..root.."/share/lua/"..version.."/?/init.lua;"..package.path
package.cpath = root.."/lib/lua/"..version.."/?.so;"..root.."/lib/lua/"..version.."/?.dll;"..package.cpath
local json = require("dkjson")
local wire = io.stdout
io.output(io.stderr)
print = function(...) local t={...}; for i=1,select("#",...) do if i>1 then io.stderr:write("\t") end; io.stderr:write(tostring(t[i])) end; io.stderr:write("\n") end
local objects, identities = {}, {}
local counter = 0
local function encode(v)
    local t = type(v)
    if v == nil then return json.null end
    if t == "string" or t == "boolean" then return v end
    if t == "number" then
        if math.type(v) == "integer" then return {int=tostring(v)} end
        if v ~= v or math.abs(v)==math.huge then error("nonfinite number") end
        return v
    end
    if not identities[v] then counter=counter+1; identities[v]=counter; objects[counter]=v end
    return {ref=identities[v]}
end
local function decode(v)
    if v == json.null then return nil end
    if type(v) ~= "table" then return v end
    if v.ref then return assert(objects[v.ref], "invalid handle") end
    if v.int then return assert(math.tointeger(v.int), "integer out of range") end
    local result = {}
    if v.map then for k,x in pairs(v.map) do result[k]=decode(x) end
    else for i,x in ipairs(v) do result[i]=decode(x) end end
    return result
end
local function call(f, args)
    local a = decode(args)
    return encode(f(table.unpack(a, 1, #args)))
end
local function execute(q)
    if q.op == "import" then return encode(require(q.module)) end
    local o = assert(objects[q.object], "invalid handle")
    if q.op == "get" then return encode(o[q.name]) end
    if q.op == "set" then o[q.name]=decode(q.value); return json.null end
    if q.op == "call" then return call(o,q.args) end
    if q.op == "member_call" then return call(o[q.name],q.args) end
    if q.op == "index" or q.op == "index_set" then
        local key=decode(q.key)
        if type(key)=="number" then key=key+1 end
        if q.op=="index" then return encode(o[key]) end
        o[key]=decode(q.value); return json.null
    end
    if q.op == "len" then return encode(#o) end
    if q.op == "display" then return tostring(o) end
    if q.op == "iter" then
        local f,s,k = ipairs(o)
        return encode(function() local v; k,v=f(s,k); return k~=nil,v end)
    end
    if q.op == "next" then local more,v=o(); if not more then return {done=true} end; return {done=false,value=encode(v)} end
    error("unknown bridge operation")
end
for line in io.lines() do
    local q, _, err = json.decode(line,1,json.null)
    if q and q.op=="shutdown" then break end
    local ok, result = pcall(function() if not q then error(err) end; return execute(q) end)
    local reply = {id=q and q.id or json.null}
    if ok then reply.result=result else reply.error=tostring(result) end
    wire:write("PJBRIDGE "..json.encode(reply).."\n"); wire:flush()
end
