//! The judge: a model that says after each turn whether the goal is reached.

use ferrmes_commands::function;
use serde_json::{Map, Value, json};

use super::{Contract, Goal, MANAGER, extra_criteria, numbered, progress};
use crate::{
    held::{Held, fill, float, int},
    loose::{dict, text, to_text},
    python::{first_letters, parse, quoted, strip, words},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::plain,
        values::{Record, Tuple, is_true},
    },
    step::{Step, except, is_a},
};

const MOST_LETTERS: usize = 4000;
const SEEN: &str =
    "[Goal set] Continue with the goal you were just given; there is no need to re-read it.";

pub const RULES: &[Rule] = &[
    plain!(
        "hermes_cli.goals.manager:_truncate",
        &[],
        |call, text: Option<String>, limit: usize| { cut(&text.unwrap_or_default(), limit) }
    ),
    function!("hermes_cli.goals.manager:_pid_alive", |call| {
        let number: Value = call.get("pid")?;
        is_running(&Live::name(&call, "gateway.status:_pid_exists"), &number).await
    }),
    function!("hermes_cli.goals.manager:_session_waiting", |call| {
        let id: Option<String> = call.get("session_id")?;
        let programs = Live::name(&call, "terminal_backends.process_registry:process_registry");
        async {
            let Some(id) = id.filter(|id| !id.is_empty()) else {
                return Ok(false);
            };
            let waits = except(programs.call::<Value>("is_session_waiting", [id]).await)?;
            Ok(waits.is_ok_and(|waits| is_true(&waits)))
        }
        .await
    }),
    function!("hermes_cli.goals.manager:_goal_judge_setting", |call| {
        let (key, default): (String, Value) = (call.get("key")?, call.get("default")?);
        let is_whole = default.is_i64();
        setting(
            &Live::name(&call, "hermes_cli.config:load_config"),
            &key,
            default,
            is_whole,
        )
        .await
    }),
    function!("hermes_cli.goals.manager:_goal_judge_max_tokens", |call| {
        let near = Live::name(&call, "hermes_cli.config:load_config");
        async {
            let default = own(&near, "DEFAULT_JUDGE_MAX_TOKENS").field("").await?;
            setting(&near, "max_tokens", default, true).await
        }
        .await
    }),
    function!("hermes_cli.goals.manager:_goal_judge_timeout", |call| {
        let near = Live::name(&call, "hermes_cli.config:load_config");
        async {
            let default = own(&near, "DEFAULT_JUDGE_TIMEOUT").field("").await?;
            setting(&near, "timeout", default, false).await
        }
        .await
    }),
    plain!(
        "hermes_cli.goals.manager:_extract_json_object",
        &[],
        |call, raw: Option<String>| { object_in(&raw.unwrap_or_default()) }
    ),
    plain!(
        "hermes_cli.goals.manager:_parse_judge_response",
        &[],
        |call, raw: Option<String>| {
            let answer = Verdict::of(&raw.unwrap_or_default());
            Tuple {
                items: (answer.word, answer.reason, answer.is_unclear, answer.wait),
            }
        }
    ),
    function!("hermes_cli.goals.manager:_call_goal_judge_llm", |call| {
        let (system, user, limit): (String, String, Value) = (
            call.get("system_prompt")?,
            call.get("user_prompt")?,
            call.get("timeout")?,
        );
        ask(&Live::argument(&call, "call_llm"), &system, &user, limit).await
    }),
    function!("hermes_cli.goals.manager:judge_goal", |call| {
        let question = Question {
            goal: call.get("goal")?,
            response: call.get("last_response")?,
            limit: call.get("timeout")?,
            subgoals: call
                .get::<Option<Vec<Option<String>>>>("subgoals")?
                .unwrap_or_default(),
            contract: call.get("contract")?,
        };
        let near = Live::name(&call, "agent.auxiliary_client:call_llm");
        question
            .judge(&near, Live::optional(&call, "progress_state"))
            .await
    }),
    function!(
        "hermes_cli.goals.manager:count_active_delegations",
        |call| {
            let id: Value = call.get("session_id")?;
            let count = Live::name(&call, "agent.subagents.background:owed_result_count");
            async {
                if !is_true(&id) {
                    return Ok(json!(0));
                }
                let named = json!({"parent_session_id": to_text(&id)});
                except(count.call_named::<Value>("", (), named).await)
                    .map(|count| count.unwrap_or_else(|_| json!(0)))
            }
            .await
        }
    ),
    plain!(
        "hermes_cli.goals.manager:goal_kick_prompt",
        &[],
        |call, goal: String, last_user_message: Value| { first_prompt(&goal, &last_user_message) }
    ),
    plain!(
        "hermes_cli.goals.manager:last_user_message_content",
        &[],
        |call, history: Option<Vec<Value>>| { last_message(&history.unwrap_or_default()) }
    ),
    function!(
        "hermes_cli.goals.manager:last_user_message_from_db",
        |call| {
            let id: Value = call.get("session_id")?;
            let near = Live::name(&call, "persistence.conversation.messages:TranscriptRead");
            async {
                if !is_true(&id) {
                    return Ok(json!(""));
                }
                except(stored_message(&near, to_text(&id)).await)
                    .map(|message| message.unwrap_or_else(|_| json!("")))
            }
            .await
        }
    ),
    function!(
        "hermes_cli.goals.manager:gather_background_processes",
        |call| {
            let (task, owner): (Value, Value) = (call.get("task_id")?, call.get("owner_task_id")?);
            let programs = Live::name(&call, "terminal_backends.process_registry:process_registry");
            running(&programs, task, &owner).await
        }
    ),
    function!("hermes_cli.goals.manager:draft_contract", |call| {
        let (objective, limit): (Option<String>, Value) =
            (call.get("objective")?, call.get("timeout")?);
        draft(
            &Live::name(&call, "agent.auxiliary_client:call_llm"),
            &objective.unwrap_or_default(),
            limit,
        )
        .await
    }),
];

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{MANAGER}:{name}"))
}

async fn info(near: &Live<'_>, text: &str, value: impl Into<Value>) -> Step<()> {
    own(near, "logger").call("info", (text, value.into())).await
}

fn cut(text: &str, limit: usize) -> String {
    let short = first_letters(text, limit);
    if short.len() == text.len() {
        text.to_owned()
    } else {
        format!("{short}… [truncated]")
    }
}

/// Whether a program with this number runs.
async fn is_running(find: &Live<'_>, number: &Value) -> Step<bool> {
    if !is_true(number) || crate::python::number(number).is_some_and(|number| number <= 0.0) {
        return Ok(false);
    }
    let Some(number) = crate::python::whole_number(number) else {
        return Ok(false);
    };
    if let Ok(runs) = except(find.call::<Value>("", [number]).await)? {
        return Ok(is_true(&runs));
    }
    let other = find.function::<Value>("psutil:pid_exists", [number]).await;
    Ok(except(other)?.is_ok_and(|runs| is_true(&runs)))
}

/// A positive number in `auxiliary.goal_judge` of the settings, or the usual one.
async fn setting(load: &Live<'_>, key: &str, default: Value, is_whole: bool) -> Step<Value> {
    let config = except(load.call::<Value>("", ()).await)?.unwrap_or_default();
    let known = config
        .get("auxiliary")
        .and_then(|config| config.get("goal_judge"))
        .and_then(|judge| judge.get(key));
    let number: Option<Value> = if is_whole {
        int(known).ok().filter(|number| *number > 0).map(Into::into)
    } else {
        float(known)
            .ok()
            .filter(|number| *number > 0.0)
            .map(Into::into)
    };
    Ok(number.unwrap_or(default))
}

/// The first JSON object in an answer of a model.
pub(super) fn object_in(raw: &str) -> Option<Map<String, Value>> {
    let mut text = strip(raw);
    if text.starts_with("```") {
        text = text.trim_matches('`');
        text = text.split_once('\n').map_or(text, |(_, rest)| rest);
    }
    let value = parse(text).ok().or_else(|| {
        let start = text.find('{')?;
        let end = text[start..].find('}')? + start;
        parse(&text[start..=end]).ok()
    });
    match value {
        Some(Value::Object(object)) if !raw.is_empty() => Some(object),
        _ => None,
    }
}

/// What the judge said.
struct Verdict {
    word: String,
    reason: String,
    /// The answer was not JSON.
    is_unclear: bool,
    wait: Option<Value>,
}

impl Verdict {
    fn new(word: &str, reason: impl Into<String>) -> Self {
        Self {
            word: word.to_owned(),
            reason: reason.into(),
            is_unclear: false,
            wait: None,
        }
    }

    /// Reads the answer. What Rust cannot read lets the agent go on.
    fn of(raw: &str) -> Self {
        let unclear = |reason: String| Self {
            is_unclear: true,
            ..Self::new("continue", reason)
        };
        if raw.is_empty() {
            return unclear("judge returned empty response".to_owned());
        }
        let Some(data) = object_in(raw) else {
            return unclear(format!(
                "judge reply was not JSON: {}",
                quoted(&cut(raw, 200))
            ));
        };
        let reason = data.get("reason").map_or_default(text);
        let reason = match strip(&reason) {
            "" => "no reason provided",
            reason => reason,
        };
        let word = match (
            data.get("verdict").and_then(Value::as_str),
            data.get("done"),
        ) {
            (Some(word), _) => strip(word).to_lowercase().replace(['-', ' '], "_"),
            (None, Some(Value::String(done))) => {
                let is_done =
                    ["true", "yes", "1", "done"].contains(&strip(done).to_lowercase().as_str());
                if is_done { "done" } else { "continue" }.to_owned()
            }
            (None, Some(done)) if is_true(done) => "done".to_owned(),
            (None, _) => "continue".to_owned(),
        };
        match word.as_str() {
            "done" | "blocked" | "needs_user" | "needs_external" => Self::new(&word, reason),
            "wait" => {
                let times = ["wait_for_seconds", "seconds", "wait_seconds"].into_iter();
                let mut times =
                    times.filter_map(|name| int(data.get(name)).ok().filter(|time| *time > 0));
                match times.next() {
                    Some(time) => Self {
                        wait: Some(json!({"seconds": time})),
                        ..Self::new("wait", reason)
                    },
                    None => Self::new(
                        "continue",
                        format!("{reason} (wait verdict had no target — continuing)"),
                    ),
                }
            }
            _ => Self::new("continue", reason),
        }
    }

    fn tuple(self, is_offline: bool) -> Judged {
        Tuple {
            items: (
                self.word,
                self.reason,
                self.is_unclear,
                self.wait,
                is_offline,
            ),
        }
    }
}

/// The word of the judge, the reason, whether the answer was no JSON, how long to wait, and whether no model answered.
pub(super) type Judged = Tuple<(String, String, bool, Option<Value>, bool)>;

/// Asks the model that the settings name for the judge.
async fn ask(model: &Live<'_>, system: &str, user: &str, limit: Value) -> Step<String> {
    let tokens: Value = model
        .function("hermes_cli.goals.manager:_goal_judge_max_tokens", ())
        .await?;
    let named = json!({
        "task": "goal_judge",
        "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
        "temperature": 0,
        "max_tokens": tokens,
        "timeout": limit,
    });
    let answer = model.part_of_named("", (), named).await?;
    let text = async {
        let first = answer.part_of("choices.__getitem__", [0]).await?;
        first.field::<Option<String>>("message.content").await
    };
    Ok(except(text.await)?.ok().flatten().unwrap_or_default())
}

/// What the judge must decide.
struct Question {
    goal: String,
    response: String,
    limit: Value,
    subgoals: Vec<Option<String>>,
    contract: Option<Record<Contract>>,
}

impl Question {
    async fn judge(self, near: &Live<'_>, progress_of: Option<Live<'_>>) -> Step<Judged> {
        if strip(&self.goal).is_empty() {
            return Ok(Verdict::new("skipped", "empty goal").tuple(false));
        }
        if strip(&self.response).is_empty() {
            return Ok(
                Verdict::new("continue", "empty response (nothing to evaluate)").tuple(false),
            );
        }
        let limit = match &self.limit {
            Value::Null => own(near, "_goal_judge_timeout").call("", ()).await?,
            limit => limit.clone(),
        };
        let mut progress_of = match progress_of {
            Some(goal) => Some(Held::<Goal>::read(goal).await?),
            None => None,
        };
        let mut prompt = self.prompt(near, progress_of.is_some()).await?;
        let mut system: String = own(near, "JUDGE_SYSTEM_PROMPT").field("").await?;
        if let Some(goal) = &progress_of {
            let policy: String = own(near, "_JUDGE_POLICY").field("").await?;
            let rules: String = own(near, "PROGRESS_RULES").field("").await?;
            system = policy + &rules;
            prompt += &progress::prompt(&goal.now);
        }
        let raw = own(near, "_call_goal_judge_llm")
            .call::<String>("", (near, system, prompt, limit))
            .await;
        let raw = match except(raw)? {
            Ok(raw) => raw,
            Err(error) => return failed(near, &error).await,
        };
        let answer = Verdict::of(&raw);
        if let Some(goal) = progress_of.as_mut().filter(|_| !answer.is_unclear) {
            let report = progress::excerpt(&self.response, MOST_LETTERS);
            progress::reconcile(&mut goal.now, &report, &object_in(&raw).unwrap_or_default());
            goal.write().await?;
        }
        let wait = answer
            .wait
            .as_ref()
            .map_or_default(|wait| format!(" wait={}", to_text(wait)));
        let text = "goal judge: verdict=%s reason=%s%s";
        let line = (text, &answer.word, cut(&answer.reason, 120), wait);
        own(near, "logger").call::<()>("info", line).await?;
        Ok(answer.tuple(false))
    }

    async fn prompt(&self, near: &Live<'_>, has_numbers: bool) -> Step<String> {
        let subgoals = self
            .subgoals
            .iter()
            .flatten()
            .map(|text| strip(text).to_owned());
        let subgoals: Vec<_> = subgoals.filter(|text| !text.is_empty()).collect();
        let goal = cut(&self.goal, 2000);
        let mut response = progress::excerpt(&self.response, MOST_LETTERS);
        if has_numbers {
            response = progress::numbered(&response);
        }
        let now = local_time(near).await?;
        let contract = self.contract.as_ref().map(|contract| &contract.fields);
        let (template, name, block) = match contract.filter(|contract| !contract.is_empty()) {
            Some(contract) => {
                let mut block = contract.block();
                if !subgoals.is_empty() {
                    block = format!("{block}\n{}", extra_criteria(&subgoals));
                }
                (
                    "JUDGE_USER_PROMPT_WITH_CONTRACT_TEMPLATE",
                    "contract_block",
                    cut(&block, 2500),
                )
            }
            None if !subgoals.is_empty() => (
                "JUDGE_USER_PROMPT_WITH_SUBGOALS_TEMPLATE",
                "subgoals_block",
                cut(&numbered(&subgoals), 2000),
            ),
            None => ("JUDGE_USER_PROMPT_TEMPLATE", "", String::new()),
        };
        let template: String = own(near, template).field("").await?;
        let values = [
            ("goal", goal.as_str()),
            ("response", &response),
            ("current_time", &now),
            (name, &block),
        ];
        Ok(fill(&template, &values))
    }
}

async fn local_time(near: &Live<'_>) -> Step<String> {
    let zone = near.other("datetime:UTC");
    let now = own(near, "datetime")
        .part_of_named("now", (), json!({"tz": zone}))
        .await?;
    let now = now.part_of("astimezone", ()).await?;
    near.function("hermes_time:safe_strftime", (now, "%Y-%m-%d %H:%M:%S %Z"))
        .await
}

/// Without an answer of the judge the agent goes on.
async fn failed(near: &Live<'_>, error: &HermesError) -> Step<Judged> {
    let class = "agent.auxiliary_unavailable:AuxiliaryClientUnavailable";
    if is_a(near, error, &[class]).await? {
        let text = "goal judge: auxiliary client unavailable (%s) — falling through to continue";
        info(near, text, error.text()).await?;
        let reason = format!("goal_judge auxiliary client unavailable: {}", error.text());
        return Ok(Verdict::new("continue", reason).tuple(true));
    }
    info(
        near,
        "goal judge: API call failed (%s) — falling through to continue",
        error.text(),
    )
    .await?;
    Ok(Verdict::new("continue", format!("judge error: {}", error.class_name())).tuple(true))
}

/// The first prompt for a goal. If the last message of the person is the goal itself, a short note is enough.
pub(super) fn first_prompt(goal: &str, last: &Value) -> String {
    let last = match last.as_array() {
        Some(parts) => {
            let parts = parts.iter().filter_map(dict);
            let texts = parts.map(|part| part.get("text").map_or_default(to_text));
            texts.collect::<Vec<_>>().join(" ")
        }
        None => text(last),
    };
    let short = |text: &str| words(text).collect::<Vec<_>>().join(" ");
    let (known, last) = (short(goal), short(&last));
    let count = known.chars().count();
    // Four parts of five of the message must be the goal.
    if count >= 400 && last.contains(&known) && count * 5 >= last.chars().count() * 4 {
        SEEN.to_owned()
    } else {
        goal.to_owned()
    }
}

pub(super) fn last_message(history: &[Value]) -> Value {
    let mut messages = history.iter().rev().filter_map(dict);
    let last = messages.find(|message| message.get("role").is_some_and(|role| role == "user"));
    last.map_or_else(
        || json!(""),
        |message| message.get("content").cloned().unwrap_or_default(),
    )
}

async fn stored_message(read: &Live<'_>, id: String) -> Step<Value> {
    let Some(store) = super::store::shared(read).await? else {
        return Ok(json!(""));
    };
    let last = read
        .part_of_named("", (), json!({"limit": 20, "latest": true}))
        .await?;
    let mut rows = Vec::new();
    for row in store
        .part_of("messages.read_transcript", (id, last))
        .await?
        .items()
        .await?
    {
        rows.push(row.call::<Value>("as_wire_row", ()).await?);
    }
    Ok(last_message(&rows))
}

/// The programs that run in the background, of one task or of one owner.
async fn running(programs: &Live<'_>, task: Value, owner: &Value) -> Step<Vec<Value>> {
    let known = programs
        .call_named::<Option<Vec<Value>>>("list_sessions", (), json!({"task_id": task}))
        .await;
    let known = match except(known)? {
        Ok(known) => known.unwrap_or_default(),
        Err(error) => {
            let line = ("gather_background_processes failed: %s", error.text());
            own(programs, "logger").call::<()>("debug", line).await?;
            Vec::new()
        }
    };
    let owner = is_true(owner).then(|| to_text(owner));
    let runs = known.into_iter().filter(|program| {
        let Some(program) = dict(program) else {
            return false;
        };
        let field = |name| program.get(name).filter(|value| is_true(value));
        let of = field("owner_task_id")
            .or_else(|| field("task_id"))
            .map_or_default(to_text);
        program
            .get("status")
            .is_none_or(|status| status != "exited")
            && owner.as_ref().is_none_or(|owner| of == *owner)
    });
    Ok(runs.collect())
}

/// Lets the model write a contract for a goal in plain words.
async fn draft(model: &Live<'_>, objective: &str, limit: Value) -> Step<Option<Record<Contract>>> {
    let objective = strip(objective);
    if objective.is_empty() {
        return Ok(None);
    }
    let limit = match limit {
        Value::Null => own(model, "_goal_judge_timeout").call("", ()).await?,
        limit => limit,
    };
    let system: String = own(model, "DRAFT_CONTRACT_SYSTEM_PROMPT").field("").await?;
    let user = format!("Objective:\n{}", cut(objective, 4000));
    let raw = own(model, "_call_goal_judge_llm")
        .call::<String>("", (model, system, user, limit))
        .await;
    let raw = match except(raw)? {
        Ok(raw) => raw,
        Err(error) => {
            info(model, "goal draft: API call failed (%s)", error.text()).await?;
            return Ok(None);
        }
    };
    let Some(data) = object_in(&raw) else {
        let line = ("goal draft: reply was not JSON: %r", cut(&raw, 200));
        own(model, "logger").call::<()>("debug", line).await?;
        return Ok(None);
    };
    let contract = Contract::from(&data.into());
    Ok((!contract.is_empty()).then(|| contract.record()))
}
