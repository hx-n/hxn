# Architecture and runtimes

[Design](../design.md) · [Conventions](../conventions.md)

hxn uses a C ABI shared by every runtime. Each library has a plain Rust core
and a generated adapter for each kind of runtime. Runtime selection never
changes the core's Cargo features.

| Component | Responsibility |
|---|---|
| `hxn-abi` | Boundary layouts, handles and ownership. |
| `hxn-hl` | HashLink primitives over `hl_abi`. |
| `hxn-rayzor` | Rayzor's plugin tables, strings and failures. |
| `include/hxn.h` | C declarations and hxcpp glue helpers. |
| `<name>-core` | Library implementation, without runtime dependencies. |
| `<name>-c` | Static C adapter for hxcpp. |
| `<name>-hl` | Shared HashLink adapter, or static library Ash links into a wasm program. |
| `<name>-rayzor` | Shared library that Rayzor loads as a plugin. |
| Generated Haxe | The same public API on each runtime. |

## Runtime support

| Runtime | Execution and limits |
|---|---|
| HashLink | Native `.hdll`, with threads. |
| Ash native | Same `.hdll`; hybrid, JIT and cooperative interpreter modes. |
| Ash wasm | Static library linked by Ash, using the program's allocator; Haxe fibers, or threads with `--threads`. |
| hxcpp | Static C adapter and C++ glue, with threads. |
| Rayzor | Shared library loaded by path, on the desktop; values with one owner, released by `close()`. See [Rayzor](rayzor.md). |
| CPPIA | Script in an hxcpp host built with `-D scriptable` and DCE off. |
| hxcpp wasm | C adapter compiled with Emscripten; threads with `--threads`, on Emscripten's pthreads; no forced GC. Requires wasm-exception-compatible hxcpp. |
| hxcpp / iOS | Rust merged into the static library, which the app or `hxn build` links into the executable. With a window host, the program runs as a fiber in the host's loop. Examples tested on simulator only; panics untested. |
| hxcpp / Android | Rust linked into the shared library, with output through logcat, or into the executable that `hxn build` has hxcpp link, with output to standard output. With a window host, `hxn build` has hxcpp link the app's `libmain.so`. Examples tested on emulator only; panics untested. |
| Ash / iOS, Android | Rust static library linked into the program with `--native-lib`, with threads. Examples and the generated fixture tested on simulator and emulator only. |

On Windows, HashLink links `libhl.lib` from `HXN_HL_DIR`. hxcpp uses its
static C runtime, Rust's required system libraries and a 64-bit host build.

Ash wasm rebuilds Rust's standard library with nightly and wasm exceptions
(`-wasm-use-legacy-eh=false`). Emscripten uses its prebuilt standard library,
or for `--threads` one rebuilt with atomics, and the program is compiled and
linked with `-pthread` and its `main` runs on a pthread. Both catch panics at the boundary.

Threadless builds queue work locally and use bounded waits; see
[scheduling](async.md). Windows is validated by CI.
