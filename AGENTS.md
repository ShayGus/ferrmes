# Working in this Rust repository

**Parity with Hermes v1.0.8 is the topmost rule. It overrides every other rule in this file.** ferrmes does what Hermes does, and nothing beyond it. Only the owner of the project can allow a difference. Without that approval, fix the difference, also when a review finds it.

## The Hermes port

- ferrmes is a port of Hermes Agent v1.0.8. The behavior of Python Hermes is the contract: command output, exit codes, wire formats, `state.db` tables and files.
- Judge a ported part with `test-kit/`. Read `test-kit/README.md` first. Use `quick.sh` while you work and `full.sh` only for milestones. Never change a list, a result or a recorded session just to make the port pass.
- Hermes stores text that can contain half of a surrogate pair. A Rust `String` cannot hold it, so keep such text as raw data. Frames for a client and messages of a chat are different: Hermes puts U+FFFD in place of each half (`_sanitize_ws_text`, `_encode_content`), and so does the port.
- When you copy text or code from Hermes, keep its MIT notice.
- When a behavior has no saved answer of Hermes yet, run Hermes once while you write the code, save its answer in the repository, and compare with it in `cargo test`. The gate (no-mistakes) does not run Hermes.
- Use the pinned stable toolchain, edition 2024 and current syntax. Change the pin in `rust-toolchain.toml` only in a tested pull request. CI installs the same pin.

## Approval, stop and talk

- Do not start, change or extend any work without a clear yes from the owner. First show the plan in a few lines, then wait.
- A question, a worry or a complaint from the owner is not a yes. Silence is not a yes. Only the owner may make the goal smaller, and only in clear words.
- You may read and look things up to answer the owner. You may not write code, run long tests, open pull requests or change settings until that yes.
- A yes covers only the plan that the owner approved. For anything more, ask again.
- These lines do not replace a rule already in this file or a Beads decision, including a closed one. A stage starts only when the owner names that stage in a sentence. A yes to something else, a merge or a question starts no stage. Building a missing behavior of Hermes, and a rare edge case, still needs no question: say the effect in one line, and ask only when a user would notice a difference that stays and matters. Then each difference stands alone, with its effect.
- Bugs that come out of code reviews, no-mistakes or other reviewing tools might or might not be fixed. Decide this with your own reasoning. It does not require the owner's decision, so do not ask and do not wait.
- Never merge a pull request. Only the owner does that.
- When the owner says stop, first make sure what exactly must stop. Stop only that. Never stop everything.
- Treat the owner as an equal partner. Respect their intelligence, their time and what they already know.
- Before you answer, find what the owner is really asking and what they need to understand or decide. Answer that, with the full facts and your own reasoning.
- Write to the owner in the eli5 style, in simple words: ASD-STE100 Simplified Technical English. That means plain approved words, active voice, and one instruction or idea per sentence. Use small words, short sentences and short paragraphs. If you must use a hard word, explain it right after. Return only what is necessary.
- A short paragraph is 2 to 4 sentences together. It is not one sentence with a blank line around it. Never put a blank line between two single-sentence paragraphs. Merge them into one paragraph instead. A blank line is allowed in exactly three places: before a heading, around a list, and around a code block. A heading followed by one sentence is fine. Consecutive one-line paragraphs are not. Before you send, count blank lines that are not next to a heading, a list or a code block. That count must be zero.
- Say what you did, whether it worked, and what the owner does now. If the owner must decide, give at most two options, the context needed to choose, and which option you would choose. Keep paths and commands exact.
- Never write a purpose tail, praise, narration, setup filler, praise of your own work, a contrast formula, a closer or an offer, apology padding, or an unasked section. State the fact. Stop. If a clause says why the work is good instead of what it is, delete it.
- Purpose tails include "because it matters", "and that matters", "which is exactly what you want", "which is the whole point", "so you're not guessing", "so nothing breaks silently", "so future-you isn't debugging this at 3am" and "so you don't have to".
- Praise includes "You're absolutely right", "Great question", "Good catch", "Spot on", "Exactly right", "Fair point", "You nailed it" and "That's the right instinct".
- Narration includes "Let me", "I'll go ahead and", "I've gone ahead and", "Let's break this down", "First things first", "Now let's", "Alright, so", "Perfect!", "Excellent!", "There we go", "Done!" and "All set!".
- Setup filler includes "Here's the thing", "Here's what's happening", "The key insight is", "The short answer is", "At its core", "Essentially", "Fundamentally", "To be clear", "Worth noting", "That said", "Importantly", "As you can see" and "Notice that".
- Praise of your own work includes "clean and simple", "nice and clean", "elegant", "rock solid", "bulletproof", "battle-tested", "future-proof", "production-ready", "robust and maintainable", "dead simple", "nothing fancy", "no magic here", "just works", "best of both worlds", "the beauty of this approach", "the nice thing here is", "under the hood", "out of the box" and "heavy lifting".
- A contrast formula is "It's not just X, it's Y" or "Not only X, but also Y".
- Closers and offers include "Hope this helps", "Let me know if you want me to tweak anything", "Happy to adjust", "Feel free to", "Just say the word" and "Want me to also".
- Apology padding includes "I apologize for the confusion", "Sorry about that" and "My mistake".
- An unasked section is a "Why it matters" heading, a "Next steps" heading with no real next step, a summary that repeats what you just showed, a restatement of the request before the work, or a closing line that adds nothing new.

## Project boundaries

- Check the relevant contract in README.md, the callers and the closest tests before changing behavior. Preserve existing interfaces, wire formats and exit codes unless the task changes them.
- Keep argument parsing, configuration, logging and I/O at the edges. Pass validated values into domain functions. Those functions should be testable without a network, a running service or a real clock.
- Keep related logic in a module. Split out a crate when it can be reused or compiled independently and the dependency direction is clear. Share versions and lints at the workspace root.
- Verify APIs against the locked version and enabled features. Explain new dependencies, enable only the features you need and keep lockfile changes scoped. Check `cargo tree -d` for duplicate versions after changing dependencies.
- Keep secrets and raw customer data out of logs, examples and test fixtures. The log of ferrmes is different: it holds what the log of Hermes holds, and nothing beyond it. Use synthetic inputs and isolate tests from production services.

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

## Pull requests

- [no-mistakes](https://github.com/kunchenguid/no-mistakes) is the gate for pull requests: an independent review of finished work. Judge each time whether that review can find something that is worth its cost. When you leave it out, open the pull request yourself and give your reason in it.
- A push to the remote of the gate starts it: `git push no-mistakes <branch>`. The gate reviews, tests and lints the branch, updates the docs, pushes it to GitHub and opens the pull request. Do not open it yourself then. `no-mistakes init` adds the remote and its hooks, once per clone.
- Push to `no-mistakes` only when the work is finished and all checks above pass. Until then, commit locally. Each push starts a full run, which uses the quota of the owner, and stops a run that is still active on the branch.
- Give the reviewer what was asked for, the decisions so far and each known difference from Hermes, in a file: `git push -o "no-mistakes.intent=$(base64 -w0 <file>)" no-mistakes <branch>`. For a difference that the owner allowed, quote the approval. The gate reports every other difference. The pull request shows this text. Use `no-mistakes axi` only to follow the run and to answer its findings.
- The gate needs a signed-in coding agent and a signed-in `gh`. Where they are missing, as in a cloud session, push the branch to GitHub, open no pull request, and hand the branch over to someone on a computer that has the gate. They check the branch out there and push it to `no-mistakes`.
- After a run, change the branch only through the gate. Take over the commits that the gate added (`no-mistakes axi sync`, or `git pull` in another clone), commit on top of them, and push to `no-mistakes` when the work is finished again. After a direct push the GitHub check `PR must be raised via no-mistakes` fails.
- Do not skip a step or approve a failed one unless the owner of the project says so. Decide yourself whether to fix a finding, also one marked `ask-user`. Do not wait for the owner. Name in the pull request what you did not fix, and why. The merge is the owner's too.

## Tasks

- The tasks of this project are in Beads (`bd`). `bd ready` shows what comes next. It is no permission: start a task only after a clear yes from the owner.
- The rules in this file win over the Beads text below and over the output of `bd prime`.
- Decisions are in Beads too, all under the epic `ferrmes-mma`. `bd children ferrmes-mma` shows all of them, and `bd list --type decision` only the open ones. Read the entry before you change a choice.
- Enter each new decision under this epic: `bd create "<title>" --type decision --parent ferrmes-mma --labels by-shay --body-file <file>`. The text says what, why, the source, the date, and who decided (label `by-shay`, `by-claude` or `by-codex`). Add the label `difference` if ferrmes then differs from Hermes. Close the entry when the choice is settled. A choice that needs the owner stays open with the label `human` and blocks its tasks. Link a replaced decision with `bd supersede <old> --with <new>`. Never write that the owner approved something without a source.
- ferrmes is public, and so are its tasks and the notes of `bd remember`. Put no private data, local paths or personal details in them.
- The first session in a new clone downloads the tasks (`bd bootstrap`). Without a network it makes an empty list instead. When `bd list` is empty, delete `.beads/embeddeddolt` and run `bd bootstrap`.
- `bd prime` prints nothing here. To read it, run `BD_PRIME_DISABLED=false bd prime`. `.beads/config.yaml` turns it off, because the Beads plugin for Claude Code runs it before a new clone has its tasks.
- The hooks of Beads are changed: the session start hooks run `bd bootstrap` first, and the hooks that show the text of `bd prime` turn it on. `bd setup <agent>` does not know this and adds its own hook again: remove that one.
- Keep `CLAUDE.md` as one line, `@AGENTS.md`. Without that line Claude Code reads `CLAUDE.md` only, and not this file.

<!-- BEGIN BEADS INTEGRATION v:1 profile:minimal hash:6ffdf896 -->
## Beads Issue Tracker

This project uses **bd (beads)** for issue tracking. Run `bd prime` to see full workflow context and commands.

### Quick Reference

```bash
bd ready              # Find available work
bd show <id>          # View issue details
bd update <id> --claim  # Claim work
bd close <id>         # Complete work
```

### Rules

- Use `bd` for ALL task tracking — do NOT use TodoWrite, TaskCreate, or markdown TODO lists
- Run `bd prime` for detailed command reference and session close protocol
- Use `bd remember` for durable project facts — not per-tool memory files, which fragment across accounts; keep per-operator preferences in your harness's own memory

**Architecture in one line:** issues live in a local Dolt DB; sync uses `refs/dolt/data` on your git remote; `.beads/issues.jsonl` is a passive export. See https://github.com/gastownhall/beads/blob/main/docs/core-concepts/sync-concepts.md for details and anti-patterns.

## Agent Context Profiles

The managed Beads block is task-tracking guidance, not permission to override repository, user, or orchestrator instructions.

- **Conservative (default)**: Use `bd` for task tracking. Do not run git commits, git pushes, or Dolt remote sync unless explicitly asked. At handoff, report changed files, validation, and suggested next commands.
- **Minimal**: Keep tool instruction files as pointers to `bd prime`; use the same conservative git policy unless active instructions say otherwise.
- **Team-maintainer**: Only when the repository explicitly opts in, agents may close beads, run quality gates, commit, and push as part of session close. A current "do not commit" or "do not push" instruction still wins.

## Session Completion

This protocol applies when ending a Beads implementation workflow. It is subordinate to explicit user, repository, and orchestrator instructions.

1. **File issues for remaining work** - Create beads for anything that needs follow-up
2. **Run quality gates** (if code changed) - Tests, linters, builds
3. **Update issue status** - Close finished work, update in-progress items
4. **Handle git/sync by active profile**:
   ```bash
   # Conservative/minimal/default: report status and proposed commands; wait for approval.
   git status

   # Team-maintainer opt-in only, unless current instructions forbid it:
   git pull --rebase
   bd dolt push
   git push
   git status
   ```
5. **Hand off** - Summarize changes, validation, issue status, and any blocked sync/commit/push step

**Critical rules:**
- Explicit user or orchestrator instructions override this Beads block.
- Do not commit or push without clear authority from the active profile or the current user request.
- If a required sync or push is blocked, stop and report the exact command and error.
<!-- END BEADS INTEGRATION -->

<!-- BEGIN BEADS CODEX SETUP: generated by bd setup codex -->
## Beads Issue Tracker

Use Beads (`bd`) for durable task tracking in repositories that include it. Use the `beads` skill at `.agents/skills/beads/SKILL.md` (project install) or `~/.agents/skills/beads/SKILL.md` (global install) for Beads workflow guidance, then use the `bd` CLI for issue operations.

### Quick Reference

```bash
bd ready                # Find available work
bd show <id>            # View issue details
bd update <id> --claim  # Claim work
bd close <id>           # Complete work
bd prime                # Refresh Beads context
```

### Rules

- Use `bd` for all task tracking; do not create markdown TODO lists.
- Run `bd prime` when Beads context is missing or stale. Codex 0.129.0+ can load Beads context automatically through native hooks; use `/hooks` to inspect or toggle them.
- Keep durable project facts in Beads via `bd remember` rather than in per-tool memory files, which fragment across accounts; per-operator preferences belong in your harness's own memory.

**Architecture in one line:** issues live in a local Dolt DB; sync uses `refs/dolt/data` on your git remote; `.beads/issues.jsonl` is a passive export. See https://github.com/gastownhall/beads/blob/main/docs/core-concepts/sync-concepts.md for details and anti-patterns.
<!-- END BEADS CODEX SETUP -->
