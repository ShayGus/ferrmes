# Hermes test kit (oracle)

The kit runs the original tests of Hermes v1.0.8 (commit `a6a705983d77`) against another gateway or another storage program.
Python Hermes is the oracle: a test counts only if it passes on Python Hermes. The Hermes checkout is not changed.

The recorded sessions in `sessions/golden/` and `sessions/golden_local_agent/` contain prompts and tool texts from Hermes. The license of Hermes for them is in [HERMES-LICENSE](HERMES-LICENSE).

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
uv venv --managed-python -p 3.14.9 venv && cd hermes
VIRTUAL_ENV=$PWD/../venv uv pip install -e '.[messaging,slack,matrix,acp,anthropic,uvloop]'
VIRTUAL_ENV=$PWD/../venv uv pip install --group dev --group test
cd .. && ./make_env.sh venv venv-rust hermes GATEWAY_PROGRAM [STORE_PROGRAM ARGS...]
```

Use uv 0.13.5 or later for Python 3.14.9, the runtime version in `pm/lock.json` of Hermes v1.0.8.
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

### Sessions with only the tools for files and `terminal`

`sessions/golden_local_agent/` has 12 of the sessions again. Its `config.yaml` goes into the settings of each session, so Hermes gives the model only `read_file`, `write_file`, `patch`, `search_files` and `terminal`. ferrmes has these tools and not the others.

```
python3 sessions/sessions.py check $PWD/venv-rust/bin/hermes --golden sessions/golden_local_agent
```

The system text in a recording names the kind of the computer and its Python tools. These recordings are from Linux in WSL, with `uv` and a `python3` that has no pip. On another kind of computer, record them again with Hermes: `sessions.py record $PWD/venv/bin/hermes -k NAMES --golden FOLDER`. When `sessions.py check` runs against `ferrmes` or an environment whose `hkit.json` configures the ferrmes gateway, it normalizes only `llm_requests[*].system_and_tools.system` lines with `../brand_decisions.json` (decision `ferrmes-mma.48`), leaving tool outputs, logs, saved recordings and plain Hermes runs untouched.

## What a gateway program must do

- For ferrmes, GATEWAY_PROGRAM is `.venv/bin/hermes` in [the folder of the program](../README.md#the-folder-of-the-program). `target/release/ferrmes` has no Python beside it, so it starts no gateway.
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

## Parity of the gateway and the storage

This is a test tool; parity with Hermes is still the goal. The same Hermes tests run on Hermes and on Rust, and the test files stay as they are.
A layer in the test environment turns the Python code of the gateway and the storage off, and sends each call to Rust:

- `switch/hkit_layer.py` stops each Python function of the gateway and the storage at its start. The Python code never answers in the place of Rust.
- `src/gateway/bridge.rs` is a test, not a part of the program. It lists the Hermes functions that Rust has, and calls the Rust code for them. For each other function the answer is "not ported", and the test fails.
- `switch/hkit_bridge.py` sends the calls: one line of JSON over a Unix socket for each call.
- `switch/hkit_definitions.py` is for the tests that call no function and only read definitions, such as a list of states. The layer asks Rust for each definition that such a test reads.
- If a test passes without calling a function of the gateway or the storage, it runs a second time with all code of Hermes turned off, subject to the Python exceptions below.
- A test that starts a Python program takes the layer with it into that program. The 583 runs in `results/gateway.json` start the Rust gateway itself, so they need no layer.

Python still runs in five places: the import of a module, the methods that Python makes for a dataclass, the automatic fixtures and hooks in each `conftest.py` of Hermes, the guards in `tests/_fixtures/`, and `hermes_bootstrap.py`, which prepares each Python process.

### Run it

The CI of Hermes uses two sets of Python packages, one of them with the packages of the chat apps. Make both, with the versions in the `uv.lock` of Hermes. It needs Linux, a normal user (not root), and `ffmpeg`, `ffprobe` and `strace` on `PATH`:

```
cd hermes
extras=$(printf -- '--extra %s ' all anthropic bedrock mistral fal modal daytona vercel parallel-web keychain)
UV_PROJECT_ENVIRONMENT=../venv-plain uv sync --locked --python 3.14.9 --group dev --group test $extras
UV_PROJECT_ENVIRONMENT=../venv-chat uv sync --locked --python 3.14.9 --group dev --group test $extras --extra messaging --extra matrix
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

Add its Hermes name to `PORTED` in `src/gateway/bridge.rs`. The bridge only changes the format of the values. It must not add behavior.

The gateway test binary enables the `test-kit` feature of `ferrmes-channels`. Original Hermes tests can call Rust for Telegram text splitting, WhatsApp formatting and allow lists, email decoding and sender addresses, A2A messages and stream frames, Relay events and descriptors, webhook validation and profile lock diagnostics. A class method keeps its class argument when the bridge replaces its body. A call that needs an unavailable Python object, plugin registry or callback stays marked `not ported`.

These things do not work yet. The first function that needs one of them must add it:

- 15,992 of the tests in the five folders replace Python parts inside Hermes (`rewrite` in `results/tests.json.gz`). Rust does not see such a replacement. A test like this can fail on Rust although Rust is correct, or can judge less than it does on Hermes. So look at each new pass, and write an oracle test where the replacement matters.
- A text with both halves of a surrogate pair as two separate characters reaches Rust as one whole character, because JSON writes both the same way.
- Rust cannot call back into Python, so a function that takes a Python function as an argument cannot be connected.
- The saved pass for `test_sanitize_ws_text_makes_utf8_encodable` checks UTF-8 encodability and removal of the lone surrogate, but not the exact replacement text. The gateway's `half_a_surrogate_pair_is_replaced_for_the_clients_and_the_model` regression test in [`tests/gateway/main.rs`](../tests/gateway/main.rs) checks that text too.

## Answers for the database in Rust

`store_oracle.py` does the same steps on the storage of Hermes that a Rust test does on `crates/storage`. The steps are in `crates/storage/tests/hermes/steps.json`, and the answers of Hermes in `answers.json` beside it: the errors, the rows in the file, what a read gives, and the lines in the log. The Rust test needs no Python. It replaces times of the run and random names in the same way as the script.

Six more lists are about the file itself. Their tests are in the source of the package, because they use its inner parts:

- `file_cases.json` has cases such as a deleted log, a damaged table or a lock of another program. Each case runs in a program of its own, on both sides. `file_answers.json` has the results, the log, and the names and rights of the files. The Rust side is `crates/storage/src/store/file_cases.rs`. A case with `home` runs in a folder with that name, where `\\xff` stands for one byte that is no UTF-8.
- `upgrade_cases.json` has files of older versions of Hermes, and `upgrade_answers.json` has what Hermes v1.0.8 makes of them. The scripts in `old_files/` give a file its older form. The step `dump` shows all rows, each object that is different from a new file, and if the search indexes fit the messages. The Rust side is the same as for `file_cases.json`.
- `search_cases.json` has searches: words, parts of words, Chinese text, tool results, left-out chats, damaged and incomplete indexes, and stores that only read. `search_answers.json` has the found messages and the log. The step `chat` writes rows directly, so that a cell can have each value. The Rust side is the same as for `file_cases.json`.
- `journal_cases.json` has a connection that gives prepared answers and errors, as a network disk or a bad disk does. `journal_answers.json` has the mode that Hermes chooses, its statements and its log. The Rust side is in `crates/storage/src/journal/mod.rs`.
- `holder_cases.json` has programs that have the file open, command lines of programs with another home, the locks of a program on its own file, and parents of a test run. `holder_answers.json` has what Hermes finds. The Rust side is `crates/storage/src/holders/cases.rs`.
- `notice_cases.json` has errors of an open, and `notice_answers.json` has what Hermes tells a person about each of them. The Rust side is in `crates/storage/src/notices.rs`.

Hermes gives some other answers on macOS. `macos_answers.json` has only those, by list and case. They come from the same commands on macOS 26. On macOS the Rust tests take them in place of the answers from Linux.

Keep existing steps, cases and expected results intact when fixing Rust. See [Random steps](#random-steps) for adding regression cases. Set `FERRMES_STORAGE_TEST_READINGS=1` and use `-- --nocapture` with the Rust steps test to print the actual stored rows, reads and logs.

Run it from the root of the repository after a change of the steps or the cases, with the environment from the [first section](#make-the-test-environment-one-time):

```
export HERMES_HOME=$(mktemp -d)
oracle() { test-kit/venv/bin/python test-kit/store_oracle.py test-kit/hermes "$@"; }
FOLDER=crates/storage/tests/hermes
oracle answers "$FOLDER"/steps.json > "$FOLDER"/answers.json
oracle files "$FOLDER"/file_cases.json > "$FOLDER"/file_answers.json
oracle files "$FOLDER"/upgrade_cases.json > "$FOLDER"/upgrade_answers.json
oracle files "$FOLDER"/search_cases.json > "$FOLDER"/search_answers.json
oracle journal "$FOLDER"/journal_cases.json > "$FOLDER"/journal_answers.json
oracle holders "$FOLDER"/holder_cases.json > "$FOLDER"/holder_answers.json
oracle notices "$FOLDER"/notice_cases.json > "$FOLDER"/notice_answers.json
oracle schema > "$FOLDER"/tables.sql
SCRIPTS=$(mktemp -d)
oracle scripts "$SCRIPTS"  # compare with the files of the same names in crates/storage/src
oracle read HOME ID    # what Hermes reads from a Rust-created HOME/state.db
```

`sessions_cli_oracle.py` runs the command line of Hermes on homes that it makes itself: `hermes sessions repair` and the other commands that check, repair and shrink `state.db`. The steps are in `tests/sessions/*_cases.json`, and the answers in the `*_answers.json` file beside each: the output, the exit code, the files with their permissions, and rows of the files. The Rust test `tests/cli_sessions.rs` does the same steps with ferrmes. A part of a name as a third argument records only those cases. A case also compares the report files that it names in `texts`. In `recover_cases.json`, a small script stands in for the `sqlite3` program: it answers with rows that `sqlite3` 3.55.0 once found in the same damaged file with `.recover`, or with rows that the case makes. From the repository root:

```sh
test-kit/venv/bin/python -B test-kit/sessions_cli_oracle.py test-kit/hermes tests/sessions/core_cases.json > tests/sessions/core_answers.json
```

`prompt_commands_oracle.py` records what Hermes answers to the commands about the system text of a chat. The part `size` runs `hermes prompt-size` in homes that it makes itself, at most 4 at the same time, and `tests/cli_prompt_size.rs` does the same with ferrmes. The part `hints` saves the texts of the channel plugins of Hermes. The part `context` gives the messages and the counted tokens of each case to `/context` of the real gateway code. `used` stands for a chat of an earlier run, and `state` in an answer is the line of `/usage` about the prompt cache. `crates/prompt/tests/context_command.rs` compares the answers. The part `personality` does the same for `/personality`, with a `config.yaml` for each case, and `crates/prompt/tests/personality_command.rs` also compares the file after the command. From the repository root, with `HERMES_HOME` set to an empty folder:

```sh
oracle() { test-kit/venv/bin/python -B test-kit/prompt_commands_oracle.py test-kit/hermes "$@"; }
oracle hints > hints.json  # compare with crates/prompt/src/plugin_hints.json
oracle size tests/fixtures/prompt_size.json > sizes.json  # then move it to tests/fixtures/prompt_size.json
oracle context crates/prompt/tests/hermes/context_command.json > context.json  # then move it there
oracle personality crates/prompt/tests/hermes/personality_command.json > personality.json  # then move it there
```

`subdirectory_hints_oracle.py` asks Hermes which rules of the folders below the work folder come with the result of a call. Each case has files in a folder of its own and calls of tools. The cases and the answers are in `crates/prompt/tests/hermes/subdirectory_hints.json`, and the script explains their fields at its top. To add a case, write it without `answers`. From the repository root:

```sh
FILE=crates/prompt/tests/hermes/subdirectory_hints.json
test-kit/venv/bin/python -B test-kit/subdirectory_hints_oracle.py test-kit/hermes "$FILE" > "$FILE".tmp &&
  mv "$FILE".tmp "$FILE"
```

`optimize_space_oracle.py` records what `hermes sessions optimize-storage` says about the free disk. The sizes of the file and of the free disk are numbers in the script, so the answers do not depend on the disk of the computer. A Rust test in `src/cli/sessions/optimize.rs` compares with them. From the repository root:

```sh
test-kit/venv/bin/python -B test-kit/optimize_space_oracle.py test-kit/hermes > tests/sessions/optimize_space.json
```

`backup_oracle.py` records the `state.db` backup interface on temporary files: the copied rows, emergency retention, archive checks, refusals, and restored epoch. The Rust test `crates/storage/tests/backup.rs` compares with `crates/storage/tests/hermes/backup_answers.json`. From the repository root:

```sh
test-kit/venv/bin/python -B test-kit/backup_oracle.py test-kit/hermes
cargo test --locked -p ferrmes-storage --test backup
```

`telegram_access_oracle.py` records what the gateway of Hermes decides before a message of Telegram starts a turn: the variables of `.env`, the settings from the files, who may use the bot, the guard against loops of bots, the session key, the "Current Session Context" text and the pairing store. It also records texts of a turn: what the chat shows for a failure, a turn without an answer, a call of a tool, a question about a permission, the thoughts and the line below the answer, and what the model reads for a message. Its other parts are the names of all commands of Hermes and the menu of the bot with the commands of plugins. The script explains the parts at its top. `pairing_cli_oracle.py` runs `hermes pairing` in homes that it makes itself. The tests in `src/gateway/chat_apps/tests.rs` and `tests/cli_pairing.rs` compare with the files. `whatsapp_access.json` and `whatsapp_cloud_access.json` have the same parts for WhatsApp and WhatsApp Business, and the same script records them. To add a case, write it without its answers. Each script but the last one takes less than a minute. From the repository root:

```sh
record() { test-kit/venv/bin/python -B "test-kit/$1" test-kit/hermes "$2" > "$2".tmp && mv "$2".tmp "$2"; }
record telegram_access_oracle.py tests/gateway/hermes/telegram_access.json
record telegram_access_oracle.py tests/gateway/hermes/email_access.json
record telegram_access_oracle.py tests/gateway/hermes/sms_access.json
record telegram_access_oracle.py tests/gateway/hermes/relay_access.json
record telegram_access_oracle.py tests/gateway/hermes/whatsapp_access.json
record telegram_access_oracle.py tests/gateway/hermes/whatsapp_cloud_access.json
record pairing_cli_oracle.py tests/fixtures/pairing_cli.json
record telegram_routes_oracle.py tests/gateway/hermes/telegram_routes.json
record model_routes_oracle.py tests/gateway/hermes/model_routes.json
record active_sessions_oracle.py tests/gateway/hermes/active_sessions.json
record platform_changes_oracle.py tests/gateway/hermes/platform_changes.json
```

`telegram_access_oracle.py` takes the chat app from the name of the file. `email_access.json` and `sms_access.json` have the same parts for email and SMS, as far as these have them. `relay_access.json` has the parts that depend on the chat app behind a relay, with the name of the app in each case.

`email_talks_oracle.py` records talks by email with the whole gateway: each letter of the agent with its heads, text and files, what the model gets, the warnings in the log, and the state of email. It starts `hermes gateway run` for each talk, with stand-ins for the IMAP, SMTP and model servers. The script explains the steps at its top. It takes about two minutes for all talks, and names of talks behind the file record only those. The test in `tests/gateway/email.rs` does the same steps with ferrmes and compares. Eleven talks also compare the rows of each letter, chat, message and answer in `state.db`. `tests/gateway/hermes/rows_of_a_talk.json` has the queries for both. Some talks turn off `gateway_restart_notification`, because ferrmes does not send the message before a stop yet:

```sh
record email_talks_oracle.py tests/gateway/hermes/email_talks.json
```

`sms_talks_oracle.py` does the same for SMS, with a stand-in for Twilio. Hermes reaches it under the real address through `HTTPS_PROXY`, so no message leaves the computer. The test in `tests/gateway/sms.rs` has the same talks with ferrmes. Run one recording at a time: on a busy computer, the first answer of a talk can come after the script went on to the next step.

```sh
record sms_talks_oracle.py tests/gateway/hermes/sms_talks.json
```

`whatsapp_business_talks_oracle.py` does the same for WhatsApp Business, with a stand-in for the Graph API of Meta at its real address. It takes the messages, cards and files of the agent, gives the files of a person, and brings each message of a person to the web hook with a signature. The test in `tests/gateway/whatsapp_business.rs` has the same talks with ferrmes:

```sh
record whatsapp_business_talks_oracle.py tests/gateway/hermes/whatsapp_business_talks.json
```

`webhook_talks_oracle.py` does the same for webhooks, with answers by email, SMS and Telegram. It also records the answers to the requests, each line of the webhooks in the log, and the chats in `state.db` with their messages. Some talks change `state.db` between two starts to what an older version of Hermes saved. The test in `tests/gateway/webhooks.rs` does the same steps with ferrmes:

```sh
record webhook_talks_oracle.py tests/gateway/hermes/webhook_talks.json
```

`relay_talks_oracle.py` does the same for Relay, with a stand-in for the connector. It records the frames of the agent, the requests for credentials and files, and each sign that the agent types. The test in `tests/gateway/relay.rs` has the same talks with ferrmes. Eight talks also compare the rows in `state.db`. A full run needs about an hour on a computer with nothing else to do, because the script waits for a quiet time after each step, and after each start until Hermes is warm.

```sh
record relay_talks_oracle.py tests/gateway/hermes/relay_talks.json
```

`api_talks_oracle.py` records how programs talk with the API server of the whole gateway: each answer with its heads, streams event by event, what the model gets, rows of `state.db` and the warnings in the log. Some talks stop or kill the gateway, close a connection early, or lock the database as another program does. The script explains the steps at its top. It takes about five minutes for all talks. The test in `tests/gateway/api.rs` does the same steps with ferrmes and compares. Both leave out a few log lines, which the script names:

```sh
record api_talks_oracle.py tests/gateway/hermes/api_talks.json
```

`a2a_talks_oracle.py` records talks with other agents over Agent2Agent with the whole gateway: the Agent Card, JSON-RPC answers and SSE streams, push callbacks, saved chats in `state.db`, `a2a_audit.jsonl`, `a2a_conversations/*.jsonl` and the log. The script explains the steps at its top, and takes names of talks behind the file as `email_talks_oracle.py` does. The test in `tests/gateway/a2a.rs` does the same steps with ferrmes and compares:

```sh
record a2a_talks_oracle.py tests/gateway/hermes/a2a_talks.json
```

`platform_changes_oracle.py` records what a running gateway of Hermes does when the settings of Telegram change: the log, the calls of the Bot API, the state of Telegram and the answers of `reconcile-platforms` on the control socket. It starts `hermes gateway run` for each case, with a stand-in for the Bot API and one for the model server, and takes some minutes. The script explains the steps at its top. The test in `tests/gateway/telegram/changes.rs` does the same steps with ferrmes and compares. The part `changes` of `telegram_access.json` has the settings that need a new connection, one change in each case.

Some moments depend on the clock. Hermes looks each half second if a turn goes on. In the case "a message waits and both have time", the saved answer is that of a run in which this look did not come between the two turns. Otherwise Hermes ends the connection there, and the second message gets no answer. ferrmes always waits until no chat has a turn. In the cases with `finder: either`, the look of each 30 seconds and the question of the client come at the same moment, so the test takes either reason in the log.

`telegram_routes_oracle.py` records which saved chat the gateway of Hermes goes on in after a new start, and what it does to the routes, the rows of `sessions` and the log. The test in `src/gateway/chat_apps/chats/tests.rs` compares with the file.

Three more scripts record the commands and titles in Telegram:

| Script | File in `tests/gateway/hermes` | What it records |
|---|---|---|
| `telegram_commands_oracle.py` | `telegram_commands.json` | `/model`, `/reasoning` and other commands with buttons: the answers, the cards, the questions to the model servers, the changed `config.yaml`, and the server, the model and the key of the next turn. Also the question before a new model for a large chat |
| `telegram_talks_oracle.py` | `telegram_talks.json` | Talks with the whole gateway: commands of `quick_commands` and of a plugin, also during a turn and with the sound of each message, files in the answer of a command or that an answer names again, and files that a message names with `@file:` and `@folder:` |
| `titles_oracle.py` | `titles.json` | Which first message can give a title, what the title is, and the questions to the model for it, with the server and the headers that the settings give them |

The tests are in `tests/gateway/telegram/commands.rs`, `src/gateway/chat_apps/model.rs`, `tests/gateway/telegram/talks.rs` and `src/gateway/titles.rs`. `telegram_talks_oracle.py` also takes names of talks behind the file, and then records only those. It waits after each step, so it takes longer than the other two. The function `record` is the one above:

```sh
record telegram_commands_oracle.py tests/gateway/hermes/telegram_commands.json
record telegram_talks_oracle.py tests/gateway/hermes/telegram_talks.json
record titles_oracle.py tests/gateway/hermes/titles.json
```

`whatsapp_talks_oracle.py` records talks with the whole gateway of Hermes in WhatsApp: who may write, messages and files in both directions, commands, questions about a permission, what happens when a message comes during a turn, and answers to web requests. A stand-in takes the place of the Node bridge, and another one that of the model server. The saved answers are the calls to the bridge, the texts that the model reads, and the warnings in the log. The test in `tests/gateway/whatsapp/talks.rs` has the same talks with ferrmes and compares. The script explains the steps at its top, and takes names of talks behind the file as `telegram_talks_oracle.py` does:

```sh
record whatsapp_talks_oracle.py tests/gateway/hermes/whatsapp_talks.json
```

`model_routes_oracle.py` records which model server the gateway of Hermes takes for a chat of Telegram, where a server that a person chose goes after the settings changed (`kept`), what `/model` does with the name of a server, how many tokens a model can read, and what `/usage` says about the limits of a server. The tests in `src/gateway/chat_apps/tests/routes.rs` compare with the file.

`active_sessions_oracle.py` records how `max_concurrent_sessions` counts the chats that work at the same time: the refusals, the file `runtime/active_sessions.json` after each step, and its rights. A test in `src/gateway/active_sessions.rs` compares with the file.

### Random steps

Two ignored tests use Proptest to run random steps on Rust and Hermes and compare the results. The generators in the table below document which steps and log entries they exclude for open tasks. Run the tests by hand from the repository root with the [test environment](#make-the-test-environment-one-time).

```
export TMPDIR=/dev/shm  # much faster than a disk
PROPTEST_CASES=700 cargo test --locked -p ferrmes-storage --test hermes -- --ignored
PROPTEST_CASES=150 cargo test --locked -p ferrmes-storage --lib -- --ignored random
```

| Test | Steps |
|---|---|
| `crates/storage/tests/hermes/random.rs` | Creating chats, appending messages singly or in batches, changing cells through SQL and reopening the file |
| `crates/storage/src/store/file_cases/random.rs` | Two stores and other programs on one file: locks, a lost or replaced log, damaged pages, a repair, files of an older Hermes, new search indexes |

Set `PROPTEST_RNG_SEED=1` on consecutive runs to repeat the generated steps. Several seeds can run side by side. Both numbers above take about two minutes on four cores. The tests start `store_oracle.py` in `serve` mode. It reads one case per line and writes one answer for each. Python can visit the elements of a set in different orders. The test tries `PYTHONHASHSEED` values 0 through 3 and accepts the first matching Hermes answer.

At the first difference, Proptest tries to simplify the failing case and prints it as one line of JSON.

1. Fix the Rust code, or find the open task that the difference belongs to. For an open task, leave the steps out in `random.rs`, and name the task there.
2. For a fix, add a named case to `steps.json`, `file_cases.json` or `upgrade_cases.json` as appropriate, and save the answer of Hermes. From then on the usual test has them.

## Answers for the gateway in Rust

`gateway_oracle.py` runs the cases in `tests/gateway/hermes/cases.json` against Hermes v1.0.8. The answers of Hermes are in the files beside it that the table below names, and `cargo test` compares ferrmes with them. The Rust tests need no Hermes.

`crates/plugins/tests/hermes/python_runtime.json` also has answers from live Hermes v1.0.8 runs in temporary homes. The gateway tests in `tests/gateway/python_runtime.rs` use them for request delay during hook import, admission during the startup event, a native Python lock, a blocked unload during reload, and a file at the hooks path. The live settings test uses the warning counts from repeated `load_user_config_effective()` calls with a broken main file, including damage to a previously repaired backup.

| Part | Answers | What it asks |
|---|---|---|
| `gateways` | `gateways.json` | Stop signals, a second gateway, and the rights of the home and its files |
| `firsts` | `firsts.json` | What a gateway does when the user has another one already, also with `--replace`, `--force`, `gateway.standalone` and a service. The script plays the other one. With `signal`, the script sends it to the gateway that waits for the end of the other one |
| `readers` | `readers.json` | Clients that ask a question and do not read the answer, and what else they can ask then |
| `stops` | `stops.json` | A stop and a restart while a turn runs |
| `frames` | `frames.json` | Requests with mistakes, and frames that are no requests |
| `answers` | `answers.json` | Answers of the model that end too early, with and without a person who sees the parts, answers that repeat themselves, and answers with thoughts between marks |
| `settings` | `settings.json` | One question with a mistake in `config.yaml` or `.env` |
| `outages` | `outages.json` | A model server with problems: each request, each notice, and the time between them |
| `chats` | `chats.json` | Whole chats with restarts, stops, errors, files that another program changed, and chats of an older Hermes: what a client sees, the rows in `state.db`, what the model gets, and some log lines. The list `OF_OTHER_PARTS` in the script has the values that belong to parts that ferrmes does not have yet. A case with `needs` waits for the task in Beads that it names, and the Rust test leaves it out. The step `ask_beside` asks in another chat while the first one waits for the model, and `settings` has more lines for `config.yaml` |
| `logs` | `logs.json` | The files of the log and stderr after one question, with different settings and options, and after a stop with a state file that does not answer or that cannot be written, or with a full disk. The list `EVENTS` in the script has the lines for the parts that ferrmes has. The answers have only these lines, and ferrmes must write no other line. With `stop`, the answer also has the lines of the stop, and with `still_runs` a turn runs at that time. With `sizes`, it has the warnings about the size of the model. The script puts words in the place of times, and of the length of a text that contains a time |
| `rotations` | `rotations.json` | A log file that is full, or that another program renames or removes |
| `notes` | `notes.json` | Notes in the home that announce a stop |
| `records` | `records.json` | Records of the first gateway of a user: does it still run? |
| `limits` | `limits.json` | What a model server says about the end of a limit and about the size of a request. `largest_request` is in bytes. `pause` is a duration in seconds. `ends_in` and `usage_ends_in` are seconds relative to the time of the check |
| `numbers` | `numbers.json` | What each form of a number is as a time in seconds, as the size of the log, and in the settings for the watchdog of the loop |
| `plugins` | `plugins.json` | A gateway with plugins in its home: the lines of the plugins and of their loader in each log and on stderr, at which moment of the start they come, and what the plugins see. Some gateways have the settings of an administrator, and in two of them a plugin also writes what it reads from `config.yaml`, itself or with the library. In another one, a plugin and a hook write what the `.env` files of the home and of the administrator put into `os.environ`. A plugin that starts another Python has a `load_timeout_seconds` of its own, because on a busy computer this can take longer than the usual ten seconds. `files` has the files of the home, `waits_for` the files for which the script waits before the stop, and `looks_for` those that it looks for after the stop. With `signals`, the plugin writes the file `loading`, the script sends these signals and then writes the file `go`. `asks` has the requests for the control socket, and `answers` what comes back. Before each request, the script removes the files in `remove` and writes those in `files`. `HOME/` in a value of `env` is the folder of the home. With `ends_after_it`, the last request ends the gateway. With `opens_a_chat`, the script opens a chat before that request. `reads` names files whose rights and text the answer has after the end. `copies` says what the answer has about the good copies of `config.yaml` after the end: their text, and with `with rights` also their rights. With `settles`, the script waits until `config.yaml` is two seconds old, before the start and after each change, because Hermes reads a newer file again. With `warnings`, the answer has how many warnings about a damaged copy are in `agent.log` before the line of the control socket, before the line of the start, before `Press Ctrl+C to stop`, before the stop, and after it. The script hides the plugins that come with Hermes, because ferrmes does not have them. The Rust test takes all lines of these loggers, so a line too many fails too |
| `hooks` | `hooks.json` | The start of a gateway with hooks in its home, in the form of `plugins`. stdout has the lines about the hooks. With `state`, the answer also has the state and the reason in the state file after the end, and whether `gateway.pid` is still there. With `watchdog`, it has what the watchdog of the loop wrote when a handler never returned |
| `rights` | `rights.json` | A gateway with a plugin that asks for a right, in the form of `plugins`. The right is in `config.yaml`, in the settings of the administrator, in a variable, or in a good copy. ferrmes gives an error in place of the answer "yes", and the Rust test puts that error into the answer of Hermes |
| `looks` | `looks.json` | A `config.yaml` that is a list, a text or a mistake, and what a gateway makes of it each time it looks. `copies` has the good copies before the first look, `text` the new file, and `age` its age in seconds. The answer has `plugins.enabled` and the text of the newest good copy after each look. `warnings` counts what each of the three readers of Hermes says about a damaged copy at that look: the one for the plugins, the one for the skills, and the one for all others |
| `minutes` | `minutes.json` | How many warnings about a damaged copy a gateway without work has in `agent.log` after `Press Ctrl+C to stop`, until each of the `seconds`. After the count of a second in `edits`, `config.yaml` gets a new text. The Rust test lets this time go by without a wait |
| `holds` | `holds.json` | A gateway in use while a thread of a plugin computes, or while C code of a plugin keeps the interpreter lock for longer than a send may take, and a stop while a client is in the middle of its first request. `words` in an answer has how many words of the answer of the model the client got |

Run a part from the repository root after changing its cases. Use the [test environment](#make-the-test-environment-one-time). Set `part` to a name from the table. Redirect to a temporary file so a failed run leaves the saved answers intact.

```sh
part=gateways
dir=tests/gateway/hermes
test-kit/venv/bin/python test-kit/gateway_oracle.py test-kit/hermes "$dir/cases.json" "$part" > "$dir/$part.json.tmp" &&
  mv "$dir/$part.json.tmp" "$dir/$part.json"
```

For each part that starts a gateway, you can pass a substring of a case name after the part name. Inspect filtered output on stdout and keep the full saved answers unchanged.

The first ten parts, `plugins`, `hooks` and `rights` start gateways in temporary homes under `~/.cache/ferrmes-gateway-oracle`. The `frames` cases share one gateway, and the `answers` cases too. The others of these parts start a gateway per case. A first start takes about 20 seconds. The `rotations`, `notes`, `records`, `limits`, `numbers` and `looks` parts call Hermes directly without starting a gateway.

The `outages` part takes about 8 minutes, because Hermes waits up to one minute between its tries. The Rust test in `src/gateway/outages.rs` jumps over these pauses. It omits notices about shortening the chat because ferrmes cannot shorten it yet, and the event `agent.print`, which the saved answers do not have. It plays each case with the shortest and with the longest pauses, and the times and numbers of Hermes must be between them.

When a full gateway replaces one with `--sessions-only`, it can exit with 75 while the old gateway still holds the lock. The script allows up to eight attempts for this case and saves only a run in which the new gateway stays.

`thoughts_oracle.py` asks the real agent of Hermes what the chat keeps of the thoughts of a model, what each server gets back of them, and what follows when a server refuses a field for them. It sends no request. The cases and the answers are in `tests/gateway/hermes/thoughts.json`, and the tests in `src/gateway/reasoning.rs` and `src/gateway/llm.rs` read them. Write a new case without `expected`, then run this from the root of the repository. It takes less than a minute:

```sh
export HERMES_HOME=$(mktemp -d)
FILE=tests/gateway/hermes/thoughts.json
test-kit/venv/bin/python test-kit/thoughts_oracle.py test-kit/hermes "$FILE" > "$FILE".tmp &&
  mv "$FILE".tmp "$FILE"
```

`message_pairs_oracle.py` asks Hermes what a saved chat with calls without results, or results without calls, becomes before the model gets it. The cases and the answers are in `tests/gateway/hermes/message_pairs.json`, and a test in `src/gateway/turn.rs` reads them:

```sh
FILE=tests/gateway/hermes/message_pairs.json
test-kit/venv/bin/python test-kit/message_pairs_oracle.py test-kit/hermes "$FILE" > "$FILE".tmp &&
  mv "$FILE".tmp "$FILE"
```

## Answers for the disk reserve and startup watchdog

Run `test-kit/venv/bin/python test-kit/disk_watchdog_oracle.py test-kit/hermes` from the root of the repository. Compare its output with `tests/gateway/hermes/disk-watchdog.json`. It runs only in temporary homes, caps the pages in a test database to provoke `SQLITE_FULL`, and substitutes an operating system write refusal for a full filesystem. The watchdog record omits live times and process IDs. The Rust tests compare the recorded return values, notices and files without Python. The Linux CLI test uses `cc` to build a write-refusal shim for the tested child process only.

Run `test-kit/venv/bin/python test-kit/search_reserve_oracle.py test-kit/hermes` to record the two search outcomes in `crates/storage/tests/hermes/search-reserve.json`. The script caps an in-memory database and passes its full-disk error to the search. It records the result, the reserve file and the number of release notices.

## Answers for JSON in Rust

`json_oracle.py` writes what Python makes of each file of the public [JSONTestSuite](https://github.com/nst/JSONTestSuite) (commit `1ef36fa`, MIT licence). The files and the answers are in `crates/types/tests/json_test_suite`, and `cargo test` compares the JSON type of `crates/types` with them. Use the Python version of Hermes:

```
test-kit/venv/bin/python test-kit/json_oracle.py crates/types/tests/json_test_suite > crates/types/tests/json_test_suite/answers.json
```

## Answers for YAML in Rust

`yaml_oracle.py` writes what the YAML reader of Hermes makes of each text in `crates/yaml/tests/hermes/cases.json`: the value as Python prints it, or the class of the error. With `mistakes` it writes the line that Hermes names for the mistake in each text. With `conversions` it writes what `str`, `float` and `int` of Python make of the value, and its text as a key. With `ports` it writes the address of the webhook server with each text as its port, and what the check of `config.yaml` says. `cargo test` compares the readers in Rust with them.

```sh
oracle() { test-kit/venv/bin/python test-kit/yaml_oracle.py test-kit/hermes "$@"; }
oracle texts crates/yaml/tests/hermes/cases.json > crates/yaml/tests/hermes/answers.json
oracle mistakes crates/yaml/tests/hermes/mistake_cases.json > crates/yaml/tests/hermes/mistakes.json
oracle conversions crates/yaml/tests/hermes/conversion_cases.json > crates/yaml/tests/hermes/conversions.json
oracle ports crates/channels/hermes/config_port_cases.json > crates/channels/hermes/config_port_answers.json
```

## Answers for the channels in Rust

The inputs and the saved answers of Hermes v1.0.8 are in [crates/channels/hermes](../crates/channels/hermes/). The default Rust tests replay them without Python, Node, an account or an external service. Loopback servers exercise HTTP, WebSocket, IMAP, SMTP and FTP. Names, addresses, messages and keys are synthetic. See [HERMES-LICENSE](HERMES-LICENSE) and the notices accompanying the bridge and relay recordings.

Run the checks from the repository root. Choose a short directory on disk for scratch space. Long paths can exceed the limit for Unix sockets in gateway tests. This example assumes `/var/tmp` is on disk. On a shared machine, run one build at a time.

```sh
TMPDIR=$(mktemp -d /var/tmp/fm.XXXXXXXX) || exit 1
export TMPDIR
export CARGO_BUILD_JOBS=1 CARGO_BUILD_WARNINGS=deny
cargo test --locked -p ferrmes-channels
cargo test --locked -p ferrmes --test cli --test cli_webhook
```

### Compare the recordings with Hermes

[check_channel_answers.py](check_channel_answers.py) runs each recorder separately and prints a diff if the answer changed. It also checks the embedded notices, MIME defaults, Telegram formatting table and relay commands. It never overwrites a saved answer. Review each difference against the pinned source before changing an expectation.

Use the [test environment](#make-the-test-environment-one-time) on Linux as a normal user with IPv6 loopback. Keep the interpreter and dependency versions fixed when comparing diagnostic text and encodings. Use Python 3.14.7 in place of the current test environment's Python to reproduce these older recordings. The recordings use OpenSSL 3.5.7, cryptography 50.0.2, httpx 0.28.1, python-telegram-bot 22.8, qrcode 7.4.2, Pillow 13.0.0 and websockets 15.0.1. The WhatsApp bridge also needs Node and FFmpeg with Opus and MP4 support. Use Node 26.13.0 to reproduce its exact certificate messages. Install the dependencies of the reference bridge once in a separate directory on disk.

```sh
bridge="$PWD/target/channel-kit/wa-oracle"
mkdir -p "$bridge"
cp test-kit/hermes/scripts/whatsapp-bridge/package{,-lock}.json "$bridge/"
(cd "$bridge" && npm ci --ignore-scripts --no-audit --no-fund)
test-kit/venv/bin/python -B test-kit/check_channel_answers.py
```

To check only some groups, use `--only`. For example, these commands need no Node dependencies.

```sh
test-kit/venv/bin/python -B test-kit/check_channel_answers.py --only base retry sms whatsapp_business httpx certificates mime
test-kit/venv/bin/python -B test-kit/check_channel_answers.py --only whatsapp_cli webhook_cli
test-kit/venv/bin/python -B -m unittest -v test-kit/tests/test_whatsapp_cli_oracle.py
```

The CLI recorders create named homes under `target/channel-kit/tmp` and set each child's `TMPDIR` to its own home. They disable Hermes's detached installer and run each command in its own process group. On exit, timeout or cancellation, they stop the group before removing the home. If the group cannot be confirmed gone, they report the preserved directory.

The Telegram and WhatsApp recorders compare group messages and the log entries for valid and invalid mention patterns. The Telegram environment overrides profile patterns. WhatsApp checks the profile first. Both compile wake words at startup. WhatsApp also reads the current profile's mention requirement and free response chats on each group message.

[mime_oracle.py](mime_oracle.py) records the interpreter's built-in MIME types in order. At runtime the channels read the system MIME files that Python uses on Linux. The comparison substitutes a small synthetic table so that host overrides are reproducible. It checks the upload headers of httpx and Telegram, the type saved for quoted files and the suffix and display name chosen by Relay.

The email tests supply local host names, addresses and aliases for the SMTP greeting. They check the literal EHLO and HELO arguments, including the second greeting after STARTTLS. The IMAP peers advertise capabilities in the greeting, in the login response or in a separate reply.

The webhook CLI recorder checks redirects from a local HTTP endpoint to a passive FTP server. It records the commands, transferred data, exit status and output, including carriage returns and line feeds. The Rust tests also check that a refused redirect makes no connection to the FTP server.

Relay and webhook tests use local HTTP proxies to check the CONNECT request, rejected status codes, reason phrases and retry counts. The Relay recorder also captures the WebSocket log for malformed frames, missing MIME types and reconnects. It fixes the random delay at zero. The Rust tests compare the log after checking that each delay is within the expected window.

[certificates_oracle.py](certificates_oracle.py) tests httpx against loopback TLS servers with a temporary trust store. Each run creates new keys. The saved answers contain only the result of each connection. The Rust tests compare the verifier's original result with the result seen by the channel and check the diagnostic against the recording. Telegram, email, Relay and webhook tests also exercise the error at the channel boundary. The WhatsApp bridge records the status and message from Baileys separately because a hostname mismatch takes a different retry path.

The httpx recorder stores the response bytes as `body_hex` and Python's `json.dumps(value, ensure_ascii=True)` as the string `json_text`. The Rust test checks each separately and gives the expected channel value for each unusual response. The [email differences](../crates/channels/hermes/email_decisions.json) are separate from the answers of Hermes too.

### Generated comparisons

For profile names, the default tests try every ASCII character in eight positions, including the first and last characters of a 64-character name. [The recorder](channel_support_oracle.py) asks Hermes which characters it accepts at each position. The Rust tests also compare the owner label and the full conflict message for 21 saved lock records. The optional `generated_lock_owner_and_conflict_match_hermes` test varies the name, Unicode characters, length and recorded home and compares each answer with Hermes.

The optional Rust comparisons send synthetic inputs to a local Python process for each group. Run these separately from the default Rust suite. This command also runs the WhatsApp conversion test, which needs FFmpeg and ffprobe. Keep a failing input and its original Hermes answer in the recorded suite after a fix.

```sh
PROPTEST_CASES=300 PROPTEST_RNG_SEED=1 cargo test --locked -p ferrmes-channels --lib -- --ignored --test-threads=1
```

## Answers for the search for keys in Rust

`redact_oracle.py` gives the same texts to the search for keys of Hermes that a test of `crates/redact` gives to Rust. The cases are in `crates/redact/tests/hermes/cases.json`, and the answers of Hermes in `answers.json` beside it. The Rust test needs no Python. Most texts come from the tests of Hermes, and all keys in them are made up. Each long word in the files has a `¦` after eight letters, so that no scanner takes one for a real key. The test and the script take it out again. A case with `known` has values that Hermes got from a password manager or typed into a page, and must hide in each text. With `stream`, the text comes in parts. A case with `output` is the output of the command in `of`: in the output of `env` or `cat .env`, more counts as a key than in a program.

Run it from the root of the repository after a change of the cases, with the environment from the [first section](#make-the-test-environment-one-time):

```sh
export HERMES_HOME=$(mktemp -d)
FOLDER=crates/redact/tests/hermes
test-kit/venv/bin/python test-kit/redact_oracle.py test-kit/hermes answers "$FOLDER"/cases.json > "$FOLDER"/answers.json.tmp &&
  mv "$FOLDER"/answers.json.tmp "$FOLDER"/answers.json
```

An ignored test makes random texts with Proptest from the parts of keys, names and signs, and from changed texts of `cases.json`. It asks Hermes about each one. Run it after a change of the patterns:

```sh
PROPTEST_CASES=12000 cargo test --release --locked -p ferrmes-redact --test hermes -- --ignored
```

This takes about 20 seconds after the build. As for the [random steps](#random-steps), `PROPTEST_RNG_SEED` repeats a run, and Proptest prints the smallest text with a difference. Fix the Rust code, and add the text to `cases.json` with the answer of Hermes.

## Answers for permissions in Rust

`approval_oracle.py` asks Hermes about dangerous commands, the paths that a tool may write or read, the `approvals` settings, who may answer a request, and the other cases in `crates/approval/tests/fixtures/hermes_v1_0_8_oracle.json`. It prints the file again with the answers of Hermes, one case in a line. The Rust test `hermes_oracle_parity` compares ferrmes with them and needs no Python. Hermes only reads the commands. All of them are made up.

To add a case, write only its inputs into its group. Then run this from the root of the repository, with the environment from the [first section](#make-the-test-environment-one-time). It takes about half a minute. Some settings in the file have mistakes on purpose, so Hermes prints warnings:

```sh
ROOT=$PWD
CASES=$ROOT/crates/approval/tests/fixtures/hermes_v1_0_8_oracle.json
(cd / && HOME=/home/testuser HERMES_HOME=/home/testuser/.hermes \
  "$ROOT"/test-kit/venv/bin/python -B "$ROOT"/test-kit/approval_oracle.py "$ROOT"/test-kit/hermes "$CASES") > "$CASES".new &&
  mv "$CASES".new "$CASES"
```

## Answers for questions to a person in Rust

`approval_gate_oracle.py` asks Hermes what happens between a tool and the person who may allow it, for `crates/approval`. The cases and the answers of Hermes are in `crates/approval/tests/hermes`. The Rust tests need no Hermes. The script explains the fields of its cases at its top.

| File | What it asks |
| --- | --- |
| `turns.json` | Calls of the real tools `terminal`, `write_file` and `patch`: the questions, what the model reads, the lines in the log, and the files that are left. The commands really run, each chat in a new folder, for Hermes and for Rust |
| `chats.json` | The open questions of a chat as a client sees and answers them, their record in the database, and the commands `/approve`, `/deny`, `/yolo` and `/approvals` |
| `people.json` | Who may use these commands in a chat with several people |
| `reviewer.json` | The requests to the model of `approvals.mode: smart`, and what its answers mean. A small server on this computer stands in for the model |

To add a case, write it without `expected`. Then run the script from the root of the repository, with the environment from the [first section](#make-the-test-environment-one-time). Each file takes less than a minute:

```sh
FILE=crates/approval/tests/hermes/turns.json
test-kit/venv/bin/python -B test-kit/approval_gate_oracle.py test-kit/hermes answers "$FILE" > "$FILE".tmp &&
  mv "$FILE".tmp "$FILE"
```

## Answers for the tools for files in Rust

`file_tools_oracle.py` runs the tools `read_file`, `write_file`, `patch` and `search_files` of Hermes for `crates/file-tools`. The cases are in `crates/file-tools/tests/hermes`, in one file for each part, with the answers of Hermes and the files that it left. The Rust tests need no Hermes. The script explains the fields of a case at its top. `references.json` has no calls of a tool: its cases are messages with `@file:` and `@folder:`, and the answers are the texts that the model gets.

To add a case, write it without `expected`. Then run the script from the root of the repository, with the environment from the [first section](#make-the-test-environment-one-time). Hermes needs the same ripgrep as the Rust tests, and `ripgrep.sh` downloads it once:

```sh
export HERMES_HOME=$(mktemp -d)
RIPGREP=$(crates/file-tools/tests/ripgrep.sh "$PWD/target/ripgrep")
FILE=crates/file-tools/tests/hermes/read.json
test-kit/venv/bin/python test-kit/file_tools_oracle.py test-kit/hermes "$RIPGREP" answers "$FILE" > "$FILE".tmp &&
  mv "$FILE".tmp "$FILE"
```

Each file takes less than a minute. Never search in a case above its own folder: the answer would hold the names of your own files. The script stops when it finds the path of your home folder.

## Answers for the tool calls in Rust

Six scripts ask Hermes what is right for `crates/tools`. The cases and the answers of Hermes are in `crates/tools/tests/hermes`, in one file for each part. The Rust tests need no Python. Each script explains the fields of its cases at its top.

| Script | Files | What it asks |
| --- | --- | --- |
| `tools_schema_oracle.py` | `arg_coercion`, `arg_validation`, `schema_sanitizer`, `tool_schemas`, `toolsets_and_validation` | Toolsets, tool schemas, and the check of arguments |
| `tools_calls_oracle.py` | `calls_and_repair`, `results_and_limits` | Repair of calls, long results, and errors |
| `tools_rounds_oracle.py` | `guardrails`, `batch_planning`, `replay`, `saved_chats` | Guards against loops, calls at the same time, and saved chats |
| `tools_batch_oracle.py` | `tool_rounds` | The real agent with a real `state.db`. Only the work of the tools and the rules of folders are made up |
| `tools_final_answer_oracle.py` | `final_answer` | What ends a turn that has tools: answers that are none, texts about the end, and the limit of requests |
| `tools_display_oracle.py` | `display` | What a person sees of a call: its short text, the changes in a file and their colors |

To add a case, write it without `expected`. Then run the script of the file from the root of the repository, with the environment from the [first section](#make-the-test-environment-one-time):

```sh
export HERMES_HOME=$(mktemp -d)
FILE=crates/tools/tests/hermes/guardrails.json
test-kit/venv/bin/python test-kit/tools_rounds_oracle.py test-kit/hermes answers "$FILE" > "$FILE".tmp &&
  mv "$FILE".tmp "$FILE"
```

`tools_batch_oracle.py` needs an empty folder too, and takes about 16 seconds:

```sh
FILE=crates/tools/tests/hermes/tool_rounds.json
test-kit/venv/bin/python test-kit/tools_batch_oracle.py test-kit/hermes "$(mktemp -d)" answers "$FILE" > "$FILE".tmp &&
  mv "$FILE".tmp "$FILE"
```

`tools_final_answer_oracle.py` and `tools_display_oracle.py` take only the folder of Hermes and the file:

```sh
export HERMES_HOME=$(mktemp -d)
FILE=crates/tools/tests/hermes/final_answer.json
test-kit/venv/bin/python test-kit/tools_final_answer_oracle.py test-kit/hermes "$FILE" > "$FILE".tmp &&
  mv "$FILE".tmp "$FILE"
```

## Answers for chats with tools

`agent_oracle.py` plays whole chats through a real gateway with a scripted model. It prints what the client, the model, `state.db` and the folder of the chat get. The cases are in `tests/gateway/agent/cases.json`, and the answers of Hermes in `answers.json` beside it. The Rust test in `tests/gateway/agent.rs` plays the same steps and compares everything.

A case has these fields. `files` and `config` are the files and the settings at the start, and `create` has more parameters for the new chat. `shows_config` puts `config.yaml` into the answer. `shows_queue` puts the messages with the state of their turns into it, as `state.db` has them.

`replies` has one answer of the model for each request:

| Field | What it is |
| --- | --- |
| `text` | The text of the answer |
| `calls` | Calls of tools, each with its name and its arguments |
| `deltas`, `end` | The parts of the answer as the server sends them, and how it ends. With these a case can cut an answer or number the calls in another way |
| `side` | With `true`, the answer for the model that looks at commands (`approvals.mode: smart`) |

`do` has the steps of the client, one after the other:

| Step | What it does |
| --- | --- |
| `ask` | Sends a question |
| `wait_for`, `wait_for_file`, `until_done` | Waits for an event, for a file, or for the end of all turns |
| `respond` | Answers the last question about a permission |
| `slash` | Sends a command such as `/yolo` |
| `interrupt` | Stops the turn |
| `leave`, `come_back` | Closes the connection, and opens a new one |
| `edit` | Changes a text in `config.yaml` |
| `restart` | Stops the gateway with this signal and starts it again. `KILL` stands for a crash: the turn has no end in `state.db` |
| `waiting` | Asks which turns wait, and remembers the one that a crash cut off |
| `discard` | Discards this turn. The fields of the step replace those of the request |
| `close` | Closes the chat with this reason, and waits until it is closed in `state.db` |
| `resume`, `result`, `call` | Asks for the state of the chat, for the result of the turn, or anything else, and puts the answer into the answers |

To add a case, write it into `cases.json`. Then ask Hermes for the answer to it. The last word is a part of its name, so the other cases do not run. Put what comes back into `answers.json`. Each case takes less than a minute:

```sh
test-kit/venv/bin/python test-kit/agent_oracle.py "$PWD/test-kit/venv/bin/hermes" tests/gateway/agent/cases.json "a question that nobody answers"
```

With `test-kit/venv-rust/bin/hermes` the same script shows what ferrmes does.

`approval_settings_oracle.py` asks Hermes how `/approvals` and "always" change `config.yaml`. The cases and the answers are in `tests/gateway/agent/approval_settings.json`:

```sh
FILE=tests/gateway/agent/approval_settings.json
test-kit/venv/bin/python test-kit/approval_settings_oracle.py test-kit/hermes "$FILE" > "$FILE".tmp &&
  mv "$FILE".tmp "$FILE"
```

## Answers for the tool `terminal` in Rust

`terminal_oracle.py` asks Hermes what is right for `crates/terminal-tool`. The cases and the answers of Hermes are in `crates/terminal-tool/tests/hermes`. The Rust tests need no Python. The script explains the fields of its cases at its top.

| File | What it asks |
| --- | --- |
| `texts.json` | Single functions: checks of a command, notes, scripts for bash, names of keys, long output, questions to a terminal, and which command checks a project |
| `sessions.json` | Whole chats with the real tool. The commands really run, each chat in a new folder, for Hermes and for Rust. Some of them also read the database `verification_evidence.db` |
| `log.json` | Chats whose lines in the log count too. Two of them wait 14 seconds, as Hermes does before it tries a command again |

No chat uses the real `sudo` or a real password. A program in the folder of the chat stands in for it.

To add a case, write it without `expected`. Then run the script from the root of the repository, with the environment from the [first section](#make-the-test-environment-one-time). The chats take about a minute, and the other files less:

```sh
export HERMES_HOME=$(mktemp -d)
FILE=crates/terminal-tool/tests/hermes/sessions.json
test-kit/venv/bin/python test-kit/terminal_oracle.py test-kit/hermes answers "$FILE" > "$FILE".tmp &&
  mv "$FILE".tmp "$FILE"
```

The package also has texts and lists of Hermes in `crates/terminal-tool/src/data`: the names of keys that no command gets, the ones among them that Hermes finds in its plugins, the usual settings, and two scripts for `sudo`. This writes them again:

```sh
test-kit/venv/bin/python test-kit/terminal_oracle.py test-kit/hermes data crates/terminal-tool/src/data
```

## Answers for the library for plugins

`plugin_oracle.py` asks Hermes about the names that `crates/plugin-library` copies. The [plugin library tests](../README.md#development-commands) compare the library with `crates/plugin-library/tests/hermes/answers.json`. It holds checksums of values that are stable across imports and records what function calls return, raise, print and change in their arguments. The lists at the top of the script name what this test cannot compare, with the reason.

The script combines calls recorded from Hermes tests with calls using simple values such as an empty string or `-1`. It runs the calls twice in Hermes. The second run changes the clock, user, working folder and machine details and hides local files such as those in `/etc`. The script rejects calls that try to use the network, start another program or access files outside the allowed paths.

When a call asks for the profile home, the script also tries it with two profiles in one process, switching from the first to the second and back. It keeps these cases only when the answers vary between profiles. For each group, it keeps the first call per function that gives identical results across runs and further repeatable calls that reach new lines.

Use the [test environment](#make-the-test-environment-one-time) with one more package: `uv pip install --python test-kit/venv time-machine`. Regenerating the answers takes about 3 minutes on 4 cores. From the root of the repository:

```sh
answers=crates/plugin-library/tests/hermes/answers.json
test-kit/venv/bin/python test-kit/plugin_oracle.py answers test-kit/hermes "$answers" > "$answers.new" &&
  mv "$answers.new" "$answers"
```

The answers hold the version of Python that gave them, and the test runs with that version. When it changes, change `PYTHON` in `crates/plugin-library/tests/library.rs` too.

The separate fixture `subclass.json` records calls to methods that plugins override. To regenerate it, run [`subclass.py`](../crates/plugin-library/tests/subclass.py) without arguments in the Hermes test environment and review its output before replacing the fixture.

For new names, the command above tries only simple values. To add calls from the tests of Hermes, record them first, and add `calls/*.json` after `"$answers"` in the oracle command above:

```sh
mkdir calls
(cd test-kit/hermes && CALLS=../../calls PYTEST_PLUGINS=plugin_oracle PYTHONPATH=.. ../venv/bin/python -m pytest TEST_FILE)
```

## Answers for the loader for plugins

`plugin_loader_oracle.py` makes the homes in `crates/plugins/tests/hermes/cases.json` and lets the loader of Hermes find their plugins. It saves the list of plugins, the number of functions for each hook, the lines in a log file of Hermes, also those of the level `DEBUG`, and what the plugins wrote in their home. It also saves the names that `ctx` has, with the private ones, what happens when the name of a profile leads to another folder than before, which values of `HERMES_ENABLE_PROJECT_PLUGINS` turn the plugins of a project on, and what the gateway says about them. For the homes and events in `profile_hooks.json`, it saves what the hooks of each profile wrote. It also saves what the watchdog of a stop does when the stop takes too long, and what the loader does when the system gives it no new thread. Each case gets a new Python process and a temporary home without an account. A value that is no text is a map with its `class` and its `text`, and a text with half of a surrogate pair is a map with its `escaped` form. `%FF` in the name of a file is a byte that is no text. The script hides the plugins that come with Hermes, because ferrmes does not have them. A case can have built-in plugins of its own, a project, Python packages and links: the start of the script names all fields. A line in the log of another logger than `hermes_cli.plugins` has the name of that logger too.

`lives.json` has homes whose plugins change while one process runs. Each step changes files, and then searches the plugins, does it again by force, or unloads them. The answer has the plugins and hooks after each step, the lines of the log, what the plugins wrote, their modules in Python, and what the listeners of the manager got. `life.py` stands before the code of each plugin.

`calls.json` has what the rest of Hermes asks of its plugins: it calls hooks and middleware, in one turn or in several, and lets a plugin use its `ctx` to read and write settings. The answer has the result or the error of each step, the lines of the log, and the text and the permissions of the files that the step names. The log also has the warnings about `config.yaml`. `calls.py` stands after `life.py`, and has the functions that a step can call.

`commands.json` has homes whose plugins register slash commands. The answer has the commands after each step, what a chat gets when somebody calls one, what the plugin wrote about the call, and the lines of the log.

`missing_names_case.json` and `missing_names_answer.json` hold a separate case and its answer from the recorder's `case` mode. The Rust test compares the load with Hermes and checks that ferrmes adds only the approved warning for a missing name. Hermes has no such check, so `missing_names_cases.txt` has no answers of Hermes: a comment behind a line of a plugin says which message the line gets.

The Rust tests need no Hermes. Recording takes about 20 seconds. From the root of the repository, as a user who is not root:

```sh
answers=crates/plugins/tests/hermes/answers.json
test-kit/venv/bin/python -B test-kit/plugin_loader_oracle.py test-kit/hermes crates/plugins/tests/hermes/cases.json > "$answers.new" &&
  mv "$answers.new" "$answers"
```

The `runtime` mode records the Python version and whether SQLite checks foreign keys by default. It runs no plugin. The embedded and separate Python tests compare with this answer. Use the Python archive that `packages.python` names in `test-kit/hermes/pm/lock.json`, with its SHA-256 checked. Set `HERMES_PYTHON` to the executable from that archive and run from the repository root:

```sh
home=$(mktemp -d)
answers=crates/plugins/tests/hermes/runtime.json
HOME="$home" HERMES_HOME="$home/.hermes" "$HERMES_PYTHON" -IB test-kit/plugin_loader_oracle.py runtime > "$answers.new" &&
  mv "$answers.new" "$answers"
rm -r "$home"
```

`sqlite_oracle.py` writes the names of the functions and of the table modules that `sqlite3` has in the Python of Hermes. A test of `crates/python-sys` looks for each of them in the SQLite of ferrmes. The script needs only the Python of the [test environment](#make-the-test-environment-one-time):

```sh
answers=crates/python-sys/tests/sqlite-of-hermes.json
test-kit/venv/bin/python -I test-kit/sqlite_oracle.py > "$answers.new" &&
  mv "$answers.new" "$answers"
```

## Answers for plugin installation

`plugin_install_oracle.py` runs `plugins install` in Hermes and in ferrmes with invented plugins in local Git repositories. The 195 cases are in `crates/plugins/tests/hermes/install_cases.py`. They have questions at a terminal, a Git that is slow or refuses, two installations at once, Ctrl-C in the download, a gateway that answers, and programs that stop in the middle.

An answer has the exit code, the whole output, and each file, link and permission in `plugins`, with `config.yaml`, `.env`, the lines of `agent.log` and `errors.log`, and an unfinished installation. The answers of Hermes are in `install-answers.json` beside the cases. `cargo test --test cli_plugin_install` compares ferrmes with them, and needs no Hermes and no network. `plugin_install_oracle.py` applies approved user-facing brand replacements from `brand_decisions.json` when comparing ferrmes output, while keeping `install-answers.json` and log lines unchanged. A case names each text that differs, with its reason. One case has an answer of Hermes, but ferrmes refuses it for now: a name from the catalog. The installation of a plugin with packages is in [the next part](#answers-for-the-packages-of-a-plugin).

To record Hermes again, get its tools once. Only `prepare` uses the network. The tools stay in the folder of `HERMES_RUNTIME_DIR`.

```sh
export HERMES_RUNTIME_DIR=/tmp/hermes-tools
oracle="test-kit/venv/bin/python test-kit/plugin_install_oracle.py"
answers=crates/plugins/tests/hermes/install-answers.json
$oracle prepare test-kit/hermes
$oracle hermes test-kit/hermes > "$answers.new" && mv "$answers.new" "$answers"
```

`$oracle names test-kit/hermes` prints the variables of Hermes in `crates/plugin-library/own/ferrmes_env_names.py`.

## Answers for the packages of a plugin

These three files in `crates/plugins/tests/hermes` have the answers of Hermes. The scripts beside them ask Hermes and ferrmes the same questions. They need `uv` and no network: the packages are invented wheels, and a small server on this computer has invented programs in place of `uv`, Node and npm.

| File | What it has | How to make it again |
| --- | --- | --- |
| `dependencies.json` | What a plugin can declare, and the questions to the user | `python test-kit/plugin_dependencies_oracle.py HERMES` |
| `dependency_generation.json` | An installation, two conflicts, and a process that takes the new packages while it runs and after a restart | `python crates/plugins/tests/hermes/dependency_environment.py SCRATCH HERMES`, with `HOME=SCRATCH` and `HERMES_HOME=SCRATCH/home` |
| `dependency_cases.json` | 64 cases in seven groups: `tools`, `resolver`, `admission`, `publication`, `members`, `start` for a start with lost or damaged packages, and `installation` for the whole command `plugins install` | `python crates/plugins/tests/hermes/dependency_cases.py GROUP HERMES` for each group. The file has one entry for each |

- `HERMES` is the folder with Hermes v1.0.8, and `python` is the Python of its environment. `SCRATCH` is a new, empty folder.
- `CASE=NAME` runs only one case of a group.
- Where Hermes names one of its `hermes pm` commands, `crates/plugins/tests/dependencies.rs` has the text of ferrmes for it.
- A case whose name starts with `own_` has no answer of Hermes, and `crates/plugins/tests/dependencies.rs` says what it has to give.
- `cargo test --locked -p ferrmes-plugins --test dependencies` compares the library with these files.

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
- For the 12 storage tests in `lists/rewrite_for_rust.txt`, see the layer's [Python replacement limitation](#add-a-rust-function).
- 29 whole-program files for updates and Windows are left out (`lists/left_out.txt`).
- `tests/e2e/core/chaos/test_gateway_stop_queued_turn.py` depends on exact timing. It passes on Python, but not through the switch. It is not in the lists.
- 94 more tests start or use a gateway, but also pass without one. They are not counted.
- With the Rust test server in place of the gateway, 479 of the 583 gateway tests were run, and all 479 fail. The other 104 were run only with no gateway.
- Tests that do not pass on Python Hermes on this computer are in `results/not_passing_on_python.json`. The causes that I found: the tests run as root, there is no IPv6, no SSH and no network for `uv sync`, and one uses the path `/opt/nvm`. I did not look for the cause of each one.
- The provider tests keep up to 38 gateways of about 380 MB each. `quick.sh` and `full.sh` set `HKIT_SMALL=1`, which stops each gateway early.
