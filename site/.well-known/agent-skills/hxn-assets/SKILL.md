---
name: hxn-assets
description: Use or change hxn-assets typed embedded and dynamic values, metadata catalogs, HTTP/WS streams, content identity, byte caching and the hxn assets CLI.
---

Declare assets in a class with `@:build(hxn.assets.Assets.build())`. Static
fields use `@:asset("path")` or `@:asset("address", "path")`, and their types
describe the payload: JSON as Dynamic, anonymous structures or typedefs, text
as String, binary data as Bytes, or PNG pixels as ImageData. Data that is
known at compile time is decoded and embedded. The addresses are generated
separately as `Class.addresses.Field`, and `catalog()` generates the
descriptors. To get SHA-256 IDs, add `@:contentAddressed` to a field or to the
class.

Mark data that is not available or not decodable at compile time with
`@:dynamicAsset`. The declared payload type selects the decoder and checks the
JSON shape. A Dynamic field gets raw bytes for the application to decode,
unless a format or decoder is given. `@:assetFormat` selects a built-in format,
and `@:assetDecode(fn)` selects a decoder of the application from Bytes to the
payload. The generated `load(loader)` returns a future and sets the dynamic
fields together. Read them after it completes. `unload()` clears them and
cancels pending loads. If source revisions change, invalidate the loader cache
separately. GPU textures need a device, but ImageData is CPU pixels. PNG is
the built-in image codec.

Use `@:assetDependsOn(OtherField)` for dependencies, and the group, label and
media type metadata that the design guide lists. Users do not write catalog
records or digests by hand. Direct catalog construction is for imports and
validation tests.

For remote assets, use dynamic HTTP(S) declarations, and `AssetStream<T>` for
WS(S). RemoteSource also supports HTTP byte-chunk streams and a borrowed local
source. The payload type of a stream selects the decoder of each message. HTTP
chunks have no record boundaries, so keep them as Bytes or add explicit
framing. `AssetStream.next` returns a future with separate `done`, `value` and
`text` fields. Mapped views share one reader and one connection. Close a
stream on unload, on a failed or replaced load, or on explicit cancellation.
Keep queues and messages bounded. Never fetch a URI at compile time. The
application configures authentication and reconnection. TLS verification
stays on in production.

Use AssetLoader to load bytes asynchronously, and FileSource to borrow an
`hxn.file.Storage`. Custom AssetSource and CatalogSource providers return
`hxn.Future`. The bytes that a loader returns are owned copies. Unloading must
also invalidate cache writes that are still in progress.

The installed haxelib supplies `hxn assets catalog` and `hxn assets stage`.
Each takes `--source`, `--out` and an optional `--content-addressed`. The
compiler integration uses `hxn_assets_dir` and stages the generated catalog of
the declarations. A directory import without declarations can use
`hxn_assets_content_addressed`. Users run hxn and installed haxelibs, not
shell scripts of the repository.

Read the [asset API](https://github.com/hx-n/hxn-assets/blob/main/packages/hxn-assets/README.md),
the [design](https://github.com/hx-n/hxn-assets/blob/main/docs/design.md)
and the [conventions](https://github.com/hx-n/hxn-assets/blob/main/docs/conventions.md).
Use the git-bug tracker of this repository. Loading assets needs no service.

## Values of abstract types

A typed dynamic payload can hold an abstract marked `@:assetValue`. The
decoder reads it as its underlying type. The `KnowledgeRef` of hxn-graphdb
carries the mark. So a `@:knowledge` typedef can be an asset payload type, and
`Knowledge.capture` of an asset field keeps its address and content ID. See
[hxn-graphdb](https://github.com/hx-n/hxn-graphdb).

## Macro changes and tests

For a macro change, run the annotation suite in `tests/assets/run.py`. It
covers compilation-server reuse, asset edits and full DCE. Compare the staged
descriptors with the generated runtime catalog. Normalize the separators of
host file systems before you compare canonical paths for containment, also for
Windows compilation and staging. Keep the rejection of symlinks that escape.
Asset files are module dependencies of the compiler. If you change the macro
generation or the staging, keep that invalidation.

When you distribute runtime decoders, keep their license terms.
The [codec notices](https://github.com/hx-n/hxn-assets/blob/main/packages/hxn-assets/third-party/NOTICES.md)
list them.
An edit to an embedded resource must invalidate the compiler-server cache, as
an edit to a descriptor or a hash does.

The remote transport tests use local HTTP(S), WS and WSS servers in
`tests/assets/remote.py`. Its temporary CA and its browser flag are for tests
only. The transport does not implement a CRDT.

## Logging

Diagnostics use core `hxn.Log` with target `hxn.assets`. The application owns
`Log.level` and `Log.sink`. Frame loops drain native records at
`hxn.Loop.sync()`, and idle background work uses `Log.flush()`.

## Repository CI

The [CI workflows](https://github.com/hx-n/hxn-assets/tree/main/.github/workflows)
run the Rust and macro checks. They run the native file, asset and remote
fixtures on Linux, macOS and Windows, and real Chrome pages with Ash and both
hxcpp wasm modes. Reuse the bounded runners in `tests/ci`, which are test
tools of the repository, not user commands.

The [mobile fixture](https://github.com/hx-n/hxn-assets/blob/main/tests/mobile/run.py)
checks bundle and APK reads, persistence across new app processes, shared
logging and real URI traffic. Run it with hl (Ash ahead of time) and cpp, on
the iOS simulator and the Android emulator. Its app hosts and its Android
context shim are for tests only, so keep them out of user tools.
