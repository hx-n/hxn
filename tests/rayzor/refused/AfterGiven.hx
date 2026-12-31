class AfterGiven {
	static function main() {
		var token = new Token(1);
		var eaten = new Token(2);
		token.eat(eaten);
		Sys.println(eaten.id());
		token.close();
	}
}
