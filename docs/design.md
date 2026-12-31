# Design

hxn shares a Rust library across Haxe runtimes through generated adapters.
For usage, see [CLI commands](cli.md), [packaging](packaging.md) and
[C imports](design/c-import.md). Contribution rules are in [Conventions](conventions.md).

## Architecture and values

- [Architecture and runtimes](design/architecture.md)
- [Boundary types and failures](design/boundary.md)
- [Data and serialization](design/data.md)
- [Handles and shared state](design/handles.md)
- [Garbage collection and native memory](design/memory.md)

## Calls and work

- [Haxe callbacks](design/callbacks.md)
- [Futures, streams and scheduling](design/async.md)
- [Reactivity](design/reactivity.md)
- [Binding generation](design/generation.md)
- [Rayzor](design/rayzor.md)
- [Logging](design/logging.md)
- [CLI extensions](design/cli-extensions.md)
