---
name: hxn-graphdb
description: Use or change hxn-graphdb, the embedded graph database for Haxe on KyuGraph. Covers knowledge metadata, snapshots, @:tracked values and the tracker, publication, Cypher queries, checkpoints and the query engines.
---

Annotate a class or typedef with `@:knowledge("Type", 1)` and one `@:identity`
String field. Select facts with `@:fact`, and relations with
`@:relation("NAME")` on fields of `hxn.graphdb.KnowledgeRef<T>`.
`@:spatial("world", "unit")` selects a point or a box. `Knowledge.capture(value)` reads the annotated fields into a
complete snapshot and excludes the others. `Knowledge.captureFields(value,
["goal"])` reads a partial snapshot of the named fields, for an entity that was
already published complete. The spatial field and its world relation go
together. `Knowledge.remove(value)` makes a tombstone.

Publish snapshots with `new Knowledge(namespace, source, sink)` and
`publish(revision, snapshots)`, with increasing revisions per namespace and
source. After a failure, `retry()` sends the same batch before another revision
can go out. The publisher keeps no durable outbox and does no CRDT merging.
Namespaces organize data but do not authorize access.

`new KnowledgeTracker(namespace, source, sink, interval)` publishes changes
without manual capture. Mark what it publishes with `@:tracked`. On a
`@:knowledge` class, each instance registers at its first write, in its
constructor, and the generated setters of its annotated fields mark writes. On
a static field, including an asset field, the value is read at each flush. On
a static `Array` or `Map`, each member is tracked, and a removed member gets a
tombstone. `Knowledge.forget(instance)` deletes a tracked instance. A tracker
created with `annotated` set to false skips `@:tracked` values.
`tracker.track(value)` adds a value by hand, and `tracker.untrack(value)`
deletes it at the next flush. `flush()` compares
each tracked value with what the sink accepted. It publishes new entities
complete, changed ones as partial snapshots, and removed ones as tombstones.
Revisions are automatic, and a sink that implements `KnowledgeRevisions`
lets them continue after a restart. A failed batch goes out again at the next
flush. With an interval in seconds, a timer flushes the tracker, and keeps the
program running until `close()`. A frame loop with `hxn.Loop.manual`
calls `flush()` itself. The identity of a tracked value must not change.

`KnowledgeGraph.open()` returns a future of a graph in memory, and
`open(directory)` stores it in a native directory. The graph is a
`KnowledgeSink`. `query(cypher, parameters)` returns owned typed rows. Bind
values as named parameters. `save(storage, path)` and
`KnowledgeGraph.load(storage, path)` write and read a checkpoint with
`hxn.file.Storage`, which in a web page is IndexedDB. `snapshot()` and
`restore(bytes)` move the same bytes. Await pending work before `close()`.
`MemoryKnowledgeSink` keeps snapshots in Haxe for relationship and box queries.

`-D hxn_graphdb_jit=auto|on|off` selects the engine at compile time. The
default is `auto`. It takes the JIT engine on desktop and Android, and the
scalar engine on iOS and wasm. `on` fails
at compile time on a target without it. The `jit` property reports the engine
in use. A CPPIA script and its host must select the same engine. Emscripten
programs that use the graph get an 8 MiB stack, and
`-D hxn_graphdb_stack_size=<bytes>` changes it.

With hxn-assets, an asset's typed payload can be an annotated typedef, and
`Knowledge.capture` of the asset field keeps its address and content id.
Capture a dynamic asset after its load completes.

Read the [knowledge guide](https://github.com/hx-n/hxn-graphdb/blob/main/docs/knowledge.md)
and the [example](https://github.com/hx-n/hxn-graphdb/tree/main/examples/knowledge).
The [design](https://github.com/hx-n/hxn-graphdb/blob/main/docs/design.md) and
[conventions](https://github.com/hx-n/hxn-graphdb/blob/main/docs/conventions.md)
cover the implementation.
`tests/knowledge/run.py` checks the schema diagnostics, full DCE and
compiler-server reuse, and `--adapter` adds KyuGraph replay. `tests/ci/run.py`
runs the binding on each runtime, and `tests/release/run.py` checks the
installed ZIP with Rust disabled. Use this repository's git-bug tracker.

When you distribute binaries, retain the applicable
[dependency licenses and notices](https://github.com/hx-n/hxn-graphdb/blob/main/packages/hxn-graphdb/third-party/NOTICES.md).
Release packages include `third-party/`.

Diagnostics use core `hxn.Log` with the target `hxn.graphdb`.
