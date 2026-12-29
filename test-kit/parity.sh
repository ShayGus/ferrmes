#!/bin/sh
# usage: parity.sh HERMES_VENV HERMES_VENV_WITH_CHAT_PACKAGES HERMES_CHECKOUT [--write]
# Runs the gateway and storage tests of Hermes on the Rust code, and gives each test one mark (see parity.py).
# Hermes' own runner runs the test files, with the settings of the CI of Hermes. Two settings differ: smaller groups of
# files and a 600-second time limit (Hermes defaults to 300). The longest file takes about six minutes;
# unfinished tests retry with one file per process.
set -eu
# Match Hermes CI so test homes are not group-writable.
umask 022
kit=$(dirname "$(readlink -f "$0")")
cargo build --release --locked --workspace --manifest-path "$kit/../Cargo.toml"
# A gateway starts only in a folder with its Python.
program=$("$kit/../target/release/ferrmes-program-folder" "$kit/../target/program")
HKIT_BRIDGE_COMMAND=$(cargo test --locked --lib --no-run --message-format=json --manifest-path "$kit/../Cargo.toml" |
    python3 -I -c 'import json, sys
for line in map(json.loads, sys.stdin):
    if line.get("executable") and line["profile"]["test"]:
        print(json.dumps([line["executable"], "--ignored", "--exact", "gateway::bridge::answer_the_calls_of_a_hermes_test"]))')
export HKIT_BRIDGE_COMMAND
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT

run() { # SET VENV CHECKOUT
    new=$kit/venv-parity-$1
    "$kit/make_env.sh" "$2" "$new" "$3" "$program"
    rm -f "$new/results.jsonl" "$new/run.log"
    touch "$new/results.jsonl"
    for batch in 10 1; do
        python3 -I "$kit/parity.py" --tests "$1" "$new/results.jsonl" > "$out/tests"
        [ -s "$out/tests" ] || break
        cut -d: -f1 "$out/tests" | sort -u > "$out/files"
        python3 -I -c 'import json, sys
with open(sys.argv[1]) as tests, open(sys.argv[2], "a") as results:
    results.write(json.dumps({"tests": tests.read().splitlines()}) + "\n")' "$out/tests" "$new/results.jsonl"
        (cd "$3" && env -i PATH="$new/bin:/usr/local/bin:/usr/bin:/bin" HOME="$out" USER="$(id -un)" LANG=C.UTF-8 TZ=UTC \
            PYTHONHASHSEED=0 HKIT_TESTS="$out/tests" PYTEST_ADDOPTS="-p hkit_pytest -p hkit_record -m ''" HERMES_TEST_FORKSERVER=1 \
            HERMES_TEST_FILE_TIMEOUT=600 "$new/bin/python" scripts/run_tests_parallel.py --pooled --strict-pooled \
            --batch-size "$batch" --file-retries 0 --files-from "$out/files" >> "$new/run.log" 2>&1) || true
    done
    cat "$new/results.jsonl" >> "$out/results.jsonl"
}
run plain "$1" "$3"
run chat "$2" "$3"
shift 3
python3 -I "$kit/parity.py" "$out/results.jsonl" "$@"
