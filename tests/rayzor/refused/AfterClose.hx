class AfterClose {
	static function main() {
		var token = new Token(1);
		token.close();
		Sys.println(token.id());
	}
}
