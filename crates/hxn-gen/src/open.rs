//! The count of the library's objects that a program did not close, which
//! `hxn check --handles` requires to be zero.
//!
//! The adapter and the Haxe classes refer to a class by its position in
//! [`closable`], so the count crosses as integers only.

use crate::haxe::own_close;
use crate::model::Library;
use crate::names::{open_export, track_export, weak_class};
use crate::rust::held;

// The Haxe classes with a `close()` that releases the handle, and the Rust
// type each one's handle holds. A class whose `close` is the library's own
// keeps its handle until it is collected, so it is not counted.
fn closable(library: &Library) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for interface in library.interfaces.iter().filter(|i| !i.namespace) {
        if !own_close(interface) {
            out.push((interface.name.clone(), held(library, &interface.name)));
        }
        if interface.shared {
            out.push((
                weak_class(&interface.name),
                format!("Weak<{}>", interface.name),
            ));
        }
    }
    out
}

/// The Rust expression for the number of open objects of the class at
/// `index`, which is a variable of any integer type.
pub(crate) fn rust_count(library: &Library) -> String {
    let arms: String = closable(library)
        .iter()
        .enumerate()
        .map(|(index, (_, held))| {
            format!("        {index} => hxn_abi::open::unclosed::<{held}>(),\n")
        })
        .collect();
    format!("match index {{\n{arms}        _ => 0,\n    }}")
}

/// The exports over the C ABI, which HashLink's adapter has as well.
pub(crate) fn rust_exports(library: &Library) -> String {
    format!(
        "\n// Starts the count of the objects the program does not close, and returns it\n// for the class at `index`.\n#[unsafe(no_mangle)]\npub extern \"C\" fn {track}() {{\n    hxn_abi::open::track();\n}}\n\n#[unsafe(no_mangle)]\npub extern \"C\" fn {open}(index: i32) -> i32 {{\n    let count: usize = {count};\n    i32::try_from(count).unwrap_or(i32::MAX)\n}}\n",
        track = track_export(library),
        open = open_export(library),
        count = rust_count(library),
    )
}

/// The Haxe field that registers the library's classes with `hxn.Handles`,
/// which starts the count in a program compiled to keep it. `native` is the
/// class that declares the library's functions.
pub(crate) fn haxe_field(library: &Library, native: &str) -> String {
    let names: Vec<String> = closable(library)
        .iter()
        .map(|(name, _)| format!("\"{name}\""))
        .collect();
    format!(
        "\t@:keep static final handles = hxn.Handles.watch(\"{}\", [{}], () -> {native}.handles_track(), index -> {native}.handles_open(index));\n",
        library.name,
        names.join(", "),
    )
}
