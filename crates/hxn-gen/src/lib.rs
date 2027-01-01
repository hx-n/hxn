//! Generates everything a runtime needs to call a library, from the
//! library's source.
//!
//! [`parse`] reads the items a library marked with `#[hxn::interface]` and
//! `#[hxn::methods]` into a [`Library`]. The emitters write from that:
//!
//! | Output | From |
//! |---|---|
//! | the manifest, which is committed and reviewed | [`manifest`] |
//! | the adapter over the plain C ABI, for hxcpp | [`c_adapter`] |
//! | the adapter exporting HashLink primitives | [`hl_adapter`] |
//! | the C header for the C ABI adapter | [`c_header`] |
//! | the C++ glue hxcpp calls it through | [`cpp_glue`] |
//! | the Haxe classes, the same on every runtime but Rayzor | [`haxe_classes`] |
//! | the adapter for Rayzor, and its Haxe classes | [`rayzor_adapter`], [`rayzor_classes`] |
//!
//! The library itself is not changed and depends on no runtime. Each adapter
//! is emitted as the text of a source file that a separate thin crate
//! includes, usually from a build script, so the library is compiled once for
//! whichever binding is built.

mod c;
mod classes;
mod data;
mod haxe;
mod later;
mod lent;
mod logging;
mod manifest;
mod model;
mod names;
mod open;
mod parse;
mod rayzor;
mod rust;

pub use c::{c_header, cpp_glue};
pub use classes::haxe_classes;
pub use haxe::File;
pub use manifest::manifest;
pub use model::{
    Case, Data, Enumeration, Error, Field, FieldDefault, Interface, Library, Method, Number, Param,
    Receiver, Record, Tagged, Type, Variant,
};
pub use parse::{parse, parse_crate, parse_crate_with};
pub use rayzor::{rayzor_adapter, rayzor_classes, rayzor_unsupported};
pub use rust::{c_adapter, hl_adapter};
