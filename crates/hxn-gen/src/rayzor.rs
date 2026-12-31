//! The binding for Rayzor: the adapter, whose functions take and return only
//! scalars and pointers, and the Haxe classes that call it.
//!
//! Rayzor has no garbage collector, so its classes are not the ones of the
//! other runtimes. Each is marked `@:move`: an object has one owner, and
//! Rayzor's compiler rejects a use after the object is closed or given away.
//! Which call borrows an object and which takes it comes from the library's
//! Rust signatures. `close()` frees the handle as well as the value, since no
//! finalizer runs later.

use crate::haxe::{File, HEADER, NAMESPACE_DOCS, docs, in_package, own_close, signature_with};
use crate::model::{Interface, Library, Method, Receiver, Type};
use crate::names::{export, has_receiver, haxe_param, local, native_class};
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
            Type::Bool | Type::I32 | Type::I64 | Type::F64 | Type::Str | Type::Handle { .. }
        );
        (!crosses || param.data.is_some())
            .then(|| format!("has a parameter, `{}`, of a type", param.name))
    });
    let returned = !matches!(
        method.returns,
        Type::Void
            | Type::Bool
            | Type::I32
            | Type::I64
            | Type::F64
            | Type::Str
            | Type::Handle { .. }
    ) || method.returns_data.is_some();
    let failed = method.error.is_some();
    let what = taken
        .or_else(|| returned.then(|| String::from("has a result of a type")))
        .or_else(|| failed.then(|| String::from("fails with an error of a type")))?;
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
        Type::Str => ("Object", "Ptr"),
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
        arguments.push(match &param.ty {
            // Only the low byte of a boolean is defined.
            Type::Bool => format!("{name} & 0xff != 0"),
            Type::I32 => rust::narrowed(param.number, &format!("{name} as i32")),
            Type::I64 | Type::F64 => rust::narrowed(param.number, name),
            Type::Str => format!("hxn_rayzor::text({name})?"),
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
    let call = rust::call(interface, method, &arguments);
    let (returns, kind) = crossing(&method.returns);
    body.push(match &method.returns {
        Type::Void => format!("{call};\n            Ok(())"),
        Type::Bool | Type::I32 => format!(
            "Ok(i64::from({}))",
            rust::widened(method.returns_number, &call)
        ),
        Type::I64 | Type::F64 => format!("Ok({})", rust::widened(method.returns_number, &call)),
        Type::Str => format!("Ok(hxn_rayzor::string({call}.as_ref()))"),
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
        "\n#[allow(unused_imports)]\nuse std::ptr::null_mut;\n\n#[allow(unused_imports)]\nuse hxn_abi::{Fault, Handle, RawHandle};\n#[allow(unused_imports)]\nuse hxn_rayzor::{Kind, Method, Object, Plugin, Symbol};\n",
    );
    out.push_str(&rust::imports(library, core));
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
            "{HEADER}/** Calls the library, and throws the failure a call met once it has returned. **/\n@:noCompletion class {native} {{\n\tstatic function check():Void {{\n\t\tvar message = {externs}.failure();\n\t\tif (message != null)\n\t\t\tthrow new haxe.Exception(message);\n\t}}\n{called}}}\n"
        ),
    });
    in_package(library, files)
}

const CLOSE_DOCS: &str = "\t/**\n\t\tReleases the native value. Rayzor has no garbage collector, so a value\n\t\tthat is not closed or given away is never released.\n\t**/\n";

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
        "@:move\nclass {name} {{\n\t@:noCompletion public var hxnRaw:hxn.Handle;\n\n\t/** An object for a value the library returned. **/\n\t@:noCompletion public static function hxnAdopt(raw:hxn.Handle):{name} {{\n\t\tvar made:{name} = Type.createEmptyInstance({name});\n\t\tmade.hxnHold(raw);\n\t\treturn made;\n\t}}\n\n\t// A method, because Rayzor's ownership check counts an assignment to a\n\t// field from outside as a move of the object.\n\t@:noCompletion function hxnHold(raw:hxn.Handle):Void\n\t\thxnRaw = raw;\n\n\t/** The handle, which this object gives up: any later use throws. **/\n\t@:noCompletion public function hxnTake():hxn.Handle {{\n\t\tvar raw = hxnRaw;\n\t\thxnRaw = null;\n\t\treturn raw;\n\t}}\n\n\t// The handle of an argument, or null for none. An `if`, because a\n\t// conditional expression with null does not keep a pointer's value.\n\t@:noCompletion public static function hxnLent(@:borrow object:Null<{name}>):hxn.Handle {{\n\t\tif (object == null)\n\t\t\treturn null;\n\t\treturn object.hxnRaw;\n\t}}\n\n\t@:noCompletion public static function hxnTaken(@:borrow object:Null<{name}>):hxn.Handle {{\n\t\tif (object == null)\n\t\t\treturn null;\n\t\treturn object.hxnTake();\n\t}}\n"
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
    out.push_str("}\n");
    out
}

fn haxe_method(library: &Library, interface: &Interface, method: &Method) -> String {
    let owned = method.receiver == Receiver::Owned;
    let mut arguments = Vec::new();
    if has_receiver(method) {
        arguments.push(String::from(if owned { "hxnTake()" } else { "hxnRaw" }));
    }
    for param in &method.params {
        let name = haxe_param(&param.name);
        arguments.push(match &param.ty {
            Type::Handle { interface, .. } if param.taken => {
                format!("{interface}.hxnTaken({name})")
            }
            Type::Handle { interface, .. } => format!("{interface}.hxnLent({name})"),
            _ => name,
        });
    }
    let call = format!(
        "{}.{}({})",
        native_class(library),
        local(&interface.name, &method.name),
        arguments.join(", ")
    );
    let body = match &method.returns {
        _ if method.constructor => format!("\n\t\thxnRaw = {call};\n"),
        Type::Void => format!("\n\t\t{call};\n"),
        Type::Handle {
            interface,
            nullable: false,
        } => format!("\n\t\treturn {interface}.hxnAdopt({call});\n"),
        Type::Handle { interface, .. } => format!(
            " {{\n\t\tvar made = {call};\n\t\tif (made == null)\n\t\t\treturn null;\n\t\treturn {interface}.hxnAdopt(made);\n\t}}\n"
        ),
        _ => format!("\n\t\treturn {call};\n"),
    };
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
