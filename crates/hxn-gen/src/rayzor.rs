//! The binding for Rayzor: the adapter, whose functions take and return only
//! scalars and pointers, and the Haxe classes that call it.
//!
//! Rayzor has no garbage collector, so its classes are not the ones of the
//! other runtimes. Each is marked `@:move`: an object has one owner, and
//! Rayzor's compiler rejects a use after the object is closed or given away.
//! Which call borrows an object and which takes it comes from the library's
//! Rust signatures. Each class also derives `Drop`, so Rayzor releases an
//! object where its owner goes out of scope. That frees the handle as well as
//! the value, since no finalizer runs later.

use crate::classes::thrown_file;
use crate::data;
use crate::haxe::{
    File, HEADER, NAMESPACE_DOCS, body, docs, in_package, own_close, read, signature_with, thrown,
    written,
};
use crate::model::{Data, Interface, Library, Method, Receiver, Type};
use crate::names::{
    export, has_receiver, haxe_param, local, native_class, open_export, thrown_class,
    thrown_export, track_export,
};
use crate::open;
use crate::rust;

/// The first item of the library that the Rayzor binding has no form for, as
/// a message for the library's author.
pub fn rayzor_unsupported(library: &Library) -> Option<String> {
    library.interfaces.iter().find_map(|interface| {
        if interface.shared {
            return Some(format!(
                "`{}` is a shared interface, which hxn does not bind for Rayzor",
                interface.name
            ));
        }
        interface.methods.iter().find_map(|method| {
            let what = unsupported(method)?;
            Some(format!("`{}::{}` {what}", interface.name, method.name))
        })
    })
}

fn unsupported(method: &Method) -> Option<String> {
    let taken = method.params.iter().find_map(|param| {
        let crosses = matches!(
            param.ty,
            Type::Bool
                | Type::I32
                | Type::I64
                | Type::F64
                | Type::Str
                | Type::Bytes
                | Type::BytesMut
                | Type::AtomicInt
                | Type::AtomicBool
                | Type::Handle { .. }
        );
        (!crosses).then(|| format!("has a parameter, `{}`, of a type", param.name))
    });
    let returned = !matches!(
        method.returns,
        Type::Void
            | Type::Bool
            | Type::I32
            | Type::I64
            | Type::F64
            | Type::Str
            | Type::Bytes
            | Type::Handle { .. }
    );
    let what = taken.or_else(|| returned.then(|| String::from("has a result of a type")))?;
    Some(format!("{what} that hxn does not bind for Rayzor"))
}

// How a type crosses: the Rust type of the exported function, and the `Kind`
// that describes it to Rayzor.
fn crossing(ty: &Type) -> (&'static str, &'static str) {
    match ty {
        Type::Void => ("()", "Void"),
        Type::Bool => ("i64", "Bool"),
        Type::I32 | Type::I64 => ("i64", "I64"),
        Type::F64 => ("f64", "F64"),
        Type::Str | Type::Bytes | Type::BytesMut => ("Object", "Ptr"),
        Type::AtomicInt | Type::AtomicBool => ("*mut i32", "Ptr"),
        Type::Handle { .. } => ("RawHandle", "Ptr"),
        _ => unreachable!("rejected by rayzor_unsupported"),
    }
}

// One exported function: its symbol, the extern method it implements, and
// the kinds of its parameters and result.
struct Export {
    symbol: String,
    method: String,
    params: Vec<&'static str>,
    returns: &'static str,
}

fn method(library: &Library, interface: &Interface, method: &Method) -> (String, Export) {
    let mut params = Vec::new();
    let mut kinds = Vec::new();
    let mut body = Vec::new();
    if has_receiver(method) {
        params.push(String::from("this: RawHandle"));
        kinds.push("Ptr");
        let name = &interface.name;
        body.push(match method.receiver {
            // The handle is freed with the value taken out of it.
            Receiver::Owned => format!("let this = hxn_rayzor::take::<{name}>(this)?;"),
            _ => rust::receiver(method, &format!("hxn_rayzor::open::<{name}>(this)"))
                .expect("a method with a receiver"),
        });
    }
    let mut arguments = Vec::new();
    for param in &method.params {
        let name = &param.name;
        let (ty, kind) = crossing(&param.ty);
        params.push(format!("{name}: {ty}"));
        kinds.push(kind);
        if let Some(data) = &param.data {
            if matches!(data, Data::Enum(_)) {
                body.push(format!("let {name} = {name} as i32;"));
            }
            let (statement, argument) = rust::decoded(
                param,
                data,
                &format!("hxn_rayzor::slice({name})?.as_bytes()?"),
            );
            body.extend(statement);
            arguments.push(argument);
            continue;
        }
        if param.elements.is_some() {
            let bytes = if param.ty == Type::BytesMut {
                format!("hxn_rayzor::slice_mut({name})?.into_bytes()?")
            } else {
                format!("hxn_rayzor::slice({name})?.as_bytes()?")
            };
            let (statement, argument) = rust::viewed(param, &bytes);
            body.push(statement);
            arguments.push(argument);
            continue;
        }
        arguments.push(match &param.ty {
            // Only the low byte of a boolean is defined.
            Type::Bool => format!("{name} & 0xff != 0"),
            Type::I32 => rust::narrowed(param.number, &format!("{name} as i32")),
            Type::I64 | Type::F64 => rust::narrowed(param.number, name),
            Type::Str => format!("hxn_rayzor::text({name})?"),
            Type::Bytes => format!("hxn_rayzor::slice({name})?.as_bytes()?"),
            Type::BytesMut => format!("hxn_rayzor::slice_mut({name})?.into_bytes()?"),
            Type::AtomicInt | Type::AtomicBool => {
                let (statement, argument) = rust::lent(param);
                body.push(statement);
                argument
            }
            Type::Handle {
                interface,
                nullable,
            } if param.taken => {
                let taken = format!("hxn_rayzor::take::<{interface}>({name})?");
                body.push(if *nullable {
                    format!("let {name} = if {name}.is_null() {{ None }} else {{ Some({taken}) }};")
                } else {
                    format!("let {name} = {taken};")
                });
                name.clone()
            }
            Type::Handle {
                interface,
                nullable,
            } => {
                let (statement, argument) = rust::borrowed(param, *nullable, false, |name| {
                    format!("hxn_rayzor::open::<{interface}>({name})")
                });
                body.push(statement);
                argument
            }
            _ => unreachable!("rejected by rayzor_unsupported"),
        });
    }
    body.splice(
        0..0,
        rust::apart_checks(method, |param| {
            format!("hxn_rayzor::slice({})?.addresses()", param.name)
        }),
    );
    let call = rust::encoded(method, rust::call(interface, method, &arguments));
    let (returns, kind) = crossing(&method.returns);
    body.push(match &method.returns {
        Type::Void => format!("{call};\n            Ok(())"),
        Type::Bool | Type::I32 => format!(
            "Ok(i64::from({}))",
            rust::widened(method.returns_number, &call)
        ),
        Type::I64 | Type::F64 => format!("Ok({})", rust::widened(method.returns_number, &call)),
        Type::Str => format!("Ok(hxn_rayzor::string({call}.as_ref()))"),
        Type::Bytes => format!("Ok(hxn_rayzor::bytes({call}.as_ref())?)"),
        Type::Handle { .. } => rust::handed(library, method, &call, "Handle::into_raw"),
        _ => unreachable!("rejected by rayzor_unsupported"),
    });
    let symbol = export(library, &interface.name, &method.name);
    let text = function(&symbol, &params, returns, &body);
    (
        text,
        Export {
            symbol,
            method: local(&interface.name, &method.name),
            params: kinds,
            returns: kind,
        },
    )
}

// The helpers are called by path, so a parameter can have the name of one.
fn function(symbol: &str, params: &[String], returns: &str, body: &[String]) -> String {
    let returns = match returns {
        "()" => String::new(),
        ty => format!(" -> {ty}"),
    };
    format!(
        "\n#[allow(unused_unsafe)]\n#[unsafe(no_mangle)]\npub unsafe extern \"C\" fn {symbol}({}){returns} {{\n    unsafe {{\n        hxn_rayzor::call(|| {{\n            {}\n        }})\n    }}\n}}\n",
        params.join(", "),
        body.join("\n            "),
    )
}

// The class Rayzor's descriptors list the functions under, which the extern
// class names with `@:native`.
fn native_name(library: &Library) -> String {
    format!("hxn_{}::Exports", library.name)
}

/// The adapter for Rayzor, which [`rayzor_unsupported`] accepted. `core` is
/// the path the library's items are found under.
pub fn rayzor_adapter(library: &Library, core: &str) -> String {
    let mut out = String::from(rust::HEADER);
    out.push_str(
        "\n#[allow(unused_imports)]\nuse hxn_abi::{AtomicFlag, Fault, Handle, RawHandle, Status};\n#[allow(unused_imports)]\nuse std::sync::atomic::AtomicI32;\n#[allow(unused_imports)]\nuse hxn_rayzor::{Kind, Method, Object, Plugin, Symbol};\n",
    );
    out.push_str(&rust::imports(library, core));
    out.push_str(&data::rust_codec(library));
    out.push_str(&data::rust_throwers(library));
    let mut exports = Vec::new();
    for interface in &library.interfaces {
        for m in &interface.methods {
            let (text, export) = method(library, interface, m);
            out.push_str(&text);
            exports.push(export);
        }
        if interface.namespace {
            continue;
        }
        let symbol = export(library, &interface.name, "drop");
        // Closing twice is not an error: a closed object holds null.
        out.push_str(&function(
            &symbol,
            &[String::from("this: RawHandle")],
            "()",
            &[format!(
                "if !this.is_null() {{\n                drop(hxn_rayzor::take::<{}>(this)?);\n            }}\n            Ok(())",
                interface.name
            )],
        ));
        exports.push(Export {
            symbol,
            method: local(&interface.name, "drop"),
            params: vec!["Ptr"],
            returns: "Void",
        });
    }
    let failure = format!("hxn_{}_failure", library.name);
    out.push_str(&format!(
        "\n// The message of the failure the last call on this thread met, or null.\n#[unsafe(no_mangle)]\npub extern \"C\" fn {failure}() -> Object {{\n    hxn_rayzor::failure()\n}}\n"
    ));
    exports.push(Export {
        symbol: failure,
        method: String::from("failure"),
        params: Vec::new(),
        returns: "Ptr",
    });
    if !library.errors().is_empty() {
        let symbol = thrown_export(library);
        out.push_str(&format!(
            "\n// The value of the failure just thrown, or null if it had none.\n#[unsafe(no_mangle)]\npub extern \"C\" fn {symbol}() -> Object {{\n    hxn_rayzor::thrown()\n}}\n"
        ));
        exports.push(Export {
            symbol,
            method: String::from("thrown_take"),
            params: Vec::new(),
            returns: "Ptr",
        });
    }
    let track = track_export(library);
    let open = open_export(library);
    out.push_str(&format!(
        "\n// Starts the count of the objects the program does not close, and returns it\n// for the class at `index`.\n#[unsafe(no_mangle)]\npub extern \"C\" fn {track}() {{\n    hxn_abi::open::track();\n}}\n\n#[unsafe(no_mangle)]\npub extern \"C\" fn {open}(index: i64) -> i64 {{\n    let count: usize = {};\n    i64::try_from(count).unwrap_or(i64::MAX)\n}}\n",
        open::rust_count(library)
    ));
    exports.push(Export {
        symbol: track,
        method: String::from("handles_track"),
        params: Vec::new(),
        returns: "Void",
    });
    exports.push(Export {
        symbol: open,
        method: String::from("handles_open"),
        params: vec!["I64"],
        returns: "I64",
    });
    let class = native_name(library);
    out.push_str("\nstatic METHODS: &[Method] = &[\n");
    for export in &exports {
        let params: Vec<String> = export
            .params
            .iter()
            .map(|kind| format!("Kind::{kind}"))
            .collect();
        out.push_str(&format!(
            "    Method::new(\"{class}\", \"{}\", \"{}\", &[{}], Kind::{}),\n",
            export.method,
            export.symbol,
            params.join(", "),
            export.returns
        ));
    }
    out.push_str("];\n\nstatic SYMBOLS: &[Symbol] = &[\n");
    for Export { symbol, .. } in &exports {
        out.push_str(&format!(
            "    Symbol::new(\"{symbol}\", {symbol} as *const _),\n"
        ));
    }
    out.push_str("];\n\n#[unsafe(no_mangle)]\npub extern \"C\" fn rayzor_plugin_abi_version() -> u32 {\n    hxn_rayzor::ABI_VERSION\n}\n\n#[unsafe(no_mangle)]\npub extern \"C\" fn rayzor_rpkg_entry() -> Plugin {\n    Plugin::new(SYMBOLS, METHODS)\n}\n\n#[unsafe(no_mangle)]\npub unsafe extern \"C\" fn plugin_describe(count: *mut usize) -> *const Method {\n    unsafe { hxn_rayzor::listed(METHODS, count) }\n}\n\n#[unsafe(no_mangle)]\npub unsafe extern \"C\" fn plugin_init(count: *mut usize) -> *const Symbol {\n    unsafe { hxn_rayzor::listed(SYMBOLS, count) }\n}\n");
    out
}

// The type a value has in the extern class.
fn extern_type(ty: &Type) -> &'static str {
    match ty {
        Type::Void => "Void",
        Type::Bool => "Bool",
        Type::I32 => "Int",
        Type::I64 => "haxe.Int64",
        Type::F64 => "Float",
        Type::Str => "String",
        Type::Bytes | Type::BytesMut => "haxe.io.Bytes",
        Type::AtomicInt | Type::AtomicBool => "rayzor.Ptr<Int>",
        Type::Handle { .. } => "hxn.Handle",
        _ => unreachable!("rejected by rayzor_unsupported"),
    }
}

/// The library's Haxe classes for Rayzor, with the public API of the ones
/// [`haxe_classes`](crate::haxe_classes) returns.
pub fn rayzor_classes(library: &Library) -> Vec<File> {
    let native = native_class(library);
    let externs = format!("{native}Exports");
    let mut files: Vec<File> = library
        .interfaces
        .iter()
        .map(|interface| File {
            path: format!("{}.hx", interface.name),
            text: class(library, interface),
        })
        .collect();
    let mut declared = String::new();
    let mut called = String::new();
    let mut add = |name: &str, symbol: &str, params: &[(String, &'static str)], returns: &str| {
        let list: Vec<String> = params.iter().map(|(n, ty)| format!("{n}:{ty}")).collect();
        let list = list.join(", ");
        let names: Vec<&str> = params.iter().map(|(n, _)| n.as_str()).collect();
        declared.push_str(&format!(
            "\t@:native(\"{symbol}\") static function {name}({list}):{returns};\n"
        ));
        let made = format!("{externs}.{name}({})", names.join(", "));
        let body = if returns == "Void" {
            format!("\t\t{made};\n\t\tcheck();\n")
        } else {
            format!("\t\tvar hxnResult = {made};\n\t\tcheck();\n\t\treturn hxnResult;\n")
        };
        called.push_str(&format!(
            "\n\tpublic static function {name}({list}):{returns} {{\n{body}\t}}\n"
        ));
    };
    for interface in &library.interfaces {
        for method in &interface.methods {
            let mut params = Vec::new();
            if has_receiver(method) {
                params.push((String::from("self"), "hxn.Handle"));
            }
            for param in &method.params {
                params.push((haxe_param(&param.name), extern_type(&param.ty)));
            }
            add(
                &local(&interface.name, &method.name),
                &export(library, &interface.name, &method.name),
                &params,
                extern_type(&method.returns),
            );
        }
        if !interface.namespace {
            add(
                &local(&interface.name, "drop"),
                &export(library, &interface.name, "drop"),
                &[(String::from("self"), "hxn.Handle")],
                "Void",
            );
        }
    }
    files.extend(data::haxe_files(library));
    let mut taken = String::new();
    if !library.errors().is_empty() {
        files.push(File {
            path: format!("{}.hx", thrown_class(library)),
            text: thrown_file(library),
        });
        declared.push_str(&format!(
            "\t@:native(\"{}\") static function thrown_take():Null<haxe.io.Bytes>;\n",
            thrown_export(library)
        ));
        taken = format!(
            "\n\tpublic static function thrown_take():Null<haxe.io.Bytes>\n\t\treturn {externs}.thrown_take();\n"
        );
    }
    declared.push_str(&format!(
        "\t@:native(\"{}\") static function handles_track():Void;\n\t@:native(\"{}\") static function handles_open(index:Int):Int;\n",
        track_export(library),
        open_export(library),
    ));
    files.push(File {
        path: format!("{externs}.hx"),
        text: format!(
            "{HEADER}/** The functions the library's adapter exports. **/\n@:native(\"{}\")\n@:noCompletion extern class {externs} {{\n{declared}\t@:native(\"hxn_{}_failure\") static function failure():Null<String>;\n}}\n",
            native_name(library),
            library.name
        ),
    });
    files.push(File {
        path: format!("{native}.hx"),
        text: format!(
            "{HEADER}/** Calls the library, and throws the failure a call met once it has returned. **/\n@:noCompletion class {native} {{\n{handles}\n\tstatic function check():Void {{\n\t\tvar message = {externs}.failure();\n\t\tif (message != null)\n\t\t\tthrow new haxe.Exception(message);\n\t}}\n{called}{taken}}}\n",
            handles = open::haxe_field(library, &externs),
        ),
    });
    in_package(library, files)
}

const CLOSE_DOCS: &str = "\t/**\n\t\tReleases the native value now. Rayzor releases it otherwise, when the\n\t\tobject's owner goes out of scope.\n\t**/\n";

fn class(library: &Library, interface: &Interface) -> String {
    let name = &interface.name;
    let native = native_class(library);
    let mut out = String::from(HEADER);
    if interface.namespace {
        out.push_str(&format!("{NAMESPACE_DOCS}class {name} {{"));
        for method in &interface.methods {
            out.push('\n');
            out.push_str(&haxe_method(library, interface, method));
        }
        out.push_str("}\n");
        return out;
    }
    out.push_str(&docs(&interface.docs, ""));
    out.push_str(&format!(
        "@:derive(Drop)\n@:move\nclass {name} {{\n\t@:noCompletion public var hxnRaw:hxn.Handle;\n\n\t/** An object for a value the library returned. **/\n\t@:noCompletion public static function hxnAdopt(raw:hxn.Handle):{name} {{\n\t\tvar made:{name} = Type.createEmptyInstance({name});\n\t\tmade.hxnHold(raw);\n\t\treturn made;\n\t}}\n\n\t// A method, because Rayzor's ownership check counts an assignment to a\n\t// field from outside as a move of the object.\n\t@:noCompletion function hxnHold(raw:hxn.Handle):Void\n\t\thxnRaw = raw;\n\n\t/** The handle, which this object gives up: any later use throws. **/\n\t@:noCompletion public function hxnTake():hxn.Handle {{\n\t\tvar raw = hxnRaw;\n\t\thxnRaw = null;\n\t\treturn raw;\n\t}}\n\n\t// The handle of an argument, or null for none. An `if`, because a\n\t// conditional expression with null does not keep a pointer's value.\n\t@:noCompletion public static function hxnLent(@:borrow object:Null<{name}>):hxn.Handle {{\n\t\tif (object == null)\n\t\t\treturn null;\n\t\treturn object.hxnRaw;\n\t}}\n\n\t@:noCompletion public static function hxnTaken(@:borrow object:Null<{name}>):hxn.Handle {{\n\t\tif (object == null)\n\t\t\treturn null;\n\t\treturn object.hxnTake();\n\t}}\n"
    ));
    for method in &interface.methods {
        out.push('\n');
        out.push_str(&haxe_method(library, interface, method));
    }
    if !own_close(interface) {
        out.push_str(&format!(
            "\n{CLOSE_DOCS}\t@:consume public function close():Void\n\t\t{native}.{}(hxnTake());\n",
            local(name, "drop")
        ));
    }
    // The adapter accepts the null that a closed or given object holds.
    out.push_str(&format!(
        "\n\t// Rayzor calls it where the object's owner goes out of scope.\n\t@:noCompletion public function drop():Void\n\t\t{native}.{}(hxnTake());\n",
        local(name, "drop")
    ));
    out.push_str("}\n");
    out
}

fn haxe_method(library: &Library, interface: &Interface, method: &Method) -> String {
    let owned = method.receiver == Receiver::Owned;
    let mut arguments = Vec::new();
    if has_receiver(method) {
        arguments.push(String::from(if owned { "hxnTake()" } else { "hxnRaw" }));
    }
    let mut lines = Vec::new();
    for param in &method.params {
        let mut name = haxe_param(&param.name);
        if let Some(data) = &param.data
            && param.ty == Type::Bytes
        {
            let (statements, bytes) = written(&name, data);
            lines.extend(statements);
            name = bytes;
        }
        arguments.push(match &param.ty {
            Type::Handle { interface, .. } if param.taken => {
                format!("{interface}.hxnTaken({name})")
            }
            Type::Handle { interface, .. } => format!("{interface}.hxnLent({name})"),
            Type::AtomicInt => format!("hxn.AtomicInt.hxnLent({name})"),
            Type::AtomicBool => format!("hxn.AtomicBool.hxnLent({name})"),
            _ if param.elements.is_some() => format!("{name}.hxnData()"),
            _ => name,
        });
    }
    let call = format!(
        "{}.{}({})",
        native_class(library),
        local(&interface.name, &method.name),
        arguments.join(", ")
    );
    match (&method.returns, &method.returns_data) {
        _ if method.constructor => lines.push(format!("hxnRaw = {call};")),
        (Type::Void, _) => lines.push(format!("{call};")),
        (Type::Bytes, Some(data)) => lines.extend(read(data, &call)),
        (
            Type::Handle {
                interface,
                nullable: false,
            },
            _,
        ) => lines.push(format!("return {interface}.hxnAdopt({call});")),
        (Type::Handle { interface, .. }, _) => {
            lines.push(format!("var made = {call};"));
            lines.push(String::from("if (made == null)\n\t\t\treturn null;"));
            lines.push(format!("return {interface}.hxnAdopt(made);"));
        }
        _ => lines.push(format!("return {call};")),
    }
    let body = body(&[], &lines, thrown(library, method).as_deref());
    // A plain parameter of a `@:move` type takes the object, so one the
    // library borrows is marked.
    let signature = signature_with(method, |param| match &param.ty {
        Type::Handle { .. } if param.taken => "@:owned ",
        Type::Handle { .. } => "@:borrow ",
        _ => "",
    });
    let signature = if owned {
        signature.replacen('\t', "\t@:consume ", 1)
    } else {
        signature
    };
    format!("{}{signature}{body}", docs(&method.docs, "\t"))
}
