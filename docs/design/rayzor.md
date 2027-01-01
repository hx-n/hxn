# Rayzor

[Design](../design.md) · [Conventions](../conventions.md)

Rayzor compiles Haxe itself and has no garbage collector. Its binding differs
from the others in two ways: the classes state who owns each object, and the
adapter is a plugin that Rayzor loads by path.

## Ownership

Each class is marked `@:move`, so an object has one owner. Rayzor's compiler
rejects a use of the object after it is closed or given away. The library's
Rust signatures decide what each call does:

| Rust | Haxe on Rayzor |
|---|---|
| `&self`, `&mut self` | A call that borrows the object. |
| `self` | `@:consume`: the object cannot be used afterwards. |
| `&T`, `&mut T`, and `Option` of either | `@:borrow`: the caller keeps the object. |
| `T`, `Option<T>` | `@:owned`: the caller gives the object away. |
| Returns `T`, `Option<T>` | A new object, which the caller owns. |

The public API has the same names and types on every runtime. Each class also
has `@:derive(Drop)`, and its `drop()` frees the value and the handle. Rayzor's
compiler calls `drop()` where the owner of the object goes out of scope.
`close()` is `@:consume`, and it releases the object at a point that the
program chooses. If a library gives an interface a `close` of its own, as
`Window` has, that method borrows the object, and `drop()` releases it.

[`hxn check --handles`](handles.md#open-objects) lists the objects that are
still open when the program exits.

Closing or giving away an object also sets its handle to null. A use that the
compiler does not see then throws "handle is closed".

## Adapter

`hxn_gen::rayzor_adapter` writes functions that take and return 64-bit
integers, floats and pointers. Text and bytes arrive as a pointer to Rayzor's
string or bytes object. A call reads and writes the memory of the bytes object
itself, without a copy. Tables list each function and the method of the extern
class that it implements. `hxn-rayzor` declares the layout of the tables and
imports Rayzor's string and bytes functions.

Number buffers such as `hxn.Float32Buffer` hold their elements in a bytes
object, and the adapter views its memory as a slice of numbers. For
`&AtomicI32` and `&AtomicFlag`, the adapter receives the address of the cell in
`hxn.AtomicInt` or `hxn.AtomicBool`, and both sides operate on the same memory.

Plain data crosses as bytes, in the encoding that every runtime uses. The
generated data classes are the same ones as on the other runtimes.

Native code does not raise an exception. A function that fails keeps the
message for its thread and returns zero. The native class then takes the
message and throws it. When the library failed with a data type of its own,
the generated class catches that exception and throws the typed one.

`hxn_gen::rayzor_classes` writes the native class as plain Haxe, so
`hxn.Native` has no Rayzor implementation. The adapter's functions pass
booleans, numbers, text, bytes, number buffers, atomic cells, plain data and
objects with one owner. Cells are parameters only. For an item of any other
type, `hxn` stops the build and prints the name of the item.

## Running a program

`hxn run rayzor` writes a `rayzor.toml` with the class paths, the defines and
the path of the library to `target/hxn/<library>/rayzor`. An entry class in the
same directory calls the program's `main`. `HXN_RAYZOR` sets the Rayzor command
and its options.

See [handles](handles.md) and [memory](memory.md) for the other runtimes.
