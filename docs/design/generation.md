# Binding generation

[Design](../design.md) · [Conventions](../conventions.md)

`hxn-gen` follows modules from `lib.rs` and reads items marked
`#[hxn::interface]`, `#[hxn::methods]`, `#[hxn::function]` and `#[hxn::data]`.
Names are unique across the library; adapters refer to items at the crate root.

Part of the API can be written by the library's build script, as a tool
like x-idl does from an API declaration: the source includes it with
`include!(concat!(env!("OUT_DIR"), "/name.rs"))`. `hxn` then runs
`cargo check` on the library, which runs the build script, takes `out_dir`
from cargo's messages and reads the file from there. A library without such
an include is not checked first. Only an include at the top level of a
file is followed; one inside an inline module, such as a backend's
`mod backend { include!(...) }`, is not part of the API.

The generated classes are in the top-level package unless the library
declares one with `hxn::package!("name")`, which puts every class,
including the support classes it gets, in that package's directory.

| Output | Purpose |
|---|---|
| JSON manifest | Committed ABI description; regenerate and review API changes. |
| Rust adapters | C exports, HashLink primitives and Rayzor's plugin functions. |
| C headers and hxcpp glue | Boundary declarations and C++ conversion. |
| Haxe classes | One public API across runtimes. |

Attribute macros retain the Rust items and remove marker notes. The generator
writes separate adapter crates, which macro expansion cannot populate.

Adapters call every support function by its path, such as `hxn_hl::bytes`, and
import only types and macros. The parameters of a library function keep their
names in the adapter, so an imported function with the same name is hidden.
`this`, `out` and `err` are the adapters' own parameters, and the generator
refuses them.

Free functions become static methods of the library's class or `class = "Name"`.

The classes are the same on every runtime except Rayzor, whose classes have
the same API and [state who owns each object](rayzor.md). They call one
native class,
`Hxn<Library>Native`, which hxn-gen writes as declarations in Haxe types:
`static function greeter_greet(self:hxn.Handle, name:String):String;`. Its
`@:build(hxn.Native.library("<library>"))` gives each a body for the runtime
being compiled. On HashLink it calls the library's `@:hlNative` primitive,
converting text, bytes and lent functions. On hxcpp it calls the glue
header's function through an extern class, and gives a returned handle a
finalizer that releases it. Generated classes contain no inline C++ and no
runtime's types. A CPPIA script compiles against the same classes with
`-D dll_import` and calls those its hxcpp host contains.

## Adapter builds

`hxn` creates adapter crates under `target/hxn/<library>`, with the manifest
in the library directory. Cargo metadata locates `hxn-abi`, `hxn-hl` and
`hxn-rayzor` from the library's own `hxn` source; command and crate versions must match.
The adapter lockfile is refreshed when the library's `Cargo.lock` changes.
Support Haxe classes, headers and compiler arguments accompany the binding.

A static library does not carry the native libraries it needs to the
program's link. For hxcpp, `hxn` writes them into `link.xml`: what the build
scripts link, from cargo's messages, and what rustc lists for the archive
(`--print native-static-libs`), which includes what a crate links with
`#[link]`, such as a system framework. The C library, libm and libSystem are
left out, since every program links them, and so is an MSVC C runtime, since
hxcpp links its own. In a package, a library found in a build script's
directory, such as the import library the `windows` crate ships, is copied
beside `link.xml` and named from there; the others are the system's.
Cross builds use only build-script output beneath the selected target's
directory. Host build dependencies can run the same scripts for another
platform; their libraries and search paths do not belong in the target link.

Libraries maintaining adapters themselves call `hxn-gen` from build scripts,
as in `tests/counter`.

## Packaged bindings

`hxn.Bind.lib`, from the `hxn` haxelib a package depends on, finds the package
manifest, validates its version and adds the pre-generated classes.
Generating classes and adapters together prevents signature drift. The macro
adds header/archive paths, the target word size and the native library
selected by Haxe's target defines or `hxn_triple`.
For HashLink it copies the `.hdll`, or the `lib<library>.a` Ash links into a
wasm or mobile program, beside the program. A
`-D scriptable` host retains all binding and support classes for its
scripts.

See [packaging](../packaging.md) and [binding rules](../conventions/bindings.md).
