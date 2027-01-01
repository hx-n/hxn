package hxn;

/**
	Finds the objects of native libraries that a program did not close.

	The collector releases such an object at some later time. On a runtime
	without a collector the native value is never released, and on any runtime
	it holds its memory, its file or its window for longer than it needs to.

	Compile the program with `-D hxn_handles` to count them, which
	`hxn check --handles` does. `Loop.exit` then prints each class that has
	objects left, and exits with status 1 if there are any. An object that the
	program gave to the library, or that the library took back, is not counted.
	Neither is a future, a stream or a signal, because they have no `close()`.
**/
class Handles {
	/** Starts each line that `Loop.exit` prints about the count. **/
	public static inline final PREFIX = "hxn handles: ";

	static final libraries:Array<Watched> = [];

	/**
		Registers a library. A binding calls this once, before the program can
		create an object. `classes` lists the library's classes, `track` starts
		the count, and `open` returns the number of open objects of the class at
		an index.
	**/
	@:noCompletion public static function watch(library:String, classes:Array<String>, track:() -> Void, open:Int->Int):Bool {
		#if hxn_handles
		track();
		libraries.push(new Watched(library, classes, open));
		return true;
		#else
		return false;
		#end
	}

	/**
		The classes with objects that are still open, each as a count, a name
		and its library: `2 Font (text)`. Empty in a program compiled without
		`-D hxn_handles`.
	**/
	public static function open():Array<String> {
		var found = [];
		for (library in libraries) {
			for (index in 0...library.classes.length) {
				var count = library.open(index);
				if (count > 0)
					found.push('$count ${library.classes[index]} (${library.name})');
			}
		}
		return found;
	}

	// Prints what is open, or the libraries counted if nothing is, and returns
	// whether everything was closed. A program in which no library is counted
	// fails, because its objects are unknown.
	@:allow(hxn.Loop) static function report():Bool {
		if (libraries.length == 0) {
			Sys.println(PREFIX + "no library was counted");
			return false;
		}
		var found = open();
		for (line in found)
			Sys.println(PREFIX + line + " not closed");
		if (found.length == 0)
			Sys.println(PREFIX + "every object was closed, in " + [for (library in libraries) library.name].join(", "));
		return found.length == 0;
	}
}

private class Watched {
	public final name:String;
	public final classes:Array<String>;
	public final open:Int->Int;

	public function new(name:String, classes:Array<String>, open:Int->Int) {
		this.name = name;
		this.classes = classes;
		this.open = open;
	}
}
