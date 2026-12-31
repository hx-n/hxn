/**
	Checks for the classes hxn-gen generates. The generated `Counter` is on
	the class path instead of a hand-written binding.
**/
class Generated {
	static var failed = 0;

	static function check(what:String, ok:Bool) {
		if (!ok) {
			failed++;
			Sys.println('FAIL $what');
		}
	}

	static function throws(what:String, body:() -> Void, expected:String) {
		var message:Null<String> = null;
		try {
			body();
		} catch (e:haxe.Exception) {
			message = e.message;
		}
		check('$what: $message', message != null && message.indexOf(expected) >= 0);
	}

	static function functions() {
		check("a function is a static of the library's own class", Counter.version() == "counter 1");
		check("or of a class named for it", Tools.clamp(12, 0, 10) == 10 && Tools.halve(5) == 2.5);
		throws("one that fails", () -> Tools.clamp(1, 5, 0), "low is above high");
		var first = new Counter(4), second = new Counter(6);
		check("one that takes objects", Tools.total(first, second) == 10);
		var made = Tools.startingAt(9);
		check("one that makes an object", made.add(1) == 10);
		made.close();
		first.close();
		second.close();
	}

	static function logging() {
		final previous = hxn.Log.sink;
		var records:Array<hxn.LogRecord> = [];
		hxn.Log.sink = record -> records.push(record);
		hxn.Log.level = Info;
		hxn.Log.debug("hidden");
		hxn.Log.info("frontend naïve ☃", "fixture.frontend");
		check("frontend level and metadata", records.length == 1
			&& records[0].origin == "haxe"
			&& records[0].target == "fixture.frontend"
			&& records[0].file.indexOf("Generated.hx") >= 0
			&& records[0].line > 0);
		check("native return unchanged by delivery", Diagnostics.emitLogs(1) == 1);
		check("native filtering, UTF-8 and source metadata", records.length == 2
			&& records[1].origin == "rust"
			&& records[1].message == "native naïve ☃ 0"
			&& records[1].file.indexOf("logging.rs") >= 0
			&& records[1].timestamp > 0);
		check("native and frontend timestamps share Unix milliseconds", Math.abs(records[0].timestamp - records[1].timestamp) < 60000);
		records = [];
		hxn.Log.level = Trace;
		Diagnostics.emitLogs(1);
		check("filter propagates to native library", records.length == 3 && records[0].level == Debug && records[1].level == Trace);
		records = [];
		hxn.Log.level = Info;
		Diagnostics.logLarge();
		check("native long UTF-8 messages are bounded", records.length == 1 && records[0].truncated && haxe.io.Bytes.ofString(records[0].message)
			.length <= 8192);
		records = [];
		Diagnostics.emitLogs(300);
		check("native overflow is bounded and reported", records.length == 257 && records[256].message.indexOf("Dropped 44") >= 0);
		records = [];
		// A sink may make another failing native call: the original typed error must already be owned.
		hxn.Log.sink = record -> {
			records.push(record);
			try
				Events.checked(0)
			catch (_:haxe.Exception) {}
		};
		var typed = false;
		try
			Diagnostics.logFailure()
		catch (error:CountException) {
			typed = switch (error.error) {
				case Unknown("logging"): true;
				case _: false;
			};
		}
		check("logging preserves the original typed failure", typed && records.length == 1 && records[0].level == Error);
		hxn.Log.sink = record -> records.push(record);
		records = [];
		check("worker result", Diagnostics.logWork().await() == 42);
		hxn.Log.flush();
		check("worker log delivered on Haxe side", records.length == 1 && records[0].message == "worker record");
		// hxcpp cannot create Haxe threads on Emscripten; Rust worker delivery is tested above.
		#if (!hxn_no_threads && !emscripten)
		records = [];
		final owner = sys.thread.Thread.current(), done = new sys.thread.Lock();
		var wrongThread = false;
		hxn.Log.sink = record -> {
			wrongThread = !(sys.thread.Thread.current() == owner);
			records.push(record);
		};
		sys.thread.Thread.create(() -> {
			hxn.Log.info("Haxe worker", "fixture");
			done.release();
		});
		check("Haxe logging worker finishes", done.wait(5));
		check("worker never calls the sink", records.length == 0);
		hxn.Loop.sync();
		check("Haxe worker is delivered by app sync", records.length == 1 && !wrongThread);
		#end
		var handled = 0;
		hxn.Log.sink = _ -> {
			handled++;
			throw new haxe.Exception("sink failed");
		};
		check("sink failure preserves native result", Diagnostics.emitLogs(1) == 1 && handled == 1);
		records = [];
		hxn.Log.sink = record -> {
			records.push(record);
			hxn.Log.info("sink recursion", "fixture");
		};
		hxn.Log.info("outer", "fixture");
		hxn.Log.flush();
		check("a recursive sink is not called recursively", records.length == 1);
		hxn.Log.sink = record -> records.push(record);

		records = [];
		hxn.Loop.manual = true;
		Diagnostics.emitLogs(1);
		hxn.Log.info("manual frontend", "fixture");
		check("manual loops defer diagnostics", records.length == 0);
		hxn.Loop.sync();
		check("manual sync delivers both origins", records.length == 2 && records[0].origin == "haxe" && records[1].origin == "rust");
		hxn.Loop.manual = false;
		records = [];
		hxn.Log.level = Off;
		Diagnostics.emitLogs(2);
		hxn.Log.error("also hidden");
		check("off disables both sides", records.length == 0);
		hxn.Log.level = Info;
		hxn.Log.sink = previous;
	}

	// Plain data: an enum is passed as its discriminant, and a struct, an
	// option or a list is serialized to bytes on one side and deserialized on
	// the other.
	static function data() {
		check("an enum crosses as itself", Shapes.louder(Mode.Off) == Mode.Quiet && Shapes.louder(Mode.Quiet) == Mode.Loud);
		check("a blocking call takes an enum", Shapes.louderWaiting(Mode.Off) == Mode.Quiet);
		check("with the numbers the library gave it", (Mode.Quiet : Int) == 3 && (Mode.Loud : Int) == 9 && (Mode.Off : Int) == 10);
		check("and by reference", Shapes.named(Mode.Loud) == "Loud");
		throws("a number that names none is refused", () -> Shapes.louder((77 : Mode)), "number out of range");
		check("an enum that may be missing", Shapes.modeOf(9) == Mode.Loud && Shapes.modeOf(4) == null);

		var before = Shapes.defaultOrigins();
		var omitted:Defaults = {name: "omitted"};
		check("default fields start absent in Haxe", omitted.retries == null && omitted.enabled == null && omitted.origin == null);
		var defaults = Shapes.defaults(omitted);
		check("Rust fills omitted scalar and collection fields", defaults.retries == 0 && defaults.enabled == false && defaults.tags.length == 0);
		check("custom Rust functions fill omitted fields", defaults.limit == 7 && defaults.origin.x == 3 && defaults.origin.y == -2 && defaults.note == null);
		check("defaulting does not mutate the input", omitted.origin == null && Shapes.defaultOrigins() == before + 1);
		var again = Shapes.defaults(defaults);
		check("returned defaults are present on the next call", again.origin.x == 3 && Shapes.defaultOrigins() == before + 1);
		var provided = Shapes.defaults({
			name: "provided",
			retries: 0,
			enabled: false,
			tags: [],
			limit: 0,
			origin: {x: 0, y: 0},
			note: "kept"
		});
		check("false, zero and empty values override defaults", provided.limit == 0 && provided.origin.x == 0 && provided.note == "kept" && Shapes.defaultOrigins() == before + 1);
		defaults.origin = null;
		defaults.limit = null;
		defaults = Shapes.defaults(defaults);
		check("null requests the Rust default again", defaults.limit == 7 && defaults.origin.y == -2 && Shapes.defaultOrigins() == before + 2);
		var list = Shapes.defaultList([{name: "first"}, {name: "second"}]);
		list[0].tags.push("one");
		check("nested default values have independent storage", list.length == 2 && list[1].tags.length == 0 && list[1].origin.x == 3);
		check("a future carries materialized defaults", Shapes.defaultAsync({name: "async"}).await().limit == 7);
		check("a signal carries explicit defaultable fields", Shapes.defaultSignal().peek().limit == 8);
		var called = Shapes.mappedDefaults(value -> {
			check("a callback receives present fields", value.retries == 4 && value.limit == 9 && value.origin.y == 6);
			return {name: "from callback"};
		});
		check("a callback result is defaulted in Rust", called.name == "from callback" && called.limit == 7 && called.origin.x == 3);
		throws("defaultable fields retain range checks", () -> Shapes.defaults({name: "bad", limit: 256}), "number out of range");
		throws("required fields remain required at runtime", () -> Shapes.defaults({name: null}), "null where text is needed");

		var made:hxn.Tuple<String, Int> = hxn.Tuple.of("pair", 42);
		check("a tuple constructor infers each position", made.at(0) == "pair" && made.at(1) == 42 && made.length == 2);
		var explicit = new hxn.Tuple<String, Int>("typed", 7);
		check("an explicit tuple constructor", explicit[0] == "typed" && explicit[1] == 7);
		check("a one-element tuple constructor", Shapes.tupleOne(hxn.Tuple.of(true))[0]);
		var mixed = hxn.Tuple.of(1, "two", true, 4.5, hxn.Tuple.of(5));
		check("tuple constructors accept arbitrary arity and nesting", mixed.length == 5 && mixed[3] == 4.5 && mixed.at(4).at(0) == 5);
		var tupleCopy = made.copy();
		check("a tuple can be copied", tupleCopy != made && tupleCopy[0] == made[0] && tupleCopy[1] == made[1]);
		tupleCopy.set(1, 99);
		check("editing a copied tuple leaves the original alone", made[1] == 42 && tupleCopy[1] == 99);
		var inspected = made.toArray();
		inspected[0] = "changed";
		check("a tuple array is an independent copy", made[0] == "pair" && inspected.length == 2 && inspected[1] == 42);
		var inferred:hxn.Tuple<String, Array<Int>> = hxn.Tuple.of("empty", []);
		inferred[1].push(3);
		check("a tuple factory respects the expected type", inferred[1][0] == 3);

		var tuples = Shapes.tupleData({
			pair: {_0: "naïve ☃", _1: 7},
			nested: {_0: {_0: true, _1: 255}, _1: {_0: "nested", _1: 2.5}},
			listed: [{_0: true}, {_0: false}]
		});
		check("tuple fields keep their types and read order", tuples.pair[0] == "naïve ☃"
			&& tuples.pair[1] == 7
			&& tuples.nested[0][0]
			&& tuples.nested[0][1] == 255
			&& tuples.nested[1][0] == "nested"
			&& tuples.nested[1][1] == 2.5);
		check("one-byte tuples work inside a list", tuples.listed.length == 2 && tuples.listed[0][0] && !tuples.listed[1][0]);
		check("a one-element tuple is distinct from its element", !Shapes.tupleOne({_0: false})[0]);
		var pairs = Shapes.tupleValues([{_0: "first", _1: 0}, {_0: "second", _1: 255}]);
		check("a slice of tuples crosses both ways", pairs.length == 2 && pairs[0][0] == "first" && pairs[1][1] == 255);
		check("an empty list of tuples", Shapes.tupleValues([]).length == 0);
		var optional = Shapes.tupleOptional({_0: Mode.Loud, _1: {x: 3.5, y: -1}});
		check("an optional tuple may contain data", optional[0] == Mode.Loud && optional[1].x == 3.5 && Shapes.tupleOptional(null) == null);
		var wide = haxe.Int64.make(0x12345678, 0x76543210);
		var bytesTuple = Shapes.tupleBytes({
			_0: wide,
			_1: haxe.io.Bytes.ofString("hello"),
			_2: Mode.Quiet,
			_3: 255
		});
		check("a tuple copy keeps wide integers", haxe.Int64.compare(bytesTuple.copy().at(0), wide) == 0);
		check("a tuple array keeps wide integers", haxe.Int64.compare(cast bytesTuple.toArray()[0], wide) == 0);
		check("tuples preserve bytes, enum and wide-number values", haxe.Int64.compare(bytesTuple.at(0), wide) == 0
			&& bytesTuple.at(1).toString() == "hello"
			&& bytesTuple[2] == Mode.Quiet
			&& bytesTuple[3] == 255);
		throws("tuple elements keep their range checks", () -> Shapes.tupleValues([{_0: "bad", _1: 256}]), "number out of range");
		throws("a null tuple is refused", () -> Shapes.tupleOne(null), "null where a tuple is needed");
		var tupleSet = Shapes.tupleSet([{_0: 2, _1: "b"}, {_0: 1, _1: "a"}, {_0: 2, _1: "b"}]).toArray();
		check("Rust equality and ordering apply to tuple sets", tupleSet.length == 2 && tupleSet[0][0] == 1 && tupleSet[1][1] == "b");
		var tupleLater = Shapes.tupleLater({_0: wide, _1: Mode.Off}).await();
		check("a future carries a tuple", haxe.Int64.compare(tupleLater.at(0), wide) == 0 && tupleLater[1] == Mode.Off);
		var tupleAsync = Shapes.tupleAsync(hxn.Tuple.of("async", 42)).await();
		check("an async function accepts and returns tuples", tupleAsync[0] == 42 && tupleAsync[1] == "async");
		check("a signal carries a tuple", Shapes.tupleSignal().peek()[0] && Shapes.tupleSignal().peek()[1] == "ready");
		var tupleItems = [for (item in Shapes.tupleStream()) item[0]];
		check("a stream carries one-element tuples", tupleItems.length == 2 && tupleItems[0] && !tupleItems[1]);
		var tupleCallback = Shapes.mappedTuple(pair -> {
			check("a callback receives a typed tuple", pair[0] == "naïve ☃" && haxe.Int64.compare(pair.at(1), wide) == 0);
			return hxn.Tuple.of(pair.at(1), pair.at(0));
		});
		check("a callback returns a typed tuple", haxe.Int64.compare(tupleCallback.at(0), wide) == 0 && tupleCallback[1] == "naïve ☃");
		throws("a tuple callback can fail", () -> Shapes.mappedTuple(_ -> throw new haxe.Exception("tuple refused")), "tuple refused");
		check("the next tuple callback remains usable", Shapes.mappedTuple(pair -> {_0: pair[1], _1: "after"})[1] == "after");

		var cursor = 0;
		check("a runtime tuple index is evaluated once", made[cursor++] == "pair" && cursor == 1);
		made[cursor++] = 43;
		check("an indexed tuple assignment uses one index", cursor == 2 && made.at(1) == 43);
		var receivers = 0;
		var receiver = () -> {
			receivers++;
			return made;
		};
		receiver()[1] += 2;
		check("compound tuple indexing evaluates its receiver once", receivers == 1 && made.at(1) == 45);
		var typedNumber:Int = receiver().at(1);
		receiver().set(1, 46);
		check("typed tuple access evaluates its receiver once", typedNumber == 45 && receivers == 3 && made.at(1) == 46);
		throws("a tuple read checks the upper bound", () -> made[2], "tuple index out of range");
		throws("a tuple write checks the lower bound", () -> made[-1] = 0, "tuple index out of range");
		throws("a tuple write checks the upper bound", () -> made[2] = 0, "tuple index out of range");
		check("an invalid index leaves a tuple unchanged", made.at(0) == "pair" && made.at(1) == 46);

		var input = [3, 1, 3];
		var local:hxn.Set<Int> = input;
		input.push(9);
		check("sets copy and deduplicate array inputs", local.length == 2 && !local.has(9));
		check("set insertion reports membership", local.add(2) && !local.add(2) && local.has(2));
		check("set iteration preserves insertion order", [for (value in local) value].join(",") == "3,1,2");
		var detached = local.toArray();
		detached.push(8);
		check("set arrays are independent copies", !local.has(8));
		var copied = local.copy();
		check("set removal reports absence", copied.remove(1) && !copied.remove(1) && local.has(1));
		copied.clear();
		check("clearing a set leaves its copy alone", copied.length == 0 && local.length == 3);
		var records = new hxn.Set<Point>([{x: 1, y: 2}, {x: 1, y: 2}], (a, b) -> a.x == b.x && a.y == b.y);
		check("set membership can compare data values", records.length == 1 && records.has({x: 1, y: 2}));
		check("a copied set keeps its comparison", !records.copy().add({x: 1, y: 2}));
		check("a set wrapper is accepted by Rust", Shapes.uniqueValues(local).toArray().join(",") == "1,2,3");
		throws("a null set is refused", () -> Shapes.uniqueValues(null), "null where a set is needed");

		check("empty records remain distinct list elements", Shapes.emptyValues([{}, {}]).length == 2);
		check("and collapse to one set element", Shapes.emptySet([{}, {}]).length == 1 && Shapes.emptySet([]).length == 0);
		var choices = Shapes.choices({selected: [Mode.Quiet, Mode.Quiet, Mode.Loud], groups: [[3, 1, 3], [], [2, -1]]});
		check("sets nested in data keep their element types", choices.selected.length == 2
			&& choices.selected.has(Mode.Quiet)
			&& choices.selected.has(Mode.Loud)
			&& choices.groups[0].toArray().join(",") == "1,3"
			&& choices.groups[1].length == 0
			&& choices.groups[2].toArray().join(",") == "-1,2");
		check("sets remove duplicate elements and preserve sorted order", Shapes.uniqueValues([3, -1, 3, 2, -1]).toArray().join(",") == "-1,2,3");
		check("sets can be empty", Shapes.uniqueValues([]).length == 0);
		check("a set of bytes contains numbers", Shapes.uniqueBytes([255, 0, 255, 1]).toArray().join(",") == "0,1,255");
		throws("set elements keep their range checks", () -> Shapes.uniqueBytes([256]), "number out of range");
		var set = Shapes.setLater([Mode.Loud, Mode.Quiet, Mode.Loud]).await();
		check("a future carries a set of enums", set.length == 2 && set.has(Mode.Loud) && set.has(Mode.Quiet));
		check("a signal carries a sorted set", Shapes.setSignal().peek().toArray().join(",") == "1,3");
		var mappedSet = Shapes.mappedSet(elements -> {
			check("a callback receives set elements", elements.length == 2 && elements.has("naïve ☃") && elements.has("alpha"));
			return ["naïve ☃", "alpha", "alpha"];
		});
		check("a callback returns a sorted set", mappedSet.toArray().join("|") == "alpha|naïve ☃");
		throws("a set callback can fail", () -> Shapes.mappedSet(_ -> throw new haxe.Exception("set refused")), "set refused");
		check("a failed set callback leaves the next call usable", Shapes.mappedSet(_ -> []).length == 0);

		var modes = Shapes.scaledModes([Mode.Quiet => 2, Mode.Loud => 3, Mode.Off => 0], 4);
		check("a map keeps its enum keys", modes.get(Mode.Quiet) == 8 && modes.get(Mode.Loud) == 12 && modes.get(Mode.Off) == 0);
		check("an empty map of enum keys", Lambda.count(Shapes.scaledModes([], 2)) == 0);
		var laterModes = Shapes.modesLater(modes).await();
		check("enum keys in a future", laterModes.get(Mode.Quiet) == 8 && laterModes.get(Mode.Loud) == 12);
		var mappedModes = Shapes.mappedModes(table -> {
			check("enum keys reach a callback", table.get(Mode.Quiet) == 2 && table.get(Mode.Loud) == 3);
			table.set(Mode.Off, 7);
			return table;
		});
		check("and come back", mappedModes.get(Mode.Off) == 7 && mappedModes.get(Mode.Loud) == 3);
		throws("an invalid enum key is refused", () -> Shapes.scaledModes([(77 : Mode) => 1], 1), "number out of range");
		check("a refused enum key leaves the next call usable", Shapes.scaledModes([Mode.Off => 3], 2).get(Mode.Off) == 6);

		var mid = Shapes.midpoint({x: 1, y: 2}, {x: 3, y: -4});
		check("a record in, by value and by reference, and one out", mid.x == 2 && mid.y == -1);

		var settings:Settings = {
			title: "naïve ☃",
			count: 41,
			wide: haxe.Int64.make(1, 2),
			ratio: 0.25,
			small: 200,
			flags: 0xF0000000,
			enabled: true,
			mode: Mode.Quiet,
			origin: {x: 0.5, y: -0.5},
			note: "kept",
			fallback: Mode.Off,
			path: [{x: 1, y: 1}, {x: 2, y: 2}, {x: 3, y: 3}],
			tags: ["a", "𝄞"],
			payload: haxe.io.Bytes.ofHex("00ff10"),
			grid: [[1, 2, 3], [], [-4]]
		};
		var described = Shapes.describe(settings);
		check('every kind of field arrives: $described',
			described == 'naïve ☃ x41 wide=4294967298 ratio=0.25 small=200 flags=4026531840 on Quiet at (0.5, -0.5) note=Some("kept") limit=None fallback=Some(Off) path=3 tags=a+𝄞 payload=[0, 255, 16] grid=[[1, 2, 3], [], [-4]]');
		var bumped = Shapes.bumped(settings);
		check("and comes back", bumped.title == "naïve ☃!"
			&& bumped.count == 42
			&& bumped.wide == haxe.Int64.make(257, 2)
			&& bumped.ratio == 0.25
			&& bumped.small == 200
			&& bumped.enabled
			&& bumped.mode == Mode.Loud
			&& bumped.origin.x == 0.5
			&& bumped.origin.y == -0.5);
		check("with what may be missing", bumped.note == "KEPT" && bumped.limit == null && bumped.fallback == Mode.Off);
		check("an unsigned field keeps its bits", (bumped.flags : UInt) == (0xF0000000 : UInt));
		check("and its lists", bumped.path.length == 3
			&& bumped.path[0].x == 3
			&& bumped.path[2].x == 1
			&& bumped.tags.join(",") == "a,𝄞,bumped"
			&& bumped.payload.toHex() == "00ff10"
			&& bumped.grid.length == 3
			&& bumped.grid[0].join(",") == "1,2,3"
			&& bumped.grid[1].length == 0
			&& bumped.grid[2][0] == -4);
		check("the record that went in is as it was", settings.count == 41 && settings.tags.length == 2);

		var preset = Shapes.preset(Mode.Loud);
		check("a record the library made", preset.title == "preset"
			&& preset.wide == haxe.Int64.make(-1, -1)
			&& preset.small == 255
			&& preset.mode == Mode.Loud
			&& preset.note == null
			&& preset.limit == 7
			&& preset.fallback == Mode.Quiet
			&& preset.path.length == 0
			&& preset.tags[1] == "naïve ☃"
			&& preset.payload.toHex() == "00ff"
			&& preset.grid[1].length == 0);
		throws("or a failure in its place", () -> Shapes.preset(Mode.Off), "nothing is preset for off");
		settings.small = 256;
		throws("a field that does not fit its number is refused", () -> Shapes.describe(settings), "number out of range");
		settings.small = 0;
		settings.title = null;
		throws("and so is text that is missing", () -> Shapes.describe(settings), "null where text is needed");
		throws("and a record that is", () -> Shapes.describe(null), "null where a Settings is needed");
		settings.title = "";

		check("a list from a slice, and a record that may be missing", Shapes.rightOf([{x: 1, y: 0}, {x: 5, y: 9}], 2).y == 9
			&& Shapes.rightOf([], 0) == null);
		check("a list of numbers", Shapes.total([1, 2, 3, 4]) == 10 && Shapes.total([]) == 0);
		check("a number that may be missing", Shapes.doubled(21) == 42 && Shapes.doubled(null) == null);
		check("a list of text out", Shapes.words(" one  two ☃ ").join("|") == "one|two|☃" && Shapes.words("").length == 0);
		settings.count = 5;
		var counter = Shapes.counter(settings);
		check("data in and an object out", counter.add(1) == 6);
		counter.close();
	}

	// Parameters named like the functions and variables of the adapters.
	static function named() {
		var one = new Named(1), two = new Named(2);
		var sum = one.sum(two, null), more = one.sum(two, sum);
		check("objects under a helper's name", sum.value() == 3 && more.value() == 6);
		var same = Named.same(4, 4);
		check("a nullable object", same != null && same.value() == 4 && Named.same(4, 5) == null);
		var listed = Named.listed(7, 8);
		check("a list", [for (item in listed) item.value()].join(",") == "7,8");
		check("bytes", Named.reversed(haxe.io.Bytes.ofString("abc")).toString() == "cba");
		check("text", Named.joined("hé", "llo") == "héllo");
		check("bytes and a length", Named.cut(haxe.io.Bytes.ofString("abcd"), 2).toString() == "ab");
		var written = haxe.io.Bytes.ofString("ab");
		Named.addInto(written, haxe.io.Bytes.ofHex("0101"), 1);
		check("bytes written through", written.toString() == "cd");
		var from = new hxn.Float32Buffer(2), to = new hxn.Float32Buffer(2);
		from[0] = 1.5;
		from[1] = 2.5;
		Named.copyInto(to, from);
		check("typed buffers", to[0] == 1.5 && to[1] == 2.5);
		for (object in [one, two, sum, more, same].concat([for (item in listed) item]))
			object.close();
	}

	static function buffers() {
		var values = new hxn.Float32Buffer(4);
		values[0] = 1.5;
		values[3] = -0.25;
		check("a library reads a buffer in place", Buffers.sum(values) == 1.25 && Buffers.sum(new hxn.Float32Buffer(0)) == 0);
		Buffers.scale(values, 2);
		check("and writes it in place", values[0] == 3 && values[3] == -0.5 && values[1] == 0);
		check("an array converts to a buffer", Buffers.mean([1.0, 2.0, 4.5]) == 2.5 && Buffers.mean([]) == 0);
		var from:hxn.Int16Buffer = [-3, 7, 32767];
		var into = new hxn.Int32Buffer(2);
		check("two buffers of different elements", Buffers.widen(from, into) == 2 && into[0] == -3 && into[1] == 7);
		Buffers.shift(into, -10);
		check("whole ones", into.toArray().join(",") == "-13,-3");
		var words:hxn.UInt32Buffer = [(0xffffffff : UInt), 1];
		check("unsigned ones", Buffers.ones(words) == 33);
		var indices = new hxn.UInt16Buffer(3);
		Buffers.countdown(indices, 1);
		check("16-bit ones wrap the same way in both languages", indices.toArray().join(",") == "1,0,65535");
		var sums:hxn.Int32Buffer = [1, 2];
		Buffers.add([10, 20], sums);
		check("a buffer read and another written", sums.toArray().join(",") == "11,22");
		throws("one buffer read and written by the same call", () -> Buffers.add(sums, sums), "passed as two arguments");
		check("bytes in and out are copies", hxn.Float32Buffer.fromBytes(values.toBytes()).toArray().join(",") == values.toArray().join(","));
		var kept:hxn.Float32Buffer = [1, 2];
		var later = Buffers.laterSum(kept);
		kept[0] = 100;
		check("async work has its own copy", later.await() == 3);
		var grown = values.resized(6);
		grown[5] = 1;
		check("growing makes a new buffer", grown.length == 6 && values.length == 4 && grown[0] == 3 && Buffers.sum(grown) == 3.5);
	}

	static function numbers() {
		check("narrow numbers come back as they went", Numbers.byte(200) == 200
			&& Numbers.small(-100) == -100
			&& Numbers.word(60000) == 60000
			&& Numbers.short(-30000) == -30000);
		throws("one too large for its type is refused", () -> Numbers.byte(256), "out of range");
		throws("and one too small", () -> Numbers.small(-129), "out of range");
		throws("an unsigned one is not negative", () -> Numbers.word(-1), "out of range");
		check("sizes", Numbers.doubled(21) == 42 && Numbers.negated(5) == -5);
		throws("a size is not negative either", () -> Numbers.doubled(-1), "out of range");
		throws("a result that does not fit is refused too", () -> Numbers.doubled(0x7fffffff), "out of range");
		check("a number is converted before the library sees it", Numbers.sized(100) == 100);
		throws("and the library can still refuse it", () -> Numbers.sized(101), "too many");
		var all:UInt = Numbers.inverted(0);
		var low:UInt = Numbers.inverted(0xF0000000);
		check('an unsigned 32-bit number keeps its bits: $all', (all : Int) == -1
			&& (low : Int) == 0x0FFFFFFF && Std.string(all) == "4294967295");
		var big = haxe.Int64.make(0x12345678, 0x9ABCDEF0);
		check('a 64-bit number comes back as it went: $big', Numbers.wide(big) == big && Numbers.wide(-big) == -big && Numbers.wide(7) == 7);
		var squared = Numbers.squared(100000);
		check('and is not cut to 32 bits: $squared', haxe.Int64.toStr(squared) == "10000000000" && squared.high == 2);
		var flipped = Numbers.invertedWide(haxe.Int64.make(0, 0xFF));
		check('an unsigned one keeps its bits: $flipped', flipped.high == -1 && flipped.low == -256);
		var third = Numbers.third(1);
		check('a float of single precision: $third', Math.abs(third - 1 / 3) < 1e-7 && third != 1 / 3);
	}

	// Out of line, so no counter is left in a register or stack slot of `main`.
	static function churn(count:Int) {
		for (i in 0...count)
			new Counter(i);
	}

	// Objects passed to, returned from and consumed by the library.
	static function handles() {
		var a = new Counter(10);
		var b = new Counter(5);
		check("another object as a parameter", a.absorb(b) == 15);
		throws("the same object twice, when one use is exclusive", () -> a.absorb(a), "in use");
		a.swap(b);
		check("an object the library changes", a.add(0) == 5 && b.add(0) == 15);
		throws("null where an object is required", () -> a.absorb(null), "null pointer");
		check("and the object is usable afterwards", a.add(0) == 5);

		var before = Counter.live();
		var forked = a.fork();
		check("a method returns a new object", forked.add(1) == 6 && a.add(0) == 5 && Counter.live() == before + 1);
		check("an absent object in gives an absent one out", a.larger(null) == null && Counter.live() == before + 1);
		var larger = a.larger(b);
		check("a present one gives a present one", larger != null && larger.add(0) == 15);

		var live = Counter.live();
		check("a method that consumes its object returns", forked.intoValue() == 6);
		check("and the value is gone", Counter.live() == live - 1);
		throws("so the object is closed", () -> forked.add(1), "closed");
		forked.close();

		var tally = new Tally();
		tally.record(a);
		check("one interface takes another", tally.record(b) == 20 && tally.total() == 20);
		var total = tally.toCounter();
		check("and makes another", total.add(1) == 21);

		for (counter in [a, b, larger, total])
			counter.close();
		tally.close();
		check("everything made was released", Counter.live() == 0);
	}

	// Atomics both sides read and write directly, without a call.
	static function atomics() {
		var counter = new Counter(0);
		var adds = counter.adds();
		counter.add(1);
		counter.add(1);
		check("a cell the library owns is read from here", adds.load() == 2);
		adds.store(10);
		counter.add(1);
		check("and written from here", adds.load() == 11);

		var locked = counter.locked();
		locked.store(true);
		check("a flag set here is seen by the library", counter.add(5) == 3 && adds.load() == 11);
		check("and read back", locked.exchange(false));
		check("and cleared", counter.add(5) == 8 && adds.load() == 12);

		var progress = new hxn.AtomicInt(0);
		var cancel = new hxn.AtomicBool(false);
		check("cells made here are lent to a call", counter.work(1000, progress, cancel) == 1000 && progress.load() == 1000);
		cancel.store(true);
		check("and a flag stops it", counter.work(1000, progress, cancel) == 0 && progress.load() == 1000);
		throws("null where a cell is required", () -> counter.work(1, null, cancel), "null pointer");

		counter.close();
		check("a cell outlives the object it came from", adds.add(1) == 12 && adds.load() == 13);

		#if !wasm
		// A thread the library starts, running while no Haxe call is in
		// progress.
		var job = new Job(100000);
		var done = job.done();
		var stop = job.stop();
		var waited = 0;
		while (done.load() < 5 && waited++ < 5000)
			Sys.sleep(0.001);
		stop.store(true);
		Sys.sleep(0.05);
		var at = done.load();
		Sys.sleep(0.05);
		check('a thread of the library\'s is watched and stopped through two cells: $at', at >= 5 && at < 100000 && done.load() == at);
		job.close();
		#end
	}

	// A shared value held by the library and by several Haxe objects at once.
	static function shared() {
		var pot = new Pot(10);
		var a = new Player(pot);
		var b = new Player(pot);
		check("a value kept by two others", a.pay(5) == 15 && b.pay(1) == 16 && pot.total() == 16);
		check("is one value", Pot.live() == 1 && a.paysInto(pot));

		var again = a.pot();
		check("the library hands it out again as a new object", again != pot && again.add(0) == 16);
		check("which holds the same value", again.same(pot) && pot.same(again) && pot.same(pot));
		var other = pot.split();
		check("and another value is not the same", !other.same(pot) && other.total() == 16 && Pot.live() == 2);
		check("nor is none", !pot.same(null));
		check("a value is told from another by the library too", !a.paysInto(other));
		throws("null where a shared object is required", () -> a.paysInto(null), "null pointer");

		pot.close();
		check("closing one object leaves the value to the rest", Pot.live() == 2 && a.pay(1) == 17 && again.total() == 17);
		throws("but closes that object", () -> pot.total(), "closed");

		check("no share is taken for none", a.moveTo(null) == null && a.paysInto(again));
		var left = a.moveTo(other);
		check("a share given to the library is kept", a.paysInto(other) && a.pay(1) == 17 && other.total() == 17);
		check("and the one it gave up comes back", left != null && left.same(again) && b.paysInto(left));
		check("an absent shared object in gives none out", a.fuller(null) == null);
		var fuller = a.fuller(again);
		check("a value returned plainly is shared by the adapter", fuller != null && fuller.total() == 17 && Pot.live() == 3 && !fuller.same(again));
		fuller.close();
		check("and released with its last holder", Pot.live() == 2);

		var weak = again.weak();
		var found = weak.upgrade();
		check("a weak reference finds a value still held", found != null && found.same(again));
		for (holder in [again, left, found])
			holder.close();
		check("the library's share keeps it alive", Pot.live() == 2 && b.pay(1) == 18);
		var last = weak.upgrade();
		check("and a weak reference still finds it", last != null && last.total() == 18);
		last.close();
		b.close();
		check("until the last holder is gone", Pot.live() == 1 && weak.upgrade() == null);
		var pots = other.pair();
		check("a list of shared objects", pots.length == 2 && pots[1].total() == 2 * other.total() && Pot.live() == 3);
		for (each in pots)
			each.close();
		check("each released with its holder", Pot.live() == 1);
		weak.close();
		throws("a closed weak reference", () -> weak.upgrade(), "closed");

		a.close();
		check("a share outlives the object that gave it", other.total() == 17 && Pot.live() == 1);
		other.close();
		check("every pot was released", Pot.live() == 0);
	}

	// Haxe functions passed as callbacks, borrowed for the duration of the
	// call.
	static function callbacks() {
		var wide = [
			haxe.Int64.make(0x12345678, 0x76543210),
			haxe.Int64.make(0x7fffffff, -1),
			haxe.Int64.make(-2147483648, 0),
			haxe.Int64.make(-1, -1),
			haxe.Int64.make(0, 0)
		];
		for (value in wide) {
			check('all 64 bits reach a callback and return: $value', Numbers.mapWide(value, n -> n) == value);
			check('a callback computes on all 64 bits: $value', Numbers.mapWide(value, n -> ~n) == ~value);
			check('a callback gives all 64 bits: $value', Numbers.wideFrom(() -> value) == value);
			check('text and 64 bits share a callback: $value', Numbers.describeWide(value, (text, n) -> '$text:$n') == 'wide:$value');
		}
		var wideError = new haxe.Exception("wide callback failed");
		var wideCaught:Null<haxe.Exception> = null;
		try {
			Numbers.mapWide(wide[0], _ -> throw wideError);
		} catch (error:haxe.Exception) {
			wideCaught = error;
		}
		check("a 64-bit callback preserves the exception", wideCaught == wideError);
		throws("a callback giving 64 bits can throw", () -> Numbers.wideFrom(() -> throw wideError), "wide callback failed");
		var afterWide = Numbers.mapWide(wide[0], n -> n);
		check('and leaves no failure for the next call: $afterWide expected ${wide[0]}', afterWide == wide[0]);

		var counter = new Counter(3);
		check("a function is called by the library", counter.apply(4, value -> value * 2) == 48);
		var seen = [];
		Counter.each(3, (n, half) -> seen.push('$n:$half'));
		check('one that returns nothing, with two arguments: $seen', seen.join(" ") == "1:0.5 2:1 3:1.5");
		check("one that returns a bool", counter.test(value -> value == 48) && !counter.test(value -> value < 0));
		check("floats and bools going in", counter.scaledBy((half, odd) -> odd ? -1.0 : half * 3) == 72);
		check("one that takes nothing", Counter.ask(() -> 7) == 7);
		var made = Counter.fromFn(() -> 9);
		check("a call that is lent a function and returns an object", made.add(0) == 9);
		made.close();

		check("text goes to a lent function and comes back", counter.described((name, value) -> '$name=$value') == "[naïve ☃ 𝄞=48]");
		var words = [];
		check("a word at a time", Counter.words("one  two ☃ three", word -> {
			words.push(word);
			return word.charAt(0) == "t";
		}) == 2 && words.join("|") == "one|two|☃|three");
		check("text from a function that takes nothing", Counter.titled(() -> "𝄞 clef") == 6 && Counter.titled(() -> "") == 0);
		throws("one that gives text can throw", () -> counter.described((_, _) -> throw new haxe.Exception("no name")), "no name");
		throws("and cannot give null", () -> Counter.titled(() -> null), "returned null");

		var chunks = [];
		check("bytes go to a lent function", counter.chunks(3,
			(bytes, index) -> chunks.push('$index:${bytes.toHex()}')) == 4 && chunks.join(" ") == "0:300000 1:00 -1:");
		var live = Counter.live();
		var kept = [];
		check("an object given to a lent function is its to keep", Counter.spawnEach(3, (made, word) -> {
			kept.push(made);
			return made.add(0) * (word == "made" ? 10 : 0);
		}) == 60 && Counter.live() == live + 3);
		check("and to use after the call", kept[2].add(1) == 4);
		for (made in kept)
			made.close();
		throws("one it was given when it threw is not lost", () -> Counter.spawnEach(2, (made, _) -> {
			kept.push(made);
			throw new haxe.Exception("not wanted");
		}), "not wanted");
		check("but is its own to close", kept[3].add(0) == 1 && Counter.live() == live + 1);
		kept[3].close();
		check("or released", Counter.live() == live);
		var pot = new Pot(10);
		var halves = [];
		check("shared objects given to one", Pot.offer(pot, (whole, half) -> {
			halves.push(half);
			var same = whole.same(pot);
			whole.close();
			return same ? half.total() : -1;
		}) == 15 && halves[0].total() == 5 && Pot.live() == 2);
		halves[0].close();
		pot.close();

		var thrown = new haxe.Exception("from the function");
		var caught:Null<haxe.Exception> = null;
		try {
			counter.apply(5, value -> {
				if (value >= 192)
					throw thrown;
				return value * 2;
			});
		} catch (error:haxe.Exception) {
			caught = error;
		}
		check("what a lent function throws reaches the caller as it was", caught == thrown);
		check("and the library stopped there", counter.add(0) == 192);
		throws("even when the library makes nothing of the failure", () -> Counter.attempt(() -> throw new haxe.Exception("ignored by the library")),
			"ignored by the library");
		throws("one that returns nothing can throw too", () -> Counter.each(3, (n, _) -> if (n == 2) throw new haxe.Exception("at two")), "at two");
		throws("an object is in use while its function runs", () -> counter.apply(1, value -> counter.add(1)), "in use");
		check("and usable afterwards", counter.add(0) == 192);
		check("nothing is left over for the next call", Counter.ask(() -> 1) == 1);
		counter.close();
	}

	// Asynchronous results from the library: awaited here, and delivered by
	// the loop.
	static function later() {
		check("a future is waited for", Later.square(7, 20).await() == 49);
		check("a text result", Later.greet("wörld ☃", 1).await() == "hello wörld ☃");
		check("work done a step at a time", Later.sum(20000).await() == 200010000);
		check("work that awaits other work", Later.combined(7, 100).await() == 5099);
		check("a bool and a float", Later.isEven(4).await() && !Later.isEven(3).await() && Later.half(5).await() == 2.5);
		throws("a failure is thrown from the wait", () -> Later.square(100000, 1).await(), "counter overflow");
		throws("a future nothing will settle is cancelled", () -> Later.abandoned().await(), "dropped before");
		throws("a function can refuse before there is a future", () -> Later.checked(-1), "negative limit");
		check("and give one otherwise", Later.checked(4).await() == 10);

		var before = Counter.live();
		var made = Later.counter(41).await();
		check("an object arrives later and is owned here", made.add(1) == 42 && Counter.live() == before + 1);
		made.close();
		var pot = Later.pot(5).await();
		check("so does a shared one", pot.add(1) == 6 && Pot.live() == 1);
		pot.close();
		check("and both are released", Counter.live() == before && Pot.live() == 0);

		check("an async function is a future of what it gives", Later.squared(7, 20).await() == 49);
		throws("and of how it fails", () -> Later.squared(100000, 1).await(), "counter overflow");
		check("what it was passed is its own by then", Later.shout("wörld ☃", haxe.io.Bytes.ofHex("010203")).await() == "hello wörld ☃! 3");
		check("one that gives nothing is still waited for", Later.settle(5).await() == hxn.Unit.Nothing
			&& Later.agree(true).await() == hxn.Unit.Nothing);
		throws("or fails", () -> Later.agree(false).await(), "refused later");
		var counted = Later.counted(8).await();
		check("an object made by async work", counted.add(1) == 9);
		var gone = counted.intoValueLater(5);
		throws("an async function that takes the object closes it at once", () -> counted.add(1), "closed");
		check("and the work has it", gone.await() == 9 && Counter.live() == before);
		var found = Later.maybeCounter(5).await();
		check("a future of an object that may be absent", found != null && found.add(0) == 5 && Later.maybeCounter(0).await() == null);
		found.close();
		var one = new Counter(3), two = new Counter(4);
		var summed = Later.totalLater(one, two);
		throws("an async function that takes an object by value closes it at once", () -> one.add(1), "closed");
		check("and the work owns it", summed.await() == 7
			&& Later.totalLater(new Counter(1), null).await() == 1
			&& Counter.live() == before);
		var batch = Later.counterBatch(3).await();
		check("a future transfers a batch in order", [for (counter in batch) counter.add(0)].join(",") == "1,2,3"
			&& Counter.live() == before + 3);
		for (counter in batch)
			counter.close();
		check("an empty future batch", Later.counterBatch(0).await().length == 0);
		var asyncBatch = Later.batchLater(2, false).await();
		check("an async function returns a batch", [for (counter in asyncBatch) counter.add(1)].join(",") == "2,3");
		for (counter in asyncBatch)
			counter.close();
		throws("a batch future can fail", () -> Later.batchLater(2, true).await(), "batch refused");
		check("owned batch values are released", Counter.live() == before);
		var potsBefore = Pot.live();
		var sharedBatch = Later.potBatch(7).await();
		check("a future batch preserves shared identity", sharedBatch.length == 2 && sharedBatch[0].same(sharedBatch[1]) && Pot.live() == potsBefore + 1);
		sharedBatch[0].close();
		check("each batch element owns a share", sharedBatch[1].add(1) == 8);
		sharedBatch[1].close();
		var batchSizes = [];
		throws("a stream of batches fails after its batches", () -> {
			for (batch in Later.counterBatches()) {
				batchSizes.push(batch.length);
				check("a stream batch keeps its order",
					[for (counter in batch) counter.add(0)].join(",") == (batch.length == 0 ? "" : batch.length == 1 ? "1" : "1,2"));
				for (counter in batch)
					counter.close();
			}
		}, "batches ended");
		check("including an empty batch", batchSizes.join(",") == "0,1,2" && Counter.live() == before);
		for (batch in Later.potBatches(9)) {
			check("a stream batch preserves shared identity", batch.length == 2 && batch[0].same(batch[1]));
			for (pot in batch)
				pot.close();
		}
		check("shared batches are released", Pot.live() == potsBefore);

		var kept = new Pot(1);
		var adding = kept.addLater(2, 20);
		kept.close();
		check("an async function of a shared value keeps it alive", adding.await() == 3 && Pot.live() == 0);
		var first = new Pot(1);
		var second = new Pot(10);
		var third = new Pot(100);
		var poured = first.pour(second, null).await();
		check("shared objects passed to async work", poured.total() == 11 && first.pour(second, third).await().total() == 121);
		for (pot in [first, second, third])
			pot.close();
		check("a stream of nothing counts what happened", [for (_ in Later.ticks(4)) 1].length == 4);
		check("a future carries 64 bits", Later.stamp(3).await() == haxe.Int64.make(3, 0));
		var frame = Later.frame(4, 0xAB).await();
		check("and bytes", frame.length == 4 && frame.get(0) == 0xAB && frame.get(3) == 0xAB && Later.frame(0, 1).await().length == 0);
		throws("or the failure of the work that would have made them", () -> Later.frame(-1, 0).await(), "negative size");
		var sizes = [for (frame in Later.frames(5)) frame.length * 10 + frame.get(frame.length - 1)];
		check('a stream of bytes, $sizes', sizes.join(",") == "11,22,33,44,55");

		check("a stream is read item by item", [for (item in Later.countUp(5, false)) item].join(",") == "1,2,3,4,5");
		check("one with nothing in it just ends", [for (item in Later.countUp(0, false)) item].length == 0);
		var got = [];
		throws("a stream that fails gives its items first", () -> {
			for (item in Later.countUp(3, true))
				got.push(item);
		}, "counter overflow");
		check('and they were $got', got.join(",") == "1,2,3");
		var total = 0;
		for (counter in Later.counters(4)) {
			total += counter.add(0);
			counter.close();
		}
		check("a stream of objects", total == 10 && Counter.live() == before);

		// Delivered when the app calls `Loop.sync`, to all of these in one
		// batch.
		hxn.Loop.manual = true;
		var deliveredBatch = -1;
		Later.counterBatch(2).then(batch -> {
			deliveredBatch = 0;
			for (counter in batch) {
				deliveredBatch += counter.add(0);
				counter.close();
			}
		});
		var listenedBatches = [];
		var batchesFailed = "";
		Later.counterBatches().listen(batch -> {
			listenedBatches.push(batch.length);
			for (counter in batch)
				counter.close();
		}, () -> {}, error -> batchesFailed = error.message);
		var squared = -1;
		Later.square(6, 1).then(value -> squared = value);
		var refused = "";
		Later.square(100000, 1).then(_ -> {}, error -> refused = error.message);
		var items = [];
		var ended = false;
		Later.countUp(3, false).listen(item -> items.push(item), () -> ended = true);
		var ramp = Later.ramp(50);
		var levels = [];
		var stop = hxn.Reactive.effect(() -> levels.push(ramp.value));
		var label = Later.label(3);
		var odometer = Later.odometer(7);
		var far = haxe.Int64.make(256, 7);
		var waited = 0;
		while ((deliveredBatch < 0 || batchesFailed == "" || squared < 0 || refused == "" || !ended || ramp.peek() != 50 || label.peek() != "3"
			|| odometer.peek() != far)
			&& waited++ < 5000) {
			hxn.Loop.sync();
			Sys.sleep(0.001);
		}
		check("a continuation gets the complete owned batch", deliveredBatch == 3);
		check("a listener gets batches before failure", listenedBatches.join(",") == "0,1,2"
			&& batchesFailed.indexOf("batches ended") >= 0);
		check("delivered batch objects are released", Counter.live() == before);
		check("a continuation is called with the value", squared == 36);
		check('or with the failure: $refused', refused.indexOf("counter overflow") >= 0);
		check('a listener gets every item and the end: $items', items.join(",") == "1,2,3" && ended);
		var rising = true;
		for (i in 1...levels.length)
			if (levels[i] <= levels[i - 1])
				rising = false;
		// A signal reports only its latest value, so the number of
		// intermediate values seen depends on how fast the library ran.
		check('a signal is followed to its last value: $levels', levels[levels.length - 1] == 50 && rising);
		check("and one of text", label.peek() == "3");
		check("and one of 64 bits", odometer.peek() == far);
		stop();
		hxn.Loop.manual = false;
	}

	// Tagged enums, maps, typed errors, and data carried by futures, streams,
	// signals and callbacks.
	static function events() {
		var history = Events.history();
		check("an enum that holds values, one of each case", history.length == 9 && history[0].match(Started));
		check("named fields", switch (history[1]) {
			case Progress(done, total): done == 3 && total == 8;
			case _: false;
		});
		check("text", history[2].match(Message("naïve ☃")));
		check("a record and an enum", switch (history[3]) {
			case Moved(point, mode): point.x == 1.5 && point.y == -2 && mode == Mode.Loud;
			case _: false;
		});
		check("a list of its own kind", history[4].match(Batch([Started, Message("in")])));
		check("a box", history[5].match(Wrapped(Progress(1, 1))));
		check("maps", switch (history[6]) {
			case Labelled(labels, order): labels.get("a") == 1 && Lambda.count(labels) == 1 && order.get(1) == "one" && order.get(2) == "two";
			case _: false;
		});
		check("a box that may be missing", history[7].match(Maybe(null)) && history[8].match(Maybe(Started)));
		var depths = [for (event in history) Events.depth(event)].join(",");
		check('each goes back as it came: $depths', depths == "0,0,0,0,1,1,0,0,1");
		var shown = Events.show(Labelled(["x" => 7], [3 => "three"]));
		check('and is read as it was written: $shown', shown == 'Labelled { labels: {"x": 7}, order: {3: "three"} }');
		var deep = Events.wrapped(Message("in"), 3);
		check("an enum taken and given back", deep.match(Wrapped(Wrapped(Wrapped(Message("in"))))) && Events.depth(deep) == 3);
		#if !emscripten
		// An Emscripten build's stack is too small to serialize a value nested
		// that deep.
		throws("one that nests too deep is refused", () -> Events.depth(Events.wrapped(Started, 200)), "nests too deep");
		#end
		throws("and one that is missing", () -> Events.depth(null), "null where a Event is needed");
		var inverted = Events.inverted(["b" => 2, "a" => 1]);
		check("a map in and a map out", inverted.get(1) == "a" && inverted.get(2) == "b" && Lambda.count(inverted) == 2);
		var none:Map<String, Int> = [];
		check("an empty map", Lambda.count(Events.inverted(none)) == 0);

		check("a function that fails with data returns as any other", Events.checked(2) == 2 && Events.modeNamed("loud") == Mode.Loud);
		var caught:CountException = null;
		try {
			Events.checked(9);
		} catch (error:CountException) {
			caught = error;
		}
		check("a failure with data is an exception that holds it", caught != null
			&& caught.message == "9 is more than 3"
			&& switch (caught.error) {
				case TooMany(limit, given): limit == 3 && given == 9;
				case _: false;
			});
		caught = null;
		try {
			Events.checked(0);
		} catch (error:CountException) {
			caught = error;
		}
		check("each case of it", caught != null && caught.error.match(Empty) && caught.message == "nothing to count");
		caught = null;
		try {
			Events.modeNamed("shrill");
		} catch (error:CountException) {
			caught = error;
		}
		check("with what the case holds", caught != null && caught.error.match(Unknown("shrill")));
		throws("and is still an exception with the library's message", () -> Events.checked(0), "nothing to count");
		Events.refuse(0);
		var refusal:RefusalException = null;
		try {
			Events.refuse(7);
		} catch (error:RefusalException) {
			refusal = error;
		}
		check("an error that is a record", refusal != null
			&& refusal.error.code == 7
			&& refusal.error.reason == "not today ☃"
			&& refusal.message == "refused (7): not today ☃");
		var trouble:TroubleException = null;
		try {
			Events.trouble(5);
		} catch (error:TroubleException) {
			trouble = error;
		}
		check("and one that is a name", trouble != null && trouble.error == Trouble.Major && trouble.message == "major trouble" && Events.trouble(2) == 2);
		throws("a failure of another kind is thrown as it always was", () -> Shapes.preset(Mode.Off), "nothing is preset for off");

		var place = Events.checkedLater(2).await();
		check("a future carries a record", place.x == 2 && place.y == -2);
		var later:CountException = null;
		try {
			Events.checkedLater(5).await();
		} catch (error:CountException) {
			later = error;
		}
		check("and fails with the library's own error", later != null && later.error.match(TooMany(3, 5)) && later.message == "5 is more than 3");
		check("an enum", Events.modeLater(Mode.Off).await() == Mode.Quiet);
		check("a narrow number", Events.smallLater(200).await() == 200);
		var path = Events.pathLater(3).await();
		check("a list of records", path.length == 3 && path[2].x == 2 && Events.pathLater(0).await().length == 0);
		check("a number that may be missing", Events.maybeLater(4).await() == 4 && Events.maybeLater(-1).await() == null);
		var fed = [for (event in Events.feed(5)) Events.depth(event)].join(",");
		check('a stream carries enums that hold values: $fed', fed == "0,0,0,0,1");

		var checked = Events.checkedFeed(true);
		var received:Array<Int> = [];
		var streamError:CountException = null;
		try {
			for (item in checked)
				received.push(item);
		} catch (error:CountException) {
			streamError = error;
		}
		check("stream values precede their typed error", received.join(",") == "1,2"
			&& streamError != null
			&& streamError.error.match(Unknown("stream ☃"))
			&& streamError.message == "unknown: stream ☃");
		check("a typed stream error ends the stream", !checked.hasNext());
		throws("a typed stream error is consumed once", () -> checked.next(), "closed");
		check("a fallible stream can end successfully", [for (value in Events.checkedFeed(false)) value].join(",") == "1,2,99");
		var points = Events.checkedPoints();
		check("a fallible stream carries records", points.hasNext() && points.next().y == 4);
		var pointError:RefusalException = null;
		try {
			points.next();
		} catch (error:RefusalException) {
			pointError = error;
		}
		check("a stream error can be a record", pointError != null && pointError.error.code == 8 && pointError.error.reason == "stream refused" && !points.hasNext());
		var ticks = Events.checkedTicks();
		check("a fallible stream carries unit", ticks.next() == hxn.Unit.Nothing);
		var tickError:TroubleException = null;
		try {
			ticks.next();
		} catch (error:TroubleException) {
			tickError = error;
		}
		check("a stream error can be a C-like enum", tickError != null && tickError.error == Trouble.Major && !ticks.hasNext());
		var chunks = Events.checkedBytes();
		check("a fallible stream carries bytes", chunks.next().toString() == "hello");
		try {
			chunks.next();
		} catch (error:CountException) {
			check("a bytes stream has a typed error", error.error.match(Empty));
		}
		check("a bytes stream ends after its error", !chunks.hasNext());

		hxn.Loop.manual = true;
		var mode = Events.modeNow();
		var moving = Events.placeNow(4);
		var failed:CountException = null;
		Events.checkedLater(0).then(_ -> {}, error -> failed = Std.downcast(error, CountException));
		var waited = 0;
		while ((mode.peek() != Mode.Off || moving.peek().x != 4 || failed == null) && waited++ < 5000) {
			hxn.Loop.sync();
			Sys.sleep(0.001);
		}
		check("a signal carries an enum", mode.peek() == Mode.Off);
		check("and a record", moving.peek().x == 4 && moving.peek().y == 1);
		check("a continuation is given the library's own error", failed != null && failed.error.match(Empty));
		var delivered:Array<Int> = [];
		var deliveredError:CountException = null;
		var ended = false;
		Events.checkedFeed(true).listen(item -> delivered.push(item), () -> ended = true, error -> deliveredError = Std.downcast(error, CountException));
		waited = 0;
		while (deliveredError == null && waited++ < 5000) {
			hxn.Loop.sync();
			Sys.sleep(0.001);
		}
		check("listen delivers values then the typed failure", delivered.join(",") == "1,2" && deliveredError != null && deliveredError.error.match(Unknown("stream ☃")) && !ended);

		hxn.Loop.manual = false;

		var modes = Events.eachPoint([{x: 1, y: 0}, {x: -1, y: 0}], point -> point.x > 0 ? Mode.Loud : Mode.Quiet);
		check("a lent function takes a record and gives an enum", modes.length == 2 && modes[0] == Mode.Loud && modes[1] == Mode.Quiet);
		var reshaped = Events.reshaped(Progress(1, 2), event -> Batch([event, Started]));
		check("takes and gives an enum that holds values", reshaped.match(Batch([Progress(1, 2), Started])));
		var picked = Events.picked([{x: 1, y: 1}, {x: 2, y: 2}], (points, mode) -> mode == Mode.Loud ? points[points.length - 1] : null);
		check("takes a list and gives what may be missing", picked.x == 2
			&& Events.picked([], (points, _) -> points.length == 0 ? null : points[0]) == null);
		check("gives bytes", Events.stamped(n -> haxe.io.Bytes.ofHex(n == 1 ? "0a0b" : "")).toHex() == "0a0b");
		check("an enum each way", Events.graded(mode -> mode == Mode.Quiet ? Mode.Off : Mode.Loud) == Mode.Off);
		throws("what one throws reaches the caller", () -> Events.reshaped(Started, _ -> throw new haxe.Exception("no shape")), "no shape");
		throws("and so does a null where it gives data", () -> Events.reshaped(Started, _ -> null), "null where a Event is needed");
		throws("or bytes", () -> Events.stamped(_ -> null), "returned null");
	}

	// Out of line, like `churn`. Returns the peak memory held.
	static function pile(count:Int, size:Int):Float {
		var peak = 0.;
		for (i in 0...count) {
			new Blob(size);
			var held = HxnCounterMemory.meter.held;
			if (held > peak)
				peak = held;
		}
		return peak;
	}

	// Native memory the collector cannot see, which the library reports to
	// it. Returns a description of the results for the summary line.
	static function memory():String {
		var meter = HxnCounterMemory.meter;
		var mib = 1024 * 1024;
		check("nothing is held to begin with", meter.held == 0);
		var blob = new Blob(mib);
		check("what a value holds is counted", meter.held == mib && blob.size() == mib);
		blob.resize(3 * mib);
		check("and follows its size", meter.held == 3 * mib);
		var copy = blob.copy();
		check("a returned value is counted", meter.held == 6 * mib);
		copy.close();
		blob.close();
		check("close stops the count at once", meter.held == 0 && Blob.live() == 0);
		throws("a constructor that fails", () -> new Blob(-1), "negative size");
		check("counts nothing", meter.held == 0 && Blob.live() == 0);

		#if emscripten
		check("no collection can be run", !hxn.Gc.collect());
		return "no blobs piled";
		#else
		check("a collection can be run", hxn.Gc.collect());

		// Dropped without `close`, and with no explicit collection.
		hxn.Gc.budget = 8 * mib;
		var peak = pile(400, mib);
		var left = Blob.live();
		check('dropped values are collected as they pile up: $left of 400 left, ${peak / mib} MiB held at most', peak <= 16 * mib && left <= 16);

		// Under the budget, so these are collected only because the library
		// requests a collection.
		hxn.Gc.collect();
		hxn.Gc.budget = 1024 * mib;
		pile(4, mib);
		var before = Blob.live();
		Blob.crowded();
		hxn.Gc.check();
		check('a library asks for a collection: $before blobs before, ${Blob.live()} after', before >= 4 && Blob.live() < before);
		return '${peak / mib} MiB held at most by 400 unclosed blobs of 1 MiB under a budget of 8';
		#end
	}

	static function typedStreamObjects() {
		var live = Counter.live();
		var objects = Events.checkedObjects();
		var owned = objects.next();
		check("a fallible stream transfers object ownership", owned.add(0) == 7 && Counter.live() == live + 2);
		try {
			objects.next();
		} catch (error:CountException) {}
		check("objects queued after an error are dropped", !objects.hasNext() && Counter.live() == live + 1);
		owned.close();
		var nullable = Events.checkedOptional();
		check("an Ok null is an item, not the end", nullable.hasNext() && nullable.next() == null && nullable.hasNext());
		owned = nullable.next();
		check("a fallible stream carries optional objects", owned.add(0) == 8);
		owned.close();
		try {
			nullable.next();
		} catch (error:CountException) {}
		var batches = Events.checkedBatches();
		var batch = batches.next();
		check("a fallible stream carries batches of objects", batch.length == 2 && batch[0].add(0) == 5 && batch[1].add(0) == 6);
		for (item in batch)
			item.close();
		check("an empty batch is still an item", batches.next().length == 0);
		try {
			batches.next();
		} catch (error:CountException) {}
		check("batches after an error are dropped", !batches.hasNext() && Counter.live() == live);
	}

	static function main() {
		SharedInbox.run(check);
		typedStreamObjects();
		var counter = new Counter(40);
		check("an int in and out", counter.add(2) == 42);
		check("text in and out", counter.label("naïve ☃ 𝄞") == "naïve ☃ 𝄞=42");
		check("empty text", counter.label("") == "=42");
		check("bytes in", counter.sum(haxe.io.Bytes.ofHex("01020304ff")) == 265);
		check("empty bytes", counter.sum(haxe.io.Bytes.alloc(0)) == 0);
		var filled = counter.fill(3);
		check("bytes out", filled.length == 3 && filled.get(0) == 42 && filled.get(2) == 42 && counter.sum(filled) == 126);
		check("no bytes out", counter.fill(0).length == 0);
		var stamped = haxe.io.Bytes.alloc(3);
		counter.stamp(stamped);
		check("bytes written in place", stamped.toHex() == "2a2a2a");
		counter.stamp(haxe.io.Bytes.alloc(0));
		var into = haxe.io.Bytes.alloc(2);
		check("bytes copied into others", Tools.copy(haxe.io.Bytes.ofHex("0102ff"), into) == 2 && into.toHex() == "0102");
		throws("the same bytes read and written", () -> Tools.copy(into, into), "passed as two arguments");
		var parts = counter.split(3);
		check("a list of objects", parts.length == 3 && parts[0].add(0) == 42 && parts[2].add(0) == 44);
		check("an empty list", counter.split(0).length == 0);
		for (part in parts)
			part.close();
		var host = new Counter(1), eaten = new Counter(5);
		check("an object taken by value", host.consume(eaten) == 6);
		throws("closes the object passed", () -> eaten.add(0), "closed");
		throws("which cannot also be the receiver", () -> host.consume(host), "in use");
		host.close();
		throws("a failure in place of bytes", () -> counter.fill(-1), "negative count");
		check("a bool out", counter.isPositive());
		check("a float in and out", counter.scaled(0.5) == 21);
		counter.set(5, true);
		check("a bool in and nothing out", counter.add(0) == -5 && !counter.isPositive());

		throws("a failure is thrown", () -> counter.add(-2147483647), "counter overflow");
		check("and leaves the value usable", counter.add(0) == -5);
		throws("a panic is thrown", Counter.fail, "failed on request");
		Counter.nap(1);

		check("a static function", Counter.live() == 1);
		counter.close();
		check("close drops the value", Counter.live() == 0);
		counter.close();
		throws("use after close", () -> counter.add(1), "closed");

		handles();
		logging();
		functions();
		numbers();
		named();
		buffers();
		data();
		atomics();
		shared();
		callbacks();
		later();
		events();
		var held = memory();

		#if emscripten
		// hxcpp's collector does not return from a forced collection under Emscripten.
		var collected = 'no collection was run; $held';
		#else
		churn(500);
		hxn.Gc.collect();
		var left = Counter.live();
		check('the collector releases the rest, $left left', left < 50);
		var collected = '$left of 500 unclosed counters left after a collection; $held';
		#end

		Sys.println(failed == 0 ? 'PASS ($collected)' : 'FAILED $failed');
		hxn.Loop.exit(failed == 0 ? 0 : 1);
	}
}
