# What is Rust, and what is still Python

A gateway that works is not a finished port. ferrmes runs together with the Python program of an installed Hermes v1.0.8, and that program still does most of the work. This file says who does what. Update it with each push.

## In Rust

- The connections of the clients, the tickets and the control socket.
- The chats and the waiting messages in `state.db`, the start and the end of each turn, and the events of a turn for all clients.
- `session.create`, `session.resume` and `session.detach` (with Hermes for the settings of a chat), `prompt.submit`, `prompt.receipt` and `prompt.resolve_unknown`.
- One gateway for a home, its files about its health and its last end, restart, drain, idle end and the signals.
- The functions of Hermes in the lists of `src/gateway/`. The next table counts them.

## In Python

- The agent with its tools and models. It is the next part of the port, and it is not in the table.
- All other requests of a client: titles, search, settings, commands and more.
- The chat apps, the HTTP interface, webhooks, timed jobs, rooms, workers and named profiles.

<!-- test-kit/pieces.py writes this table -->
| Piece | Hermes files | Lines | Functions | In Rust |
| --- | ---: | ---: | ---: | ---: |
| Delivery and live text | 74 | 23,546 | 1,249 | 300 |
| Queue and turns | 94 | 44,066 | 1,969 | 2 |
| Who may write, and which chat | 50 | 18,531 | 1,050 | 65 |
| Commands and chat control | 177 | 60,150 | 2,406 | 148 |
| Chat apps | 183 | 62,909 | 3,318 | 0 |
| Profiles and HTTP | 58 | 26,041 | 1,330 | 0 |
| Relay | 20 | 6,970 | 320 | 0 |
| Life of the gateway | 62 | 18,298 | 880 | 12 |
| Rooms, workers and timed jobs | 75 | 25,195 | 1,376 | 0 |
<!-- end of the table -->

`python3 test-kit/pieces.py --write` counts again. `test-kit/lists/pieces.tsv` gives each Hermes module to one piece, and `python3 test-kit/pieces.py --files "Queue and turns"` prints the modules of a piece.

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
5. When all functions that a test needs are in Rust, the test must also pass with `python3 test-kit/rules.py --strict FILE`. Only such a test counts as ported.
6. When no test of Hermes calls a function, compare it with Hermes in `test-kit/oracle/`.

A module outside the gateway stays in Python for now, for example `agent.i18n:t` for a text in the language of the person. Name it as something that the function needs, and call it. Shared helpers are in `files.rs` (files), `python.rs` (JSON as Python writes it), `text.rs` (text with half of a surrogate pair) and `store/` (the database).

## The pieces

Each piece has its own folders in `src/gateway/`, so that several people can work at the same time. What people use every day comes first.

| Piece | Folder | First |
| --- | --- | --- |
| Who may write, and which chat | `access/` | `session.py`, `pairing.py`, `authz_mixin.py`, `slash_access.py`, `config*.py`, `platforms/helpers.py`, `run_inbound*.py` |
| Commands and chat control | `commands/` | `slash_commands*.py`, `session_commands.py`, `session_listing.py`, `session_mutations.py`, `session_transcript*.py` |
| Delivery and live text | `delivery/` | `response_filters.py`, `stream_consumer*.py`, `delivery*.py`, `run_turn_progress.py`, `platforms/base*.py`, the cards for a permission and for a question, `run_voice.py` |
| Profiles and HTTP | `profiles/` | `platforms/webhook*.py`, `platforms/api_server*.py`, `session_authorities.py`, `run_profile_*.py` |
| Queue and turns | `busy/`, `store/`, `agent.rs`, `session.rs`, `rpc.rs` | `run_busy.py`, `session_queue*.py`, `session_ingress*.py`, `session_authority.py` |
| Life of the gateway | the other files of `src/gateway/` | `run_shutdown.py`, `run_startup.py`, `run_bootstrap.py` |
| Chat apps | `apps/` | Telegram, Slack, Discord |
| Rooms, workers and timed jobs | `automation/` | `session_automation.py`, `cron*.py`, `kanban*.py` |
| Relay | none yet | |
