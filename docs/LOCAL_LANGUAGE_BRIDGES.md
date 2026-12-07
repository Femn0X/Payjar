# Project-local language bridges (experimental)

Ruby 3+ and 64-bit PHP 8.1+ can run project-local modules in persistent
foreign worker processes. No gems or Composer packages are downloaded by
Payjar. Install the interpreter separately; optional dependencies can be
managed by the project's own tooling. Use PAYJAR_RUBY or PAYJAR_PHP to
override the executable. Ruby's standard JSON library and PHP's JSON
extension must be available.

## Module layout

```text
my_project/
  main.pj
  foreign/
    ruby/
      calculator.rb
    php/
      calculator.php
```

Ruby modules return the export object as their last expression:

```ruby
module Calculator
  def self.add(a, b)
    a + b
  end
end
Calculator
```

PHP modules return their export object or a map of closures:

```php
<?php
return ['add' => static fn(int $a, int $b): int => $a + $b];
```

Payjar:

```payjar
import "ruby:calculator" as rb;
import "php:calculator" as php;
public class main(@self) {
    println(rb.add(20, 22));
    println(php.add(20, 22));
}
```

Dotted module names map to directories (e.g. ruby:tools.calc loads
foreign/ruby/tools/calc.rb). Only explicit runtime-qualified imports select
these adapters; they do not participate in PJPM registry discovery or
installation. Imported files are cached per worker. The two runtimes
have separate object tables; remote handles cannot cross runtimes.

## Semantics

Strings, booleans, null, signed 64-bit integers and finite floats are
passed by value. Payjar lists and maps become native arrays/hashes.
Objects, callables and returned collections are represented by remote
handles. Members, calls, indexing, assignment, length, iteration and
display follow the foreign runtime's semantics; unsupported operations
raise foreign errors. Ruby member access exposes public methods as
callables, constants on modules/classes, and string keys on hashes;
use a member call for a Ruby getter. Ruby classes can be called to
construct instances. PHP exposes properties and methods; use a factory
closure to create instances. Returned PHP arrays are mutable remote
copies; passing one back to PHP passes an array value rather than a
shared PHP reference. PHP iteration requires Traversable; array
wrappers satisfy this. Ruby iteration follows each (hashes yield pairs).

Module files run with the user's permissions. Entry-file path containment
is checked, but this is not a sandbox: trusted modules may load other code,
access files or start processes. Embedded SDK mode does not allow these
workers. Do not import untrusted modules. Ordinary print/echo output is
redirected to stderr; avoid writing directly to the protocol's stdout.

See [compiled language bridges](COMPILED_LANGUAGE_BRIDGES.md) for Go, C, C++ and Java modules and reverse SDK usage.
