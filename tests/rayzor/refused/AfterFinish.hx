class AfterFinish {
	static function main() {
		var token = new Token(1);
		token.finish();
		Sys.println(token.id());
	}
}
