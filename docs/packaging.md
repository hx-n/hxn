# Packaging a library

[CLI usage](cli.md) · [Design](design.md)

`hxn package` builds both bindings by default. Specify `hl` or `cpp` to select
one. With a program file, it [packages an app](#packaging-an-app) instead. Use
`--release --out <directory>` to create the distributable haxelib. Haxe
programs use it with `-lib <library>` and need no Rust source.

`--release` builds each binding with fat link-time optimization and one codegen
unit. A static library then holds only the code that its exported functions
reach, instead of every object of its dependencies and of Rust's standard
library. The standard library is then part of the library's own object, and
some of its symbols stay global. hxn adds the suffix `.hxn.<library>` to each
of them, so that two libraries link into one program. Other objects in the
archive, such as `compiler_builtins`, refer to some of these symbols, for
example `rust_eh_personality`. Those symbols keep their name and become weak,
so the program keeps one definition of each. On Windows, a linker directive
in the object can refer to one of these symbols, for example a `#[used]` static.
That symbol gets a new name of the same length, and the directive refers to it.
hxn changes the symbols with
`llvm-objcopy` from the Rust toolchain. Install that tool with
`rustup component add llvm-tools`. A wasm binding is built
without link-time optimization, because `llvm-objcopy` cannot rename the
symbols of a wasm object. Each threaded wasm library compiles its own copy of
the standard library from source, and two copies define some of the same
symbols. A threaded Emscripten program is linked with
`-Wl,--allow-multiple-definition`, so `wasm-ld` keeps the first definition of
each, as Ash does.

## Library repository layout

A library for Haxe consumers keeps its generated `binding/`, `include/`,
`haxelib.json`, `extraParams.hxml` and API manifest in its package directory.
For a single-package repository this is the repository root. Regenerate those
files with `hxn package hl cpp --release --out .` and check their drift in CI.
Keep `native/` ignored in Git. CI builds the platform binaries and combines
them in the installed release ZIP. Generated files under `target/` alone are
development output and do not complete a distributable Haxelib.

Haxe consumers install the prebuilt Haxelib and compile with `-lib`. They do not
build Rust, generate adapters or fork the repository to run packaging scripts.
Release checks install the actual ZIP into an isolated Haxelib repository and
compile examples with Rust disabled. Keep source-build instructions in the
contributor guide and retain licenses and packaged skills with the library.

Produce wasm archives on the common pinned Linux/toolchain setup used by the
other hxn libraries. Rebuilt Rust standard-library identities can differ across
producer hosts, even at the same compiler version. Installed consumer checks
must link composed SDKs with their published dependencies before release.

## Package contents

| Path | Contents |
|---|---|
| `<library>.hxn.json` | API manifest. |
| `binding/` | Generated classes, the same for every runtime. |
| `sources/` | The crate's own hand-written Haxe, from its `sources/` directory. |
| `include/` | C headers and glue. |
| `native/<triple>/` | Native library for each packaged target. A threaded Emscripten one is under `native/wasm32-unknown-emscripten-threads/`. |
| `haxelib.json`, `extraParams.hxml` | Metadata, the hxn version that generated the package, the dependency on `hxn`, and automatic `hxn.Bind.lib` setup, then the library's `init` macros. |

hxn's own Haxe classes, `hxn.Bind` among them, are the `hxn` haxelib, which
this repository is. Every hxn library that a program uses shares one copy. A
package depends on `hxn` with no version, so haxelib takes the installed
version or a dev link to a checkout. The package lists the hxn that generated
it as `hxn.version` in `haxelib.json`. If the hxn in use at compile time is
older than that version, or has another minor version, `hxn.Bind.lib` stops
the compile.

## Additional platforms

Run packaging again into the same directory to add platforms. `--wasm` adds
`wasm32-wasip1` or `wasm32-unknown-emscripten`, and with `--threads` the
threaded build of either. `--target` adds a static library for that triple,
including iOS and Android. Install its Rust target first. For hxcpp, the
static library is linked into the app.

HashLink programs on wasm, Android and iOS cannot open an `.hdll`. For them,
the library is `lib<library>.a`. `hxn.Bind` copies it next to `main.hl`, and
Ash links it into the program with `--native-lib`. The `link.xml` of each
triple lists the system libraries and frameworks that the library links, and
hxn passes them to Ash and hxcpp.

A host HashLink library has two files. A VM loads `<library>.hdll`. Ash links
`lib<library>.a` (`<library>.lib` on Windows) into the executable it builds
ahead of time. Build both on the system they run on.

`hxn.Bind.lib` selects the host, wasm or mobile library from Haxe defines.
Use `-D hxn_triple=<triple>` to override the selection. Haxelib gives a
program one hxn, from the first `-lib` that depends on it. If that hxn is
older than the one a package names, or another minor version, `hxn.Bind.lib`
fails. CPPIA scripts use an hxcpp host that contains the binding. See
[binding generation](design/generation.md).

## Packaging an app

`hxn package` also packages an app: a [program file](cli.md#program-files)
that uses installed hxn libraries. It builds the program for distribution
and copies it into one directory with every file it loads:

```
hxn package hl app.hxml --out dist/hl
hxn package cpp app.hxml --out dist/cpp
```

For `hl`, Ash compiles the program ahead of time into a native executable.
When the program loads a library's `.hdll`, the directory also holds the
`.hdll` files and Ash's runtime. For `cpp`, the directory holds hxcpp's
executable. For `cppia`, it holds the host and the script.

`--target <triple>` packages the app for another desktop, such as
`x86_64-apple-darwin`. Each library that the app uses must include that
triple, which `hxn package --target <triple>` adds to it. Ash builds for each
triple that it supports and needs its runtime for that triple. If Ash cannot
locate the runtime, specify it with `--ash "ash --runtime <path>"`. hxcpp
builds for another machine of the same system, such as an Intel Mac on Apple
Silicon.

## Hand-written Haxe

Each library can carry Haxe of its own with the generated classes: helpers,
macros, or an hxnsl target that a GPU driver registers. Put it in the crate's
`sources/` directory. `hxn build`, `run` and `check` add it to the class path.
`hxn package` copies it into the package, and `hxn.Bind.lib` adds the
package's `sources/` to the class path. `init` under `[package.metadata.hxn]`
lists macros to run after `hxn.Bind.lib`. These macros can refer to classes in
`sources/`:

```toml
[package.metadata.hxn]
init = ["hxn.gpu.metal.Shaders.register()"]
```

`hxn package` writes each into `extraParams.hxml` as `--macro <call>`, and
local builds pass them to `haxe` the same way, CPPIA scripts included. The
directory keeps its name in the package, so a repository whose root is its
haxelib has the same layout as the package.

## Page files

Some libraries serve a browser API to a threaded wasm program, through a
browser agent that the web page starts. Such a library keeps the shim of the
browser agent, and what the shim imports, in the crate's `page/` directory.
When the library calls `ash_host_agent`, Ash's page starts the agent. Under
Emscripten, the library starts it from the thread of the web page.

`hxn build hl --wasm` and `hxn run cpp --wasm --threads` copy these files to
the program's directory, where Ash or Emscripten writes its web page.
`hxn package` copies them into the package's `page/`. `hxn.Bind.lib` copies
them to the directory of the `.hl` output of a wasm build, or of the web page
of a threaded hxcpp build.

## Metadata

Cargo supplies the name, version, description, repository URL, keywords as
tags, and the SPDX license mapped to a haxelib license. Set `contributors`
(haxelib account names) and `releasenote` under `[package.metadata.hxn]`.
The haxelib has the name of the library, or the value of `haxelib` there. The
native library and `hxn.Bind.lib` keep the library's name. `hxn package` lists
the fields that `haxelib submit` still requires.

The keywords of the hxn libraries include `hxcpp`, `hashlink`, `native` and
`cross`. A haxelib search for any of them finds every hxn library. Each
library that runs in a browser also has the keyword `wasm`. The Metal,
Vulkan, Direct3D 12 and GLES drivers do not.

`link-args` passes arguments to the program's link for hxcpp, by target
triple, for what a static library cannot carry, such as an Emscripten port:

```toml
[package.metadata.hxn]
link-args = { wasm32-unknown-emscripten = ["--use-port=emdawnwebgpu"] }
```

A threaded Emscripten build takes those of `wasm32-unknown-emscripten`, then
those of `wasm32-unknown-emscripten-threads`. Its `main` runs on a pthread.
Each library that draws on the canvas of the web page from there adds
`-sOFFSCREENCANVAS_SUPPORT`. This flag transfers the element with the id
`canvas` to that thread:

```toml
[package.metadata.hxn.link-args]
wasm32-unknown-emscripten = ["-sMIN_WEBGL_VERSION=2", "-sMAX_WEBGL_VERSION=2"]
wasm32-unknown-emscripten-threads = ["-sOFFSCREENCANVAS_SUPPORT"]
```

## CLI extensions

`[package.metadata.hxn.cli]` registers the CLI namespace and lifecycle hooks
of a library. Packaging keeps it as `hxn.cli` in `haxelib.json`. Haxe tools in
`sources/` travel with the library. `hxn package` copies the extra tool files
and directories that `cli.files` lists as bytes, and keeps their executable
permissions. Consumers find them with `hxn plugins` and run
`hxn <namespace> ...`, without repository scripts or Rust sources. See the
[versioned extension protocol](design/cli-extensions.md).
