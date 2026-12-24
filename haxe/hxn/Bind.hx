package hxn;

#if macro
import haxe.io.Path;
import haxe.macro.Compiler;
import haxe.macro.Context;
import sys.FileSystem;
import sys.io.File;

/**
	Configures a Haxe compilation to use a library packaged by `hxn package`.

	The package's `extraParams.hxml` specifies
	`--macro hxn.Bind.lib("name")`, so a program's build only needs
	`-lib name`. The package is located by its manifest, `name.hxn.json`, on
	the class path. This adds the library's classes to the class path, the
	same on every runtime; depending on the compilation target, it defines the
	header and library paths for hxcpp, and copies a HashLink library next to
	the compiled program.

	A CPPIA script is compiled against the same classes and calls those its
	host contains: an hxcpp program compiled with `-D scriptable` and this
	same macro. In the host, the macro includes the library's classes whether
	or not the host uses them.

	The native library used is the one built for the host machine, or for
	wasm when `wasm` or `emscripten` is defined; `hxn_threads` with either
	selects the threaded library. `-D hxn_triple=<triple>`
	selects another, given as a Rust target triple.
**/
class Bind {
	/** The manifest version this macro reads. **/
	static inline final VERSION = 1;

	public static function lib(name:String):Void {
		var manifest = try Context.resolvePath('$name.hxn.json') catch (_:Dynamic) null;
		if (manifest == null)
			fail('no $name.hxn.json on the class path: name the package `hxn package` made with -lib or -cp');
		var root = Path.directory(manifest);
		var read:{?hxn:Int, ?library:String} = try haxe.Json.parse(File.getContent(manifest)) catch (_:Dynamic) null;
		if (read == null || read.library != name)
			fail('$manifest is not the manifest of a library named $name');
		if (read.hxn != VERSION)
			fail('$manifest is version ${read.hxn} of the manifest and this hxn reads version $VERSION: package the library and compile with the same hxn');
		compatible(name, root);

		var runtime = if (Context.defined("hl")) "hl" else if (Context.defined("cpp")) "cpp" else null;
		if (runtime == null)
			fail('$name is bound for HashLink and hxcpp, and this compile is for neither');
		// A CPPIA script is also compiled as hxcpp, and calls the classes its
		// host contains, so it makes no native calls itself.
		var script = Context.defined("cppia");
		// The same classes for every runtime: hxn.Native implements their
		// native class for the one compiled.
		var classes = Path.join([root, "binding"]);
		if (!FileSystem.isDirectory(classes))
			fail('the package in $root has no classes: run `hxn package` on the library');
		Compiler.addClassPath(classes);
		// The library's own Haxe, which the init macros after this one in extraParams.hxml may name.
		var sources = Path.join([root, "sources"]);
		if (FileSystem.isDirectory(sources))
			Compiler.addClassPath(sources);
		// A display request from an editor only needs types. Nothing is built, so no native library is looked up.
		if (script || Context.defined("display"))
			return;
		if (runtime == "cpp" && Context.defined("scriptable")) {
			Compiler.include("hxn");
			Compiler.include("", true, null, [classes]);
		}

		var triple = triple(runtime);
		// Rust gives a threaded Emscripten build the same triple, so its
		// library has a directory of its own.
		var threaded = runtime == "cpp" && triple == "wasm32-unknown-emscripten" && Context.defined("hxn_threads");
		var built = Path.join([root, "native", threaded ? '$triple-threads' : triple]);
		function library(files:Array<String>):String {
			for (file in files) {
				var path = Path.join([built, file]);
				if (FileSystem.exists(path))
					return path;
			}
			var held = FileSystem.isDirectory(Path.join([root, "native"])) ? FileSystem.readDirectory(Path.join([root, "native"])) : [];
			var has = held.length == 0 ? "none" : held.join(", ");
			return fail('the package in $root has no ${files[0]} for $triple (it has native libraries for: $has). Install a release of the package that includes $triple, run `hxn package $runtime` where Rust builds for $triple, or name another with -D hxn_triple=<triple>');
		}
		switch runtime {
			case "hl":
				var wasm = StringTools.startsWith(triple, "wasm32");
				// A library for wasm or cross-compiled for another platform is
				// an archive, which Ash links into the program it builds.
				var from = library(wasm ? ['lib$name.a'] : ['$name.hdll', 'lib$name.a', '$name.lib']);
				var file = Path.withoutDirectory(from);
				// A host library has both: the .hdll for a VM, and the archive
				// Ash links into a program it builds ahead of time.
				var archives = [for (other in ['lib$name.a', '$name.lib']) if (other != file && FileSystem.exists(Path.join([built, other]))) other];
				// The VM loads an .hdll by name from the program's directory; an
				// archive is put there too, for Ash's `--native-lib`.
				// A wasm library's page files go there too, beside the page Ash
				// writes for the program: the shim of a browser agent it starts.
				var page = Path.join([root, "page"]);
				Context.onAfterGenerate(() -> {
					var output = Compiler.getOutput();
					if (Path.extension(output) != "hl")
						return;
					var dir = Path.directory(FileSystem.absolutePath(output));
					File.copy(from, Path.join([dir, file]));
					for (other in archives)
						File.copy(Path.join([built, other]), Path.join([dir, other]));
					// What the archive links, for hxn to give Ash. The paths it gives relative to
					// its own directory are made absolute, because the copy is elsewhere.
					var link = Path.join([built, "link.xml"]);
					if (!wasm && FileSystem.exists(link))
						File.saveContent(Path.join([dir, 'lib$name.link.xml']),
							StringTools.replace(File.getContent(link), "${this_dir}", Path.normalize(FileSystem.absolutePath(built))));
					if (wasm && FileSystem.isDirectory(page))
						for (entry in FileSystem.readDirectory(page))
							if (!FileSystem.isDirectory(Path.join([page, entry])))
								File.copy(Path.join([page, entry]), Path.join([dir, entry]));
				});
			case _:
				var upper = name.toUpperCase();
				// hxcpp builds a program for Emscripten single-threaded unless told.
				if (threaded)
					Compiler.define("HXCPP_MULTI_THREADED_APP");
				// A threaded build's library may start a browser agent, as under
				// Ash: its page files go beside the page Emscripten writes.
				var page = Path.join([root, "page"]);
				if (threaded && FileSystem.isDirectory(page))
					Context.onAfterGenerate(() -> {
						var dir = FileSystem.absolutePath(Compiler.getOutput());
						FileSystem.createDirectory(dir);
						for (entry in FileSystem.readDirectory(page))
							if (!FileSystem.isDirectory(Path.join([page, entry])))
								File.copy(Path.join([page, entry]), Path.join([dir, entry]));
					});
				var include = Path.join([root, "include"]);
				Compiler.define("HXN_INCLUDE", include);
				Compiler.define('${upper}_INCLUDE', include);
				var archive = library(['lib${name}_cpp.a', '${name}_cpp.lib']);
				Compiler.define('${upper}_LIB', archive);
				// What the archive links: system libraries its build scripts named.
				// For iOS, hxcpp merges the archive into the program's static library and
				// leaves the link to hxn, which reads this list from the output directory.
				// On Android, a window host's archive makes the program an app.
				var link = Path.join([built, "link.xml"]);
				var ios = Context.defined("iphoneos") || Context.defined("iphonesim");
				if (Context.defined("android") && definesAndroidMain(archive))
					Compiler.define('${upper}_LINK', androidApp(name, link));
				else if (FileSystem.exists(link) && !ios)
					Compiler.define('${upper}_LINK', link);
				if (FileSystem.exists(link) && ios)
					Context.onAfterGenerate(() -> {
						var dir = FileSystem.absolutePath(Compiler.getOutput());
						FileSystem.createDirectory(dir);
						File.saveContent(Path.join([dir, 'lib${name}_cpp.link.xml']),
							StringTools.replace(File.getContent(link), "${this_dir}", Path.normalize(FileSystem.absolutePath(built))));
					});
				// Unless one of these is defined, hxcpp builds 32-bit on
				// Windows and the host's 64-bit under Emscripten. Neither
				// matches the library.
				if (!Lambda.exists(["HXCPP_M64", "HXCPP_ARM64", "HXCPP_M32"], Context.defined)) {
					if (StringTools.endsWith(triple, "windows-msvc"))
						Compiler.define(StringTools.startsWith(triple, "aarch64") ? "HXCPP_ARM64" : "HXCPP_M64");
					else if (StringTools.startsWith(triple, "wasm32"))
						Compiler.define("HXCPP_M32");
				}
		}
	}

	// Whether the GNU archive at `path` defines `android_main`, the entry that a
	// window host's native activity calls. Only its symbol table is read.
	static function definesAndroidMain(path:String):Bool {
		var input = File.read(path);
		try {
			if (input.readString(8) != "!<arch>\n")
				throw "no archive";
			var header = input.readString(60);
			if (!StringTools.startsWith(header, "/ "))
				throw "no symbol table";
			var table = input.read(Std.parseInt(StringTools.trim(header.substr(48, 10))));
			input.close();
			var count = (table.get(0) << 24) | (table.get(1) << 16) | (table.get(2) << 8) | table.get(3);
			var start = 4 + 4 * count;
			return table.sub(start, table.length - start).toString().split("\x00").indexOf("android_main") >= 0;
		} catch (_:Dynamic) {
			input.close();
			return false;
		}
	}

	// Makes the program the shared library that an Android app's native activity
	// loads, and returns the file for hxcpp to include in place of the archive's
	// `link`. hxcpp links a shared library when `dll_link` is defined, even with
	// the `exe_link` that hxn gives. The entry it adds, `xwindow_main`, is what the
	// window host's `android_main` calls to run the program. hxn then writes the APK.
	static function androidApp(name:String, link:String):String {
		Compiler.define("dll_link");
		var dir = FileSystem.absolutePath(Compiler.getOutput());
		FileSystem.createDirectory(dir);
		var entry = Path.join([dir, "hxn_android_main.c"]);
		var run = Context.defined("exe_link") ? "main(0, 0);" : "hxcpp_main();";
		File.saveContent(entry, "// The entry that the window host's android_main calls: the program's main.\n"
			+ "int main(int argc, char **argv);\n"
			+ "void hxcpp_main(void);\n"
			+ 'void xwindow_main(void) { $run }\n');
		var xml = '<xml>\n'
			+ '<files id="haxe"><file name="$entry"/></files>\n'
			// Nothing in the program refers to the activity's entry, which Android looks up by name.
			+ '<target id="haxe"><lib name="-Wl,-u,ANativeActivity_onCreate"/></target>\n'
			+ (FileSystem.exists(link) ? '<include name="$link"/>\n' : "")
			+ '</xml>\n';
		var file = Path.join([dir, 'lib${name}_cpp.app.xml']);
		File.saveContent(file, xml);
		return file;
	}

	// The Rust target triple the library was built for.
	static function triple(runtime:String):String {
		var named = Context.definedValue("hxn_triple");
		if (named != null && named != "1")
			return named;
		if (Context.defined("emscripten"))
			return "wasm32-unknown-emscripten";
		if (Context.defined("wasm") && runtime == "hl")
			return Context.defined("hxn_threads") ? "wasm32-wasip1-threads" : "wasm32-wasip1";
		if (Context.defined("wasm"))
			return "wasm32-unknown-emscripten";
		// iOS and Android, detected from the defines hxcpp sets when building for them.
		if (runtime == "cpp") {
			if (Context.defined("iphoneos"))
				return "aarch64-apple-ios";
			if (Context.defined("iphonesim"))
				return Context.defined("HXCPP_ARM64") ? "aarch64-apple-ios-sim" : "x86_64-apple-ios";
			if (Context.defined("android")) {
				if (Context.defined("HXCPP_ARM64"))
					return "aarch64-linux-android";
				if (Context.defined("HXCPP_X86_64"))
					return "x86_64-linux-android";
				if (Context.defined("HXCPP_X86"))
					return "i686-linux-android";
				return "armv7-linux-androideabi";
			}
		}
		var system = Sys.systemName();
		var machine = if (runtime == "cpp" && Context.defined("HXCPP_ARM64")) "arm64" else if (runtime == "cpp" && Context.defined("HXCPP_M64")) "x86_64" else if (system == "Windows") Sys.getEnv("PROCESSOR_ARCHITECTURE") else StringTools.trim(new sys.io.Process("uname", ["-m"]).stdout.readAll().toString());
		var arch = switch machine == null ? "" : machine.toLowerCase() {
			case "arm64" | "aarch64": "aarch64";
			case "x86_64" | "amd64": "x86_64";
			case other: fail('hxn does not know what Rust calls a machine of kind "$other": name what to build for with -D hxn_triple=<triple>');
		}
		return switch system {
			case "Windows": '$arch-pc-windows-msvc';
			case "Mac": '$arch-apple-darwin';
			case "Linux": '$arch-unknown-linux-gnu';
			case other: fail('hxn does not know what Rust calls $other: name what to build for with -D hxn_triple=<triple>');
		}
	}

	// Haxelib resolves one hxn for the whole compile. A package generated for a
	// newer hxn, or another minor version, fails here rather than with a missing
	// type later. The package lists that hxn as `hxn.version`. Packages from
	// before that field pin it as their dependency.
	static function compatible(name:String, root:String):Void {
		var have = Context.definedValue("hxn");
		var listing = Path.join([root, "haxelib.json"]);
		if (have == null || !FileSystem.exists(listing))
			return;
		var read:{?name:String, ?hxn:{?version:String}, ?dependencies:haxe.DynamicAccess<String>} = try haxe.Json.parse(File.getContent(listing)) catch (_:Dynamic) null;
		if (read == null)
			return;
		var want = read.hxn != null && read.hxn.version != null ? read.hxn.version : read.dependencies != null ? read.dependencies.get("hxn") : null;
		var a = version(have), b = version(want);
		// A dev checkout of the package has no version to compare.
		if (a == null || b == null)
			return;
		if (a[0] != b[0] || a[1] != b[1] || a[2] < b[2])
			fail('${read.name != null ? read.name : name} was generated by hxn $want, and this compile uses hxn $have: run `haxelib install hxn $want`, or link a checkout of hxn $want or a later ${b[0]}.${b[1]} release with `haxelib dev hxn <directory>`');
	}

	static function version(text:Null<String>):Null<Array<Int>> {
		var parts = text == null ? [] : text.split(".").map(Std.parseInt);
		return parts.length == 3 && !parts.contains(null) ? parts : null;
	}

	static function fail(message:String):Dynamic {
		return Context.fatalError('hxn: $message', Context.currentPos());
	}
}
#end
