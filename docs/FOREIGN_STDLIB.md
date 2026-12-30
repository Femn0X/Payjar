# Foreign standard libraries (experimental)

Payjar can explicitly import a curated subset of C, C++, Rust and Go standard
libraries through project-built shared libraries. These are native calls, not
reimplementations in Python: the existing isolated Python worker transports
values and validates a small typed C ABI. They are **not** unrestricted imports
of arbitrary headers, crates or Go packages.

## Build and use

Install Python 3.11+, a C/C++ toolchain, Rust and Go with cgo. From a Payjar
checkout, run this once for each project (choose the languages you need):

```sh
python3 foreign_std/build.py --project /path/to/project
# or only build Rust and Go:
python3 foreign_std/build.py --project /path/to/project --languages rust go
```

This writes platform-specific shared libraries under
`foreign/<language>/std/` in that project. Re-run after updating the adapters.
The runtime never downloads or compiles code implicitly. Linux is covered
by the integration workflow; macOS/Windows builds are best effort and need
compatible host toolchains (on Windows use GCC-compatible CC/CXX and cgo).
Use CC, CXX, RUSTC and GO to override the build executables, PAYJAR_PYTHON for
the worker. Do not copy shared libraries between incompatible platforms.

```payjar
import "c:std.math" as cm;
import "cpp:std.string" as cs;
import "rust:std" as rs;
import "go:std.string" as gs;

public class main(@self) {
    println(cm.sqrt(144));
    println(cs.indexOf("hello world", "world"));
    println(rs.pow(2, 8));
    println(gs.byteLen("Grüße"));
}
```

Expected numeric results: 12, 6, 256, 7.

All four selectors (c, cpp or c++, rust, go or golang) expose the same names
via `std.math`, `std.string`, or the combined `std` module.

| Module | Functions |
| --- | --- |
| std.math | sqrt(x), sin(x), cos(x), tan(x), floor(x), ceil(x), abs(x), log(x), exp(x), pow(x,y), hypot(x,y) |
| std.string | byteLen(s), compare(a,b), indexOf(s,needle), contains(s,needle), startsWith(s,prefix), endsWith(s,suffix) |

Math arguments are converted to double precision, including integer arguments;
large integers may lose precision. Angles are radians, log is natural log.
Nonfinite inputs/results, wrong argument types, wrong arity and unknown
functions raise catchable foreign runtime errors. Finite results may differ
slightly by language/toolchain. Strings are UTF-8 with byte offsets and
unsigned bytewise comparison (-1, 0, 1). indexOf returns -1 when absent and
0 for an empty needle; embedded NUL characters are preserved. Predicates
return foreign booleans. Use Payjar's existing Unicode APIs for character
indices if needed.

The exact selectors std, std.math and std.string are reserved for these
four adapters; other Rust imports retain the locked registry ABI and other
C/C++/Go modules retain project-local JSON dispatch.

Rust also supports `import "rust:std::env" as env;` without running
`foreign_std/build.py` or installing a crate. The worker exposes a deliberately
small environment API: `var`, `var_os`, `current_dir`, `temp_dir`,
`home_dir`, `vars`, `set_var` and `remove_var`. `var` raises a catchable
foreign runtime error when the key is absent; `var_os` returns null.
`home_dir` returns null when no home directory can be determined. Environment
changes are confined to the worker process and do not modify the parent Payjar
process. This is a compatibility bridge, not a complete implementation of
Rust's `std::env` types or platform-specific `OsString` behavior. A Rust registry package
named std remains accessible through registry:std. No raw pointers are
exposed to Payjar, and all data buffers are borrowed only during a call.
As with other native bridges, the shared libraries run trusted code with
the user's permissions; this is not a security sandbox. Restricted embedded
SDKs and WebAssembly do not support these imports.

## Validation

After cargo build, run `python tests/foreign_std_e2e.py`. The test builds all
four adapters offline, exercises the worker transport and runs a mixed Payjar
program. The existing compiled bridge tests should also continue to pass.
