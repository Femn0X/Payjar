# Java SDK (experimental, JDK 17+)

Build the restricted C SDK first (from the repository root). Linux example:

```sh
cargo build --release --manifest-path bindings/c/Cargo.toml
mkdir -p /tmp/payjar-java/classes
cc -std=c11 -shared -fPIC -I"$JAVA_HOME/include" -I"$JAVA_HOME/include/linux" \
  -Ibindings/c/include bindings/java/native/payjar_jni.c \
  -Lbindings/c/target/release -lpayjar_c -o /tmp/payjar-java/libpayjar_jni.so
javac -encoding UTF-8 -d /tmp/payjar-java/classes bindings/java/src/payjar/Payjar.java bindings/java/tests/Smoke.java
LD_LIBRARY_PATH="$PWD/bindings/c/target/release" java \
  -Dpayjar.jni.library=/tmp/payjar-java/libpayjar_jni.so \
  -cp /tmp/payjar-java/classes Smoke
```

Use payjar.Payjar.run, runStatements or runWorkspace. Each invocation has an
independent restricted engine and returns a Result with status and copied UTF-8
output/diagnostics. A guest failure is a nonzero kind, not a JNI exception.
This wrapper does not implement host callbacks or full CLI foreign imports.
For mixed projects using full imports, launch the configured PJC target as
described in the compiled bridge documentation. Linux CI is configured; other
platforms require matching JNI headers and native library/linker configuration.
