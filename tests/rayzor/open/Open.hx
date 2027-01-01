class Open {
	static function main() {
		var kept = new Token(1), closed = new Token(2), eaten = new Token(3);
		var twin = kept.twin();
		kept.eat(eaten);
		closed.close();
		Sys.println(kept.id() + " " + twin.id());
		hxn.Loop.exit(0);
	}
}
