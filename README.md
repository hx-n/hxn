<p align="center">
  <img src="https://raw.githubusercontent.com/hx-n/hxn/main/docs/logo.png" alt="hxn" width="280">
</p>

# hxn

Use the same Rust library from Haxe on HashLink, Ash and hxcpp, natively and
on wasm. Annotate the Rust types and methods to expose. hxn generates one set
of Haxe classes for every runtime and a native adapter for each target.

See [CLI usage](https://github.com/hx-n/hxn/blob/main/docs/cli.md),
[packaging](https://github.com/hx-n/hxn/blob/main/docs/packaging.md),
[design](https://github.com/hx-n/hxn/blob/main/docs/design.md) and
[conventions](https://github.com/hx-n/hxn/blob/main/docs/conventions.md).

## Quick setup

You need Rust, Haxe, and HashLink or hxcpp. For hxcpp, use its git version.
On Windows, hxcpp 4.3.2 can crash at the exit of a program that exits right
after a collection
([HaxeFoundation/hxcpp#1470](https://github.com/HaxeFoundation/hxcpp/issues/1470)).
The git version has the fix.

```
haxelib git hxcpp https://github.com/HaxeFoundation/hxcpp
cd "$(haxelib libpath hxcpp)/tools/hxcpp" && haxe compile.hxml
```

Install the `hxn` command from the latest release:

```sh
curl -fsSL https://hxn.dev/install.sh | bash
```

On Windows, run this command in PowerShell:

```powershell
irm https://hxn.dev/install.ps1 | iex
```

Both installers select the x86-64 or ARM64 binary and compare its SHA-256
hash with the one the release lists. The Unix installer uses `~/.local/bin`.
If that directory is not on your `PATH`, add it. The PowerShell installer uses `%LOCALAPPDATA%\hxn\bin`
and adds it to the current and future terminals' user `PATH`.
You can also [download a release](https://github.com/hx-n/hxn/releases).
Set `HXN_VERSION` to select a release tag or `HXN_INSTALL_DIR` to choose
another directory, for example:

```sh
curl -fsSL https://hxn.dev/install.sh | HXN_VERSION=v0.3.16 HXN_INSTALL_DIR="$HOME/.local/bin" bash
```

To build the command from source, use Cargo:

```
cargo install --git https://github.com/hx-n/hxn --tag v0.3.16 hxn-cli
```

Create a library with `hxn new`:

```
hxn new greeter
cd greeter
```

Write the library in `src/lib.rs`. `#[hxn::interface]` exposes a Rust struct
to Haxe as a class, and `#[hxn::methods]` exposes its public functions as that
class's public Haxe methods. A function outside an `impl` is marked
`#[hxn::function]` and becomes a static method.

```rust
/// Greets people, and counts them.
#[hxn::interface]
pub struct Greeter {
    greeting: String,
    greeted: i32,
}

#[hxn::methods]
impl Greeter {
    pub fn new(greeting: &str) -> Self {
        Self {
            greeting: greeting.to_owned(),
            greeted: 0,
        }
    }

    /// A greeting for `name`. Fails for an empty name.
    pub fn greet(&mut self, name: &str) -> Result<String, &'static str> {
        if name.is_empty() {
            return Err("nobody to greet");
        }
        self.greeted += 1;
        Ok(format!("{}, {name}!", self.greeting))
    }

    /// How many have been greeted.
    pub fn greeted(&self) -> i32 {
        self.greeted
    }
}
```

Use the generated class from `haxe/Main.hx`:

```haxe
class Main {
	static function main() {
		var greeter = new Greeter("Hello");
		Sys.println(greeter.greet("Haxe"));
		Sys.println(greeter.greet("Rust"));
		Sys.println('${greeter.greeted()} greeted');
		try {
			greeter.greet("");
		} catch (error:haxe.Exception) {
			Sys.println('refused: ${error.message}');
		}
		greeter.close();
	}
}
```

Run it on either target:

```
hxn run hl
hxn run cpp
```

```
Hello, Haxe!
Hello, Rust!
2 greeted
refused: nobody to greet
```

`hxn run hl` runs the program in a HashLink VM, `hl` unless `--vm` names
another. `hxn run hl --vm ash` runs it in Ash's hybrid mode, which starts at
once and compiles the hot code while the program runs.

`hxn build hl` or `hxn build cpp` generates the Haxe classes and builds the
native library without running anything. It prints the `haxe` arguments that
compile your own program against them.

Add `--wasm` to build and run the same program as wasm: `hxn run hl --wasm`
compiles it with Ash, and `hxn run cpp --wasm` with hxcpp. The first needs
Ash 0.1.19 or later and a nightly Rust toolchain. The second needs the
Emscripten SDK and Rust's Emscripten target
(`rustup target add wasm32-unknown-emscripten`).

`hxn run cppia` runs the same program as a CPPIA script: it builds the hxcpp
binding into a host executable, which runs the script. The script calls the
library through the host. When the library changes, only the host needs a
rebuild.

`hxn check` runs the program on HashLink and hxcpp, or on the runtimes you
list. If their outputs are identical, the check passes. `hxn doctor` lists the
targets your machine can build for and what is missing for the others.

Installed `hxn-*` libraries, and others named `hxn*` such as `hxnme`, can
add CLI commands and workflow hooks.
`hxn plugins` lists their namespaces, such as `hxn window doctor`.
Library tools ship in the haxelib. Consumers need no source checkout.
See [CLI extensions](docs/design/cli-extensions.md).

`hxn package` builds the library for both runtimes and collects the Haxe
classes, headers and native libraries into a haxelib directory. Haxe projects
can compile against this package without the library's Rust source. A
release build uses `llvm-objcopy` from the Rust toolchain, which
`rustup component add llvm-tools` installs:

```
rustup component add llvm-tools
hxn package --release --out ../greeter-haxelib
haxelib git hxn https://github.com/hx-n/hxn
haxelib dev greeter ../greeter-haxelib
haxe -lib greeter -cp src -main Main -hl main.hl
```

The package depends on the `hxn` haxelib, this repository, for hxn's own
classes, so every hxn library a program uses shares them. `-lib greeter`
runs the macro `hxn.Bind.lib("greeter")`. The macro adds the package's
classes and passes hxcpp the header and library paths. For HashLink, it
copies `greeter.hdll`, which a VM loads, and `libgreeter.a`, which Ash links
into an executable, next to `main.hl`. The package
contains native libraries for the machine it was built on. To add more, run
`hxn package` with the same output directory on another machine, or with
`--wasm`. The hxcpp library can also be cross-compiled, including for iOS
and Android:

```
rustup target add aarch64-apple-ios aarch64-linux-android
hxn package cpp --target aarch64-apple-ios --out ../greeter-haxelib
hxn package cpp --target aarch64-linux-android --out ../greeter-haxelib
```

Compiling with hxcpp's defines for that platform (`-D iphoneos`, or
`-D android -D HXCPP_ARM64`) selects the matching library.

A HashLink program can run on iOS and Android as well, built by Ash. A
program on those platforms cannot load an `.hdll`. For them, `--target`
packages the HashLink library as a static archive, and Ash links it into the
executable:

```
hxn package hl --target aarch64-linux-android --out ../greeter-haxelib
haxe -lib greeter -D hxn_triple=aarch64-linux-android -cp src -main Main -hl main.hl
ash --build main --target aarch64-linux-android --native-lib libgreeter.a main.hl
```

`-D hxn_triple` selects the Android library from the package, and
`hxn.Bind` copies it, `libgreeter.a`, next to `main.hl`. For the iOS
simulator the triple is `aarch64-apple-ios-sim`. Ash also links its own
runtime for the platform. Ash finds it in the directory of the `ash`
command, or takes it from `--runtime`.

A wasm program is linked the same way. `-D wasm` selects the library
`hxn package hl --wasm` added, and Ash links it into `main.wasm`:

```
haxe -lib greeter -D wasm -cp src -main Main -hl main.hl
ash --build main.wasm --target wasm32-wasip1 --native-lib libgreeter.a main.hl
```

`hxn package hl --wasm --threads` and `hxn package cpp --wasm --threads` add
threaded wasm libraries, which `-D hxn_threads` selects: Ash builds those
programs for `wasm32-wasip1-threads`, and hxcpp compiles and links them with
Emscripten's pthreads. Either way, the program runs on a thread of its own,
not on the thread of the web page. So `await` works in a web page on a future
that the library's threads settle. Under hxcpp, a future the browser settles on the program's
own thread, such as a WebGPU promise, still needs `then`.

The hxn command runs such a program on every runtime. Put the program's
flags in an `.hxml` file without an output line:

```
-lib greeter
-cp src
-main Main
```

`hxn run` and `hxn check` compile it with the output and defines for each
runtime, and take the same options as for a library:

```
hxn run hl app.hxml
hxn run hl --wasm --threads app.hxml
hxn check hl cpp cppia app.hxml
```

`hxn build` builds the program for distribution without running it, and
prints how to run it. For `hl`, Ash builds it ahead of time into a native
executable. That executable and the files colocated with it are the program
you distribute.
For `cpp`, it is hxcpp's executable:

```
hxn build hl app.hxml
hxn build cpp app.hxml
```

`hxn package` builds it the same way and copies it into one directory with
every file it loads, ready to ship. `--target` packages it for another
desktop, such as `x86_64-apple-darwin`:

```
hxn package hl app.hxml --out dist
hxn package hl app.hxml --target x86_64-apple-darwin --out dist-x86_64
```

`haxelib submit` requires a few more fields. Set `repository` and `license`
in Cargo.toml, and the haxelib contributors and a release note under
`[package.metadata.hxn]`:

```toml
[package.metadata.hxn]
contributors = ["your-haxelib-name"]
releasenote = "First release."
```

## Logging

Core logging uses `hxn.Log.info("message", "target")` in Haxe and
`hxn::log::info!("message")` in Rust. Both feed an application-configurable
Haxe sink, with console output by default. See [logging](https://github.com/hx-n/hxn/blob/main/docs/design/logging.md)
for filters, worker delivery and record metadata.

## Binding a C library

`hxn import` uses clang to read a C header and generate a Rust library crate.
The hxn generator then creates Haxe bindings from that crate.

```
hxn import vendor/tally.h --source vendor/tally.c
cd tally
```

`hxn import` writes the library's API to `tally.webidl`. A header does not specify
which `int` is an error code or who frees a returned pointer, so annotate
those before you build:

- `[HxnStatus]` on a function that returns a status code: a non-zero result
  throws in Haxe.
- `[HxnFree=function]` on returned text or an object the caller must free,
  naming the C function that frees it.

`hxn build` regenerates `src/bindings.rs` from the WebIDL on every build.

Callbacks map by lifetime. A callback the C function calls before it returns
takes a Haxe function. One that C stores and calls later, such as the hook
`sqlite3_update_hook` registers, comes back as a stream of its calls.

To link a prebuilt library instead of compiling C sources, pass
`--link <library>` in place of `--source`.
[Importing C libraries](https://github.com/hx-n/hxn/blob/main/docs/design/c-import.md)
lists the supported declarations and what the import cannot handle.

## Examples

[examples/](https://github.com/hx-n/hxn/tree/main/examples) contains `greeter` and six other libraries. Each example
has a Rust crate and a Haxe program that you can run from a checkout:

| Example | Features |
|---|---|
| [greeter](https://github.com/hx-n/hxn/tree/main/examples/greeter) | A struct exposed as a Haxe class, string parameters and return values, and an error thrown as an exception. |
| [picture](https://github.com/hx-n/hxn/tree/main/examples/picture) | A Haxe callback called by the library, a byte array return value, and an object passed as a parameter to another object's method. |
| [primes](https://github.com/hx-n/hxn/tree/main/examples/primes) | Work done on another thread: a future that can be awaited or given a completion callback, and a stream. |
| [downloads](https://github.com/hx-n/hxn/tree/main/examples/downloads) | An `async fn`, a value shared between the library and Haxe, and an atomic counter that Haxe reads without a native call. |
| [thermostat](https://github.com/hx-n/hxn/tree/main/examples/thermostat) | A value the library updates, observed from Haxe as a signal. |
| [pantry](https://github.com/hx-n/hxn/tree/main/examples/pantry) | Records and enums passed by value, an optional field, a list of records returned, and a typed error. |
| [document](https://github.com/hx-n/hxn/tree/main/examples/document) | Wraps an existing crate (`serde_json`): JSON values as a recursive enum, objects as a map, and parse errors as a typed exception with line and column. |

```
cargo install --path crates/hxn-cli
cd examples/primes
hxn run hl
```

To work on hxn itself, see [AGENTS.md](https://github.com/hx-n/hxn/blob/main/AGENTS.md).

## Agent skill

[`skills/hxn/SKILL.md`](https://github.com/hx-n/hxn/blob/main/skills/hxn/SKILL.md) describes hxn for coding
agents. The haxelib includes it.

## License

Licensed under Apache-2.0. See [LICENSE](https://github.com/hx-n/hxn/blob/main/LICENSE).

Third-party license and attribution notices are included in
[third-party/NOTICES.md](third-party/NOTICES.md) with the release archives.
