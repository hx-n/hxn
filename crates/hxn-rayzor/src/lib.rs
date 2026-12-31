//! Rayzor support: what a library's Rayzor adapter shares with every other.
//!
//! A Rayzor plugin is a shared library that lists its functions and the Haxe
//! extern method each implements. A
//! function takes and returns 64-bit integers, floats, booleans and pointers.
//! Text and bytes arrive as a pointer to the runtime's object.
//!
//! A failure is not raised from native code. [`call`] keeps its message for
//! the thread, and the binding takes it with [`failure`] and throws it once
//! the function has returned.

use std::cell::RefCell;
use std::ffi::c_void;

use hxn_abi::{Failure, Fault, Handle, RawHandle, Slice, SliceMut, catch, release};

/// A string or bytes object of the runtime.
pub type Object = *mut c_void;

unsafe extern "C" {
    fn rayzor_plugin_string_data(value: *const c_void) -> *const u8;
    fn rayzor_plugin_string_len(value: *const c_void) -> usize;
    fn rayzor_plugin_string_new(data: *const u8, len: usize) -> Object;
    fn rayzor_plugin_bytes_data(value: *const c_void) -> *const u8;
    fn rayzor_plugin_bytes_data_mut(value: Object) -> *mut u8;
    fn rayzor_plugin_bytes_len(value: *const c_void) -> usize;
    fn rayzor_plugin_bytes_new(data: *const u8, len: usize) -> Object;
}

/// The plugin ABI version these declarations match. Rayzor rejects a library
/// that reports another.
pub const ABI_VERSION: u32 = 2;

/// The most parameters a method can have.
pub const MAX_PARAMS: usize = 16;

/// The type of a parameter or result.
#[repr(u8)]
#[derive(Clone, Copy)]
pub enum Kind {
    Void = 0,
    I64 = 1,
    F64 = 2,
    Ptr = 3,
    Bool = 4,
}

/// One method of a Haxe extern class, and the symbol that implements it.
#[repr(C)]
pub struct Method {
    symbol: *const u8,
    symbol_len: usize,
    class: *const u8,
    class_len: usize,
    name: *const u8,
    name_len: usize,
    is_static: u8,
    param_count: u8,
    returns: u8,
    params: [u8; MAX_PARAMS],
}

// The pointers are to string literals.
unsafe impl Sync for Method {}

impl Method {
    /// The static method `class.name`, implemented by `symbol`.
    pub const fn new(
        class: &'static str,
        name: &'static str,
        symbol: &'static str,
        params: &[Kind],
        returns: Kind,
    ) -> Self {
        assert!(params.len() <= MAX_PARAMS);
        let mut kinds = [0; MAX_PARAMS];
        let mut at = 0;
        while at < params.len() {
            kinds[at] = params[at] as u8;
            at += 1;
        }
        Self {
            symbol: symbol.as_ptr(),
            symbol_len: symbol.len(),
            class: class.as_ptr(),
            class_len: class.len(),
            name: name.as_ptr(),
            name_len: name.len(),
            is_static: 1,
            param_count: params.len() as u8,
            returns: returns as u8,
            params: kinds,
        }
    }
}

/// A symbol's name and address.
#[repr(C)]
pub struct Symbol {
    name: *const u8,
    len: usize,
    address: *const c_void,
}

// The name is a string literal, and the address is a function's.
unsafe impl Sync for Symbol {}

impl Symbol {
    pub const fn new(name: &'static str, address: *const c_void) -> Self {
        Self {
            name: name.as_ptr(),
            len: name.len(),
            address,
        }
    }
}

/// What `rayzor_rpkg_entry` returns, for a library in an rpkg. For a library
/// loaded by path, Rayzor calls `plugin_describe` and `plugin_init`, which
/// return the same tables through [`listed`].
#[repr(C)]
pub struct Plugin {
    symbols: *const Symbol,
    symbol_count: usize,
    methods: *const Method,
    method_count: usize,
}

impl Plugin {
    pub const fn new(symbols: &'static [Symbol], methods: &'static [Method]) -> Self {
        Self {
            symbols: symbols.as_ptr(),
            symbol_count: symbols.len(),
            methods: methods.as_ptr(),
            method_count: methods.len(),
        }
    }
}

/// Writes a table's length to `count` and returns its first element.
///
/// # Safety
/// `count` is valid for writing.
pub unsafe fn listed<T>(table: &'static [T], count: *mut usize) -> *const T {
    unsafe { count.write(table.len()) };
    table.as_ptr()
}

thread_local! {
    static FAILED: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Runs an exported function's body. If it fails, keeps the message for
/// [`failure`] and returns the type's zero value.
pub fn call<T: Zero>(body: impl FnOnce() -> Result<T, Failure>) -> T {
    match catch(body) {
        Ok(value) => value,
        Err(failure) => {
            hxn_abi::thrown::keep(failure.value);
            FAILED.with(|failed| *failed.borrow_mut() = Some(failure.message));
            T::ZERO
        }
    }
}

/// The message of the failure this thread's last call met, as a string of the
/// runtime, or null if it succeeded. The next call returns null.
pub fn failure() -> Object {
    FAILED.with(|failed| {
        failed
            .borrow_mut()
            .take()
            .map_or(std::ptr::null_mut(), |message| string(&message))
    })
}

/// A value a failed call returns, which the binding does not read.
pub trait Zero {
    const ZERO: Self;
}

impl Zero for () {
    const ZERO: Self = ();
}

impl Zero for i64 {
    const ZERO: Self = 0;
}

impl Zero for f64 {
    const ZERO: Self = 0.0;
}

impl<T> Zero for *mut T {
    const ZERO: Self = std::ptr::null_mut();
}

/// The text of a string of the runtime.
///
/// # Safety
/// `value` is null or a string that lives through `'a`.
pub unsafe fn text<'a>(value: Object) -> Result<&'a str, Fault> {
    if value.is_null() {
        return Err(Fault::Null);
    }
    let len = unsafe { rayzor_plugin_string_len(value) };
    if len == 0 {
        return Ok("");
    }
    let bytes = unsafe { std::slice::from_raw_parts(rayzor_plugin_string_data(value), len) };
    std::str::from_utf8(bytes).map_err(|_| Fault::Encoding)
}

/// A new string of the runtime, which the caller owns.
pub fn string(text: &str) -> Object {
    unsafe { rayzor_plugin_string_new(text.as_ptr(), text.len()) }
}

/// The memory of a bytes object.
///
/// # Safety
/// `value` is null or a bytes object that lives through `'a`, and nothing
/// writes it while the result is used.
pub unsafe fn slice<'a>(value: Object) -> Result<Slice<'a>, Fault> {
    if value.is_null() {
        return Err(Fault::Null);
    }
    unsafe {
        Ok(Slice::from_raw(
            rayzor_plugin_bytes_data(value),
            rayzor_plugin_bytes_len(value),
        ))
    }
}

/// The memory of a bytes object, to write.
///
/// # Safety
/// As for [`slice`], and nothing else reads it while the result is used.
pub unsafe fn slice_mut<'a>(value: Object) -> Result<SliceMut<'a>, Fault> {
    if value.is_null() {
        return Err(Fault::Null);
    }
    unsafe {
        Ok(SliceMut::from_raw(
            rayzor_plugin_bytes_data_mut(value),
            rayzor_plugin_bytes_len(value),
        ))
    }
}

/// A new bytes object of the runtime, which the caller owns.
pub fn bytes(value: &[u8]) -> Result<Object, Fault> {
    let made = unsafe { rayzor_plugin_bytes_new(value.as_ptr(), value.len()) };
    if made.is_null() {
        return Err(Fault::TooLarge);
    }
    Ok(made)
}

/// The value of the failure this thread just met, as a bytes object, or null
/// if it had none.
pub fn thrown() -> Object {
    let value = hxn_abi::thrown::take();
    if value.is_empty() {
        return std::ptr::null_mut();
    }
    bytes(&value).unwrap_or(std::ptr::null_mut())
}

/// The handle an object holds. An object that was closed holds null, because
/// `close` frees the handle.
///
/// # Safety
/// As for [`Handle::from_raw`].
pub unsafe fn open<'a, T: Send + 'static>(raw: RawHandle) -> Result<&'a Handle<T>, Fault> {
    if raw.is_null() {
        return Err(Fault::Closed);
    }
    unsafe { Handle::from_raw(raw) }
}

/// Takes the value out of the handle and frees the handle, which no object
/// refers to afterwards.
///
/// # Safety
/// As for [`release`].
pub unsafe fn take<T: Send + 'static>(raw: RawHandle) -> Result<T, Fault> {
    let value = unsafe { open::<T>(raw) }?.take()?.ok_or(Fault::Closed)?;
    unsafe { release(raw) };
    Ok(value)
}
