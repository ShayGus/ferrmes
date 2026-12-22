# ferrmes

A Rust port of [Hermes Agent](https://github.com/NousResearch/hermes-agent) by Nous Research.

**Status: the port has not started. ferrmes cannot replace Hermes yet.** This repository holds the Rust project setup and the test kit that will judge the port. ferrmes is not an official Nous Research project.

## Goal

The goal is a program that does what the Hermes command line program does, with less memory and more speed. The reference is Hermes v1.0.8. The first part to port is the gateway. The desktop app is not in scope.

## Contents

| Path | What it is |
| --- | --- |
| `src/`, `tests/` | The `ferrmes` library, a thin program, and their tests |
| [`test-kit/`](test-kit/README.md) | Runs the original Hermes tests and recorded sessions against another gateway or store |
| [`AGENTS.md`](AGENTS.md) | Rules for work on the code, for people and AI agents |

## Contract of the program today

`ferrmes --version` prints the name and the version. All other arguments print an error on stderr, nothing on stdout, and give exit code 2.

## Development commands

`rust-toolchain.toml` pins the Rust version. Install it with `rustup toolchain install`.

| Goal | Command |
| --- | --- |
| Check the library | `cargo check --locked --lib` |
| Run one unit test | `cargo test --locked --lib no_arguments` |
| Run one program test | `cargo test --locked --test cli version` |
| Build with full debug symbols | `cargo build --profile debug --locked` |

Before a pull request, run the three commands under Verification in [AGENTS.md](AGENTS.md). The CI job `check` runs them too. Every pull request goes through no-mistakes, as the same file describes.

## License

The recorded sessions in the test kit contain texts from Hermes Agent, which is under the MIT License, copyright 2025 Nous Research. See [test-kit/HERMES-LICENSE](test-kit/HERMES-LICENSE).
