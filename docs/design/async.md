# Futures, streams and scheduling

[Design](../design.md) · [Conventions](../conventions.md)

Results stay in Rust-owned storage until Haxe retrieves them. Producer threads
never touch the runtime or its heap.

| Rust constructor | Result | Haxe |
|---|---|---|
| `pending()` | One result, which settles once. Dropping every producer cancels it and wakes waiters. | `Future.await`, `then` |
| `channel()` | Every item in order. It ends after all senders drop, or with a failure after earlier items. | `Stream` iteration, `listen` |
| `signal()` | Latest value. | `Signal`, `Reactive.follow` |

Repeated future settlement returns false. After the reader is gone, `send`
and `set` return false.

`map`, `flatMap` and `recover` derive a future from another, and it
settles during the source's delivery. `Future.resolved` and
`Future.rejected` create settled futures. `await` on a derived future waits
for the native future at its root, and `then` on one that has already
settled calls back at once.

Futures and streams carry scalars, text, bytes, data, objects, object lists,
optional objects or `()` (`hxn.Unit`). Signals carry scalars, text and
cloneable data. Taking objects transfers ownership to Haxe. Object lists
use the [completed-stream protocol](handles.md#ownership).

`async fn` becomes a future started with `spawn`. It owns copied text/bytes
and shared object references. The receiver is `self` or shared `&self`.
Call-only borrows, cells and Haxe functions are rejected. `Result` errors
fail the future, as [typed failures](boundary.md#failures) describes.

## Scheduling

| Entry point | With threads | Without threads |
|---|---|---|
| `spawn(async { … })` | Worker pool. It polls only after a wake. | Calling thread's queue. |
| `stepped(\|\| …)` | Worker pool. | Calling thread's queue. |
| `spawn_blocking(\|\| …)` | Dedicated thread. | Runs before returning. |

The schedulers use `krio-parallel` and `krio-runtime`. `spawn` and `stepped`
run their first step before returning. Waiting futures sleep until woken.
Without threads, waits advance a bounded queue slice so the host can yield.

Use `stepped` for computation: `Poll::Pending` requests another immediate
step. Use `spawn` for work that waits. Tasks never call Haxe functions.

## Delivery

Each binding has one `hxn.Inbox`. Statically linked adapters can share their
native outbox. Watched result ids are queued once until read. Unwatched
results add no entries. An inbox forwards consumed ids to other interested
inboxes, which check their own values on their delivery thread.
Independently allocated ids can overlap, so a notification is a readiness
hint, not permission to take a pending value. Watchers run in production
order as one batch per inbox.

`hxn.Loop` delivers through the Haxe event loop on the thread that first
requested delivery. For an application-owned loop, set `Loop.manual` and
call `Loop.sync()`. Automatic delivery then no longer keeps the event loop
alive.

With threads, one Haxe thread waits for every library. It waits on each
library with watched results in turn, in slices that together take 20 ms.
It then runs each ready library's delivery on that library's event loop.
Each program has one delivery thread for all the libraries that it links.
The thread starts at the first watch and sleeps while nothing is watched, so
it never starts again. A runtime with a fixed number of threads, such as a
threaded Ash web page, therefore gives it a thread only once.

Under hxcpp and Emscripten, `hxn.native.Emscripten.later` runs work from the
host's event loop. If work throws, the exception is printed to stderr and the
rest of the work still runs. When nothing keeps the program alive, it exits
with status 1.

`hxn_future::together(|| { … })` batches related signal writes. Scopes on
different threads serialize, and host reads wait until the scope ends. Rust
reads never wait. Effects run after the complete batch is read.

See [reactivity](reactivity.md) and [thread rules](../conventions/threads.md).
