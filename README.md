# ferrmes

A Rust port of [Hermes Agent](https://github.com/NousResearch/hermes-agent) by Nous Research.

**Status: early work.** The gateway of ferrmes can take the place of the gateway of Hermes: chats of the `hermes` command, chat apps, webhooks, timed jobs, profiles and the HTTP interface work. But most of its functions are still the Python ones of an installed Hermes. Rust takes them over one after the other, and [`PORTING.md`](PORTING.md) counts them. This repository also holds the test kit that judges the port. ferrmes is not an official Nous Research project.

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

The gateway is the background program behind the `hermes` command and the chat apps. `ferrmes gateway run` takes its place for one Hermes home. When no gateway runs, `hermes` starts the Python one, so start ferrmes first.

ferrmes needs an installed Hermes v1.0.8. It takes the first `hermes` in `PATH`, and starts its Python with the unchanged program behind it. The two processes are one gateway:

- ferrmes is the process that others know. It has the name, the number and the exit code of the gateway, and it gets the signals. When it dies, the Python program dies too. When the Python program ends, ferrmes ends with the same exit code or signal.
- The Python program runs `hermes gateway run` with all its options. When it comes to a function that Rust has, Rust does the work. [`src/gateway/program/host.py`](src/gateway/program/host.py) and [`src/gateway/rules/rules.py`](src/gateway/rules/rules.py) say how.

So the settings, files, tools, skills, plugins, models and chat apps are those of Hermes. An existing home works without a change, and Hermes can take it back at any time.

The same steps run with Hermes and with ferrmes in [`test-kit/oracle/`](test-kit/README.md#the-same-steps-on-both), and each one has the same result: the chats of the `hermes` command, start, stop, restart, sleep and crash, the control socket, Telegram, new people with a code, webhooks, timed jobs, two profiles and the HTTP interface. The other chat apps are not compared yet.

These things do not work:

- A restart from inside, such as `/restart` in a chat without a service manager, starts the Python gateway in place of ferrmes. The commands of `hermes gateway` that install or start a service do the same.
- Windows. ferrmes is tested only on Linux, not on macOS.

The [gateway and storage test tool](test-kit/README.md#parity-of-the-gateway-and-the-storage) runs unchanged Hermes tests against Rust. Its saved results and limitations are documented there; the tool does not establish parity with Hermes.

## Contract of the program today

`ferrmes --version` prints the name and the version. `ferrmes [OPTIONS] gateway run [OPTIONS]` takes the options of `hermes`, and Hermes checks them. The exit codes are those of Hermes, too:

| Exit code | Meaning |
| --- | --- |
| 0 | The gateway ran and stopped as asked, or another gateway serves the home already |
| 1 | It could not start, and the reason is on stderr. Or SIGTERM came and nobody had announced it, so a service manager must start the gateway again |
| 75 | It stopped for a restart. A service manager starts it again |
| 2 | The arguments are wrong, or the command is not ported |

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

The recorded sessions in the test kit and some messages in `src/gateway/` are texts from Hermes Agent, which is under the MIT License, copyright 2025 Nous Research. See [test-kit/HERMES-LICENSE](test-kit/HERMES-LICENSE).
