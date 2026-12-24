# ferrmes

A Rust port of [Hermes Agent](https://github.com/NousResearch/hermes-agent) by Nous Research.

**Status: early work.** The gateway of ferrmes can take the place of the gateway of Hermes: chats of the `hermes` command, chat apps, webhooks, timed jobs, profiles and the HTTP interface work. It runs together with the Python program of an installed Hermes, which still has the agent, the state of the gateway and all functions that are not in Rust. [`PORTING.md`](PORTING.md) counts the functions and says what must happen until Python can go. This repository also holds the test kit that judges the port. ferrmes is not an official Nous Research project.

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

The gateway is the background program behind the `hermes` command and the chat apps. `ferrmes swap on` lets ferrmes take its place in the installed Hermes, and `ferrmes swap off` gives the place back. After each of them, `hermes gateway restart` starts the other gateway. From then on, everything that starts the gateway of Hermes starts ferrmes: `hermes gateway run`, `start` and `restart`, a service, `/restart` in a chat, and `hermes` itself when no gateway runs.

The swap writes two small files into the packages of the Python of Hermes, [`ferrmes_swap.py`](src/gateway/swap/ferrmes_swap.py) and `ferrmes.pth`, and changes no file of Hermes. It remembers the path of ferrmes, so run it again when you move ferrmes. When ferrmes cannot start, Hermes says so and runs its own gateway. When an update of Hermes brings another Python, the swap is gone, and Hermes runs its own gateway until you run `ferrmes swap on` again.

`ferrmes gateway run` starts the gateway without a swap, for one Hermes home.

ferrmes needs an installed Hermes v1.0.8. `swap on` and `gateway run` take the first `hermes` in `PATH`. ferrmes starts its Python with the unchanged program behind it. The two processes are one gateway:

- ferrmes is the process that others know. It has the name, the number and the exit code of the gateway, and it gets the signals. When it dies, the Python program dies too. When the Python program ends, ferrmes ends with the same exit code or signal.
- The Python program runs `hermes gateway run` with all its options. When it comes to a function that Rust has, Rust does the work. When a module is not the one of Hermes v1.0.8, Python does all the work of this module. [`src/gateway/program/host.py`](src/gateway/program/host.py) and [`crates/base/src/rules/rules.py`](crates/base/src/rules/rules.py) say how.

So the settings, files, tools, skills, plugins, models and chat apps are those of Hermes. An existing home works without a change, and Hermes can take it back at any time.

The same steps run with Hermes and with ferrmes in [`test-kit/oracle/`](test-kit/README.md#the-same-steps-on-both), and 86 of the 90 cases have the same result. The other four are talks in Discord, IRC, ntfy and Matrix, where a sign on one message carries the number of another one. The cases are the chats of the `hermes` command, start, stop, restart, sleep and crash, the commands of `hermes gateway`, the control socket, new people with a code, webhooks, timed jobs, two profiles, the HTTP interface, and twelve chat apps with a false server: Telegram, Slack, Discord, Matrix, IRC, ntfy, LINE, SMS, BlueBubbles, SimpleX, Photon and Raft. For the other chat apps, only the tests of Hermes run on the Rust functions.

These things do not work:

- Windows. ferrmes is tested only on Linux, not on macOS.
- Less memory and more speed. Today the gateway needs about a quarter more memory than the one of Hermes, and 10 to 20 milliseconds more for one answer, because the Python program is still there. [`PORTING.md`](PORTING.md#what-it-costs-today-and-how-python-goes-away) says what must happen first.

The [gateway and storage test tool](test-kit/README.md#parity-of-the-gateway-and-the-storage) runs unchanged Hermes tests against Rust. Its saved results and limitations are documented there; the tool does not establish parity with Hermes.

## Contract of the program today

`ferrmes --version` prints the name and the version. `ferrmes swap on`, `ferrmes swap off` and `ferrmes swap status` print what they did or found, and end with 0, or with 1 and the reason on stderr. `ferrmes [OPTIONS] gateway run [OPTIONS]` takes the options of `hermes`, and Hermes checks them. The exit codes are those of Hermes, too:

| Exit code | Meaning |
| --- | --- |
| 0 | The gateway ran and stopped as asked, or another gateway serves the home already |
| 1 | It could not start, and the reason is on stderr. Or SIGTERM came and nobody had announced it, so a service manager must start the gateway again |
| 75 | It stopped for a restart. A service manager starts it again |
| 2 | The arguments are wrong, or the command is not ported |

The variable `FERRMES_LOG` chooses what ferrmes writes to stderr, in the form of `RUST_LOG`: `FERRMES_LOG=debug`. With `FERRMES_LIVE=1`, ferrmes runs without the Python gateway, see [`PORTING.md`](PORTING.md#the-gateway-without-the-python-gateway). This mode is not finished.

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

`rust-toolchain.toml` pins the Rust version. Install it with `rustup toolchain install`.

| Goal | Command |
| --- | --- |
| Check the library | `cargo check --locked --lib` |
| Run one unit test | `cargo test --locked --lib a_call_takes_its_own_lines` |
| Run one program test (needs `python3`) | `cargo test --locked --test gateway hermes_gets_the_signals` |
| Build with full debug symbols | `cargo build --profile debug --locked` |

Follow the [verification requirements](AGENTS.md#verification) and [pull request workflow](AGENTS.md#pull-requests).

## License

Most of the code in `crates/` is a translation of the gateway of Hermes Agent. The recorded sessions in the test kit and the file `tests/gateway/webhook_targets.py` are from Hermes Agent too. Hermes Agent is under the MIT License, copyright 2025 Nous Research. See [HERMES-LICENSE](HERMES-LICENSE). ferrmes itself has no license yet.
