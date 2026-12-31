//! Runs a library's Haxe program with Rayzor.
//!
//! Rayzor compiles Haxe itself, and reads the class paths, the defines and
//! the native libraries of a program from a `rayzor.toml`. It looks for that
//! file from the directory of the program's file upwards, so hxn writes it
//! next to an entry class that calls the program's own `main`. The program
//! then runs in the directory hxn was started in, as on the other runtimes.

use std::path::Path;
use std::process::Command;

use crate::make::{Built, Runtime, text, write};
use crate::project::Project;
use crate::{Arguments, Program, words};

const ENTRY: &str = "HxnRayzorEntry";

/// The Rayzor command, with its options: the value of `HXN_RAYZOR`, otherwise
/// `rayzor`.
pub fn command() -> String {
    std::env::var("HXN_RAYZOR").unwrap_or_else(|_| String::from("rayzor"))
}

/// Refuses the options that select a build Rayzor does not have.
pub fn accepts(runtime: Runtime, arguments: &Arguments) -> Result<(), String> {
    if runtime != Runtime::Rayzor {
        return Ok(());
    }
    if arguments.wasm {
        return Err(String::from("`rayzor` does not support --wasm"));
    }
    if arguments.cross.is_some() {
        return Err(String::from("`rayzor` does not support --target"));
    }
    Ok(())
}

/// Writes the project file for the program, and returns the command that
/// compiles and runs it.
pub fn program(project: &Project, built: &Built, arguments: &Arguments) -> Result<Program, String> {
    let mut flags: Vec<(String, String)> = built
        .arguments
        .iter()
        .map(|(flag, value)| ((*flag).to_owned(), value.clone()))
        .collect();
    let mut given = project.flags.iter();
    while let Some(flag) = given.next() {
        let value = given
            .next()
            .ok_or(format!("the haxe flag `{flag}` has no value"))?;
        flags.push((flag.clone(), value.clone()));
    }
    let manifest = manifest(&built.dir, &project.haxe, &built.library, &flags)?;
    write(&built.dir.join("rayzor.toml"), &manifest)?;
    let entry = built.dir.join(format!("{ENTRY}.hx"));
    write(&entry, &entry_class(&project.main))?;

    let given = command();
    let (rayzor, options) = words(&given)?;
    let mut command = Command::new(rayzor);
    command
        .arg("run")
        .arg(&entry)
        .arg("--plain")
        .arg("--cache-dir")
        .arg(built.dir.join("cache"))
        .args(options);
    if !arguments.rest.is_empty() {
        command.arg("--").args(&arguments.rest);
    }
    Ok(command.into())
}

fn entry_class(main: &str) -> String {
    format!(
        "// Written by hxn. Do not edit.\nclass {ENTRY} {{\n\tstatic function main():Void\n\t\t@:privateAccess {main}.main();\n}}\n"
    )
}

// The text of `rayzor.toml`: every path is absolute.
fn manifest(
    dir: &Path,
    haxe: &Path,
    library: &Path,
    flags: &[(String, String)],
) -> Result<String, String> {
    let mut paths = vec![text(dir), text(haxe)];
    let mut defines = Vec::new();
    let mut macros = Vec::new();
    for (flag, value) in flags {
        match flag.as_str() {
            "-cp" | "-p" | "--class-path" => paths.push(value.clone()),
            "-D" | "--define" => {
                let (name, value) = value.split_once('=').unwrap_or((value, "1"));
                defines.push(format!("{} = {}\n", quoted(name), quoted(value)));
            }
            "--macro" => macros.push(quoted(value)),
            other => {
                return Err(format!(
                    "hxn cannot give Rayzor the haxe flag `{other} {value}`"
                ));
            }
        }
    }
    let paths: Vec<String> = paths.iter().map(|path| quoted(path)).collect();
    let mut out = format!(
        "# Written by hxn. Do not edit.\n[project]\nname = \"program\"\nentry = \"{ENTRY}.hx\"\n\n[build]\nclass-paths = [{}]\nnative-libs = [{}]\n",
        paths.join(", "),
        quoted(&text(library)),
    );
    if !macros.is_empty() {
        out.push_str(&format!("macros = [{}]\n", macros.join(", ")));
    }
    if !defines.is_empty() {
        out.push_str("\n[build.defines]\n");
        out.push_str(&defines.concat());
    }
    Ok(out)
}

// A TOML basic string.
fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags(given: &[(&str, &str)]) -> Vec<(String, String)> {
        given
            .iter()
            .map(|(flag, value)| ((*flag).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn haxe_flags_become_keys_of_the_project_file() {
        let text = manifest(
            Path::new("/out"),
            Path::new("/lib/haxe"),
            Path::new("/out/libgreeter_rayzor.so"),
            &flags(&[
                ("-cp", "/support"),
                ("-D", "loud"),
                ("-D", "size=4"),
                ("--macro", "tool.Setup.run()"),
            ]),
        )
        .unwrap();
        assert!(text.contains("class-paths = [\"/out\", \"/lib/haxe\", \"/support\"]\n"));
        assert!(text.contains("native-libs = [\"/out/libgreeter_rayzor.so\"]\n"));
        assert!(text.contains("macros = [\"tool.Setup.run()\"]\n"));
        assert!(text.ends_with("[build.defines]\n\"loud\" = \"1\"\n\"size\" = \"4\"\n"));
    }

    #[test]
    fn a_flag_rayzor_has_no_key_for_is_refused() {
        let error = manifest(
            Path::new("/out"),
            Path::new("/haxe"),
            Path::new("/lib.so"),
            &flags(&[("-lib", "format")]),
        )
        .unwrap_err();
        assert!(error.contains("`-lib format`"), "{error}");
    }

    #[test]
    fn the_entry_calls_the_main_class_by_its_path() {
        assert!(entry_class("app.Main").contains("@:privateAccess app.Main.main();"));
    }
}
