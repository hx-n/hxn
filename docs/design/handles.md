# Handles and shared state

[Design](../design.md) · [Conventions](../conventions.md)

`Handle<T>` drops its value at `close()` and frees its allocation at
finalization. Access to closed, foreign or wrongly typed handles fails.
Conflicting runtime borrows return `Busy`, including re-entry from callbacks.
Values must be `Send` because finalizers may run on another thread.

## Ownership

| Rust position | Effect |
|---|---|
| `&T`, `&mut T` parameter | Shared or exclusive borrow for the call. |
| `T` parameter or `self` receiver | Moves the value; closes the Haxe object even if the call fails. |
| `T` result | Creates a new Haxe owner. |
| `Option<T>` | Allows `null`. |
| `Vec<T>` result | Produces an array of owned Haxe objects. |

Borrowed returns are unsupported. A child needing its parent keeps a shared
reference. Object lists transfer through a completed stream that Haxe drains
before returning; untaken values remain owned by Rust.

Host objects stay in Haxe fields or tables; Rust may retain their ids.
Native GC roots would hide reference cycles from the collector.

## Shared interfaces

`#[hxn::interface(shared)]` stores one `Arc` per handle and requires
`Send + Sync`. Methods take `&self`; mutation uses interior mutability.

| Operation | Effect |
|---|---|
| Accept `&T` | Borrows for the call. |
| Accept `Arc<T>` | Lets Rust retain a reference. |
| Return `T` or `Arc<T>` | Creates a Haxe object owning one reference. |
| `same(other)` | Compares underlying identity. |
| `close()` or finalization | Releases that object's reference. An interface with a `close` of its own is released by finalization only. Rayzor has no finalization, and [drops](rayzor.md#ownership) the object instead. |
| `weak()` / `upgrade()` | Produces `<Interface>Weak` / a new owner, or null after destruction. |

The value is dropped after the last reference, including references held by
Rust. Use weak references for parent links that would otherwise form cycles.

## Open objects

`hxn check --handles` compiles the program with `-D hxn_handles`, which counts
the objects that the program creates and does not close. An object leaves the
count when the program closes it or gives it to the library. A collection does
not change the count, so the result is the same on every runtime that has a
collector. On Rayzor, an object that the compiler drops leaves the count too.

`hxn.Loop.exit` prints each class with open objects and exits with status 1 if
there are any. If there are none, it lists the libraries that it counted. Only
a binding that this version of hxn generated is counted, and a program with no
counted library fails. `check --handles` requires this report from the program.
`hxn.Handles.open()` returns the same list at any time.

The count covers the classes with a generated `close()`. Futures, streams,
signals and atomic cells have none. An interface with a `close` of its own keeps
its handle until finalization.

`hxn_abi::open` keeps the count for each library. Without the define, creating
an object costs one check of a flag.

## Atomics

| Rust | Haxe | Lifetime |
|---|---|---|
| `&AtomicI32`, `&AtomicFlag` | `hxn.AtomicInt`, `hxn.AtomicBool` | Borrowed for the call. |
| `Arc<AtomicI32>`, `Arc<AtomicFlag>` | The same classes over Rust memory | Kept alive by the Haxe object; no `close()`. |

Both sides operate on the same four-byte cell. Flags use integer 0/1;
Rust's one-byte `AtomicBool` is incompatible. See [thread rules](../conventions/threads.md).
