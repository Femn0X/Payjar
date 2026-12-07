# Project-local Ruby worker. Modules return an export object as their last expression.
require "json"

wire = STDOUT.dup
$stdout = STDERR
root = File.realpath(ARGV.fetch(0))
objects = {}
identities = {}
leases = Hash.new(0)
modules = {}
next_id = 0

encode = lambda do |v|
  case v
  when NilClass, TrueClass, FalseClass, String then v
  when Integer
    raise RangeError, "integer outside Payjar i64 range" unless (-2**63...2**63).cover?(v)
    {"int" => v.to_s}
  when Float
    raise RangeError, "non-finite number" unless v.finite?
    v
  else
    id = identities[v.object_id]
    unless id
      next_id += 1
      id = next_id
      identities[v.object_id] = id
      objects[id] = v
    end
    leases[id] += 1
    {"ref" => id}
  end
end

decode = lambda do |v|
  case v
  when Array then v.map { |x| decode.call(x) }
  when Hash
    if v.key?("ref")
      objects.fetch(v["ref"])
    elsif v.key?("int")
      n = Integer(v["int"], 10)
      raise RangeError, "integer outside Payjar i64 range" unless (-2**63...2**63).cover?(n)
      n
    elsif v.key?("map")
      v["map"].transform_values { |x| decode.call(x) }
    else
      raise ArgumentError, "invalid bridge value"
    end
  else v
  end
end

execute = lambda do |q|
  case q.fetch("op")
  when "import"
    name = q.fetch("module")
    raise ArgumentError, "invalid module name" unless /\A[A-Za-z0-9_-]+(?:\/[A-Za-z0-9_-]+)*\z/.match?(name)
    file = File.realpath(File.join(root, name + ".rb"))
    raise ArgumentError, "module escapes project runtime root" unless file.start_with?(root + File::SEPARATOR) && File.file?(file)
    unless modules.key?(file)
      # A separate binding prevents module-local variables leaking into another import.
      modules[file] = Object.new.instance_eval { eval(File.read(file, encoding: "UTF-8"), binding, file, 1) }
    end
    return encode.call(modules[file])
  when "release"
    q.fetch("objects").each do |id|
      next unless objects.key?(id)
      leases[id] -= 1
      next unless leases[id] <= 0
      identities.delete(objects.delete(id).object_id)
      leases.delete(id)
    end
    return nil
  end

  o = objects.fetch(q.fetch("object"))
  case q["op"]
  when "get"
    name = q.fetch("name")
    if o.is_a?(Module) && /\A[A-Z]\w*\z/.match?(name) && o.const_defined?(name, false)
      encode.call(o.const_get(name, false))
    elsif o.is_a?(Hash) && o.key?(name)
      encode.call(o[name])
    else
      encode.call(o.public_method(name))
    end
  when "set"
    o.public_send(q.fetch("name") + "=", decode.call(q.fetch("value")))
    nil
  when "call"
    args = decode.call(q.fetch("args"))
    encode.call(o.is_a?(Class) ? o.new(*args) : o.call(*args))
  when "member_call"
    encode.call(o.public_send(q.fetch("name"), *decode.call(q.fetch("args"))))
  when "index"
    encode.call(o[decode.call(q.fetch("key"))])
  when "index_set"
    o[decode.call(q.fetch("key"))] = decode.call(q.fetch("value"))
    nil
  when "len" then encode.call(o.size)
  when "display" then o.inspect
  when "iter" then encode.call(o.to_enum(:each))
  when "next"
    begin
      {"done" => false, "value" => encode.call(o.next)}
    rescue StopIteration
      {"done" => true}
    end
  else raise ArgumentError, "unknown bridge operation"
  end
end

STDIN.each_line do |line|
  q = {}
  begin
    q = JSON.parse(line)
    break if q["op"] == "shutdown"
    reply = {"id" => q["id"], "result" => execute.call(q)}
    payload = JSON.generate(reply)
  rescue StandardError, ScriptError => e
    payload = JSON.generate({"id" => q.is_a?(Hash) ? q["id"] : nil,
                             "error" => "#{e.class}: #{e.message}".encode("UTF-8", invalid: :replace, undef: :replace)})
  end
  wire.puts("PJBRIDGE " + payload)
  wire.flush
end
