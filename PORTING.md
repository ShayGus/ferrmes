# What is Rust, and what is still Python

A gateway that works is not a finished port. ferrmes runs together with the Python program of an installed Hermes v1.0.8, and that program still does most of the work. This file says who does what. Update it with each push.

## In Rust

- The process of the gateway: its name, its number, the signals and the exit code.
- The functions of Hermes in the lists of `src/gateway/`. The next table counts them.

## In Python

- All other functions of the gateway. They run in the Python program behind ferrmes, with the original code.
- The agent with its tools and models. It is the next part of the port, and it is not in the table.

<!-- test-kit/pieces.py writes this table -->
| Piece | Hermes files | Lines | Functions | In Rust |
| --- | ---: | ---: | ---: | ---: |
| Delivery and live text | 74 | 23,546 | 1,249 | 448 |
| Queue and turns | 94 | 44,066 | 1,969 | 656 |
| Who may write, and which chat | 50 | 18,531 | 1,050 | 885 |
| Commands and chat control | 177 | 60,150 | 2,406 | 1346 |
| Chat apps | 183 | 62,909 | 3,318 | 0 |
| Profiles and HTTP | 58 | 26,041 | 1,330 | 244 |
| Relay | 20 | 6,970 | 320 | 0 |
| Life of the gateway | 62 | 18,298 | 880 | 39 |
| Rooms, workers and timed jobs | 75 | 25,195 | 1,376 | 0 |
<!-- end of the table -->

`python3 test-kit/pieces.py --write` counts again. `test-kit/lists/pieces.tsv` gives each Hermes module to one piece, and `python3 test-kit/pieces.py --files "Queue and turns"` prints the modules of a piece.

The older terminal server of Hermes (`tui_gateway`) can also run as a program of its own, without a gateway. `test-kit/lists/not_reached.tsv` names its functions that a running gateway cannot reach, each with the reason. They do not need Rust code. `python3 test-kit/not_reached.py --write` writes the list from the code of Hermes. `test-kit/lists/ran.tsv` has the functions that ran in real gateways, with the number of test cases in which each one ran; `test-kit/ran.py` records it in about 6 minutes.

## What it costs today, and how Python goes away

Function by function, the gateway does not get smaller or faster. Python loads the module of a function also when Rust has the function, because other Python code uses the module. And each message between the two programs takes about 0.2 milliseconds, which is more than most of these functions need. `test-kit/measure.py` compares a ferrmes with the Python gateway: the memory, the start, and the time for one answer.

So a small function that Python calls many times for one answer stays in Python while the gateway runs, also when Rust has it and the tests of Hermes check it there. `src/gateway/rules/often.rs` has the list. The gain comes in these steps:

1. **A piece is complete.** All its functions are in Rust, and its Rust functions call each other without Python. Its Python code is still loaded.
2. **Rust runs the gateway.** This needs the pieces "Life of the gateway", "Who may write", "Queue and turns", "Delivery" and "Profiles and HTTP", because they are the way of a message through the gateway. Then ferrmes itself starts the gateway, listens on the control socket and on HTTP, keeps the queue and sends the answers. Python does not run `hermes gateway run` any more. It starts with the first message, and has only the agent and the chat apps that are not in Rust. This is the first step that makes the gateway start faster and use less memory while nobody writes. With a chat app in Python, or while an agent works, Python is still there.
3. **The chat apps are in Rust.** Each one leaves the Python program when its adapter is in Rust. A gateway with only such apps needs Python only while an agent works, and can end it after some quiet time.
4. **The agent is in Rust.** It is the next part of the port. Then no Python program is left.

## How a function moves to Rust

The gateway of Hermes stays whole, and Rust takes over one function after the other. `src/gateway/rules/rules.py` gives each function of the lists a new body that asks Rust. The same code does it in the running gateway and in the original tests of Hermes.

1. Take a whole module, or a whole class with its state. Begin with the modules that call no others.
2. Write normal Rust code with Rust types in the folder of the piece. It knows nothing of Python, so that other Rust code can call it later.
3. Add an entry to the `RULES` of the file, and the list of a new file to the `RULES` of the folder. An entry only changes the format of the values, see `src/gateway/rules/values.rs`:
   - `Rule::plain` is for a function that needs nothing from Python while it works. `src/gateway/access/mute.rs` is the example.
   - `Rule::flow` is for a function that waits, or that calls Python, for example the adapter of a chat app. `src/gateway/busy/reply.rs` is the example.
   - The second argument names what the function reads besides its parameters: a field of `self`, a name of a module, or the value of a call such as `time:time()`. Many tests of Hermes replace these.
   - `None` means that Rust cannot do it for these arguments. Then Python does it, and the check below counts that.
4. Run the tests of Hermes that name the module, with Rust and Python mixed as in the running gateway: `python3 test-kit/rules.py gateway.chat_mute`. Each test must end as on Hermes. The list at the end must show the new functions, with no call that Python had to answer.
5. If Python calls the function many times for one answer, put it into `src/gateway/rules/often.rs`. `python3 test-kit/measure.py --calls target/debug/ferrmes` counts the messages for one answer. With the variable `FERRMES_ALL_FUNCTIONS=1`, ferrmes uses these functions too.
6. When all functions that a test needs are in Rust, the test must also pass with `python3 test-kit/rules.py --strict FILE`. Only such a test counts as ported.
7. When no test of Hermes calls a function, compare it with Hermes in `test-kit/oracle/`.

A module outside the gateway stays in Python for now, for example `agent.i18n:t` for a text in the language of the person. Name it as something that the function needs, and call it. Shared helpers are in `files.rs` (files) and `python.rs` (JSON as Python writes it).

Rust code for some more parts was in the repository until 23 December 2026, for a gateway that had its own connections, queue and database: the control socket, the WebSocket, `session.*` and `prompt.*`, the queue in `state.db`, stop and restart, the health files and the lock of a home. It served only the chats of the `hermes` command, and not the chat apps. It comes back as functions of the lists, where the tests of Hermes check it. Look into the history of Git before you write one of these: `git show c8b3294:src/gateway/session.rs`.

## The pieces

Each piece has its own folders in `src/gateway/`, so that several people can work at the same time. What people use every day comes first.

| Piece | Folder | First |
| --- | --- | --- |
| Who may write, and which chat | `access/` | `session.py`, `pairing.py`, `authz_mixin.py`, `slash_access.py`, `config*.py`, `platforms/helpers.py`, `run_inbound*.py` |
| Commands and chat control | `commands/` | `slash_commands*.py`, `session_commands.py`, `session_listing.py`, `session_mutations.py`, `session_transcript*.py` |
| Delivery and live text | `delivery/` | `response_filters.py`, `stream_consumer*.py`, `delivery*.py`, `run_turn_progress.py`, `platforms/base*.py`, the cards for a permission and for a question, `run_voice.py` |
| Profiles and HTTP | `profiles/` | `platforms/webhook*.py`, `platforms/api_server*.py`, `session_authorities.py`, `run_profile_*.py` |
| Queue and turns | `busy/` | `run_busy.py`, `session_queue*.py`, `session_ingress*.py`, `session_authority.py` |
| Life of the gateway | `life/` | `run_shutdown.py`, `run_startup.py`, `run_bootstrap.py` |
| Chat apps | `apps/` | Telegram, Slack, Discord |
| Rooms, workers and timed jobs | `automation/` | `session_automation.py`, `cron*.py`, `kanban*.py` |
| Relay | none yet | |
