# ferrmes

A Rust port of [Hermes Agent](https://github.com/NousResearch/hermes-agent) by Nous Research.

**Status: early work. ferrmes cannot replace Hermes yet.** The first part of the gateway works: the real `hermes` command sends it a question, and it returns the answer of the model. The gateway has no tools or memory. For storage support, see [the database today](#the-database-today). This repository also holds the test kit that judges the port. ferrmes is not an official Nous Research project.

## Goal

The goal is a program that does what the Hermes command line program does, with less memory and more speed. The reference is Hermes v1.0.8. The first part to port is the gateway. The desktop app is not in scope.

## Contents

| Path | What it is |
| --- | --- |
| `src/`, `tests/` | The `ferrmes` library, a thin program, and their tests |
| `crates/types/` | The `ferrmes-types` library: chats and messages, with one type for each role |
| `crates/storage/` | The `ferrmes-storage` library: the database of a Hermes home |
| [`test-kit/`](test-kit/README.md) | Runs the original Hermes tests and recorded sessions against another gateway or store |
| [`AGENTS.md`](AGENTS.md) | Rules for work on the code, for people and AI agents |

## The gateway today

The gateway is the background program behind the `hermes` command. `ferrmes gateway run` takes its place for one Hermes home. When no gateway runs, `hermes` starts the Python one, so start ferrmes first.

These things work with the `hermes` command of Hermes v1.0.8:

- `hermes -z "question"`, `hermes chat -q "question"` and a typed `hermes chat`, with the answer as it comes and Ctrl-C to stop it.
- More than one chat at the same time, and messages that wait for the running one.
- An answer that comes in parts. When the model reaches its limit for one answer, or the connection breaks, the gateway asks the model to go on, up to three times. It checks cut answers for repetition and discards a repetitive answer instead of continuing.
- A model that does not want to answer. The person sees the reason, and the model does not get that question again.
- The numbers of tokens after each step of an answer, which the command reads for its status bar.
- `hermes gateway status` and `hermes gateway stop`, if ferrmes was started under the name `hermes-gateway`. Hermes knows a gateway by the name of its program.
- The same exit codes as Hermes for an answer, an error and a stop.

These things are not ported:

- Tools, skills, plugins, MCP, memory, the system prompt, `SOUL.md`, images, chat apps and timed jobs. The model gets only the text of the chat.
- The use of the database. Chats live in the memory of the gateway. They end when it stops, and `hermes sessions list` and `hermes --resume` do not find them.
- Model providers other than custom endpoints that speak the "chat completions" format. See the [supported settings](#contract-of-the-program-today) below.
- Named profiles. ferrmes serves only the default one, or the home in `HERMES_HOME`.
- Options such as `--toolsets` and `--reasoning`. The gateway refuses them with a clear message.
- Windows. ferrmes is tested only on Linux, not on macOS.

The short check of the test kit passes 0 of 101 gateway tests and 0 of 4 recorded sessions. Almost all of them need tools, the system prompt or the database.

The [gateway and storage test tool](test-kit/README.md#parity-of-the-gateway-and-the-storage) runs unchanged Hermes tests against Rust. Its saved results and limitations are documented there; the tool does not establish parity with Hermes.

## The database today

`crates/storage` reads and writes `state.db`, the database of Hermes v1.0.8. Python Hermes can use a file that Rust made, and Rust can use a file of Hermes. The library makes a new file, saves a chat, adds messages to it one by one or as a group, and reads back the chat and its active messages in order of row ID.

- Saving a chat again fills missing details and can replace an unknown source. A deleted chat does not come back.
- Messages and assistant tool calls with a provider ID get stable IDs. Within a batch, the store links tool results to matching earlier calls since the last user message. It does not look up calls from earlier writes.
- In the one batch mode ferrmes supports, a group is saved completely or not at all.
- When a value returned by Hermes does not fit its Rust field, look under the column name in the chat or message's `unusual` map. Invalid UTF-8 in a SQLite text column stops the read.
- JSON supports lone surrogate halves, `NaN` and thousands of nested levels. An integer with more than 4,300 digits stops the read when decoding JSON in model settings, message content, tool calls or display metadata. An integer used as the entire message content must fit in a signed 64-bit SQLite integer.
- The [storage comparison](test-kit/README.md#answers-for-the-database-in-rust) checks log messages, levels and logger names against Hermes.

The other functions of the Hermes storage are not ported: titles and lists of chats, search, repair and removal of messages, shorter copies of long chats, routes, tasks and locks. These parts of the functions above are not ported yet either:

- Hermes keeps separate connections for readers and logs their statistics every minute. It warns when one program opens the same file more than four times. All long-lived parts of a Hermes program share one open store for each file, and a write after a close opens the file again. In ferrmes each open makes a store of its own.
- Hermes shows the reason of the last failed open in other places too, and it tells its start-up watchdog about long work in the file.
- Hermes finds the profile name from the file path. ferrmes takes it from the caller.
- Hermes can create a chat with a parent for a branch, compression or a task.
- Hermes can lease a turn, repair or adopt the row of a repeated message, and save a large group in chunks.
- The store returns `StoreError::TooOld` for an older schema or two chats with the same title. Hermes upgrades the schema and resolves duplicate titles when it opens the file.
- Two kinds of user messages are stored without `display_identity`, the check sum that finds copies of a message: a user message that starts like a summary of Hermes and has its full end mark, or has such a start after the delimiter; and a message into a running turn that has its own text for the model. Hermes adds a missing check sum itself.
- Hermes also searches for other programs with the open file on macOS. ferrmes does it only on Linux. On another system it does not repair a damaged table list or a damaged search index, because it cannot know if somebody uses the file.

### How the file stays safe

The caller passes the profile, Hermes home and database settings to `Store::open` in `StoreOptions`. `DatabaseSettings::from_config` reads the `database` section of `config.yaml`, including `journal_mode`, `cache_size`, `mmap_size`, `temp_store`, `wal_autocheckpoint`, `journal_size_limit` and `synchronous`.

- On local disks the store normally uses a write-ahead log (WAL) for recent changes. On network disks it keeps the current mode by default, but `journal_mode: wal` can enable WAL. On disks shared between a virtual machine and its host, such as a Windows disk in WSL, it refuses to enable WAL. Both kinds of shared storage can lack the shared memory WAL needs to prevent corruption. The store keeps an existing WAL even with `journal_mode: delete` because switching modes could lose another writer's changes.
- An open makes the folder, but never the home of a deleted profile. The store can restore the owner's write access inside the supplied Hermes home. It refuses read-only files elsewhere. An empty file or a file that is no database moves aside to a name ending in `.bak`.
- An open adds missing tables, columns, indexes and triggers. For a malformed schema the store backs up the file before attempting repair. It tries once per path per process and stops after three recorded failures for the same file fingerprint.
- The store stops writes if it detects file replacement, a deleted WAL or database damage. A deleted WAL can contain the only copy of recent messages. The store tries to save it beside the database. If that fails on `Store::close`, the caller gets the store back with the error and can retry before dropping it.
- The store allows 60 seconds for a write lock and 20 seconds for a competing writer during open. A separate repair lock can take up to two minutes. After a disk error, a write that did not start yet is tried one time again, and a read three times.
- If the store can detach a damaged search index, it retries the write without it. The next open or a call to `Store::retry_search_index` can rebuild the index when no other program holds the file.
- Every 50 successful writes the store tries to copy WAL pages into the database without waiting for other users. Every 1,000 successful writes it also tries to merge parts of the search index.

Four differences remain:

- Python stops at JSON with too many levels. The number depends on the size of its stack, and it was about 65,000 in a test. ferrmes reads any number of levels.
- In JSON encoded twice, Python can keep the two halves of a surrogate pair as separate characters. ferrmes joins them into one.
- In the section `database` of `config.yaml`, five rare forms of a value give another result: `0o10`, `1__0`, a number with colons such as `1:30`, a date, and a whole number with more than 128 bits.
- The manifest beside a saved log has `null` in place of the version of Python.

## Contract of the program today

`ferrmes --version` prints the name and the version. `ferrmes [--profile default] gateway run [--quiet | --verbose]` runs the gateway until Ctrl-C or SIGTERM. The options `--idle-exit` and `--sessions-only` are those that the `hermes` command adds when it starts a gateway. The test kit starts ferrmes in this way.

| Exit code | Meaning |
| --- | --- |
| 0 | The gateway ran and stopped as asked |
| 1 | It could not start. The reason is on stderr |
| 2 | The arguments are wrong, or the command is not ported |

The gateway finds its home as Hermes does: `HERMES_HOME`, or `~/.hermes`. The path can have a `~` or a `$NAME`. The gateway uses these settings from `config.yaml`, and takes keys from `.env` and the environment:

| Setting | Use |
| --- | --- |
| `model.default`, `model.base_url`, `model.api_key`, `model.key_env` | The model, its server and the key |
| `model.provider` | `custom`, `auto` or omitted; a server URL is required |
| `model.context_length` | The size that the command shows. The gateway stops continuations when the server's prompt token count leaves fewer than 512 tokens |
| `agent.api_max_retries` | The attempt limit for each answer part after retryable errors or empty replies. Default: 3, including the first attempt |
| `gateway.unmanaged_idle_exit_seconds` | When a gateway that the command started stops by itself. Default: 600 |

The older ways to write these settings work too. A model name can be `model: my-model`, or the first non-empty name in `model.default`, `model.model`, `model.name` order. Each of those three fields can also hold an object with `model` (or `default`) and `provider`. Nested providers fill an absent or `auto` section provider, in the same field order; the top-level `provider` fills an absent provider after that.

The server URL is the first non-empty value in this order: `model.base_url`, top-level `base_url`, top-level `api_base`, `model.api_base`. The first positive `context_length` in the model section or at the top level supplies the context size.

The key comes from `model.api_key`, then the variable named by `model.key_env`, then the variable that belongs to the host of the server. For example, `api.deepseek.com` gets `DEEPSEEK_API_KEY`. Without one, the server gets no real key.

The work for a single question (`hermes -z`) stops when its last client goes away, as in Hermes. One case is different on purpose: when the client does not read and 4096 events wait for it, ferrmes closes the connection and stops the work too. Hermes v1.0.8 goes on with the work.

A gateway that a supervisor started, such as systemd, does not stop by itself when nobody uses it.

When a server asks for a pause, the gateway reads it as Hermes does: a number of seconds, or a date in one of the forms of HTTP. It can be in the header `Retry-After` or in the field `retry_after` of the body.

Each continuation's token cap follows Hermes's `boosted_output_cap` rule, using the preceding request's cap or 4096 when it had none. Rate-limit and empty-answer retries carry no cap.

A gateway that already runs keeps the home. A second one, in Rust or in Python, does not start.

The control socket is `gateway.sock` in the home. If the path is too long for a socket, or the file system cannot have a private one, the socket is in a private folder with a short path, and `gateway.sock.path` in the home names it. The usual fallback folder has a fixed name for each home and remains after shutdown; the socket and pointer file are removed.

The home must belong to the gateway user and must not be writable by others. Read and search permissions for others are allowed. Group write is allowed only for the owner's private group: the owner's primary group, with the same name and no other explicit or primary members, and no POSIX access ACL. On Linux, this exception requires `getent` to query the system account databases; missing, failed or invalid queries reject group write. The ACL check uses the existing `rustix` filesystem feature, with no new crate dependency.

## Try it

Use a new home, not your real one. You need Hermes v1.0.8 and a model server.

```sh
cargo build --release --locked
ln -s ferrmes target/release/hermes-gateway
export HERMES_HOME=$(mktemp -d)
printf 'model:\n  provider: custom\n  base_url: http://127.0.0.1:8080/v1\n  default: my-model\n' > "$HERMES_HOME/config.yaml"
target/release/hermes-gateway --profile default gateway run &
hermes -z "What is the capital of France?"
hermes gateway stop
```

## Development commands

`rust-toolchain.toml` pins the Rust version. Install it with `rustup toolchain install`. The build also needs a C compiler for the TLS library and the bundled copy of SQLite.

| Goal | Command |
| --- | --- |
| Check the library | `cargo check --locked --lib` |
| Run one unit test | `cargo test --locked --lib a_ticket_works_one_time` |
| Run one program test | `cargo test --locked --test gateway half_a_surrogate_pair` |
| Test the database and its types | `cargo test --locked -p ferrmes-storage -p ferrmes-types` |
| Build with full debug symbols | `cargo build --profile debug --locked` |

Follow the [verification requirements](AGENTS.md#verification) and [pull request workflow](AGENTS.md#pull-requests).

## License

The recorded sessions in the test kit, some messages in `src/gateway/`, the log lines and errors of `crates/storage`, the scripts in `crates/storage/src/schema/` and `crates/storage/src/search_index/`, `crates/storage/src/sessions/create.sql`, and the answers in `crates/storage/tests/hermes/` are texts from Hermes Agent, which is under the MIT License, copyright 2025 Nous Research. See [test-kit/HERMES-LICENSE](test-kit/HERMES-LICENSE).
