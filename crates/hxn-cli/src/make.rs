//! Generates and builds a library's binding for one runtime.
//!
//! All output goes under cargo's target directory, in `hxn/<library>`:
//!
//! | Path | What it is |
//! |---|---|
//! | `support/` | hxn's Haxe support classes (a class path) |
//! | `include/` | `hxn.h` and the library's headers |
//! | `<runtime>/crate/` | the adapter crate, which depends on the library |
//! | `<runtime>/haxe/` | the library's Haxe classes (a class path) |
//! | `<runtime>/build.hxml` | the `haxe` arguments for compiling against them |
//! | `hl/<library>.hdll` | the built library for HashLink |
//! | `hl-<triple>/lib<library>.a` | the built library for HashLink on another platform, which Ash links into the program |
//! | `cppia/` | the files a CPPIA script needs, written by [`crate::script`] |
//! | `hl-wasm/lib<library>.a` | the built library for wasm, which Ash links into the program it builds |
//!
//! `<runtime>` is `hl` or `cpp`, or `hl-wasm` or `cpp-wasm` for a wasm
//! build. One file is written into the library's own crate: its manifest.
//! The `package/` directory next to these is assembled from them by
//! [`crate::package`].

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::project::{Project, quoted};
use crate::support;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Runtime {
    Hl,
    Cpp,
    Rayzor,
}

impl Runtime {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "hl" => Some(Self::Hl),
            "cpp" => Some(Self::Cpp),
            "rayzor" => Some(Self::Rayzor),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Hl => "hl",
            Self::Cpp => "cpp",
            Self::Rayzor => "rayzor",
        }
    }
}

/// The build target of a binding: a runtime, built for the host, for wasm,
/// or cross-compiled.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target {
    pub runtime: Runtime,
    pub wasm: bool,
    /// With `--wasm`: a threaded library over shared memory, for a program
    /// Ash builds for `wasm32-wasip1-threads` or hxcpp links with Emscripten's
    /// pthreads.
    pub threads: bool,
    /// The target triple of a cross-compiled build. The binding is then a
    /// static library, linked later with the program: by hxcpp, or by Ash
    /// for HashLink.
    pub cross: Option<&'static str>,
}

impl Target {
    /// The name of its output directory, such as `hl`, `cpp-wasm` or
    /// `cpp-aarch64-apple-ios`.
    pub fn name(self) -> String {
        let runtime = self.runtime.name();
        match self.cross {
            Some(triple) => format!("{runtime}-{triple}"),
            None if self.wasm && self.threads => format!("{runtime}-wasm-threads"),
            None if self.wasm => format!("{runtime}-wasm"),
            None => runtime.to_owned(),
        }
    }

    // The rustc target triple, or `None` for the host. The wasm triple
    // depends on what compiles the program: Ash compiles HashLink bytecode
    // to wasm, and Emscripten compiles hxcpp's C++.
    pub fn triple(self) -> Option<&'static str> {
        match (self.cross, self.wasm, self.runtime) {
            (Some(triple), _, _) => Some(triple),
            (None, false, _) => None,
            (None, true, Runtime::Hl) if self.threads => Some("wasm32-wasip1-threads"),
            (None, true, Runtime::Hl) => Some("wasm32-wasip1"),
            (None, true, Runtime::Cpp) => Some("wasm32-unknown-emscripten"),
            (None, true, Runtime::Rayzor) => None,
        }
    }

    /// The name of the package's `native/` directory for its library: the
    /// target triple, with `-threads` after it for a threaded Emscripten
    /// build, which Rust gives the same triple.
    pub fn platform(self) -> Option<String> {
        let triple = self.triple()?;
        Some(if self.threads && self.runtime == Runtime::Cpp {
            format!("{triple}-threads")
        } else {
            triple.to_owned()
        })
    }

    // Whether the adapter is a static library, linked into the program by a
    // later step. A native HashLink or Rayzor binding is a library that the
    // runtime loads.
    fn archive(self) -> bool {
        self.runtime == Runtime::Cpp || self.wasm || self.cross.is_some()
    }

    // Whether the target platform is Windows.
    pub(crate) fn windows(self) -> bool {
        self.cross
            .map_or(cfg!(windows), |triple| triple.contains("windows"))
    }

    // Extra rustc flags. Emscripten implements exceptions as JavaScript
    // exceptions, which a library that unwinds cannot link against, so that
    // build aborts on panic.
    fn rustflags(self) -> Option<&'static str> {
        match (self.wasm, self.runtime) {
            // hxcpp links the static C runtime on Windows, and a library
            // linked into its program has to use the same one.
            (false, Runtime::Cpp) if self.windows() => Some("-C target-feature=+crt-static"),
            (false, _) => None,
            // Unwinding with wasm exceptions in the encoding Ash emits, and for
            // threads, atomics over shared memory.
            (true, Runtime::Hl) if self.threads => Some(
                "-C target-feature=+mutable-globals,+exception-handling,+atomics,+bulk-memory -C panic=unwind -C llvm-args=-wasm-use-legacy-eh=false",
            ),
            (true, Runtime::Hl) => Some(
                "-C target-feature=+mutable-globals,+exception-handling -C panic=unwind -C llvm-args=-wasm-use-legacy-eh=false",
            ),
            // The prebuilt std unwinds with wasm exceptions, as hxcpp does;
            // a threaded build rebuilds it with atomics.
            (true, Runtime::Cpp) if self.threads => Some("-C target-feature=+atomics,+bulk-memory"),
            (true, Runtime::Cpp | Runtime::Rayzor) => None,
        }
    }
}

// Whether `file` was modified after `than`, or `than` does not exist.
fn newer(file: &Path, than: &Path) -> bool {
    let modified = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    match (modified(file), modified(than)) {
        (Some(file), Some(than)) => file > than,
        (_, None) => true,
        (None, Some(_)) => false,
    }
}

// The adapters this command generates are written against the `hxn` crates
// of its own version, which the library's `hxn` dependency selects, so the
// two have to match.
fn check_version(package: &str, hxn: &str) -> Result<(), String> {
    let own = env!("CARGO_PKG_VERSION");
    if hxn.is_empty() || hxn == own {
        return Ok(());
    }
    Err(format!(
        "this is hxn {own}, and `{}` depends on hxn {}: the bindings it generates are for its own version. Depend on `hxn = {{ git = \"{}\", tag = \"v{own}\" }}`, or install the command of the library's version with `cargo install --git {} --tag v{} hxn-cli`",
        package,
        hxn,
        env!("CARGO_PKG_REPOSITORY"),
        env!("CARGO_PKG_REPOSITORY"),
        hxn,
    ))
}

/// The outputs of a build that a Haxe compile uses.
pub struct Built {
    /// Plugin arguments also needed when compiling a CPPIA script.
    pub plugin_haxe: Vec<(&'static str, String)>,
    /// Extra browser files contributed by CLI plugins, copied beside the build.
    pub plugin_page: Vec<PathBuf>,
    /// The runtime's output directory: it holds the built library, and a
    /// compiled program is written there.
    pub dir: PathBuf,
    /// `haxe` flags and their values: the class paths, and for hxcpp the
    /// locations of the headers and the library.
    pub arguments: Vec<(&'static str, String)>,
    /// The same arguments as an hxml file.
    pub hxml: PathBuf,
    /// The class path of the library's Haxe classes, the same for every
    /// runtime.
    pub classes: PathBuf,
    /// `hxn.h` and the library's headers, which hxcpp compiles against.
    pub include: PathBuf,
    /// The build artifact: the library a VM loads, or the static library
    /// hxcpp links.
    pub library: PathBuf,
    /// For HashLink on the desktop, the static library that Ash links into a
    /// program it builds ahead of time.
    pub archive: Option<PathBuf>,
    /// Options for Ash that build hooks contributed, each a flag and its value
    /// if it has one.
    pub ash_args: Vec<Vec<String>>,
    /// For hxcpp, what the static library needs linked with it.
    pub linked: Linked,
}

// Writes `text` to `path` unless the file already has that content, so that
// cargo and haxe rebuild only what changed.
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    if std::fs::read_to_string(path).is_ok_and(|existing| existing == text) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
}

/// Runs a command with its output shown to the user, and returns an error
/// if it fails.
pub fn run(command: &mut Command) -> Result<(), String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let status = command.status().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            format!("`{program}` was not found: it has to be installed and on PATH")
        } else {
            format!("running {program}: {error}")
        }
    })?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} failed"))
    }
}

/// What a library's build scripts asked to link: library names and
/// directories, as cargo reports them.
#[derive(Default, Debug, PartialEq)]
pub struct Linked {
    libraries: Vec<String>,
    frameworks: Vec<String>,
    paths: Vec<String>,
    /// The library's own `link-args` for the target, passed to the linker as they are.
    args: Vec<String>,
}

impl Linked {
    // Reads cargo's `build-script-executed` messages. A static library is
    // already inside the archive cargo builds, so it is left out.
    fn read(messages: &str, target_dir: Option<&Path>) -> Self {
        let mut out = Self::default();
        for line in messages.lines() {
            let Ok(message) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            if message.get("reason").and_then(|r| r.as_str()) != Some("build-script-executed") {
                continue;
            }
            if let Some(target_dir) = target_dir
                && !message["out_dir"]
                    .as_str()
                    .is_some_and(|dir| Path::new(dir).starts_with(target_dir))
            {
                continue;
            }
            let strings = |key: &str| -> Vec<String> {
                message
                    .get(key)
                    .and_then(|v| v.as_array())
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            };
            for library in strings("linked_libs") {
                let (kind, name) = library.split_once('=').unwrap_or(("", &library));
                // `dylib:+verbatim=x` and the like: the kind ends at a colon.
                let kind = kind.split(':').next().unwrap_or(kind);
                let list = match kind {
                    "static" => continue,
                    "framework" => &mut out.frameworks,
                    _ => &mut out.libraries,
                };
                if !list.iter().any(|known| known == name) {
                    list.push(name.to_owned());
                }
            }
            for path in strings("linked_paths") {
                let (kind, dir) = path.split_once('=').unwrap_or(("", &path));
                if kind != "framework" && !out.paths.iter().any(|known| known == dir) {
                    out.paths.push(dir.to_owned());
                }
            }
        }
        out
    }

    /// Adds what rustc's `--print native-static-libs` lists: `-lname`,
    /// `-framework Name`, or `name.lib` for MSVC. The C library, libm and
    /// Apple's libSystem are left out, since every program links them and a
    /// static archive cannot name them; so is an MSVC C runtime, since hxcpp
    /// links its own.
    fn add_native(&mut self, listed: &str) {
        const BASE: [&str; 3] = ["c", "m", "System"];
        const RUNTIMES: [&str; 9] = [
            "msvcrt",
            "msvcrtd",
            "libcmt",
            "libcmtd",
            "ucrt",
            "libucrt",
            "vcruntime",
            "libvcruntime",
            "oldnames",
        ];
        let mut words = listed.split_whitespace();
        while let Some(word) = words.next() {
            let (list, name) = if word == "-framework" {
                let Some(name) = words.next() else { break };
                (&mut self.frameworks, name)
            } else if let Some(name) = word.strip_prefix("-l") {
                if BASE.contains(&name) {
                    continue;
                }
                (&mut self.libraries, name)
            } else if let Some(name) = word.strip_suffix(".lib") {
                if RUNTIMES.contains(&name.to_ascii_lowercase().as_str()) {
                    continue;
                }
                (&mut self.libraries, name)
            } else {
                continue;
            };
            if !list.iter().any(|known| known == name) {
                list.push(name.to_owned());
            }
        }
    }

    /// The hxcpp build XML that links these, for a program built for
    /// Windows or not.
    pub fn xml(&self, windows: bool) -> String {
        let libraries: Vec<String> = self
            .libraries
            .iter()
            .map(|library| system_library(library, windows))
            .collect();
        self.text(&self.paths, &libraries, windows)
    }

    /// The build XML for a package, written into `into`. A library found in
    /// a build script's directory, which is on the machine that packaged
    /// it, is copied beside the XML and named from there; the rest are the
    /// system's.
    pub fn package(&self, windows: bool, into: &Path) -> Result<String, String> {
        let mut libraries = Vec::new();
        for library in &self.libraries {
            let file = if windows {
                format!("{library}.lib")
            } else {
                format!("lib{library}.a")
            };
            let found = self
                .paths
                .iter()
                .map(|dir| Path::new(dir).join(&file))
                .find(|path| path.is_file());
            match found {
                Some(path) => {
                    std::fs::copy(&path, into.join(&file))
                        .map_err(|error| format!("{}: {error}", path.display()))?;
                    libraries.push(format!("${{this_dir}}/{file}"));
                }
                None => libraries.push(system_library(library, windows)),
            }
        }
        Ok(self.text(&[], &libraries, windows))
    }

    fn text(&self, paths: &[String], libraries: &[String], windows: bool) -> String {
        let mut out = String::from(
            "<xml>\n<!-- Written by hxn: what the library links. -->\n<target id=\"haxe\">\n",
        );
        for path in paths {
            if windows {
                out.push_str(&format!("\t<flag value=\"-libpath:{}\"/>\n", escape(path)));
            } else {
                out.push_str(&format!("\t<flag value=\"-L{}\"/>\n", escape(path)));
            }
        }
        for library in libraries {
            out.push_str(&format!("\t<lib name=\"{}\"/>\n", escape(library)));
        }
        for framework in &self.frameworks {
            out.push_str(&format!(
                "\t<flag value=\"-framework\"/>\n\t<flag value=\"{}\"/>\n",
                escape(framework)
            ));
        }
        for arg in &self.args {
            out.push_str(&format!("\t<flag value=\"{}\"/>\n", escape(arg)));
        }
        out.push_str("</target>\n</xml>\n");
        out
    }
}

// How the linker is given a library it finds on its own search path.
fn system_library(library: &str, windows: bool) -> String {
    if windows {
        format!("{library}.lib")
    } else {
        format!("-l{library}")
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

// Runs cargo with `--message-format=json-render-diagnostics` and reads what
// its build scripts link. Diagnostics still go to standard error.
fn linked_by(cargo: &mut Command, target_dir: Option<&Path>) -> Result<Linked, String> {
    let output = cargo
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|error| format!("running cargo: {error}"))?;
    if !output.status.success() {
        return Err(String::from("cargo failed"));
    }
    Ok(Linked::read(
        &String::from_utf8_lossy(&output.stdout),
        target_dir,
    ))
}

// The `out_dir` of the build script of the package `id`, from cargo's
// messages.
fn out_dir_in(messages: &str, id: &str) -> Option<PathBuf> {
    messages
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| message["reason"] == "build-script-executed")
        .find(|message| message["package_id"] == id)
        .and_then(|message| message["out_dir"].as_str().map(PathBuf::from))
}

/// The library's parsed API. A file its source includes from the build
/// script's `OUT_DIR` is read after `cargo check` has run that script, for
/// the host.
pub fn parse(project: &Project) -> Result<hxn_gen::Library, String> {
    let manifest = project.dir.join("Cargo.toml");
    let mut out_dir = || -> Result<PathBuf, String> {
        let id = printed(
            Command::new("cargo")
                .arg("pkgid")
                .arg("--manifest-path")
                .arg(&manifest)
                .args(["-p", &project.package]),
        )
        .ok_or_else(|| format!("`cargo pkgid -p {}` failed", project.package))?;
        let output = Command::new("cargo")
            .arg("check")
            .arg("--manifest-path")
            .arg(&manifest)
            .args(["-p", &project.package, "--message-format=json"])
            .arg("--target-dir")
            .arg(&project.target)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::inherit())
            .output()
            .map_err(|error| format!("running cargo: {error}"))?;
        if !output.status.success() {
            return Err(String::from(
                "`cargo check`, which runs the build script, failed",
            ));
        }
        out_dir_in(&String::from_utf8_lossy(&output.stdout), id.trim())
            .ok_or_else(|| format!("`{}` has no build script that cargo ran", project.package))
    };
    hxn_gen::parse_crate_with(&project.library, &project.source, &mut out_dir)
        .map(|(library, _)| library)
        .map_err(|error| error.to_string())
}

pub fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

const NOTE: &str = "# Written by hxn. Do not edit.\n";

// The Cargo manifest of an adapter crate. It depends on the library, and on
// hxn's crates from the same source the library uses. Its empty
// `[workspace]` table keeps it out of any enclosing workspace.
fn manifest(project: &Project, target: Target, later: bool) -> String {
    let (kind, crates): (&str, &[&str]) = match target.runtime {
        // cargo cannot link a wasm library whose imports are provided by
        // the program, so it is built as a static library and linked in a
        // later step.
        Runtime::Hl if target.archive() => ("\"staticlib\"", &["hxn-abi", "hxn-hl"]),
        // On the desktop a VM loads the shared library, and Ash links the
        // static one into a program it builds ahead of time.
        Runtime::Hl => ("\"cdylib\", \"staticlib\"", &["hxn-abi", "hxn-hl"]),
        Runtime::Cpp => ("\"staticlib\"", &["hxn-abi"]),
        Runtime::Rayzor => ("\"cdylib\"", &["hxn-abi", "hxn-rayzor"]),
    };
    let library = &project.library;
    let suffix = target.runtime.name();
    let mut out = format!(
        "{NOTE}[package]\nname = \"{library}-{suffix}\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n\n[lib]\nname = \"{library}_{suffix}\"\ncrate-type = [{kind}]\ntest = false\ndoctest = false\n\n[dependencies]\n{package} = {{ path = {path} }}\n",
        package = project.package,
        path = quoted(&text(&project.dir)),
    );
    for name in crates {
        out.push_str(&format!("{name} = {}\n", project.hxn.dependency(name)));
    }
    // Only the adapter of a library with asynchronous results depends on
    // hxn-future.
    if later {
        out.push_str(&format!(
            "hxn-future = {}\n",
            project.hxn.dependency("hxn-future")
        ));
    }
    out.push_str("\n[workspace]\n");
    // A static library holds every object of its dependencies and of std, and
    // only the program's linker drops what nothing calls. With fat LTO and one
    // codegen unit, rustc drops it before it writes the archive. LTO leaves a
    // few std symbols global, which `rename_std_symbols` makes the library's
    // own. No tool renames the symbols of a wasm object, so a wasm library is
    // built without LTO.
    if !target.wasm {
        out.push_str("\n[profile.release]\nlto = \"fat\"\ncodegen-units = 1\n");
    }
    out
}

// The file name of the static library cargo builds from an adapter crate.
fn static_artifact(library: &str, target: Target) -> String {
    match target.runtime {
        Runtime::Hl if target.windows() && !target.wasm => format!("{library}_hl.lib"),
        Runtime::Hl => format!("lib{library}_hl.a"),
        Runtime::Cpp | Runtime::Rayzor => artifact(library, target),
    }
}

// Whether a symbol is one of std's or another Rust crate's, which a library
// built with LTO keeps for itself. The library's exports are not mangled.
fn rust_internal(symbol: &str, apple: bool) -> bool {
    let bare = if apple {
        symbol.strip_prefix('_').unwrap_or(symbol)
    } else {
        symbol
    };
    let legacy = bare.starts_with("_ZN")
        && bare.strip_suffix('E').is_some_and(|rest| {
            rest.len() > 19
                && rest[rest.len() - 19..].starts_with("17h")
                && rest[rest.len() - 16..]
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit())
        });
    !symbol.contains(".hxn.")
        && !symbol.contains("$hxn$")
        && (bare.starts_with("_R")
            || legacy
            || bare.starts_with("rust_")
            || bare.starts_with("__rust_"))
}

// With fat LTO, std is compiled into the library's own object, and a few of
// its symbols stay global, such as `rust_eh_personality`. Two such libraries
// in one program would define them twice. Each one global and defined in that
// object gets the suffix `.hxn.<library>`, so each library keeps its own.
// The archive's other Rust objects, such as compiler_builtins, refer to some
// of them, and llvm-objcopy does not rename a reference in a Mach-O object.
// Those keep their name and become weak, so the program keeps one of them.
// Only the adapter's objects are rewritten: a Windows archive also holds
// short import objects, which llvm-objcopy cannot read.
// On Windows, a `/INCLUDE:` linker directive in `.drectve` names some of
// them, such as a `#[used]` static. The directive must name the new symbol,
// and llvm-objcopy rewrites the section only at its old size, so each of
// those gets a new name of the same length.
fn rename_std_symbols(archive: &Path, library: &str, target: Target) -> Result<(), String> {
    let apple = target
        .cross
        .map_or(cfg!(target_vendor = "apple"), |triple| {
            triple.contains("apple")
        });
    let coff = target.windows() && !target.wasm;
    let ar = llvm_tool("llvm-ar")?;
    let members = printed(Command::new(&ar).arg("t").arg(archive))
        .ok_or_else(|| format!("llvm-ar could not read {}", archive.display()))?;
    // The adapter crate's codegen units, named after the crate, with or
    // without its hash: `greeter_cpp-<hash>.greeter_cpp.<hash>-cgu.0.rcgu.o`.
    let krate = format!("{library}_{}", target.runtime.name());
    let own: Vec<&str> = members
        .lines()
        .map(str::trim)
        .filter(|member| {
            (member.starts_with(&format!("{krate}-")) || member.starts_with(&format!("{krate}.")))
                && member.ends_with(".rcgu.o")
        })
        .collect();
    if own.is_empty() {
        return Ok(());
    }
    let work = archive.with_extension("rename");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|error| format!("{}: {error}", work.display()))?;
    let archive = std::path::absolute(archive).map_err(|error| error.to_string())?;
    run(Command::new(&ar)
        .arg("x")
        .arg(&archive)
        .args(&own)
        .current_dir(&work))?;
    let nm = llvm_tool("llvm-nm")?;
    let objcopy = llvm_tool("llvm-objcopy")?;
    let listed = printed(
        Command::new(&nm)
            .args(["--undefined-only", "--print-file-name", "--format=posix"])
            .arg(&archive),
    )
    .ok_or_else(|| format!("llvm-nm could not read {}", archive.display()))?;
    let referred = referred_elsewhere(&listed, &text(&archive), &own);
    let mut changed = Vec::new();
    for member in own {
        let object = work.join(member);
        let listed = printed(
            Command::new(&nm)
                .args(["--defined-only", "--extern-only", "--format=just-symbols"])
                .arg(&object),
        )
        .ok_or_else(|| format!("llvm-nm could not read {}", object.display()))?;
        let symbols: std::collections::BTreeSet<&str> = listed
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.ends_with(':'))
            .filter(|symbol| rust_internal(symbol, apple))
            .collect();
        if symbols.is_empty() {
            continue;
        }
        let section = work.join(format!("{member}.drectve"));
        let directives = if coff
            && Command::new(&objcopy)
                .arg(format!("--dump-section=.drectve={}", text(&section)))
                .arg(&object)
                .output()
                .is_ok_and(|output| output.status.success())
        {
            std::fs::read(&section).map_err(|error| format!("{}: {error}", section.display()))?
        } else {
            Vec::new()
        };
        let included = included_symbols(&directives);
        let renamed: Vec<(&str, String)> = symbols
            .iter()
            .filter(|symbol| !referred.contains(**symbol))
            .filter_map(|symbol| {
                if included.contains(*symbol) {
                    same_length(symbol, library).map(|name| (*symbol, name))
                } else {
                    Some((*symbol, format!("{symbol}.hxn.{library}")))
                }
            })
            .collect();
        let renames: String = renamed
            .iter()
            .map(|(symbol, name)| format!("{symbol} {name}\n"))
            .collect();
        let list = work.join(format!("{member}.renames"));
        write(&list, &renames)?;
        let mut objcopy_run = Command::new(&objcopy);
        objcopy_run
            .arg(format!("--redefine-syms={}", text(&list)))
            .args(
                symbols
                    .iter()
                    .filter(|symbol| referred.contains(**symbol))
                    .map(|symbol| format!("--weaken-symbol={symbol}")),
            );
        let rewritten = rewrite_directives(&directives, &renamed);
        if rewritten != directives {
            std::fs::write(&section, &rewritten)
                .map_err(|error| format!("{}: {error}", section.display()))?;
            objcopy_run.arg(format!("--update-section=.drectve={}", text(&section)));
        }
        run(objcopy_run.arg(&object))?;
        changed.push(member);
    }
    // `r` replaces each member in its place, and rewrites the symbol table.
    if !changed.is_empty() {
        run(Command::new(&ar)
            .arg("r")
            .arg(&archive)
            .args(&changed)
            .current_dir(&work))?;
    }
    let _ = std::fs::remove_dir_all(&work);
    Ok(())
}

// The symbols that the `/INCLUDE:` directives of a `.drectve` section name.
fn included_symbols(directives: &[u8]) -> std::collections::BTreeSet<String> {
    String::from_utf8_lossy(directives)
        .split(|c: char| c.is_whitespace() || c == '\0')
        .filter_map(|word| {
            let lower = word.to_ascii_lowercase();
            let rest = lower
                .strip_prefix("/include:")
                .or_else(|| lower.strip_prefix("-include:"))?;
            let name = &word[word.len() - rest.len()..];
            Some(name.trim_matches('"').to_string())
        })
        .filter(|name| !name.is_empty())
        .collect()
}

// `symbol` with its end replaced by a mark and a hash of the library and the
// symbol, so that a directive naming it keeps its length. None when the
// symbol is too short to hold the mark.
fn same_length(symbol: &str, library: &str) -> Option<String> {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in library.bytes().chain([0]).chain(symbol.bytes()) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    let tail = format!("$hxn${:011x}", hash & 0x0fff_ffff_ffff);
    let keep = symbol
        .len()
        .checked_sub(tail.len())
        .filter(|&keep| keep > 8)?;
    symbol
        .is_char_boundary(keep)
        .then(|| format!("{}{tail}", &symbol[..keep]))
}

// `directives` with each renamed symbol that has a name of the same length
// replaced where it stands as a whole word.
fn rewrite_directives(directives: &[u8], renamed: &[(&str, String)]) -> Vec<u8> {
    let mut out = directives.to_vec();
    for (symbol, name) in renamed {
        let (from, to) = (symbol.as_bytes(), name.as_bytes());
        if from.len() != to.len() {
            continue;
        }
        let mut at = 0;
        while let Some(found) = out[at..].windows(from.len()).position(|w| w == from) {
            let start = at + found;
            let end = start + from.len();
            let before = start == 0 || matches!(out[start - 1], b':' | b'"');
            let after = end == out.len() || matches!(out[end], b' ' | b'"' | b'\0' | b'\t' | b'\n');
            if before && after {
                out[start..end].copy_from_slice(to);
            }
            at = end;
        }
    }
    out
}

// The symbols that the Rust objects of an archive, other than `own`, refer
// to without defining them. Reads `llvm-nm --print-file-name --format=posix`
// lines of the form `<archive>[<member>]: <symbol> U ...`.
fn referred_elsewhere(
    listed: &str,
    archive: &str,
    own: &[&str],
) -> std::collections::BTreeSet<String> {
    let prefix = format!("{archive}[");
    let mut symbols = std::collections::BTreeSet::new();
    for line in listed.lines() {
        let Some((member, rest)) = line
            .strip_prefix(&prefix)
            .and_then(|rest| rest.split_once("]: "))
        else {
            continue;
        };
        let mut fields = rest.split_whitespace();
        if let (Some(symbol), Some("U" | "w" | "v")) = (fields.next(), fields.next())
            && member.ends_with(".rcgu.o")
            && !own.contains(&member)
        {
            symbols.insert(symbol.to_string());
        }
    }
    symbols
}

// An LLVM tool of the current Rust toolchain, from its `llvm-tools`
// component, or else from PATH.
fn llvm_tool(name: &str) -> Result<PathBuf, String> {
    let exe = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    if let Some(sysroot) = printed(Command::new("rustc").args(["--print", "sysroot"]))
        && let Ok(host) = rustc_reports("host:")
    {
        let path = Path::new(sysroot.trim())
            .join("lib/rustlib")
            .join(host)
            .join("bin")
            .join(&exe);
        if path.is_file() {
            return Ok(path);
        }
    }
    if on_path(name) {
        return Ok(PathBuf::from(exe));
    }
    Err(format!(
        "a release build renames symbols in its static library with `{name}`, which was not found: install it with `rustup component add llvm-tools`"
    ))
}

// The VM's symbols are resolved when the VM loads the library. Most Unix
// linkers allow undefined symbols in a shared object. Apple's linker needs
// `-undefined dynamic_lookup` for that. On Windows the symbols are resolved
// at link time against the VM's `libhl.lib`, found in HXN_HL_DIR.
const HL_BUILD_SCRIPT: &str = "// Written by hxn. Do not edit.\nfn main() {\n    println!(\"cargo:rerun-if-changed=build.rs\");\n    println!(\"cargo:rerun-if-env-changed=HXN_HL_DIR\");\n    if std::env::var(\"CARGO_CFG_TARGET_VENDOR\").as_deref() == Ok(\"apple\") {\n        println!(\"cargo:rustc-cdylib-link-arg=-Wl,-undefined,dynamic_lookup\");\n    }\n    if std::env::var(\"CARGO_CFG_TARGET_OS\").as_deref() == Ok(\"windows\") {\n        if let Ok(dir) = std::env::var(\"HXN_HL_DIR\") {\n            println!(\"cargo:rustc-link-search=native={dir}\");\n        }\n        println!(\"cargo:rustc-link-lib=dylib=libhl\");\n    }\n}\n";

// The Rayzor adapter imports functions that Rayzor provides when it loads the
// library.
const RAYZOR_BUILD_SCRIPT: &str = "// Written by hxn. Do not edit.\nfn main() {\n    println!(\"cargo:rerun-if-changed=build.rs\");\n    if std::env::var(\"CARGO_CFG_TARGET_VENDOR\").as_deref() == Ok(\"apple\") {\n        println!(\"cargo:rustc-cdylib-link-arg=-Wl,-undefined,dynamic_lookup\");\n    }\n}\n";

// The file name of the library cargo builds from an adapter crate.
fn artifact(library: &str, target: Target) -> String {
    match target.runtime {
        Runtime::Hl if target.archive() && target.windows() && !target.wasm => {
            format!("{library}_hl.lib")
        }
        Runtime::Hl if target.archive() => format!("lib{library}_hl.a"),
        Runtime::Hl if cfg!(windows) => format!("{library}_hl.dll"),
        Runtime::Hl if cfg!(target_os = "macos") => format!("lib{library}_hl.dylib"),
        Runtime::Hl => format!("lib{library}_hl.so"),
        Runtime::Rayzor => format!(
            "{}{library}_rayzor{}",
            std::env::consts::DLL_PREFIX,
            std::env::consts::DLL_SUFFIX
        ),
        Runtime::Cpp if target.windows() && !target.wasm => format!("{library}_cpp.lib"),
        Runtime::Cpp => format!("lib{library}_cpp.a"),
    }
}

// A command's standard output, or `None` if it could not be run or failed.
pub fn printed(command: &mut Command) -> Option<String> {
    let output = command.output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

// The line of `rustc -vV` that starts with `key`.
pub fn rustc_reports(key: &str) -> Result<String, String> {
    printed(Command::new("rustc").arg("-vV"))
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix(key).map(|value| value.trim().to_owned()))
        })
        .ok_or_else(|| String::from("`rustc -vV` did not print the expected line"))
}

/// Copies the files of a library's `page` directory into `dir`.
pub fn copy_page(page: &Path, dir: &Path) -> Result<(), String> {
    for file in files_under(page)? {
        let from = page.join(&file);
        let to = dir.join(&file);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        std::fs::copy(&from, &to).map_err(|error| format!("{}: {error}", from.display()))?;
    }
    Ok(())
}

/// Whether `program` is in a directory on PATH.
pub fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path)
            .any(|dir| dir.join(program).is_file() || dir.join(format!("{program}.exe")).is_file())
    })
}

// Writes these classes to `dir` and deletes every other file there. A stale
// class for an interface the library has removed would otherwise still be
// compiled.
fn classes_in(dir: &Path, classes: &[hxn_gen::File]) -> Result<(), String> {
    for class in classes {
        write(&dir.join(&class.path), &class.text)?;
    }
    let kept: Vec<PathBuf> = classes
        .iter()
        .map(|class| PathBuf::from(&class.path))
        .collect();
    keep_only(dir, &kept)
}

/// The files under `dir`, as paths relative to it, in any order. A class in
/// a package is in a directory of its own.
pub fn files_under(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        let at = dir.join(&relative);
        for entry in std::fs::read_dir(&at).map_err(|error| format!("{}: {error}", at.display()))? {
            let entry = entry.map_err(|error| format!("{}: {error}", at.display()))?;
            let path = relative.join(entry.file_name());
            if entry.path().is_dir() {
                pending.push(path);
            } else {
                found.push(path);
            }
        }
    }
    Ok(found)
}

/// Deletes every file under `dir` that is not one of `kept`, relative paths,
/// and then every directory left empty.
pub fn keep_only(dir: &Path, kept: &[PathBuf]) -> Result<(), String> {
    for file in files_under(dir)? {
        if !kept.contains(&file) {
            let path = dir.join(&file);
            std::fs::remove_file(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        }
    }
    // Deepest first, so a directory's own subdirectories have gone.
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut pending = vec![dir.to_owned()];
    while let Some(at) = pending.pop() {
        for entry in std::fs::read_dir(&at).map_err(|error| format!("{}: {error}", at.display()))? {
            let entry = entry.map_err(|error| format!("{}: {error}", at.display()))?;
            if entry.path().is_dir() {
                pending.push(entry.path());
                dirs.push(entry.path());
            }
        }
    }
    dirs.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    for path in dirs {
        if std::fs::read_dir(&path).is_ok_and(|mut entries| entries.next().is_none()) {
            std::fs::remove_dir(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        }
    }
    Ok(())
}

/// Build options.
#[derive(Clone, Copy, Default)]
pub struct Options<'a> {
    pub release: bool,
    /// Passes `--timings` to cargo, which reports how long each crate took
    /// to build.
    pub timings: bool,
    /// The directory that contains the HashLink VM.
    pub hashlink: Option<&'a Path>,
}

/// The defines that a program compiled for `target` needs, both for a
/// library that hxn builds and for installed libraries. `hxn.Bind.lib` uses
/// them to select the native file of each library.
pub fn defines(target: Target) -> Vec<(&'static str, String)> {
    let mut defines = Vec::new();
    if target.wasm {
        defines.push(("-D", String::from("wasm")));
    }
    if target.threads {
        defines.push(("-D", String::from("hxn_threads")));
    }
    if target.runtime == Runtime::Cpp {
        // hxcpp builds a program for Emscripten single-threaded unless told.
        if target.threads {
            defines.push(("-D", String::from("HXCPP_MULTI_THREADED_APP")));
        }
        if target.wasm {
            // hxcpp assumes the host's 64-bit pointers unless told
            // otherwise, and its UTF-16 strings call a Windows-only function
            // under Emscripten.
            for define in ["emscripten", "HXCPP_M32", "disable_unicode_strings"] {
                defines.push(("-D", String::from(define)));
            }
        } else if cfg!(windows) && target.cross.is_none() {
            // On Windows hxcpp builds a 32-bit program by default, and the
            // library is built for the host architecture.
            let bits = if cfg!(target_arch = "aarch64") {
                "HXCPP_ARM64"
            } else {
                "HXCPP_M64"
            };
            defines.push(("-D", String::from(bits)));
        }
    }
    defines
}

/// Parses the library's marked items, generates its binding for `target`
/// and builds the adapter.
pub fn build(project: &Project, target: Target, options: Options) -> Result<Built, String> {
    let Options {
        release,
        timings,
        hashlink,
    } = options;
    let name = &project.library;
    let runtime = target.runtime;
    check_version(&project.package, &project.hxn_version)?;
    if target.wasm && (runtime == Runtime::Hl || target.threads) {
        // An Ash wasm library needs std rebuilt to unwind with wasm exceptions,
        // a threaded one with atomics, and only a nightly cargo can rebuild std.
        let release = rustc_reports("release:")?;
        if !release.contains("nightly") && !release.contains("dev") {
            return Err(format!(
                "a wasm build rebuilds Rust's standard library, which requires a nightly toolchain, but the current toolchain is {release}: install one with `rustup toolchain install nightly --component rust-src` and set RUSTUP_TOOLCHAIN=nightly"
            ));
        }
    }
    if target.wasm && runtime == Runtime::Cpp && !on_path("emcc") {
        return Err(String::from(
            "`emcc` was not found: hxcpp builds for wasm with the Emscripten SDK, which has to be installed and on PATH",
        ));
    }
    let plugins = crate::plugins::for_project(project)?;
    let context = crate::plugins::context(project, Some(target), None, None);
    let before = crate::plugins::hooks(&plugins, "before-build", &context, &project.dir)?;
    if let Some(webidl) = &project.webidl {
        crate::import::sync(name, webidl, &project.bindings)?;
    }
    let library = parse(project)?;
    if library.interfaces.is_empty() {
        return Err(format!(
            "{}: nothing is marked `#[hxn::interface]` or `#[hxn::function]`",
            project.source.display()
        ));
    }

    if runtime == Runtime::Rayzor
        && let Some(what) = hxn_gen::rayzor_unsupported(&library)
    {
        return Err(what);
    }

    // The manifest is written into the crate's directory so that it is
    // committed: a change to it is a change to the library's ABI.
    write(
        &project.dir.join(format!("{name}.hxn.json")),
        &hxn_gen::manifest(&library),
    )?;

    let out = project.target.join("hxn").join(name);
    let support = out.join("support");
    for (path, text) in support::HAXE {
        write(&support.join(path), text)?;
    }
    let dir = out.join(target.name());
    let krate = dir.join("crate");
    write(
        &krate.join("Cargo.toml"),
        &manifest(project, target, library.returns_later()),
    )?;
    let adapter = match runtime {
        Runtime::Hl => {
            if !target.archive() {
                write(&krate.join("build.rs"), HL_BUILD_SCRIPT)?;
            }
            hxn_gen::hl_adapter(&library, &project.krate)
        }
        Runtime::Cpp => {
            let include = out.join("include");
            write(&include.join("hxn.h"), support::HEADER)?;
            write(
                &include.join(format!("{name}_abi.h")),
                &hxn_gen::c_header(&library),
            )?;
            write(
                &include.join(format!("{name}_glue.h")),
                &hxn_gen::cpp_glue(&library),
            )?;
            hxn_gen::c_adapter(&library, &project.krate)
        }
        Runtime::Rayzor => {
            write(&krate.join("build.rs"), RAYZOR_BUILD_SCRIPT)?;
            hxn_gen::rayzor_adapter(&library, &project.krate)
        }
    };
    // The exports carry no safety docs of their own: each one's safety
    // contract is the ABI's, and its arguments are the ones the runtime
    // passes.
    write(
        &krate.join("src/lib.rs"),
        &format!("#![allow(clippy::missing_safety_doc)]\n\n{adapter}"),
    )?;

    // Rayzor's classes state who owns each object. The other runtimes share
    // one set, whose natives hxn's native class implements for each.
    let haxe = dir.join("haxe");
    let classes = match runtime {
        Runtime::Rayzor => hxn_gen::rayzor_classes(&library),
        Runtime::Hl | Runtime::Cpp => hxn_gen::haxe_classes(&library),
    };
    classes_in(&haxe, &classes)?;

    // The adapter starts from the library's Cargo.lock, so it uses the
    // dependency versions the library resolved, and starts from it again
    // whenever the library's changes; cargo then adds the adapter's own.
    let lock = krate.join("Cargo.lock");
    let library_lock = project
        .dir
        .ancestors()
        .map(|above| above.join("Cargo.lock"))
        .find(|path| path.is_file());
    if let Some(library_lock) = library_lock
        && newer(&library_lock, &lock)
    {
        std::fs::copy(&library_lock, &lock)
            .map_err(|error| format!("{}: {error}", library_lock.display()))?;
    }
    let mut cargo = Command::new("cargo");
    // The hxcpp archive is built with `cargo rustc`, so that rustc, asked
    // for this crate alone, writes out the native libraries it needs.
    if runtime == Runtime::Cpp {
        cargo.args(["rustc", "--lib"]);
    } else {
        cargo.arg("build");
    }
    cargo
        .arg("--manifest-path")
        .arg(krate.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&project.target);
    if release {
        cargo.arg("--release");
    }
    if timings {
        cargo.arg("--timings");
    }
    let mut built = project.target.clone();
    if let Some(triple) = target.triple() {
        cargo.args(["--target", triple]);
        // A library's C code, compiled by the `cc` crate, is compiled for
        // Emscripten by its own compiler, which `cc` does not pick itself.
        if triple == "wasm32-unknown-emscripten" {
            for (variable, tool) in [
                ("CC_wasm32_unknown_emscripten", "emcc"),
                ("AR_wasm32_unknown_emscripten", "emar"),
            ] {
                if std::env::var_os(variable).is_none() {
                    cargo.env(variable, tool);
                }
            }
        }
        if target.wasm && (runtime == Runtime::Hl || target.threads) {
            cargo.arg("-Zbuild-std=std,panic_unwind");
        }
        built.push(triple);
    }
    // HXN_HL_DIR tells the adapter's build script where the VM's library is.
    // A value already set in the environment is kept.
    if let Some(dir) = hashlink
        && std::env::var_os("HXN_HL_DIR").is_none()
    {
        cargo.env("HXN_HL_DIR", dir);
    }
    // Appended to the RUSTFLAGS already in the environment, which setting
    // the variable would otherwise replace.
    if let Some(flags) = target.rustflags() {
        let given = std::env::var("RUSTFLAGS").unwrap_or_default();
        cargo.env("RUSTFLAGS", format!("{given} {flags}"));
    }
    // For hxcpp, what the library's build scripts link is read from cargo's
    // messages: a static library does not carry it to the program's link.
    // So does rustc, for what a crate links with `#[link]` in its source,
    // such as a system framework.
    let mut linked = if runtime == Runtime::Cpp {
        let native = dir.join("native-static-libs.txt");
        cargo
            .arg("--message-format=json-render-diagnostics")
            .arg("--")
            .arg(format!("--print=native-static-libs={}", text(&native)));
        let cross_dir = target.triple().map(|triple| project.target.join(triple));
        let mut linked = linked_by(&mut cargo, cross_dir.as_deref())?;
        // Kept from the last build that compiled the crate: an unchanged
        // crate is not compiled again.
        if let Ok(listed) = std::fs::read_to_string(&native) {
            linked.add_native(&listed);
        }
        linked
    } else {
        run(&mut cargo)?;
        Linked::default()
    };
    // The triple's link arguments, then those a threaded Emscripten build
    // adds under its package directory's name.
    if runtime == Runtime::Cpp {
        let names = [target.triple().map(str::to_owned), target.platform()];
        let mut seen = Vec::new();
        for name in names.into_iter().flatten() {
            if seen.contains(&name) {
                continue;
            }
            if let Some(args) = project.link_args.get(&name) {
                linked.args.extend(args.iter().cloned());
            }
            seen.push(name);
        }
    }
    built.push(if release { "release" } else { "debug" });
    // A shared library keeps std's symbols to itself.
    if release && !target.wasm && runtime != Runtime::Rayzor {
        rename_std_symbols(&built.join(static_artifact(name, target)), name, target)?;
    }
    built.push(artifact(name, target));

    let mut arguments = vec![("-cp", text(&support)), ("-cp", text(&haxe))];
    // The library's own Haxe, then its init macros, which may name classes there.
    if let Some(sources) = &project.sources {
        arguments.push(("-cp", text(sources)));
    }
    for call in &project.init {
        arguments.push(("--macro", call.clone()));
    }
    arguments.extend(defines(target));
    let mut archive = None;
    match runtime {
        Runtime::Hl if target.wasm => {
            // Ash links it into the program it builds, with `--native-lib`.
            // Ash would also load a `<library>.wasm` it finds beside the
            // program, so none is left there.
            let _ = std::fs::remove_file(dir.join(format!("{name}.wasm")));
            let archive = dir.join(format!("lib{name}.a"));
            std::fs::copy(&built, &archive)
                .map_err(|error| format!("{}: {error}", built.display()))?;
            built = archive;
            // Beside the program, where Ash writes its page.
            if let Some(page) = &project.page {
                copy_page(page, &dir)?;
            }
        }
        Runtime::Hl if target.cross.is_some() => {
            // Named after the library, as an .hdll is, for Ash's
            // `--native-lib`.
            let archive = dir.join(if target.windows() {
                format!("{name}.lib")
            } else {
                format!("lib{name}.a")
            });
            std::fs::copy(&built, &archive)
                .map_err(|error| format!("{}: {error}", built.display()))?;
            built = archive;
        }
        Runtime::Hl => {
            // Copied to the file name the Haxe classes load it by.
            let hdll = dir.join(format!("{name}.hdll"));
            std::fs::copy(&built, &hdll)
                .map_err(|error| format!("{}: {error}", built.display()))?;
            let (from, to) = if cfg!(windows) {
                (format!("{name}_hl.lib"), format!("{name}.lib"))
            } else {
                (format!("lib{name}_hl.a"), format!("lib{name}.a"))
            };
            let from = built.with_file_name(from);
            let to = dir.join(to);
            std::fs::copy(&from, &to).map_err(|error| format!("{}: {error}", from.display()))?;
            archive = Some(to);
            built = hdll;
        }
        Runtime::Rayzor => {
            let library = dir.join(artifact(name, target));
            std::fs::copy(&built, &library)
                .map_err(|error| format!("{}: {error}", built.display()))?;
            built = library;
        }
        Runtime::Cpp => {
            let include = text(&out.join("include"));
            let upper = name.to_uppercase();
            arguments.push(("-D", format!("HXN_INCLUDE={include}")));
            arguments.push(("-D", format!("{upper}_INCLUDE={include}")));
            arguments.push(("-D", format!("{upper}_LIB={}", text(&built))));
            let link = dir.join("link.xml");
            write(&link, &linked.xml(target.windows()))?;
            arguments.push(("-D", format!("{upper}_LINK={}", text(&link))));
        }
    }
    let hxml = dir.join("build.hxml");
    let lines: Vec<String> = arguments
        .iter()
        .map(|(flag, value)| format!("{flag} {value}\n"))
        .collect();
    write(&hxml, &lines.concat())?;

    let mut result = Built {
        plugin_haxe: Vec::new(),
        plugin_page: Vec::new(),
        dir,
        arguments,
        hxml,
        classes: haxe,
        include: out.join("include"),
        library: built,
        archive,
        ash_args: Vec::new(),
        linked,
    };
    before.apply(&mut result, &project.dir)?;
    let context = crate::plugins::context(project, Some(target), Some(&result.dir), None);
    crate::plugins::hooks(&plugins, "after-build", &context, &project.dir)?
        .apply(&mut result, &project.dir)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_file_is_copied_again_once_it_changes() {
        let dir = std::env::temp_dir().join(format!("hxn-newer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (library, adapter) = (dir.join("library.lock"), dir.join("adapter.lock"));
        std::fs::write(&library, "a").unwrap();
        assert!(newer(&library, &adapter));
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&adapter, "a").unwrap();
        assert!(!newer(&library, &adapter));
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&library, "b").unwrap();
        assert!(newer(&library, &adapter));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_library_on_another_hxn_is_refused() {
        let own = env!("CARGO_PKG_VERSION");
        assert!(check_version("lib", own).is_ok());
        let error = check_version("lib", "0.0.1").unwrap_err();
        assert!(error.contains(&format!(
            "this is hxn {own}, and `lib` depends on hxn 0.0.1"
        )));
        assert!(error.contains(&format!("tag = \"v{own}\"")));
        assert!(error.contains("--tag v0.0.1 hxn-cli"));
    }

    #[test]
    fn cross_linking_excludes_host_build_dependencies() {
        let messages = [
            serde_json::json!({"reason":"build-script-executed", "out_dir":"/build/release/build/codec/out", "linked_libs":["framework=AudioToolbox"], "linked_paths":["native=/host/lib"]}),
            serde_json::json!({"reason":"build-script-executed", "out_dir":"/build/wasm32-unknown-emscripten/release/build/codec/out", "linked_libs":["dylib=target_codec"], "linked_paths":["native=/target/lib"]}),
            serde_json::json!({"reason":"build-script-executed", "out_dir":"/build/wasm32-unknown-emscripten-other/release/build/codec/out", "linked_libs":["wrong_target"]}),
        ].map(|message| message.to_string()).join("\n");
        let linked = Linked::read(
            &messages,
            Some(Path::new("/build/wasm32-unknown-emscripten")),
        );
        assert_eq!(linked.libraries, ["target_codec"]);
        assert_eq!(linked.paths, ["/target/lib"]);
        assert!(linked.frameworks.is_empty());
    }

    #[test]
    fn what_build_scripts_link_is_read_from_cargo() {
        let messages = concat!(
            "{\"reason\":\"compiler-artifact\"}\n",
            "{\"reason\":\"build-script-executed\",\"linked_libs\":[\"sqlite3\",\"static=tally_c\",\"dylib=z\",\"framework=Security\"],\"linked_paths\":[\"native=/opt/lib\"]}\n",
            "not json\n",
        );
        let mut linked = Linked::read(messages, None);
        assert_eq!(linked.libraries, ["sqlite3", "z"]);
        linked.add_native(
            "-framework CoreVideo -lobjc -lsqlite3 -lSystem -lc -lm kernel32.lib msvcrt.lib",
        );
        assert_eq!(linked.frameworks, ["Security", "CoreVideo"]);
        assert_eq!(linked.libraries, ["sqlite3", "z", "objc", "kernel32"]);
        linked.frameworks.truncate(1);
        linked.libraries.truncate(2);
        assert_eq!(linked.frameworks, ["Security"]);
        assert_eq!(linked.paths, ["/opt/lib"]);
        let xml = linked.xml(false);
        assert!(
            xml.contains("<lib name=\"-lsqlite3\"/>")
                && xml.contains("<flag value=\"-L/opt/lib\"/>")
        );
        assert!(xml.contains("<flag value=\"Security\"/>"));
        assert!(linked.xml(true).contains("<lib name=\"sqlite3.lib\"/>"));
        assert!(
            Linked::default()
                .xml(false)
                .contains("<target id=\"haxe\">\n</target>")
        );
    }

    #[test]
    fn a_package_carries_the_libraries_its_build_scripts_found() {
        let root = std::env::temp_dir().join(format!("hxn-linked-{}", std::process::id()));
        let (found, into) = (root.join("registry"), root.join("native"));
        std::fs::create_dir_all(&found).unwrap();
        std::fs::create_dir_all(&into).unwrap();
        std::fs::write(found.join("windows.0.52.0.lib"), "import").unwrap();
        let linked = Linked {
            libraries: vec![String::from("windows.0.52.0"), String::from("kernel32")],
            frameworks: Vec::new(),
            paths: vec![found.to_string_lossy().into_owned()],
            args: vec![String::from("--use-port=emdawnwebgpu")],
        };
        let xml = linked.package(true, &into).unwrap();
        assert!(xml.contains("<lib name=\"${this_dir}/windows.0.52.0.lib\"/>"));
        assert!(xml.contains("<flag value=\"--use-port=emdawnwebgpu\"/>"));
        assert!(xml.contains("<lib name=\"kernel32.lib\"/>"));
        assert!(!xml.contains("-libpath:"));
        assert!(into.join("windows.0.52.0.lib").is_file());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_build_script_output_is_found_for_its_package() {
        let messages = concat!(
            "{\"reason\":\"build-script-executed\",\"package_id\":\"path+file:///w/other#0.1.0\",\"out_dir\":\"/t/other/out\"}\n",
            "{\"reason\":\"compiler-artifact\",\"package_id\":\"path+file:///w/window#0.1.0\"}\n",
            "{\"reason\":\"build-script-executed\",\"package_id\":\"path+file:///w/window#0.1.0\",\"out_dir\":\"/t/window/out\"}\n",
        );
        assert_eq!(
            out_dir_in(messages, "path+file:///w/window#0.1.0"),
            Some(PathBuf::from("/t/window/out"))
        );
        assert_eq!(out_dir_in(messages, "path+file:///w/none#0.1.0"), None);
    }

    #[test]
    fn a_wasm_build_has_its_own_directory_and_target() {
        let native = Target {
            runtime: Runtime::Hl,
            wasm: false,
            threads: false,
            cross: None,
        };
        assert_eq!(native.name(), "hl");
        assert_eq!((native.triple(), native.rustflags()), (None, None));
        let ash = Target {
            runtime: Runtime::Hl,
            wasm: true,
            threads: false,
            cross: None,
        };
        assert_eq!(ash.name(), "hl-wasm");
        assert_eq!(ash.triple(), Some("wasm32-wasip1"));
        assert_eq!(artifact("greeter", ash), "libgreeter_hl.a");
        let emscripten = Target {
            runtime: Runtime::Cpp,
            wasm: true,
            threads: false,
            cross: None,
        };
        // A cross-compiled build uses the installed standard library.
        let mobile = Target {
            runtime: Runtime::Cpp,
            wasm: false,
            threads: false,
            cross: Some("aarch64-apple-ios"),
        };
        assert_eq!(mobile.name(), "cpp-aarch64-apple-ios");
        assert_eq!(
            (mobile.triple(), mobile.rustflags()),
            (Some("aarch64-apple-ios"), None)
        );
        assert_eq!(artifact("greeter", mobile), "libgreeter_cpp.a");
        let windows = Target {
            cross: Some("x86_64-pc-windows-msvc"),
            ..mobile
        };
        assert_eq!(artifact("greeter", windows), "greeter_cpp.lib");
        // So is a HashLink one, which Ash links into a mobile program.
        let ash_mobile = Target {
            runtime: Runtime::Hl,
            ..mobile
        };
        assert_eq!(ash_mobile.name(), "hl-aarch64-apple-ios");
        assert!(ash_mobile.archive() && !native.archive() && ash.archive());
        assert_eq!(artifact("greeter", ash_mobile), "libgreeter_hl.a");
        assert!(windows.rustflags().is_some());
        assert_eq!(emscripten.name(), "cpp-wasm");
        assert_eq!(emscripten.triple(), Some("wasm32-unknown-emscripten"));
        assert_eq!(artifact("greeter", emscripten), "libgreeter_cpp.a");
    }

    #[test]
    fn finds_what_the_other_rust_objects_refer_to() {
        let listed = concat!(
            "/o/libfile_cpp.a[compiler_builtins-af19.compiler_builtins.e732-cgu.000.rcgu.o]: _rust_eh_personality U 0 0\n",
            "/o/libfile_cpp.a[file_cpp-87ea.file_cpp.1f12-cgu.0.rcgu.o]: _own_reference U 0 0\n",
            "/o/libfile_cpp.a[kernel32.dll]: _import U 0 0\n",
            "/o/libfile_cpp.a[compiler_builtins-af19.compiler_builtins.e732-cgu.002.rcgu.o]: no symbols\n",
        );
        let referred = referred_elsewhere(
            listed,
            "/o/libfile_cpp.a",
            &["file_cpp-87ea.file_cpp.1f12-cgu.0.rcgu.o"],
        );
        assert!(referred.contains("_rust_eh_personality"));
        assert!(!referred.contains("_own_reference"));
        assert!(!referred.contains("_import"));
        assert!(!referred.contains("no"));
    }

    #[test]
    fn renames_only_rust_internal_symbols() {
        let v0 = "_RNvNtCs6pj0xgrkNps_3std9panicking11EMPTY_PANIC";
        let legacy = "_ZN3std2rt10lang_start17h0123456789abcdefE";
        for symbol in [v0, legacy, "rust_eh_personality", "__rust_alloc"] {
            assert!(rust_internal(symbol, false), "{symbol}");
            assert!(rust_internal(&format!("_{symbol}"), true), "{symbol}");
        }
        for symbol in [
            "hxn_greeter_hello",
            "hlp_greeter_hello",
            "_ZN7greeter5Hello3sayEv",
            "_ZN4core3ptr13drop_in_placeE",
            "ring_core_0_17_14__x25519_sc_mask",
            "rust_eh_personality.hxn.greeter",
        ] {
            assert!(!rust_internal(symbol, false), "{symbol}");
        }
        assert!(!rust_internal("_hxn_greeter_hello", true));
    }

    #[test]
    fn a_symbol_that_a_directive_includes_keeps_its_length() {
        let symbol = "_RNvNvNtNtNtCskCAx6KpoGV6_5winit13platform_impl7windows10event_loop14main_thread_id19INIT_MAIN_THREAD_ID";
        let directives = format!(" /INCLUDE:{symbol} /INCLUDE:\"{symbol}x\" /EXPORT:other\0");
        assert_eq!(
            included_symbols(directives.as_bytes()),
            [symbol.to_string(), format!("{symbol}x")].into()
        );
        let name = same_length(symbol, "xwindow").unwrap();
        assert_eq!(name.len(), symbol.len());
        assert_ne!(name, same_length(symbol, "audio").unwrap());
        assert!(!rust_internal(&name, false));
        assert_eq!(same_length("_Rshort", "xwindow"), None);
        let rewritten = rewrite_directives(directives.as_bytes(), &[(symbol, name.clone())]);
        assert_eq!(
            String::from_utf8(rewritten).unwrap(),
            format!(" /INCLUDE:{name} /INCLUDE:\"{symbol}x\" /EXPORT:other\0")
        );
    }
}
