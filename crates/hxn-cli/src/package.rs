//! Copies everything a Haxe program needs to use a library into one
//! directory, laid out as a haxelib:
//!
//! | Path | What it is |
//! |---|---|
//! | `haxelib.json` | the library's name and version, and the other haxelib fields the crate's metadata provides |
//! | `extraParams.hxml` | calls the macro `hxn.Bind.lib`, which sets up the rest at compile time, then the library's `init` macros |
//! | `<library>.hxn.json` | the manifest, which `hxn.Bind` uses to locate the package |
//! | `binding/` | the library's Haxe classes, the same for every runtime |
//! | `sources/` | the crate's own hand-written Haxe, from its `sources` directory, when it has one |
//! | `page/` | files an Ash program's page needs beside it, from the crate's `page` directory, when it has one |
//! | `include/` | `hxn.h` and the library's headers, for hxcpp |
//! | `native/<triple>/` | the built libraries for one target triple, which may be a wasm one; for hxcpp also `link.xml`, the libraries the archive links, with those a build script found outside the system beside it. A host HashLink library is `<library>.hdll`, which a VM loads, and the archive `lib<library>.a` (`<library>.lib` on Windows), which Ash links into a program it builds ahead of time; one built for wasm or with `--target` is the archive alone |
//!
//! Only `native/` differs between platforms. Packaging on another machine
//! into the same directory, or copying that machine's `native/<triple>/` into
//! it, adds that platform to the package.

use std::path::{Path, PathBuf};

use crate::make::{self, Built, Runtime, Target, write};
use crate::project::Project;

// Copies the files under `from` into `to` and deletes every other file
// under `to`.
fn mirror(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|error| format!("{}: {error}", to.display()))?;
    let kept = make::files_under(from)?;
    for file in &kept {
        let path = from.join(file);
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        write(&to.join(file), &text)?;
    }
    make::keep_only(to, &kept)
}

// The file name of a built library in a package. `hxn.Bind` looks for it
// under that name.
fn packaged(library: &str, target: Target, built: &Built) -> String {
    match target.runtime {
        Runtime::Hl if target.wasm => format!("lib{library}.a"),
        Runtime::Hl if target.cross.is_none() => format!("{library}.hdll"),
        _ => built
            .library
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
    }
}

// The text of haxelib.json. An optional field is written only if the
// crate's metadata provides it.
fn haxelib(project: &Project) -> String {
    let quoted = |text: &str| serde_json::Value::from(text).to_string();
    let list = |items: &[String]| {
        let items: Vec<String> = items.iter().map(|item| quoted(item)).collect();
        format!("[{}]", items.join(", "))
    };
    let listing = &project.listing;
    let mut fields = vec![
        format!("\"name\": {}", quoted(&project.haxelib)),
        format!("\"version\": {}", quoted(&project.version)),
        format!("\"description\": {}", quoted(&project.description)),
    ];
    if let Some(url) = &listing.url {
        fields.push(format!("\"url\": {}", quoted(url)));
    }
    if let Some(license) = listing.haxelib_license() {
        fields.push(format!("\"license\": {}", quoted(license)));
    }
    if !listing.tags.is_empty() {
        fields.push(format!("\"tags\": {}", list(&listing.tags)));
    }
    if !listing.contributors.is_empty() {
        fields.push(format!("\"contributors\": {}", list(&listing.contributors)));
    }
    if let Some(note) = &listing.releasenote {
        fields.push(format!("\"releasenote\": {}", quoted(note)));
    }
    fields.push(hxn_fields(&project.hxn_version, project.cli.as_ref()));
    format!("{{\n  {}\n}}\n", fields.join(",\n  "))
}

/// hxn's own classes are the `hxn` haxelib, shared by every hxn library a
/// program uses. The dependency gives no version: haxelib satisfies an exact
/// version only from that version's folder, never from a dev link, and two
/// libraries pinned to different versions would each install their own.
/// `hxn.Bind.lib` compares the hxn in use with `hxn.version`, the version
/// that generated the classes.
fn hxn_fields(version: &str, cli: Option<&serde_json::Value>) -> String {
    let mut own = vec![format!("\"version\": {}", serde_json::Value::from(version))];
    if let Some(cli) = cli {
        own.push(format!("\"cli\": {cli}"));
    }
    format!(
        "\"hxn\": {{ {} }},\n  \"dependencies\": {{ \"hxn\": \"\" }}",
        own.join(", ")
    )
}

/// Builds the library for each of `targets` and copies the results into
/// `out`. Returns the target triples of the libraries it added.
pub fn package(
    project: &Project,
    targets: &[Target],
    options: make::Options,
    out: &Path,
) -> Result<Vec<String>, String> {
    let plugins = crate::plugins::for_project(project)?;
    let context = crate::plugins::context(project, None, Some(out), None);
    crate::plugins::hooks(&plugins, "before-package", &context, &project.dir)?;
    let name = &project.library;
    let host = make::rustc_reports("host:")?;
    let mut triples = Vec::new();
    let mut plugin_page = Vec::new();
    for &target in targets {
        let built = make::build(project, target, options)?;
        plugin_page.extend(built.plugin_page.iter().cloned());
        mirror(&built.classes, &out.join("binding"))?;
        if target.runtime == Runtime::Cpp {
            mirror(&built.include, &out.join("include"))?;
        }
        let triple = target.platform().unwrap_or(host.clone());
        let native = out.join("native").join(&triple);
        std::fs::create_dir_all(&native)
            .map_err(|error| format!("{}: {error}", native.display()))?;
        std::fs::copy(&built.library, native.join(packaged(name, target, &built)))
            .map_err(|error| format!("{}: {error}", built.library.display()))?;
        // A host HashLink library also has the archive that Ash links into a
        // program it builds ahead of time.
        if let Some(archive) = &built.archive
            && let Some(file) = archive.file_name()
        {
            std::fs::copy(archive, native.join(file))
                .map_err(|error| format!("{}: {error}", archive.display()))?;
        }
        // What the hxcpp archive links, beside it.
        if target.runtime == Runtime::Cpp {
            let xml = built.linked.package(target.windows(), &native)?;
            write(&native.join("link.xml"), &xml)?;
        }
        if !triples.contains(&triple) {
            triples.push(triple);
        }
    }

    let manifest = format!("{name}.hxn.json");
    let text = std::fs::read_to_string(project.dir.join(&manifest))
        .map_err(|error| format!("{manifest}: {error}"))?;
    write(&out.join(&manifest), &text)?;
    // hxn.Bind.lib adds the sources to the class path, so the init macros after it can name
    // classes there.
    // Packaging into the crate itself, as a library whose repository is its haxelib does,
    // leaves its sources as they are.
    if let Some(sources) = &project.sources {
        let into = out.join("sources");
        if std::fs::canonicalize(&into).ok() != std::fs::canonicalize(sources).ok() {
            mirror(sources, &into)?;
        }
    }
    // hxn.Bind.lib copies these beside an Ash wasm program's output.
    if let Some(page) = &project.page {
        let into = out.join("page");
        if std::fs::canonicalize(&into).ok() != std::fs::canonicalize(page).ok() {
            mirror(page, &into)?;
        }
    }
    for from in plugin_page {
        let into = out
            .join("page")
            .join(from.file_name().ok_or("plugin page file has no name")?);
        std::fs::create_dir_all(into.parent().unwrap()).map_err(|error| error.to_string())?;
        std::fs::copy(&from, &into).map_err(|error| format!("{}: {error}", into.display()))?;
    }
    crate::plugins::package_files(project, out)?;
    write(
        &out.join("extraParams.hxml"),
        &extra_params(name, &project.init),
    )?;
    write(&out.join("haxelib.json"), &haxelib(project))?;
    let context = crate::plugins::context(project, None, Some(out), Some(0));
    crate::plugins::hooks(&plugins, "after-package", &context, &project.dir)?;
    Ok(triples)
}

/// The package's `extraParams.hxml`: `hxn.Bind.lib`, then the library's init macros.
fn extra_params(name: &str, init: &[String]) -> String {
    let mut text = format!("--macro hxn.Bind.lib(\"{name}\")\n");
    for call in init {
        text.push_str(&format!("--macro {call}\n"));
    }
    text
}

/// Where a library is packaged unless the command line specifies a directory.
pub fn default_directory(project: &Project) -> PathBuf {
    project
        .target
        .join("hxn")
        .join(&project.library)
        .join("package")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_macros_follow_the_binding() {
        assert_eq!(
            extra_params("metal", &[]),
            "--macro hxn.Bind.lib(\"metal\")\n"
        );
        assert_eq!(
            extra_params("metal", &[String::from("hxn.gpu.metal.Shaders.register()")]),
            "--macro hxn.Bind.lib(\"metal\")\n--macro hxn.gpu.metal.Shaders.register()\n"
        );
    }

    #[test]
    fn a_package_lists_its_hxn_without_pinning_the_dependency() {
        let listing: serde_json::Value =
            serde_json::from_str(&format!("{{ {} }}", hxn_fields("0.3.17", None))).unwrap();
        assert_eq!(listing["hxn"]["version"], "0.3.17");
        assert_eq!(listing["dependencies"]["hxn"], "");
        let cli = serde_json::json!({"namespace": "window", "version": 1});
        let listing: serde_json::Value =
            serde_json::from_str(&format!("{{ {} }}", hxn_fields("0.3.17", Some(&cli)))).unwrap();
        assert_eq!(listing["hxn"]["cli"], cli);
        assert_eq!(listing["hxn"]["version"], "0.3.17");
    }

    #[test]
    fn the_hxn_haxelib_is_the_commands_version() {
        let listed: serde_json::Value =
            serde_json::from_str(include_str!("../../../haxelib.json")).unwrap();
        assert_eq!(listed["name"], "hxn");
        assert_eq!(listed["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(listed["classPath"], "haxe");
    }

    #[test]
    fn a_mirrored_directory_loses_what_its_source_no_longer_has() {
        let dir = std::env::temp_dir().join(format!("hxn-mirror-{}", std::process::id()));
        let (from, to) = (dir.join("from"), dir.join("to"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("Kept.hx"), "class Kept {}").unwrap();
        std::fs::write(from.join("Gone.hx"), "class Gone {}").unwrap();
        mirror(&from, &to).unwrap();
        std::fs::remove_file(from.join("Gone.hx")).unwrap();
        std::fs::write(from.join("Kept.hx"), "class Kept { var one:Int; }").unwrap();
        mirror(&from, &to).unwrap();
        let held: Vec<_> = std::fs::read_dir(&to)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(held, ["Kept.hx"]);
        assert_eq!(
            std::fs::read_to_string(to.join("Kept.hx")).unwrap(),
            "class Kept { var one:Int; }"
        );

        // A class moved into a package is in its directory, and the
        // directory goes once the package is no longer declared.
        std::fs::create_dir_all(from.join("sound/devices")).unwrap();
        std::fs::rename(from.join("Kept.hx"), from.join("sound/devices/Kept.hx")).unwrap();
        mirror(&from, &to).unwrap();
        assert!(to.join("sound/devices/Kept.hx").is_file() && !to.join("Kept.hx").exists());
        std::fs::rename(from.join("sound/devices/Kept.hx"), from.join("Kept.hx")).unwrap();
        std::fs::remove_dir_all(from.join("sound")).unwrap();
        mirror(&from, &to).unwrap();
        assert!(to.join("Kept.hx").is_file() && !to.join("sound").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
