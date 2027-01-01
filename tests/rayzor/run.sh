#!/usr/bin/env bash
# Runs the fixture on Rayzor in each of its tiers and compares what it prints
# with expected.txt, then compiles the programs in refused/, each of which
# uses an object it no longer owns, and requires Rayzor to reject them. The
# count of open objects has to be zero for the fixture and right for
# open/Open.hx.
#   run.sh [rayzor]    rayzor is the Rayzor command, default `rayzor`
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
rayzor="${1:-rayzor}"

cargo build --manifest-path "$root/Cargo.toml" -p hxn-cli
hxn="$root/target/debug/hxn"
out="$(mktemp -d)"
trap 'rm -r "$out"' EXIT
cd "$here"

for tier in "--preset embedded" "--preset application" "--llvm --preset benchmark"; do
	echo "== $tier"
	HXN_RAYZOR="$rayzor $tier" "$hxn" run rayzor >"$out/printed"
	diff "$here/expected.txt" "$out/printed"
done

echo "== handles"
HXN_RAYZOR="$rayzor" "$hxn" check rayzor --handles >"$out/printed"
grep -q "^hxn handles: every object was closed, in tokens" "$out/printed"

# Compiled next to a copy of the project file that `hxn run` wrote.
built="$root/target/hxn/tokens/rayzor"
cp open/Open.hx "$out/"
sed "s/HxnRayzorEntry/Open/" "$built/rayzor.toml" >"$out/rayzor.toml"
status=0
"$rayzor" run "$out/Open.hx" --plain --no-cache >"$out/printed" || status=$?
if [ "$status" = 0 ] || ! grep -q "^hxn handles: 2 Token (tokens) not closed" "$out/printed"; then
	cat "$out/printed" >&2
	echo "FAILED: the objects that Open leaves open were not counted" >&2
	exit 1
fi

for program in refused/*.hx; do
	name="$(basename "$program" .hx)"
	echo "== $name"
	cp "$program" "$out/"
	sed "s/HxnRayzorEntry/$name/" "$built/rayzor.toml" >"$out/rayzor.toml"
	if "$rayzor" run "$out/$name.hx" --plain --no-cache >"$out/printed" 2>&1; then
		echo "FAILED: Rayzor ran $name, which uses an object it does not own" >&2
		exit 1
	fi
	if ! grep -q "E0382" "$out/printed"; then
		cat "$out/printed" >&2
		echo "FAILED: $name was rejected for another reason" >&2
		exit 1
	fi
done
echo "PASS"
