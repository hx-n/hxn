#!/usr/bin/env bash
# Runs each library under examples/ with `hxn run`, as its readme describes,
# and compares what it prints with its expected.txt.
#   run.sh hl [vm]     vm is a HashLink-compatible executable, default `hl`,
#                      with any options for it: "ash --mode jit"
#   run.sh cpp
#   run.sh cppia       as a CPPIA script, in an hxcpp host that contains the library
#   run.sh rayzor [rayzor]
#                      each library whose types hxn binds for Rayzor
#   run.sh wasm [ash]  built and run by Ash
#   run.sh wasm-threads [ash]
#                      the same, threaded: wasm32-wasip1-threads over shared memory
#   run.sh wasm-page [ash] and wasm-threads-page [ash]
#                      the same, in a page Ash serves, in headless Chrome
#   run.sh emcc        hxcpp compiled to wasm, run by node; needs emcc on PATH
#   run.sh emcc-threads the same, threaded: Emscripten's pthreads over shared memory
#   run.sh emcc-page and emcc-threads-page
#                      the same, in a page emrun serves, in headless Chrome
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
runtime="${1:?usage: run.sh hl [vm] | cpp | cppia | rayzor [rayzor] | wasm [ash] | wasm-threads [ash] | wasm-page [ash] | wasm-threads-page [ash] | emcc | emcc-threads | emcc-page | emcc-threads-page}"

case "$runtime" in
	hl) arguments=(run hl --vm "${2:-hl}") ;;
	cpp) arguments=(run cpp) ;;
	cppia) arguments=(run cppia) ;;
	rayzor)
		arguments=(run rayzor)
		export HXN_RAYZOR="${2:-rayzor}"
		;;
	wasm) arguments=(run hl --wasm --vm "${2:-ash}") ;;
	wasm-threads) arguments=(run hl --wasm --threads --vm "${2:-ash}") ;;
	wasm-page) arguments=(run hl --wasm --browser --vm "${2:-ash}") ;;
	wasm-threads-page) arguments=(run hl --wasm --threads --browser --vm "${2:-ash}") ;;
	emcc) arguments=(run cpp --wasm) ;;
	emcc-threads) arguments=(run cpp --wasm --threads) ;;
	emcc-page) arguments=(run cpp --wasm --browser) ;;
	emcc-threads-page) arguments=(run cpp --wasm --threads --browser) ;;
	*)
		echo "unknown runtime: $runtime" >&2
		exit 2
		;;
esac

cargo build --manifest-path "$root/Cargo.toml" -p hxn-cli
hxn="$root/target/debug/hxn"

out="$(mktemp)"
trap 'rm "$out"' EXIT
for example in "$root"/examples/*/; do
	name="$(basename "$example")"
	echo "== $name"
	if [ "$runtime" = rayzor ] && ! refused="$(cd "$example" && "$hxn" build rayzor 2>&1)"; then
		case "$refused" in
			*"hxn does not bind for Rayzor"*)
				echo "skipped: ${refused##*hxn: }"
				continue
				;;
		esac
	fi
	# Strip the carriage returns of Windows line endings.
	(cd "$example" && "$hxn" "${arguments[@]}") | tr -d '\r' | tee "$out"
	# The program's output is the last lines, after the build output.
	expected="$example/expected.txt"
	if [ "$(tail -n "$(wc -l <"$expected")" "$out")" != "$(cat "$expected")" ]; then
		echo "FAILED: $name did not print what expected.txt lists" >&2
		exit 1
	fi
done
echo "PASS"
