# Working in this Rust repository

**DO NOT REINVENT THE WHEEL.** Before you write any code, look for a ready crate, library, connector or tool that already does the job. If one exists, use it. Write your own code only when nothing ready can do the job, and give the reason in one line.

## The Hermes port

- ferrmes is a port of Hermes Agent v1.0.8. The behavior of Python Hermes is the contract: command output, exit codes, wire formats, `state.db` tables and files.
- Judge a ported part with `test-kit/`. Read `test-kit/README.md` first. While you work, use `rules.py` for the Hermes tests of one module, and `oracle/oracle.py check` for the running gateway. When a part is finished, run `parity.sh`: it runs the Hermes tests of the gateway and the storage with Rust only and compares the saved marks, which takes some hours on 4 cores. Use `full.sh` only for milestones. Never change a list, a result or a recorded session just to make the port pass.
- [PORTING.md](PORTING.md) says what is Rust and what is still Python, and how a function moves to Rust. Update it with each push: `python3 test-kit/pieces.py --write`.
- Hermes stores text that can contain half of a surrogate pair. A Rust `String` cannot hold it, so keep such text as raw data. Frames for a client and messages of a chat are different: Hermes puts U+FFFD in place of each half (`_sanitize_ws_text`, `_encode_content`), and so does the port.
- When you copy text or code from Hermes, keep its MIT notice.
- Use the pinned stable toolchain, edition 2024 and current syntax. Change the pin in `rust-toolchain.toml` only in a tested pull request. CI installs the same pin.

## Project boundaries

- Check the relevant contract in README.md, the callers and the closest tests before changing behavior. Preserve existing interfaces, wire formats and exit codes unless the task changes them.
- Keep argument parsing, configuration, logging and I/O at the edges. Pass validated values into domain functions. Those functions should be testable without a network, a running service or a real clock.
- Keep related logic in a module. Split out a crate when it can be reused or compiled independently and the dependency direction is clear. Share versions and lints at the workspace root.
- Verify APIs against the locked version and enabled features. Explain new dependencies, enable only the features you need and keep lockfile changes scoped. Check `cargo tree -d` for duplicate versions after changing dependencies.
- Keep secrets and raw customer data out of logs, examples and test fixtures. Use synthetic inputs and isolate tests from production services.

## Rust decisions

- Use separate types for IDs or units that could be swapped. Use enums for exclusive states and validated constructors for constrained values. Keep fields private when direct construction could violate a rule.
- Borrow for temporary reads. Move when the callee takes ownership. Clone when a second owner is actually needed. Before adding a clone or lock to fix a borrow error, check the lifetime and scope of the borrow.
- Prefer concrete application parameters like `&str` and `&[T]`. Introduce traits for actual polymorphism. If a generic wrapper instantiates a large body many times, move the shared work into a concrete helper.
- Return `Result` for recoverable failures. Preserve the error source and use a typed error when callers must distinguish outcomes. Handle fallible results explicitly. Never silently turn failed I/O or invalid input into a default value.
- Keep items private by default. Expose one public path per type. Document non-obvious invariants, failure cases and examples that callers can run.
- In async code, keep blocking work off executor threads. Release synchronous lock guards before `.await`. Define who cancels a spawned task and who observes its errors.

## Fast feedback

- For library edits, use `cargo check --locked --lib` or go straight to `cargo test --locked --lib <filter>` when a test covers the change. For the CLI use `cargo test --locked --test cli <filter>`. Verify that the intended tests ran. In a workspace, add `-p <package>`.
- Keep the same target directory, feature set and compiler flags between edits. Reserve clean builds for diagnosis. Avoid compiling release artifacts during ordinary iteration.
- Declare every file and environment input to a build script with the appropriate `cargo::rerun-if-*` directives. Use `cargo build --timings --locked` to diagnose slow builds. Run `cargo build --profile debug --locked` for variable inspection.

## Verification

- For a bug, reproduce it with a failing regression test first when feasible. For new behavior, cover the normal path and a relevant boundary or failure. Derive expected results from the contract, independently of the implementation.
- Keep tests deterministic. Use the public interface for integration tests. Never weaken assertions, skip tests or relax lint settings just to make a change pass.
- For a genuine lint exception, prefer a narrowly scoped `#[expect(specific_lint, reason = "...")]` that explains the invariant.
- Before handing off Rust changes, run the following from the project root with `CARGO_BUILD_WARNINGS=deny` (Cargo 1.97+). Exercise affected optional features separately.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked
cargo test --workspace --locked
```

Report the behavior changed, checks actually run and any gaps. Update the documented contract when behavior changes.

Treat the owner as an equal partner. Respect their intelligence, their time and what they already know. Before you report, think about what they are really asking and what they need in order to understand or decide. Give that, with the full facts and your own reasoning, in plain language and short sentences.

## Pull requests

- [no-mistakes](https://github.com/kunchenguid/no-mistakes) is the gate for pull requests: an independent review of finished work. Judge each time whether that review can find something that is worth its cost. When you leave it out, open the pull request yourself and give your reason in it.
- A push to the remote of the gate starts it: `git push no-mistakes <branch>`. The gate reviews, tests and lints the branch, updates the docs, pushes it to GitHub and opens the pull request. Do not open it yourself then. `no-mistakes init` adds the remote and its hooks, once per clone.
- Push to `no-mistakes` only when the work is finished and all checks above pass. Until then, commit locally. Each push starts a full run, which uses the quota of the owner, and stops a run that is still active on the branch.
- Give the reviewer what was asked for, the decisions so far and each known difference from Hermes, in a file: `git push -o "no-mistakes.intent=$(base64 -w0 <file>)" no-mistakes <branch>`. The pull request shows this text. Use `no-mistakes axi` only to follow the run and to answer its findings.
- The gate needs a signed-in coding agent and a signed-in `gh`. Where they are missing, as in a cloud session, push the branch to GitHub, open no pull request, and hand the branch over to someone on a computer that has the gate. They check the branch out there and push it to `no-mistakes`.
- After a run, change the branch only through the gate. Take over the commits that the gate added (`no-mistakes axi sync`, or `git pull` in another clone), commit on top of them, and push to `no-mistakes` when the work is finished again. After a direct push the GitHub check `PR must be raised via no-mistakes` fails.
- Do not skip a step or approve a failed one unless the owner of the project says so. Decide yourself whether to fix a finding, also one marked `ask-user`. Do not wait for the owner. Name in the pull request what you did not fix, and why. The merge is the owner's too.
