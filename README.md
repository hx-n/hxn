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

You need Rust, Haxe, and HashLink or hxcpp. For hxcpp, use its git version,
which fixes a crash on Windows:

```
haxelib git hxcpp https://github.com/HaxeFoundation/hxcpp
cd "$(haxelib libpath hxcpp)/tools/hxcpp" && haxe compile.hxml
```

Install the `hxn` command:

```sh
curl -fsSL https://hxn.dev/install.sh | bash
```

On Windows, run `irm https://hxn.dev/install.ps1 | iex` in PowerShell.
[Installation](https://github.com/hx-n/hxn/blob/main/docs/cli.md#installation)
lists the installers' options and how to build `hxn` from source.

Create a library with `hxn new`:

```
hxn new greeter
cd greeter
```

`hxn new` creates `src/lib.rs` with the library below. `#[hxn::interface]`
exposes a Rust struct to Haxe as a class, and `#[hxn::methods]` exposes its
public functions as that class's public Haxe methods. Mark a function outside
an `impl` with `#[hxn::function]` to expose it as a static method.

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

The Haxe program in `haxe/Main.hx` uses the class that hxn generates.
`close()` releases the Rust value without waiting for the garbage collector:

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

`hxn run` generates the Haxe class, builds the native library, and runs the
program on HashLink or hxcpp:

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

Both runtimes print the same output.

## Next steps

The tutorials on [hxn.dev](https://hxn.dev/tutorials/) continue from this
library:

- [Create, run and package](https://hxn.dev/tutorials/cli/): compare
  runtimes with `hxn check`, run a CPPIA script, and share a haxelib.
- [Build for other targets](https://hxn.dev/tutorials/targets/): wasm,
  cross-compiled bindings for iOS and Android, and apps packaged for a
  desktop.
- [Pass data and handle errors](https://hxn.dev/tutorials/data/): records,
  tuples and sets, and typed Rust errors.
- [Call Haxe from Rust](https://hxn.dev/tutorials/callbacks/): Haxe
  functions as callbacks, borrowed objects, and bytes.
- [Work with asynchronous results](https://hxn.dev/tutorials/async/):
  futures, streams and signals.

[CLI usage](https://github.com/hx-n/hxn/blob/main/docs/cli.md) lists every
command and option. Installed hxn libraries can add their own commands to
`hxn`, as [CLI extensions](https://github.com/hx-n/hxn/blob/main/docs/design/cli-extensions.md)
describes.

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
  with the C function that frees it.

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
