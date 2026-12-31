class AfterMove {
	static function main() {
		var token = new Token(1);
		var other = token;
		Sys.println(token.id());
		other.close();
	}
}
