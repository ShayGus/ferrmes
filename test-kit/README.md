# Hermes test kit (oracle)

The kit runs the original tests of Hermes v1.0.8 (commit `a6a705983d77`) against another gateway or another storage program.
Python Hermes is the oracle: a test counts only if it passes on Python Hermes. The Hermes checkout is not changed.

The recorded sessions in `sessions/golden/` contain prompts and tool texts from Hermes. The license of Hermes for them is in [HERMES-LICENSE](HERMES-LICENSE).

## The three checks

| Check | What it does | Size | Proof that it judges |
|---|---|---|---|
| Gateway | Original tests that start a real gateway process. The switch starts your program in its place. | 583 tests in 208 files | All fail when there is no gateway |
| Storage | Original tests of the storage rules. The switch sends each storage call to your program over a Unix socket. | 2,341 tests in 171 files | All fail when the store is empty |
| Sessions | 19 recorded sessions of the real `hermes` command with a fake LLM: output, LLM requests, database rows, files. | 19 sessions | 19 of 19 the same on Python, 0 of 19 with the Rust test server |

## Make the test environment (one time)

```
cd test-kit
git clone --depth 1 --branch v1.0.8 https://github.com/NousResearch/hermes-agent hermes
uv venv -p 3.14 venv && cd hermes
VIRTUAL_ENV=$PWD/../venv uv pip install -e '.[messaging,slack,matrix,acp,anthropic,uvloop]'
VIRTUAL_ENV=$PWD/../venv uv pip install --group dev --group test
cd .. && ./make_env.sh venv venv-rust hermes GATEWAY_PROGRAM [STORE_PROGRAM ARGS...]
```

Use `-` for GATEWAY_PROGRAM to keep the Python gateway (for example, to test only the store).
`make_env.sh` makes a copy of the environment with links, so it is small. Run it again after a change in `switch/`.

## Run it

```
./quick.sh venv-rust hermes            # the short check: 101 gateway tests, 972 storage tests, 4 sessions. About 5 minutes on 4 cores, also when the gateway fails all tests.
./quick.sh venv-rust hermes gateway    # one part only: gateway, storage or sessions
./full.sh venv-rust hermes             # all of it. My estimate is 1 hour on 4 cores. Only for milestones.
```

`HKIT_JOBS=2` runs fewer files at the same time. Each part prints how many tests pass and names each test that does not.
One file: `python3 run_files.py hermes venv-rust/bin/python out.json tests/gateway/test_session_commands.py`, then `python3 compare.py results/gateway.json out.json --list`.

## What a gateway program must do

- The switch starts it with the arguments `hermes gateway run ...`, and with the same process id, folder, environment and output files as the Python gateway.
- It gets `HKIT_CHECKOUT` (the Hermes checkout; the client compares `code_sha` with its commit) and `HKIT_PYTHON` (the Python of the environment, for the parts that Python still does).
- `gateways/rust-test-server/` is the smallest example. It is in Rust 1.100.1, edition 2024. It answers one question, and has no tools and no storage.
- `gateways/python_gateway.py` starts the Python gateway again through the switch. All 583 tests pass with it, so the switch itself changes no result.
- `gateways/no_gateway.sh` stops at once. `gateways/wrong_gateway.sh` starts the Rust test server.

## What a store program must do

- It listens on the Unix socket that it gets as its last argument, and answers one JSON line for each call. `switch/hkit_wire.py` gives the full format.
- `switch/hkit_store_python.py` is the example: the Python store behind the same socket. With `--empty` no call works.
  To use it: `./make_env.sh venv venv-py-store hermes - $PWD/venv-py-store/bin/python -m hkit_store_python`.
- The test's own SQL checks stay in Python and read the same `state.db`. So the Rust store must use the same tables.
- A Rust `String` cannot hold half of a surrogate pair (a broken Unicode character), but Hermes makes different hashes for such texts. Two storage tests check this. Keep such text as raw data, not as `String`.

## All 72,747 original test functions

`classify.py` sorted them from the source code. `results/tests.json.gz` has the answer for each test.

| Part of Hermes | Storage switch | Starts a program | Calls plain Python functions | Changes Python parts inside | No Hermes code found | Total |
|---|---|---|---|---|---|---|
| Gateway | 1,867 | 302 | 3,172 | 15,992 | 128 | 21,461 |
| Command line | 0 | 295 | 4,429 | 15,175 | 89 | 19,988 |
| Agent and tools | 0 | 250 | 4,930 | 15,568 | 262 | 21,010 |
| Plugins, jobs, voice, editor | 0 | 38 | 1,109 | 3,566 | 70 | 4,783 |
| Whole program | 0 | 292 | 16 | 133 | 130 | 571 |
| Shared helpers | 0 | 57 | 407 | 470 | 47 | 981 |
| Not in the port (desktop, web, packages) | 0 | 786 | 1,183 | 1,432 | 552 | 3,953 |

- **Storage switch** and **starts a program**: can run as they are. Not each program is a gateway, so the real number of gateway tests is the one in the first table.
- **Calls plain Python functions**: can judge Rust code through a small bridge (a Python module that calls Rust). The kit has no bridge yet.
- **Changes Python parts inside** (72 %): cannot run against Rust. Read them as a list of rules, and write new Rust tests from them.
- One test function can run many times with different data, so the counts here and in the first table are not the same unit.

## Known gaps

- 310 files that can start a program were not run (`lists/not_run.txt`). Some of them can hold more gateway tests.
- 12 storage tests change Python functions inside the store. Write them again for Rust (`lists/rewrite_for_rust.txt`).
- 29 whole-program files for updates and Windows are left out (`lists/left_out.txt`).
- `tests/e2e/core/chaos/test_gateway_stop_queued_turn.py` depends on exact timing. It passes on Python, but not through the switch. It is not in the lists.
- 94 more tests start or use a gateway, but also pass without one. They are not counted.
- With the Rust test server in place of the gateway, 479 of the 583 gateway tests were run, and all 479 fail. The other 104 were run only with no gateway.
- Tests that do not pass on Python Hermes on this computer are in `results/not_passing_on_python.json`. The causes that I found: the tests run as root, there is no IPv6, no SSH and no network for `uv sync`, and one uses the path `/opt/nvm`. I did not look for the cause of each one.
- The provider tests keep up to 38 gateways of about 380 MB each. `quick.sh` and `full.sh` set `HKIT_SMALL=1`, which stops each gateway early.
