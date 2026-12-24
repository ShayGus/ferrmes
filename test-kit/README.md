# Hermes test kit (oracle)

The kit runs the original tests of Hermes v1.0.8 (commit `a6a705983d77`) against another gateway or another storage program.
Python Hermes is the oracle: a test counts only if it passes on Python Hermes. The Hermes checkout is not changed.

The recorded sessions in `sessions/golden/` contain prompts and tool texts from Hermes. The license of Hermes for them is in [HERMES-LICENSE](../HERMES-LICENSE).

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
VIRTUAL_ENV=$PWD/../venv uv pip install -e '.[matrix-e2ee,google-chat,google,teams]' PySocks numpy==2.5.5
cd .. && HERMES_HOME=$(mktemp -d) HERMES_RUNTIME_DIR=$PWD/tools venv/bin/hermes pm install node
./make_env.sh venv venv-rust hermes GATEWAY_PROGRAM [STORE_PROGRAM ARGS...]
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

- It listens on the Unix socket that it gets as its last argument, and answers one JSON line for each call. [`crates/base/src/rules/wire.py`](../crates/base/src/rules/wire.py) gives the full format.
- `switch/hkit_store_python.py` is the example: the Python store behind the same socket. With `--empty` no call works.
  To use it: `./make_env.sh venv venv-py-store hermes - $PWD/venv-py-store/bin/python -m hkit_store_python`.
- The test's own SQL checks stay in Python and read the same `state.db`. So the Rust store must use the same tables.
- A Rust `String` cannot hold half of a surrogate pair (a broken Unicode character), but Hermes makes different hashes for such texts. Two storage tests check this. Keep such text as raw data, not as `String`.

## The same steps on both

Many behaviors of the gateway have no test in Hermes that can reach a Rust program, for example how it stops, what it writes into its files, and what its control socket answers.
`oracle/` has these as cases. Each case starts a real gateway in a new home with a fake LLM, does its steps from outside, and returns what it saw. The results of Python Hermes are saved in `oracle/golden.json`.

```
python3 oracle/oracle.py check ../target/debug/ferrmes              # compare Rust with the saved results
python3 oracle/oracle.py check ../target/debug/ferrmes -k restart   # only the cases with this text in the name
python3 oracle/oracle.py record venv/bin/hermes                     # run new cases on Hermes, and save them
```

`record` runs each case two times and saves it only if both results are the same. It never changes a saved result. To record a case again, first remove it from the file.
`check` makes a second Hermes with the packages of `venv`, and runs `ferrmes swap on` for it. So it tests what a person gets, and it needs the setup from above. `telegram.py`, `false_slack.py` and `false_discord.py` are false servers for the cases with chat apps, and `false_hosts/` lets the libraries of Slack and Discord find them. `false_phone_apps.py` and `false_team_apps.py` have WhatsApp, WhatsApp Cloud, Signal, Email, Mattermost, Buzz and A2A. Two of them need more programs: WhatsApp needs the Node.js of Hermes in `tools`, and the mail server `false_mail.py` needs `uv`, which gets the packages `aiosmtpd` and `pymap` for it. `cargo test --locked --test oracle -- --ignored` runs all cases too. A plain `cargo test` shows this test as ignored, because it needs the setup and about 10 minutes.

### One chat app alone

`oracle/alone.py` runs one chat app without the rest of the gateway and without the Python gateway: a person writes three texts, and the bot answers each with fixed words. It does this with the code of Hermes and with Rust, against the same false server, and compares what the server got. All apps need about 4 minutes. The logs are in `/tmp/ferrmes-alone`.

```
cargo test --lib --no-run                                                         # prints the path of the test program
HERMES_RUNTIME_DIR=$PWD/tools venv/bin/python oracle/alone.py TEST_PROGRAM        # all apps
HERMES_RUNTIME_DIR=$PWD/tools venv/bin/python oracle/alone.py TEST_PROGRAM slack  # one app
```

## The package tool

`pm_compare.py` runs the package tool on real files, on Hermes and with Rust, and compares 1,219 answers. `changed/test_pm_store.py` has the cases: stores, facts, environments, receipts, settings of `pip`, and a false worker program with all its errors. The tests of Hermes (`tests/pm`) replace most of these parts, so they run Python there. `pm_packages.py` writes the table of the packages, `crates/pm/src/packages.json`, from Hermes.

## The library of Slack

`crates/slack` does the work of `slack_sdk` and `slack_bolt`. `slack/client.py` and `slack/live.py` run these Python libraries against a small server and save what the server, the bot and the caller saw in `slack/client.json` and `slack/live.json`. `cargo test -p ferrmes-slack` does the same steps with Rust and compares.

```
venv/bin/python slack/client.py    # record the calls and the files again
venv/bin/python slack/live.py      # record the live connection again
```

## Memory and speed

`python3 measure.py venv/bin/hermes ../target/release/ferrmes` runs both gateways in turns, and prints the middle values: the time of the start, the memory, and the time and the work for one answer. The model answers at once, so the numbers show only the gateway and the agent. `python3 measure.py --calls ../target/debug/ferrmes` prints which functions cost the most messages between Python and Rust.

## Parity of the gateway and the storage

This is a test tool; parity with Hermes is still the goal. The same Hermes tests run on Hermes and on Rust, and the test files stay as they are.
A layer in the test environment turns the Python code of the gateway and the storage off, and sends each call to Rust:

- `switch/hkit_layer.py` stops each Python function of the gateway and the storage at its start. The Python code never answers in the place of Rust.
- `crates/base/src/rules/` has the Hermes functions that Rust has, see [PORTING.md](../PORTING.md). `src/gateway/bridge.rs` is a test, not a part of the program. It adds the functions that the running gateway does not need from Python, and answers the calls of the layer. For each other function the answer is "not ported", and the test fails.
- `switch/hkit_bridge.py` sends the calls: lines of JSON over a Unix socket.
- `rules.py` runs a few test files with this layer. Without `--strict`, the functions that Rust does not have run in Python, as in the running gateway. This proves that the Rust functions do the same, but such a test does not count as ported. `rules.py changed` runs our own tests in `changed/`: they check what a test in `lists/rewrite_for_rust.txt` checks, but in a way that Rust does not go around.
- `switch/hkit_definitions.py` is for the tests that call no function and only read definitions, such as a list of states. The layer asks Rust for each definition that such a test reads.
- If a test passes without calling a function of the gateway or the storage, it runs a second time with all code of Hermes turned off, subject to the Python exceptions below.
- A test that starts a Python program takes the layer with it into that program. The 583 runs in `results/gateway.json` start the Rust gateway itself, so they need no layer.

Python still runs in five places: the import of a module, the methods that Python makes for a dataclass, the automatic fixtures and hooks in each `conftest.py` of Hermes, the guards in `tests/_fixtures/`, and `hermes_bootstrap.py`, which prepares each Python process.

### Run it

The CI of Hermes uses two sets of Python packages, one of them with the packages of the chat apps. Make both, with the versions in the `uv.lock` of Hermes. It needs Linux, a normal user (not root), and `ffmpeg`, `ffprobe` and `strace` on `PATH`:

```
cd hermes
extras=$(printf -- '--extra %s ' all anthropic bedrock mistral fal modal daytona vercel parallel-web keychain)
UV_PROJECT_ENVIRONMENT=../venv-plain uv sync --locked --python 3.14 --group dev --group test $extras
UV_PROJECT_ENVIRONMENT=../venv-chat uv sync --locked --python 3.14 --group dev --group test $extras --extra messaging --extra matrix
uv pip install --python ../venv-chat/bin/python numpy==2.5.5
cd ..
./parity.sh venv-plain venv-chat hermes            # runs all tests, and compares the marks with results/parity.tsv.gz
./parity.sh venv-plain venv-chat hermes --write    # the same, and saves the new marks
```

Files first run in groups of 10, with a 600-second limit per file. Tests with the `integration` mark run too.
Without `--write`, the end code is 0 if each test has a mark, and if no test that passed before stopped passing.
Tests still without a mark run once more, with one file per process. Tests that already have a mark do not run again.
Only the latest attempt supplies cases for completeness; a Rust failure from an earlier attempt remains a failure once the test is complete.
Each changed mark is printed with its old and new value. A test still without a mark remains an error.
Run the focused checks from the repository root: `python3 -m unittest discover -s test-kit/tests -p test_parity.py -v` (Python 3.14 on Linux).

### The marks

`results/parity.tsv.gz` is the saved baseline, with one mark and a reason for each test. The counts below come from that file; `parity.sh` reports the current run and its differences from the baseline.

| Mark | Meaning | Saved tests |
|---|---|---|
| passes | It passes on Hermes and on Rust. Rust answered each call, or was the gateway of the test | 8 |
| fails | It reached Rust code, and Rust did something else than Hermes | 217 |
| not ported | It asks for a part of Hermes that Rust does not have. It proves nothing yet | 23,745 |
| no rust part | It judges a thing that no Rust program has: a Python import, the test suite itself, a shell script | 35 |
| needs oracle | The layer cannot send to Rust what this test judges. It needs an oracle test: the same input on Hermes and on Rust, and the same result | 3 |
| not judged | It does not pass on Hermes on this computer, for example because it is only for Windows | 193 |

- `lists/marked_by_hand.tsv` gives the marks "no rust part" and "needs oracle", with the reason for each test. A mark by hand counts only if no case of the test asked Rust for a function of the gateway or the storage. Calls marked `rust_other_part` in the all-code rerun ask for another part of Hermes and do not prevent a mark by hand.
- The 24,201 tests are all tests in the five folders of the gateway and the storage (21,461), and 2,740 tests in other folders. Those count when their source names gateway or storage code and no other part of Hermes, and when the run reaches this code.
- `results/hermes.json.gz` has the result of each test on the original Hermes, so Hermes itself runs one time only.
- `results/mixed.tsv.gz` lists 4,915 tests in other folders that use gateway or storage code together with another part of Hermes. They are not in the numbers here. They come with the port of that other part.

### Add a Rust function

[`PORTING.md`](../PORTING.md) says how. `python3 rules.py gateway.chat_mute` runs the tests that name a module, with Rust and Python mixed as in the running gateway. `python3 rules.py --strict FILE` runs them with Rust only, as `parity.sh` does.

A text with both halves of a surrogate pair as two separate characters reaches Rust as one whole character, because JSON writes both the same way.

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
- **Calls plain Python functions** and **changes Python parts inside**: can judge Rust code through the layer above. The layer covers the gateway and the storage. The other parts of Hermes are not connected yet.
- One test function can run many times with different data, so the counts here and in the first table are not the same unit.

## Known gaps in the three checks

- 310 files that can start a program were not run (`lists/not_run.txt`). Some of them can hold more gateway tests.
- `lists/rewrite_for_rust.txt` has 36 tests that replace or watch a part of Python that Rust does not use, each with the reason. They cannot pass with the Rust function, so each one needs a test in Rust for the same behavior.
- 29 whole-program files for updates and Windows are left out (`lists/left_out.txt`).
- `tests/e2e/core/chaos/test_gateway_stop_queued_turn.py` depends on exact timing. It passes on Python, but not through the switch. It is not in the lists.
- 94 more tests start or use a gateway, but also pass without one. They are not counted.
- With the Rust test server in place of the gateway, 479 of the 583 gateway tests were run, and all 479 fail. The other 104 were run only with no gateway.
- Tests that do not pass on Python Hermes on this computer are in `results/not_passing_on_python.json`. The causes that I found: the tests run as root, there is no IPv6, no SSH and no network for `uv sync`, and one uses the path `/opt/nvm`. I did not look for the cause of each one.
- The provider tests keep up to 38 gateways of about 380 MB each. `quick.sh` and `full.sh` set `HKIT_SMALL=1`, which stops each gateway early.
