# ferrmes

A Rust port of [Hermes Agent](https://github.com/NousResearch/hermes-agent) by Nous Research.

**Status: early work. ferrmes cannot replace Hermes yet.** The `hermes` command works with the Rust gateway: it answers questions, uses tools, asks for permission, and goes on after a restart. The agent is still the Python one of an installed Hermes. Chat apps do not work yet. This repository also holds the test kit that judges the port. ferrmes is not an official Nous Research project.

## Goal

The goal is a program that does what the Hermes command line program does, with less memory and more speed. The reference is Hermes v1.0.8. The first part to port is the gateway. The desktop app is not in scope.

## Contents

| Path | What it is |
| --- | --- |
| `src/`, `tests/` | The `ferrmes` library, a thin program, and their tests |
| [`test-kit/`](test-kit/README.md) | Runs the original Hermes tests and recorded sessions against another gateway or store |
| [`PORTING.md`](PORTING.md) | What is Rust and what is still Python, and how a function moves to Rust |
| [`AGENTS.md`](AGENTS.md) | Rules for work on the code, for people and AI agents |

## The gateway today

The gateway is the background program behind the `hermes` command. `ferrmes gateway run` takes its place for one Hermes home. When no gateway runs, `hermes` starts the Python one, so start ferrmes first.

ferrmes needs an installed Hermes v1.0.8. The gateway has the connections, the chats, the waiting messages and their results. For the answers, it starts the agent of that Hermes as a program of its own. So the tools, skills, plugins and models are those of Hermes, with the settings in `config.yaml`. The agent starts with the first request of a client, which takes some seconds, and it ends with the gateway. When it breaks in the middle of an answer, the gateway drops its connections. The clients connect again, and the person decides about the lost answer. The next request starts a new agent.

These things work with the `hermes` command of Hermes v1.0.8:

- `hermes -z "question"`, `hermes chat -q "question"` and a typed `hermes chat`, with tools, with the questions for permission, and with Ctrl-C to stop an answer.
- More than one chat at the same time, and messages that wait for the running one.
- Chats and waiting messages that stay in `state.db`, in the format of Hermes v1.0.8. A chat goes on after a stop, a restart or a crash. After a crash in the middle of an answer, the chat waits until the person says that it can go on.
- `hermes status`, `hermes gateway status` and `hermes gateway stop`. Hermes knows a gateway by the name of its program, so ferrmes takes the name `hermes-gateway` when it runs as one.
- The same exit codes as Hermes for an answer, an error and a stop.
- A restart that waits for the running answers, the notes about the health of the gateway and about a crash, and the requests of a program that updates Hermes.

Python code of Hermes still answers the other requests of a client, for example those for the titles, the search, the settings and the commands. It runs in the program of the agent. This port does not have them yet.

These things do not work:

- Chat apps, the HTTP interface, webhooks and timed jobs.
- Named profiles. ferrmes serves only the default one, or the home in `HERMES_HOME`.
- A client that connects again gets the chat as it is, and not the single events that it missed.
- The older forms of `state.db`. Start Hermes v1.0.8 one time with the home, and it changes the file.
- Windows. ferrmes is tested only on Linux, not on macOS.

The same steps run with Hermes and with ferrmes in [`test-kit/oracle/`](test-kit/README.md#the-same-steps-on-both). The output names each difference that is known and still open.

The [gateway and storage test tool](test-kit/README.md#parity-of-the-gateway-and-the-storage) runs unchanged Hermes tests against Rust. Its saved results and limitations are documented there; the tool does not establish parity with Hermes.

## Contract of the program today

`ferrmes --version` prints the name and the version. `ferrmes [--profile default] gateway run [--quiet | --verbose]` runs the gateway until Ctrl-C or SIGTERM. The options `--idle-exit` and `--sessions-only` are those that the `hermes` command adds when it starts a gateway. The test kit starts ferrmes in this way.

| Exit code | Meaning |
| --- | --- |
| 0 | The gateway ran and stopped as asked, or another gateway serves the home already |
| 1 | It could not start, and the reason is on stderr. Or SIGTERM came and nobody had announced it, so a service manager must start the gateway again |
| 75 | It stopped for a restart. A service manager starts it again |
| 2 | The arguments are wrong, or the command is not ported |

The gateway finds its home as Hermes does: `HERMES_HOME`, or `~/.hermes`. The path can have a `~` or a `$NAME`. The agent reads the settings of Hermes. The gateway itself uses these from `config.yaml`:

| Setting | Use |
| --- | --- |
| `gateway.unmanaged_idle_exit_seconds` | When a gateway that the command started stops by itself. Default: 600 |
| `agent.restart_drain_timeout` | How long a stop waits for the running answers, in seconds |

The gateway takes the first `hermes` in `PATH` and starts the agent with the Python of that Hermes. `FERRMES_AGENT` can name another program that speaks the same lines of JSON, see [`src/gateway/agent/host.py`](src/gateway/agent/host.py). The tests use it.

The work for a single question (`hermes -z`) stops when its last client goes away, as in Hermes. One case is different on purpose: when a client does not read and 4096 events wait for it, ferrmes closes the connection. Hermes v1.0.8 takes the client off the chat.

A gateway that a supervisor started, such as systemd, does not stop by itself when nobody uses it.

The gateway stops as Hermes does:

- `hermes gateway stop` and a new gateway that takes over first write `.gateway-planned-stop.json` or `.gateway-takeover.json`. SIGTERM ends the gateway with code 0 only after such a file. Ctrl-C needs no file.
- SIGUSR1 asks for a restart. The gateway waits until no answer runs, and ends with code 75. A program that updates Hermes asks for the same through the control socket, and can call it off.
- `agent.restart_drain_timeout` is the time in seconds that a stop gives to the running answers. While the gateway ends, a new connection gets the HTTP status 403, a request ends its connection with the code 1000, and all other clients get the code 1012.
- `.drain_request.json` in the home stops new answers until the file is gone. The operator of a hosted gateway uses it.

Other programs read these files in the home: `gateway_state.json` (what the gateway does), `state/gateway.heartbeat` (written each 30 seconds, with the memory and the socket that proves that the gateway answers), `state/gateway.lifecycle.json` (how the last gateway ended) and `logs/gateway-exit-diag.log` (one line for each gateway that was killed).

A gateway that already runs keeps the home. A second one, in Rust or in Python, does not start.

The control socket is `gateway.sock` in the home. If the path is too long for a socket, or the file system cannot have a private one, the socket is in a private folder with a short path, and `gateway.sock.path` in the home names it. The usual fallback folder has a fixed name for each home and remains after shutdown; the socket and pointer file are removed.

The gateway makes the home private (rights 0700), as Hermes does. `HERMES_HOME_MODE` can name other rights. In a container and with a package manager (`HERMES_MANAGED` or `.managed`), the rights stay as they are. After that, the home must belong to the gateway user and must not be writable by others. Read and search permissions for others are allowed. Group write is allowed only for the owner's private group: the owner's primary group, with the same name and no other explicit or primary members, and no POSIX access ACL. On Linux, this exception requires `getent` to query the system account databases; missing, failed or invalid queries reject group write. The ACL check uses the existing `rustix` filesystem feature, with no new crate dependency.

## Try it

Use a new home, not your real one. You need Hermes v1.0.8 and a model server.

```sh
cargo build --release --locked
export HERMES_HOME=$(mktemp -d)
printf 'model:\n  provider: custom\n  base_url: http://127.0.0.1:8080/v1\n  default: my-model\n' > "$HERMES_HOME/config.yaml"
target/release/ferrmes --profile default gateway run &
hermes -z "What is the capital of France?"
hermes gateway stop
```

## Development commands

`rust-toolchain.toml` pins the Rust version. Install it with `rustup toolchain install`. The build also needs a C compiler, because the database library is C code.

| Goal | Command |
| --- | --- |
| Check the library | `cargo check --locked --lib` |
| Run one unit test | `cargo test --locked --lib a_ticket_works_one_time` |
| Run one program test (needs `python3`) | `cargo test --locked --test gateway a_message_waits` |
| Build with full debug symbols | `cargo build --profile debug --locked` |

Follow the [verification requirements](AGENTS.md#verification) and [pull request workflow](AGENTS.md#pull-requests).

## License

The recorded sessions in the test kit and some messages in `src/gateway/` are texts from Hermes Agent, which is under the MIT License, copyright 2025 Nous Research. See [test-kit/HERMES-LICENSE](test-kit/HERMES-LICENSE).
