# kaleidl bindings

Language bindings over the kaleidl C ABI (kaleidl/kaleidl-rs#138): the core
ships no bindings itself; each binding here calls the `kaleidl-c` crate's three
C entry points — `kaleidl_version`, `kaleidl_call` and `kaleidl_free` — and
returns the JSON response envelope as a string.

The C ABI crate, its header (`../c-abi/include/kaleidl.h`), the envelope and
every op's exact request/response shape are documented in
[`../c-abi/README.md`](../c-abi/README.md).

## Bindings

| Binding | Directory | Requirements | How it reaches the library |
| --- | --- | --- | --- |
| Java | [`java/`](java/README.md) | JDK 22+ (Foreign Function & Memory API) | `java.lang.foreign`, `KALEIDL_C_LIB` or the cargo target dir |
| Go | [`go/`](go/README.md) | Go 1.22+, cgo | `#cgo` linking the debug staticlib |
| .NET | [`dotnet/`](dotnet/README.md) | .NET with `NativeLibrary` (6/8+) | P/Invoke `kaleidl_c` |

## Build the native library

```sh
cargo build --manifest-path c-abi/Cargo.toml           # debug (used by the Go binding)
cargo build --manifest-path c-abi/Cargo.toml --release # release
```

## Platform library names

| Platform | cdylib | staticlib |
| --- | --- | --- |
| Linux | `libkaleidl_c.so` | `libkaleidl_c.a` |
| macOS | `libkaleidl_c.dylib` | `libkaleidl_c.a` |
| Windows (MSVC) | `kaleidl_c.dll` (+ `kaleidl_c.dll.lib`) | `kaleidl_c.lib` |

Linking the static library on Linux also needs the Rust standard library's
system dependencies: `-lpthread -ldl -lm`. On macOS plain `cc` suffices.

## WASI

The unified `kaleidl` CLI also builds for `wasm32-wasip1` (CI builds
`cargo build --target wasm32-wasip1 --bin kaleidl`) — a WASI runtime can run
`kaleidl label|verify|lint|manifest|...` with no native binding at all.
