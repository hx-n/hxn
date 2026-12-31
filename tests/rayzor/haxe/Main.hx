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
	}
}
