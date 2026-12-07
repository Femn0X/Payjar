# Compiled language bridges (experimental)

Payjar projects can import explicitly built C, C++, Go and Java modules.
Foreign programs can also execute Payjar using the native SDK or by invoking
a project target. This is a two-direction interface, not a unified shared
memory model. Local modules are trusted code; they run with your permissions.

## Payjar calling C, C++, Go and Java

Create a project with pjpm init or the PJC init command. From the project
directory, compile the example modules (Linux; replace /path/to/Payjar with
the checkout location):

```sh
REPO=/path/to/Payjar
mkdir -p foreign/{c,cpp,go,java}
cc -std=c11 -shared -fPIC -I"$REPO/bindings/c/include" \
  "$REPO/examples/compiled-bridges/calculator.c" -o foreign/c/libcalculator.so
c++ -std=c++17 -shared -fPIC -I"$REPO/bindings/c/include" \
  "$REPO/examples/compiled-bridges/calculator.cpp" -o foreign/cpp/libcalculator.so
CGO_ENABLED=1 go build -buildmode=c-shared \
  -o foreign/go/libcalculator.so "$REPO/examples/compiled-bridges/calculator.go"
javac -d foreign/java "$REPO/examples/compiled-bridges/Calculator.java"
```

Use the native selectors in Payjar:

```java
import "c:calculator" as cmod;
import "cpp:calculator" as cppmod;
import "go:calculator" as gomod;
import "java:example.Calculator" as jmod;

public class main(@self) {
    println(cmod.answer());
    println(cppmod.answer());
    println(gomod.add(20, 22));
    println(jmod.add(20, 22));
    let instance: Any = jmod(40);
    println(instance.increment(2));
}
```

All five lines should print 42.

C, C++ and Go use the existing versioned native ABI, not arbitrary
signature discovery. A module exports payjar_call_v1 as defined in
[payjar_native_bridge.h](../bindings/c/include/payjar_native_bridge.h).
It receives a UTF-8 JSON request with method and args and responds exactly
once with a UTF-8 JSON result via a synchronous callback. The return status
is zero for success, nonzero for failure. See the [native ABI contract](rust-packages.md).
The C/C++ example only accepts a fixed zero-argument request; real libraries
should parse JSON. Go has a real JSON dispatcher using its standard library.
C/C++/Go use the isolated Python ctypes worker and PAYJAR_PYTHON.

On macOS native filenames are libNAME.dylib (use -dynamiclib); on Windows
they are NAME.dll (use a compatible C ABI toolchain). Go requires cgo.
Nested names such as c:math.vector map to foreign/c/math/libvector.so.
No implicit compilation or package installation is performed.

Java uses a JDK 17+ source-launcher worker; set PAYJAR_JAVA to override java.
Classes must be compiled beneath foreign/java in package directories.
Public constructors, static methods/fields, instance methods/fields,
arrays, List/Map indexing, length and iteration are supported. Java
overloads are selected by compatible argument types; a tied match errors.
Varargs are not supported. The class loader only searches the local class
directory and platform classes; unpack other trusted dependencies into
that directory if needed. No Maven/Gradle resolution or JAR discovery.
Array indexes are zero-based. Remote object identities are per worker;
objects cannot be passed directly between different runtimes.

## C, C++, Go and Java calling Payjar

Use the existing restricted [C SDK](../bindings/c/README.md), the C++17
RAII header payjar.hpp, the [Go SDK](../bindings/go/README.md), or the
[Java JNI SDK](../bindings/java/README.md). C/C++ can also use the existing
C ABI host callback API pj_run_with_host for allowlisted callbacks.

C++:

```cpp
#include "payjar.hpp"
#include <iostream>
int main() {
    auto result = payjar::run_statements("println(40 + 2);");
    if (!result.ok()) return 1;
    std::cout << result.out;
}
```

Go (with the local bindings/go module linked against the C SDK):

```go
r, err := payjar.RunStatements("println(40 + 2);")
if err != nil { panic(err) }
if !r.OK() { panic(r.Message) }
fmt.Print(r.Stdout)
```

Java:

```java
var result = payjar.Payjar.runStatements("println(40 + 2);");
if (!result.ok()) throw new IllegalStateException(result.message());
System.out.print(result.stdout());
```

The new convenience SDK calls run full programs, statements, or an in-memory
Payjar workspace, and return copied stdout, stderr, status and diagnostics.
They use a fresh engine per call. The embedded profile deliberately denies
foreign process imports, filesystem/OS/network capabilities, etc. Go and
Java SDK wrappers do not implement host callbacks yet; C/C++ can use the
underlying C API. They are not a way to reenter an active Payjar engine.

## Full mixed-language projects in either direction

A foreign host can start the full Payjar CLI as a child process with argument
vector [PJC, "run", "--bin", "helper"] and the project directory as its working
directory. Within a CLI foreign worker, PAYJAR_EXECUTABLE is set to the
current Payjar binary and the working directory is the project root.
Standalone hosts should supply the absolute path themselves.

Use a separate named Payjar target for a reverse call to avoid infinite
recursion. The target may itself import foreign modules. Communicate via
stdin/stdout and check the exit status; do not build a shell command from
untrusted input. There is no shared interpreter state or remote handle
transfer across processes. Reverse child processes must complete within
the outer worker's request timeout.

For example, add another binary to config.toml (use [[bin]] for each target):

```toml
[[bin]]
name = "helper"
path = "helper.pj"
```

helper.pj:

```java
import "c:calculator" as cmod;
public class main(@self) { println(cmod.answer()); }
```

The example Go and Java modules implement payjarAnswer() by invoking that
target. From the main Payjar entry point call:

```java
println(jmod.payjarAnswer());
println(gomod.payjarAnswer());
```

This produces a real Payjar -> Java/Go -> Payjar -> C round trip in the
compiled bridge integration test. The same CLI mechanism is available
from Python (subprocess.run), Node (child_process.spawn), Ruby (Open3),
PHP (proc_open with an argument array), Lua (a process library), Rust
(Command), and C/C++ (a platform subprocess library). C/C++ may also use
the SDK directly within their foreign module for restricted Payjar code.

## Validation

Run python tests/compiled_bridge_e2e.py after cargo build, and the SDK smoke
tests documented above after building bindings/c. Linux CI includes both
directions. Runtime and build-tool availability is required; CI must pass
before release. This does not claim that cross-platform native/JNI toolchains
or arbitrary package APIs are supported.
