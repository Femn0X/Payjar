<?php
// Project-local PHP 8.1+ worker. Modules return an object, closure or array.
declare(strict_types=1);
ob_start(static function (string $output): string {
    fwrite(STDERR, $output);
    return '';
}, 1);

$root = realpath($argv[1]);
if ($root === false) {
    throw new RuntimeException('Invalid runtime root');
}

// PHP arrays have value semantics; a wrapper gives a returned array its own
// mutable bridge handle. Passing it to a PHP function passes an array value.
final class PayjarBridgeArray extends ArrayObject {}

final class PayjarBridge {
    private array $objects = [];
    private array $identities = [];
    private array $leases = [];
    private array $modules = [];
    private int $nextId = 0;

    public function __construct(private string $root) {}

    private function encode(mixed $v): mixed {
        if ($v === null || is_bool($v) || is_string($v)) return $v;
        if (is_int($v)) return ['int' => (string)$v];
        if (is_float($v)) {
            if (!is_finite($v)) throw new RangeException('non-finite number');
            return $v;
        }
        if (is_array($v)) $v = new PayjarBridgeArray($v);
        if (!is_object($v)) throw new InvalidArgumentException('unsupported PHP value');
        $identity = spl_object_id($v);
        if (!isset($this->identities[$identity])) {
            $id = ++$this->nextId;
            $this->identities[$identity] = $id;
            $this->objects[$id] = $v;
            $this->leases[$id] = 0;
        }
        $id = $this->identities[$identity];
        ++$this->leases[$id];
        return ['ref' => $id];
    }

    private function object(int $id): object {
        return $this->objects[$id] ?? throw new InvalidArgumentException('invalid remote handle');
    }

    private function decode(mixed $v): mixed {
        if (is_array($v)) return array_map(fn($x) => $this->decode($x), $v);
        if ($v instanceof stdClass) {
            if (isset($v->ref)) {
                $o = $this->object($v->ref);
                return $o instanceof PayjarBridgeArray ? $o->getArrayCopy() : $o;
            }
            if (isset($v->int)) {
                $n = filter_var($v->int, FILTER_VALIDATE_INT);
                if ($n === false) throw new RangeException('integer outside PHP integer range');
                return $n;
            }
            if (isset($v->map) && $v->map instanceof stdClass) {
                return array_map(fn($x) => $this->decode($x), (array)$v->map);
            }
            throw new InvalidArgumentException('invalid bridge value');
        }
        return $v;
    }

    private function member(object $o, string $name): mixed {
        if ($o instanceof PayjarBridgeArray && $o->offsetExists($name)) return $o[$name];
        if (property_exists($o, $name) || isset($o->$name)) return $o->$name;
        if (is_callable([$o, $name])) return Closure::fromCallable([$o, $name]);
        throw new InvalidArgumentException("attribute not found: $name");
    }

    private function import(string $name): mixed {
        if (!preg_match('~\A[A-Za-z0-9_-]+(?:/[A-Za-z0-9_-]+)*\z~', $name)) {
            throw new InvalidArgumentException('invalid module name');
        }
        $file = realpath($this->root . DIRECTORY_SEPARATOR . $name . '.php');
        if ($file === false || !is_file($file) ||
            !str_starts_with($file, $this->root . DIRECTORY_SEPARATOR)) {
            throw new InvalidArgumentException('missing module or module escapes project runtime root');
        }
        if (!array_key_exists($file, $this->modules)) {
            $value = (static function (string $path) { return require $path; })($file);
            $this->modules[$file] = is_array($value) ? new PayjarBridgeArray($value) : $value;
        }
        return $this->encode($this->modules[$file]);
    }

    public function execute(stdClass $q): mixed {
        if ($q->op === 'import') return $this->import($q->module);
        if ($q->op === 'release') {
            foreach ($q->objects as $id) {
                if (!isset($this->objects[$id]) || --$this->leases[$id] > 0) continue;
                unset($this->identities[spl_object_id($this->objects[$id])],
                      $this->objects[$id], $this->leases[$id]);
            }
            return null;
        }
        $o = $this->object($q->object);
        switch ($q->op) {
            case 'get': return $this->encode($this->member($o, $q->name));
            case 'set':
                if ($o instanceof PayjarBridgeArray) $o[$q->name] = $this->decode($q->value);
                else $o->{$q->name} = $this->decode($q->value);
                return null;
            case 'call': return $this->encode($o(...$this->decode($q->args)));
            case 'member_call':
                $fn = $this->member($o, $q->name);
                return $this->encode($fn(...$this->decode($q->args)));
            case 'index': return $this->encode($o[$this->decode($q->key)]);
            case 'index_set':
                $o[$this->decode($q->key)] = $this->decode($q->value);
                return null;
            case 'len': return $this->encode(count($o));
            case 'display': return print_r($o, true);
            case 'iter':
                if (!$o instanceof Traversable) throw new InvalidArgumentException('object is not iterable');
                return $this->encode((static function () use ($o) {
                    foreach ($o as $value) yield $value;
                })());
            case 'next':
                if (!$o instanceof Generator) throw new InvalidArgumentException('invalid iterator');
                if (!$o->valid()) return ['done' => true];
                $value = $this->encode($o->current());
                $o->next();
                return ['done' => false, 'value' => $value];
            default: throw new InvalidArgumentException('unknown bridge operation');
        }
    }
}

$bridge = new PayjarBridge($root);
while (($line = fgets(STDIN)) !== false) {
    $q = null;
    try {
        $q = json_decode($line, false, 512, JSON_THROW_ON_ERROR);
        if (($q->op ?? null) === 'shutdown') break;
        $payload = json_encode(['id' => $q->id, 'result' => $bridge->execute($q)],
                               JSON_THROW_ON_ERROR | JSON_PRESERVE_ZERO_FRACTION);
    } catch (Throwable $e) {
        $payload = json_encode(['id' => $q->id ?? null,
                                'error' => get_class($e) . ': ' . $e->getMessage()],
                               JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE);
    }
    fwrite(STDOUT, "PJBRIDGE " . $payload . "\n");
    fflush(STDOUT);
}
