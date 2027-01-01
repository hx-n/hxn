class Main {
	static function caught(run:() -> Void):String {
		try {
			run();
		} catch (error:haxe.Exception) {
			return "threw " + error.message;
		}
		return "no error";
	}

	static function main() {
		Sys.println(Tokens.flip(true));
		Sys.println(Tokens.flip(false));
		Sys.println(Tokens.negate(-7));
		Sys.println(haxe.Int64.toStr(Tokens.before(haxe.Int64.make(0x7fffffff, 0))));
		Sys.println(Tokens.scale(3, 0.5));
		Sys.println(Tokens.small(255));
		Sys.println(caught(() -> Tokens.small(256)));
		var u:UInt = Tokens.unsigned(0xffffffff);
		Sys.println(u > 5);
		Sys.println("[" + Tokens.echo("") + "]");
		Sys.println(Tokens.echo("żółw 🐢 done"));
		Sys.println(caught(() -> Tokens.boom()));
		Sys.println(caught(() -> new Token(-3)));

		var a = new Token(8);
		var b = a.twin();
		Sys.println(a.add(b, null));
		Sys.println(a.add(b, b));
		a.swap(b);
		Sys.println(a.id() + " " + b.id());
		var half = a.half();
		Sys.println(half.id());
		var third = b.half();
		Sys.println(third.id());
		var odd = new Token(7);
		Sys.println(odd.half() == null);
		Sys.println(Token.live());
		a.eat(half);
		Sys.println(a.id());
		Sys.println(a.eatMaybe(third));
		Sys.println(a.eatMaybe(null));
		Sys.println(a.id());
		Sys.println(odd.finish());
		Sys.println(Token.live());
		a.close();
		b.close();
		Sys.println(Token.live());
		door();
		Sys.println(Token.live());
		unclosed();
		Sys.println(Token.live());
		Sys.println(caught(thrown));
		Sys.println(Token.live());
		bytes();
		data();
		buffers();
		cells();
		hxn.Loop.exit(0);
	}

	// Each object is released where its owner goes out of scope.
	static function door() {
		var door = new Door(5);
		Sys.println(door.close() + " " + door.isOpen() + " " + Token.live());
	}

	static function unclosed() {
		var made = new Token(6);
		var twin = made.twin();
		for (i in 0...2) {
			var each = new Token(i);
			Sys.println(each.id() + " " + Token.live());
		}
		Sys.println(twin.id() + " " + Token.live());
	}

	static function thrown() {
		var made = new Token(7);
		if (made.id() == 7)
			throw new haxe.Exception("left");
	}

	static function bytes() {
		var some = haxe.io.Bytes.ofString("abcd");
		Sys.println(Tokens.reversed(some).toString());
		Sys.println(Tokens.reversed(haxe.io.Bytes.alloc(0)).length);
		var into = haxe.io.Bytes.alloc(3);
		into.set(0, 255);
		into.set(2, 1);
		Tokens.addInto(into, haxe.io.Bytes.ofHex("020304"));
		Sys.println(into.toHex());
		Sys.println(caught(() -> Tokens.addInto(some, some)));
		Sys.println(some.toString());
	}

	static function buffers() {
		var floats = new hxn.Float32Buffer(3);
		floats[0] = 1.5;
		floats[2] = -0.25;
		Sys.println(floats.length + " " + floats[1] + " " + Tokens.total(floats));
		Sys.println(Tokens.total(new hxn.Float32Buffer(0)));
		var doubles:hxn.Float64Buffer = [1.25, 2.5];
		Tokens.twice(doubles);
		Sys.println(doubles.toArray().join(","));
		var small:hxn.Int16Buffer = [-3, 32767];
		var wide = new hxn.Int32Buffer(3);
		wide.fill(9, 0, 3);
		Tokens.widen(small, wide);
		Sys.println(wide.toArray().join(",") + " " + small[0]);
		var bits:hxn.UInt32Buffer = [(0xffffffff : UInt), 1];
		Sys.println(Tokens.ones(bits) + " " + (bits[0] > bits[1]));
		var down = new hxn.UInt16Buffer(3);
		Tokens.countdown(down, 65533);
		Sys.println(down.toArray().join(","));
		var longer = wide.resized(5);
		longer.blit(1, longer, 0, 3);
		Sys.println(longer.toArray().join(",") + " " + wide.length);
		Sys.println(hxn.Float32Buffer.fromBytes(floats.toBytes()).toArray().join(","));
		Sys.println(caught(() -> new hxn.Int32Buffer(-1)));
	}

	static function cells() {
		var progress = new hxn.AtomicInt(5), done = new hxn.AtomicBool();
		Sys.println(Tokens.work(1000, progress, done) + " " + progress.load() + " " + done.load());
		Sys.println(done.exchange(false) + " " + done.compareExchange(true, true) + " " + done.load());
		Sys.println(progress.store(12) + " " + progress.add(3) + " " + progress.sub(1) + " " + progress.load());
		Sys.println(progress.and(7) + " " + progress.or(9) + " " + progress.xor(3) + " " + progress.exchange(-1) + " " + progress.load());
		Sys.println(progress.compareExchange(0, 4) + " " + progress.compareExchange(-1, 4) + " " + progress.load());
		Sys.println(caught(() -> Tokens.work(1, null, done)));
	}

	static function shown(item:Item):String
		return item.name + " " + item.amount + " " + haxe.Int64.toStr(item.count) + " " + item.unit + " [" + item.tags.join(",") + "] " + item.note + " "
			+ item.limit;

	static function data() {
		var item:Item = {
			name: "rice",
			amount: 1.25,
			count: haxe.Int64.make(1, 2),
			unit: Unit.Kilo,
			tags: ["dry", "żółw"],
			note: "top shelf",
			limit: 50
		};
		Sys.println(shown(Tokens.doubled(item)));
		var plain:Item = {name: "salt", amount: 3, count: 1, unit: Unit.Each, tags: []};
		Sys.println(shown(Tokens.doubled(plain)));
		for (limit in [2, 50]) {
			var limited:Item = {name: limit == 2 ? "oil" : "", amount: 3, count: 1, unit: Unit.Each, tags: [], limit: limit};
			try {
				Tokens.doubled(limited);
			} catch (thrown:RefusalException) {
				Sys.println(thrown.message + ": " + (switch (thrown.error) {
					case Unnamed: "unnamed";
					case Over(limit, name): name + " " + (limit + 1);
				}));
			}
		}
		Sys.println(Tokens.otherUnit(Unit.Each) == Unit.Kilo);
		Sys.println(Tokens.longest(["a", "ccc", "bb"]));
		Sys.println(Tokens.longest([]) == null);
	}
}
