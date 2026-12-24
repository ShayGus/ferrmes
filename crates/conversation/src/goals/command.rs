//! The command `/goal`, the same in each place where a person can type it: `hermes_cli.goal_command`.

use ferrmes_commands::function;
use regex::Regex;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

use super::{Contract, Goal};
use crate::{
    held::{Held, ends, plural},
    python::{integer, pattern, quoted, strip},
    rules::{HermesError, Rule, live::Live, macros::plain},
    step::{Step, except, is_a},
};

const MODULE: &str = "hermes_cli.goal_command";
const MOST_TURNS: i64 = 1000;

pub const RULES: &[Rule] = &[
    function!("hermes_cli.goal_command:resume_token", |call| {
        let prompt: String = call.get("prompt")?;
        token(&Live::argument(&call, "state"), &prompt).await
    }),
    function!("hermes_cli.goal_command:refresh_resume", |call| {
        let (text, token, media): (String, String, bool) =
            (call.get("text")?, call.get("token")?, call.get("media")?);
        refresh(&Live::argument(&call, "mgr"), text, &token, media).await
    }),
    Rule::plain("hermes_cli.goal_command:_english", &[], |call| {
        let (text, values): (String, Value) = (call.get("default")?, call.get("values")?);
        let values = values
            .as_object()?
            .iter()
            .map(|(name, value)| (name.clone(), crate::loose::to_text(value)));
        let values: Vec<_> = values.collect();
        let values: Vec<_> = values
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        crate::rules::Answer::of(&crate::held::fill(&text, &values))
    }),
    plain!(
        "hermes_cli.goal_command:is_subgoal_form",
        &[],
        |call, arg: String| {
            ["add", "remove", "subgoals"].contains(&first_word(&arg).0.as_str())
        }
    ),
    plain!(
        "hermes_cli.goal_command:is_goal_control",
        &[],
        |call, arg: String| {
            let (word, _) = first_word(&arg);
            is_exact(&strip(&arg).to_lowercase())
                || is_control(&word)
                || ["wait", "gate", "add", "remove"].contains(&word.as_str())
        }
    ),
    function!("hermes_cli.goal_command:dispatch_goal_command", |call| {
        let arg: String = call.get("arg")?;
        let typed = Typed {
            goals: Live::argument(&call, "mgr"),
            allow: Live::argument(&call, "authorize_gate"),
            render: Live::argument(&call, "render"),
            progress: Live::optional(&call, "progress"),
            last: call.get("last_user_message")?,
        };
        typed.run(strip(&arg)).await
    }),
];

/// The first word of a command in small letters, and the rest.
fn first_word(arg: &str) -> (String, &str) {
    let arg = strip(arg);
    let (word, rest) = arg.split_once(crate::python::is_space).unwrap_or((arg, ""));
    (word.to_lowercase(), strip(rest))
}

/// Words that are a whole command.
fn is_exact(arg: &str) -> bool {
    is_control(arg) || ["", "clear", "stop", "done"].contains(&arg)
}

/// Words that never begin the text of a goal.
fn is_control(word: &str) -> bool {
    [
        "resume", "continue", "unpause", "pause", "status", "show", "unwait", "subgoals",
    ]
    .contains(&word)
}

fn digest(text: &str) -> String {
    base16ct::lower::encode_string(&Sha256::digest(text))
}

/// Names one start of a goal and the prompt for it.
async fn token(goal: &Live<'_>, prompt: &str) -> Step<String> {
    let mut times = Vec::new();
    for name in ["created_at", "resumed_at"] {
        times.push(crate::loose::to_text(&goal.field::<Value>(name).await?));
    }
    Ok(format!(
        "{}:{}:{}",
        times.join(":"),
        prompt.chars().count(),
        digest(prompt)
    ))
}

/// Gives a waiting prompt of a goal its newest text. Without a prompt and without words of the person there is nothing
/// to send.
async fn refresh(
    goals: &Live<'_>,
    text: String,
    known: &str,
    has_files: bool,
) -> Step<Option<String>> {
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r"^\d+(?:\.\d+)?:\d+(?:\.\d+)?:([1-9][0-9]{0,8}):([a-f0-9]{64})$")
    });
    static FILES: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:@\w+:[^\n]+\n)+\n$"));
    let Some(parts) = TOKEN.captures(known) else {
        return Ok(Some(text));
    };
    let size: usize = parts[1].parse().unwrap_or(usize::MAX);
    let prompt = ends(&text, size).1;
    let before = &text[..text.len() - prompt.len()];
    if prompt.chars().count() != size || digest(prompt) != parts[2] {
        return Ok(Some(text));
    }
    if !before.is_empty() && !FILES.is_match(before) {
        return Ok(Some(text));
    }
    if let Some(goal) = goals.child("state").await?
        && goals
            .function::<String>("hermes_cli.goal_command:resume_token", (goal, prompt))
            .await?
            == known
        && let Some(prompt) = goals
            .call::<Option<String>>("next_continuation_prompt", ())
            .await?
        && !prompt.is_empty()
    {
        return Ok(Some(format!("{before}{prompt}")));
    }
    let before = before.strip_suffix("\n\n").unwrap_or(before);
    Ok(match before {
        "" => has_files.then(|| "What's in this attachment?".to_owned()),
        before => Some(before.to_owned()),
    })
}

/// The answer of the command: what the person sees, and what happens next.
#[derive(Default)]
struct Answer {
    output: String,
    prompt: Option<String>,
    kickoff: bool,
    clear_pending: Option<&'static str>,
    error: bool,
}

impl Answer {
    fn text(output: impl Into<String>) -> Self {
        Self {
            output: output.into(),
            ..Self::default()
        }
    }

    fn error(output: impl Into<String>) -> Self {
        Self {
            error: true,
            ..Self::text(output)
        }
    }
}

struct Typed<'a> {
    goals: Live<'a>,
    /// Says why the person must not add a gate, or nothing.
    allow: Live<'a>,
    render: Live<'a>,
    progress: Option<Live<'a>>,
    last: Value,
}

impl<'a> Typed<'a> {
    async fn run(&self, arg: &str) -> Step<Option<Live<'a>>> {
        let (word, rest) = first_word(arg);
        let work = self.answer(arg, &word, rest).await;
        let answer = match work {
            Ok(answer) => answer,
            Err(error) => {
                let classes = [
                    "builtins:RuntimeError",
                    "builtins:ValueError",
                    "builtins:IndexError",
                ];
                if !is_a(&self.goals, &error, &classes).await? {
                    return Err(error);
                }
                Answer::error(match word.as_str() {
                    "wait" | "gate" | "add" | "remove" => format!("/goal {word}: {}", error.text()),
                    _ => {
                        let values = json!({"error": error.text()});
                        self.words("gateway.goal.invalid", "Invalid goal: {error}", values)
                            .await?
                    }
                })
            }
        };
        let named = json!({
            "output": answer.output,
            "prompt": answer.prompt,
            "kickoff": answer.kickoff,
            "clear_pending": answer.clear_pending,
            "error": answer.error,
        });
        self.goals
            .other(&format!("{MODULE}:GoalCommandResult"))
            .make_named("", (), named)
            .await
    }

    async fn words(&self, key: &str, text: &str, values: Value) -> Step<String> {
        self.render.call_named("", (key, text), values).await
    }

    async fn status_line(&self) -> Step<String> {
        self.goals.call("status_line", ()).await
    }

    async fn answer(&self, arg: &str, word: &str, rest: &str) -> Step<Answer> {
        static COUNT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[+-]?\d+$"));
        let exact = arg.to_lowercase();
        match word {
            "--" => self.start(rest, false).await,
            _ if is_exact(&exact) => self.control(&exact, None).await,
            "resume" | "continue" | "unpause" if COUNT.is_match(rest) => {
                self.control(word, Some(rest)).await
            }
            _ if is_control(word) => {
                let mut answer = self.control(word, None).await?;
                answer.output += &format!(
                    "\n(ignored {}: a control command never sets goal text — use /goal -- <text> when the goal really \
                     starts with a control word.)",
                    quoted(rest)
                );
                Ok(answer)
            }
            "wait" => self.wait(rest).await,
            "gate" => self.gate(rest).await,
            "add" | "remove" => {
                if !self.goals.call::<bool>("has_goal", ()).await? {
                    self.control("subgoals", None).await
                } else if word == "add" {
                    self.add_subgoal(rest).await
                } else {
                    self.remove_subgoal(rest).await
                }
            }
            "draft" => self.start(rest, true).await,
            _ => self.start(arg, false).await,
        }
    }

    async fn control(&self, word: &str, turns: Option<&str>) -> Step<Answer> {
        let goals = &self.goals;
        match word {
            "" | "status" => self.status_line().await.map(Answer::text),
            "show" => {
                let contract: String = goals.call("render_contract", ()).await?;
                Ok(Answer::text(format!(
                    "{}\n{contract}",
                    self.status_line().await?
                )))
            }
            "pause" => {
                let goal = goals
                    .make_named("pause", (), json!({"reason": "user-paused"}))
                    .await?;
                let Some(goal) = goal else {
                    let text = self
                        .words("gateway.goal.no_goal_set", "No goal set.", json!({}))
                        .await?;
                    return Ok(Answer::text(text));
                };
                let values = json!({"goal": goal.field::<Value>("goal").await?});
                let text = self
                    .words("gateway.goal.paused", "⏸ Goal paused: {goal}", values)
                    .await?;
                Ok(Answer {
                    clear_pending: Some("pause"),
                    ..Answer::text(text)
                })
            }
            "resume" | "continue" | "unpause" => self.resume(turns).await,
            "unwait" => {
                let is_cleared: bool = goals.call("stop_waiting", ()).await?;
                let done = "▶ Wait barrier cleared — goal loop resumes.";
                Ok(Answer::text(if is_cleared {
                    done
                } else {
                    "No wait barrier set."
                }))
            }
            "subgoals" => {
                if !goals.call::<bool>("has_goal", ()).await? {
                    let none = "No active goal. Set one with /goal <text>.";
                    return self
                        .words("gateway.subgoal.no_goal", none, json!({}))
                        .await
                        .map(Answer::text);
                }
                let line = self.status_line().await?;
                let subgoals: String = goals.call("render_subgoals", ()).await?;
                Ok(Answer::text(format!("{line}\n{subgoals}")))
            }
            _ => {
                let had: bool = goals.call("has_goal", ()).await?;
                goals.call::<Value>("clear", ()).await?;
                let (key, text) = if had {
                    ("gateway.goal_cleared", "✓ Goal cleared.")
                } else {
                    ("gateway.no_active_goal", "No active goal.")
                };
                let text = self.words(key, text, json!({})).await?;
                Ok(Answer {
                    clear_pending: Some("clear"),
                    ..Answer::text(text)
                })
            }
        }
    }

    async fn resume(&self, turns: Option<&str>) -> Step<Answer> {
        let turns = turns.map(|turns| integer(turns).unwrap_or(i64::MAX));
        if turns.is_some_and(|turns| !(1..=MOST_TURNS).contains(&turns)) {
            let text = "/goal continue: N must be 1-{max} turns.";
            let text = self
                .words(
                    "gateway.goal.continue_range",
                    text,
                    json!({"max": MOST_TURNS}),
                )
                .await?;
            return Ok(Answer::error(text));
        }
        let Some(goal) = self
            .goals
            .make_named("resume", (), json!({"max_turns": turns}))
            .await?
        else {
            return self
                .words("gateway.goal.no_resume", "No goal to resume.", json!({}))
                .await
                .map(Answer::text);
        };
        let goal = Held::<Goal>::read(goal).await?.now;
        let resumed = self
            .words(
                "gateway.goal.resumed",
                "▶ Goal resumed: {goal}",
                json!({"goal": goal.goal}),
            )
            .await?;
        let values = json!({"turns": goal.max_turns - goal.turns_used});
        let budget = "{turns} more turns before it pauses again.";
        let budget = self
            .words("gateway.goal.round_budget", budget, values)
            .await?;
        let prompt = self.goals.call("next_continuation_prompt", ()).await?;
        Ok(Answer {
            prompt,
            ..Answer::text(format!("{resumed}\n{budget}"))
        })
    }

    async fn wait(&self, arg: &str) -> Step<Answer> {
        if arg.is_empty() {
            return Ok(Answer::error("Usage: /goal wait <pid> [reason]"));
        }
        let (number, reason) = arg.split_once(crate::python::is_space).unwrap_or((arg, ""));
        let Some(number) = integer(number) else {
            return Ok(Answer::error(
                "/goal wait: <pid> must be an integer process id.",
            ));
        };
        let reason = strip(reason);
        self.goals
            .make_named("wait_on", [number], json!({"reason": reason}))
            .await?;
        let more = if reason.is_empty() {
            String::new()
        } else {
            format!(" ({reason})")
        };
        Ok(Answer::text(format!(
            "⏳ Goal parked on pid {number}{more}. Loop pauses until it exits."
        )))
    }

    async fn gate(&self, arg: &str) -> Step<Answer> {
        if arg.is_empty() || arg.to_lowercase() == "list" {
            return self
                .goals
                .call::<String>("render_gates", ())
                .await
                .map(Answer::text);
        }
        let (word, rest) = first_word(arg);
        let is_known = match word.as_str() {
            "add" | "remove" | "rm" => !rest.is_empty(),
            "clear" => rest.is_empty(),
            _ => false,
        };
        if !is_known {
            let usage =
                "Usage: /goal gate [list | add [--freeze <path>] <command> | remove <N> | clear]";
            return Ok(Answer::error(usage));
        }
        // A gate runs a command later without a question, so not everyone may add one.
        if word == "add"
            && let Some(why) = self
                .allow
                .call::<Option<String>>("", ())
                .await?
                .filter(|why| !why.is_empty())
        {
            return Ok(Answer::error(why));
        }
        let work = async {
            match word.as_str() {
                "add" => self.add_gate(rest).await,
                "clear" => {
                    let count: usize = self.goals.call("clear_gates", ()).await?;
                    Ok(format!("✓ Cleared {count} gate{}.", plural(count)))
                }
                _ => {
                    let command: String = self.goals.call("remove_gate", [number(rest)?]).await?;
                    Ok(format!("✓ Gate removed: $ {command}"))
                }
            }
        };
        match work.await {
            Ok(text) => Ok(Answer::text(text)),
            Err(error) => {
                let classes = [
                    "builtins:RuntimeError",
                    "builtins:ValueError",
                    "builtins:IndexError",
                ];
                if !is_a(&self.goals, &error, &classes).await? {
                    return Err(error);
                }
                let word = if word == "rm" { "remove" } else { &word };
                Ok(Answer::error(format!(
                    "/goal gate {word}: {}",
                    error.text()
                )))
            }
        }
    }

    async fn add_gate(&self, arg: &str) -> Step<String> {
        static FREEZE: LazyLock<Regex> =
            LazyLock::new(|| pattern(r#"^--freeze(?:=|\s+)(?:"([^"]*)"|'([^']*)'|(\S+))\s*"#));
        let (mut paths, mut rest) = (Vec::new(), arg);
        while let Some(found) = FREEZE.captures(rest) {
            let quoted = found
                .get(1)
                .or_else(|| found.get(2))
                .map(|path| path.as_str());
            let given: Vec<_> = match (quoted, found.get(3)) {
                (Some(path), _) => vec![path],
                (None, Some(paths)) => paths.as_str().split(',').collect(),
                (None, None) => Vec::new(),
            };
            if given.contains(&"") {
                return Err(HermesError::new(
                    "builtins:ValueError",
                    "--freeze needs a path",
                ));
            }
            paths.extend(given.into_iter().map(str::to_owned));
            rest = &rest[found[0].len()..];
        }
        let named = if paths.is_empty() {
            json!({})
        } else {
            json!({"freeze": paths})
        };
        let gate = self.goals.part_of_named("add_gate", [rest], named).await?;
        let (command, retries): (String, i64) = (
            gate.field("command").await?,
            gate.field("max_retries").await?,
        );
        let seconds: i64 = gate.field("timeout_seconds").await?;
        let frozen = if paths.is_empty() {
            String::new()
        } else {
            let frozen: Vec<String> = gate
                .function("builtins:list", [gate.part("frozen").await?])
                .await?;
            format!(
                " Frozen: {} (any edit to them fails the gate).",
                frozen.join(", ")
            )
        };
        Ok(format!(
            "⚿ Gate added: $ {command} ({retries} retries, {seconds}s timeout). It must pass before the goal can \
             complete.{frozen}"
        ))
    }

    async fn add_subgoal(&self, arg: &str) -> Step<Answer> {
        if arg.is_empty() {
            let usage = "Usage: /goal add <criterion> (use /goal -- <text> for a goal that starts with 'add')";
            return Ok(Answer::error(usage));
        }
        let text: String = self.goals.call("add_subgoal", [arg]).await?;
        let count = self.goals.part("state.subgoals").await?.length().await?;
        let values = json!({"index": count, "text": text});
        self.words(
            "gateway.subgoal.added",
            "✓ Added subgoal {index}: {text}",
            values,
        )
        .await
        .map(Answer::text)
    }

    async fn remove_subgoal(&self, arg: &str) -> Step<Answer> {
        if arg.to_lowercase() == "all" {
            let count: usize = self.goals.call("clear_subgoals", ()).await?;
            let (key, text) = match count {
                0 => ("gateway.subgoal.none_to_clear", "No subgoals to clear."),
                1 => ("gateway.subgoal.cleared_one", "✓ Cleared {count} subgoal."),
                _ => (
                    "gateway.subgoal.cleared_other",
                    "✓ Cleared {count} subgoals.",
                ),
            };
            let values = if count == 0 {
                json!({})
            } else {
                json!({"count": count})
            };
            return self.words(key, text, values).await.map(Answer::text);
        }
        let Some(number) = integer(arg) else {
            let usage = "Usage: /goal remove <N|all> (N is the 1-based subgoal number from /goal subgoals; use /goal \
                         -- <text> for a goal that starts with 'remove')";
            return Ok(Answer::error(usage));
        };
        let removed: Value = self.goals.call("remove_subgoal", [number]).await?;
        let values = json!({"index": number, "text": removed});
        self.words(
            "gateway.subgoal.removed",
            "✓ Removed subgoal {index}: {text}",
            values,
        )
        .await
        .map(Answer::text)
    }

    /// Sets a goal. With `/goal draft` a model writes its contract first.
    async fn start(&self, arg: &str, is_draft: bool) -> Step<Answer> {
        let goals = &self.goals;
        let (headline, contract) = if is_draft {
            if arg.is_empty() {
                return Ok(Answer::error(
                    "Usage: /goal draft <objective in plain language>",
                ));
            }
            if let Some(progress) = &self.progress {
                progress
                    .call::<Value>("", ["Drafting completion contract…"])
                    .await?;
            }
            let contract = goals
                .other("hermes_cli.goals:draft_contract")
                .make("", [arg])
                .await;
            let contract = match except(contract)? {
                Ok(contract) => contract,
                Err(error) => {
                    let log = goals.other(&format!("{MODULE}:logger"));
                    log.call::<()>("debug", ("goal draft failed: %s", error.text()))
                        .await?;
                    None
                }
            };
            (arg.to_owned(), contract)
        } else {
            let parsed = goals
                .other("hermes_cli.goals:parse_contract")
                .part_of("", [arg])
                .await?;
            let headline: String = parsed.value(0).await?;
            let contract = parsed.item(1).await?;
            let is_empty = match &contract {
                Some(contract) => contract.call("is_empty", ()).await?,
                None => true,
            };
            (headline, contract.filter(|_| !is_empty))
        };
        let before: String = if goals.call("has_goal", ()).await? {
            goals.field("state.goal").await?
        } else {
            String::new()
        };
        let headline = if headline.is_empty() { arg } else { &headline };
        let goal = goals
            .part_of_named("set", [headline], json!({"contract": contract}))
            .await?;
        let goal = Held::<Goal>::read(goal).await?.now;
        let values = json!({"budget": goal.max_turns, "goal": goal.goal});
        let text = "⊙ Goal set ({budget}-turn budget): {goal}";
        let mut output = self.words("gateway.goal.set", text, values).await?;
        if !before.is_empty() && before != goal.goal {
            output += &format!("\n(replaced the previous goal)\n  was: {before}");
        }
        let block = goal.contract().map(Contract::block);
        if let Some(block) = &block {
            let label = if is_draft {
                "Drafted completion contract:"
            } else {
                "Completion contract:"
            };
            output += &format!("\n{label}\n{block}");
        }
        output += match (is_draft, block.is_some()) {
            (true, true) => {
                "\nTighten any field by re-setting the goal with inline lines (e.g. verify: <command>), then /goal \
                 resume. Use /goal show to review."
            }
            (true, false) => {
                "\nCouldn't draft a contract (aux model unavailable) — running as a free-form goal. The per-turn judge \
                 still applies."
            }
            (false, _) => "",
        };
        if !is_draft {
            let against = if block.is_some() {
                " against the contract above"
            } else {
                ""
            };
            output += &format!(
                "\nAfter each turn, a judge model checks if the goal is done{against}. Hermes keeps working until it \
                 is, you pause/clear it, or the budget is exhausted. Use /goal status, /goal show, /goal pause, /goal \
                 resume, /goal clear."
            );
        }
        let prompt = goals
            .function("hermes_cli.goals:goal_kick_prompt", (goal.goal, &self.last))
            .await?;
        Ok(Answer {
            prompt,
            kickoff: true,
            ..Answer::text(output)
        })
    }
}

/// `int(text)`, with the error of Python.
fn number(text: &str) -> Step<i64> {
    integer(text).ok_or_else(|| {
        let text = format!("invalid literal for int() with base 10: {}", quoted(text));
        HermesError::new("builtins:ValueError", text)
    })
}
