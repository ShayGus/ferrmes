//! The goal of a chat, which stays until the agent reached it: `hermes_cli.goals`.

pub mod command;
pub mod gates;
pub mod judge;
pub mod manager;
pub mod progress;
pub mod store;

use ferrmes_commands::function;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    held::{as_dict, fields, fill, float, int},
    loose::{dict, text, to_text},
    python::{json_dumps_utf8, strip},
    rules::{
        Rule,
        live::Live,
        macros::plain,
        values::{Record, Tuple, is_true},
    },
    step::Step,
};

use manager::judged_dict;

const MANAGER: &str = "hermes_cli.goals.manager";
const MAX_TURNS: i64 = 250;
const GATE_TIMEOUT: i64 = 300;
const GATE_RETRIES: i64 = 3;

pub const RECORDS: &[Rule] = &[
    Rule::plain(
        "hermes_cli.goals.manager:GoalContract.is_empty",
        &[],
        |call| {
            let contract: Record<Contract> = call.get("self")?;
            crate::rules::Answer::of(&contract.fields.is_empty())
        },
    ),
    Rule::plain(
        "hermes_cli.goals.manager:GoalContract.to_dict",
        &[],
        |call| {
            let contract: Record<Contract> = call.get("self")?;
            crate::rules::Answer::of(&contract.fields)
        },
    ),
    Rule::plain(
        "hermes_cli.goals.manager:GoalContract.render_block",
        &[],
        |call| {
            let contract: Record<Contract> = call.get("self")?;
            crate::rules::Answer::of(&contract.fields.block())
        },
    ),
    function!("hermes_cli.goals.manager:GoalContract.from_dict", |call| {
        let data: Value = call.get("data")?;
        let class = Live::argument(&call, "cls");
        class.make_named("", (), json!(Contract::from(&data))).await
    }),
    plain!(
        "hermes_cli.goals.manager:parse_contract",
        &[],
        |call, text: Option<String>| {
            let (headline, contract) = Contract::parse(&text.unwrap_or_default());
            Tuple {
                items: (headline, contract.record()),
            }
        }
    ),
    plain!(
        "hermes_cli.goals.manager:_render_extra_criteria",
        &[],
        |call, subgoals: Vec<String>| { extra_criteria(&subgoals) }
    ),
    function!("hermes_cli.goals.manager:GoalGate.failure_prompt", |call| {
        let goal: Value = call.get("goal")?;
        let gate: Record<Gate> = call.get("self")?;
        gate.fields
            .failure(&Live::argument(&call, "self"), &to_text(&goal))
            .await
    }),
    function!("hermes_cli.goals.manager:GoalGate.to_dict", |call| {
        fields(&Live::argument(&call, "self")).await.map(as_dict)
    }),
    function!("hermes_cli.goals.manager:GoalGate.from_dict", |call| {
        let data: Value = call.get("data")?;
        let class = Live::argument(&call, "cls");
        async { class.make_named("", (), json!(Gate::from(&data)?)).await }.await
    }),
    Rule::plain(
        "hermes_cli.goals.manager:GoalState.accepts_reply_at",
        &[],
        |call| {
            let (goal, at): (Record<Map<String, Value>>, Value) =
                (call.get("self")?, call.get("submitted_at")?);
            let since = goal
                .fields
                .get("blocker_since")
                .and_then(Value::as_f64)
                .unwrap_or_default();
            crate::rules::Answer::of(&(since != 0.0 && at.as_f64().is_some_and(|at| at > since)))
        },
    ),
    Rule::plain(
        "hermes_cli.goals.manager:GoalState.display_subgoals",
        &[],
        |call| {
            let goal: Record<Goal> = call.get("self")?;
            crate::rules::Answer::of(&goal.fields.shown_subgoals())
        },
    ),
    Rule::plain(
        "hermes_cli.goals.manager:GoalState.render_subgoals_block",
        &[],
        |call| {
            let goal: Record<Goal> = call.get("self")?;
            crate::rules::Answer::of(&goal.fields.subgoals_block())
        },
    ),
    Rule::plain(
        "hermes_cli.goals.manager:GoalState.has_contract",
        &[],
        |call| {
            let goal: Record<Goal> = call.get("self")?;
            crate::rules::Answer::of(&goal.fields.has_contract())
        },
    ),
    function!("hermes_cli.goals.manager:GoalState.to_json", |call| {
        to_json(&Live::argument(&call, "self")).await
    }),
    function!("hermes_cli.goals.manager:GoalState.from_json", |call| {
        let raw: String = call.get("raw")?;
        from_json(&Live::argument(&call, "cls"), raw).await
    }),
    function!("hermes_cli.goals.manager:GoalState.clear_wait", |call| {
        let goal = Live::argument(&call, "self");
        async {
            let mut goal = crate::held::Held::<Goal>::read(goal).await?;
            goal.now.clear_wait();
            goal.write().await
        }
        .await
    }),
];

/// What a goal must give, how to prove it, and when to stop.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Contract {
    outcome: String,
    verification: String,
    constraints: String,
    boundaries: String,
    stop_when: String,
}

impl Contract {
    fn parts(&self) -> [(&str, &str); 5] {
        [
            ("Outcome", &self.outcome),
            ("Verification", &self.verification),
            ("Constraints", &self.constraints),
            ("Boundaries", &self.boundaries),
            ("Stop when blocked", &self.stop_when),
        ]
    }

    pub fn is_empty(&self) -> bool {
        self.parts().iter().all(|(_, text)| strip(text).is_empty())
    }

    pub fn block(&self) -> String {
        let parts = self
            .parts()
            .into_iter()
            .filter(|(_, text)| !strip(text).is_empty());
        let lines: Vec<_> = parts
            .map(|(label, text)| format!("- {label}: {}", strip(text)))
            .collect();
        lines.join("\n")
    }

    fn from(data: &Value) -> Self {
        let field = |name| {
            dict(data)
                .and_then(|data| data.get(name))
                .map_or_default(text)
        };
        let field = |name| strip(&field(name)).to_owned();
        Self {
            outcome: field("outcome"),
            verification: field("verification"),
            constraints: field("constraints"),
            boundaries: field("boundaries"),
            stop_when: field("stop_when"),
        }
    }

    /// The goal and its contract from the text of a person, in which a line such as `verify: tests pass` is a part of
    /// the contract.
    pub fn parse(text: &str) -> (String, Self) {
        let (mut headline, mut contract) = (Vec::new(), Self::default());
        for line in crate::loose::split_lines(text).into_iter().map(strip) {
            let part = line.split_once(':').and_then(|(name, value)| {
                let part = contract.part(&strip(name).to_lowercase())?;
                Some((part, strip(value))).filter(|(_, value)| !value.is_empty())
            });
            match part {
                Some((part, value)) => {
                    if !part.is_empty() {
                        part.push(' ');
                    }
                    part.push_str(value);
                }
                None if !line.is_empty() => headline.push(line),
                None => {}
            }
        }
        (headline.join(" "), contract)
    }

    fn part(&mut self, name: &str) -> Option<&mut String> {
        Some(match name {
            "outcome" | "goal" | "done" | "done when" => &mut self.outcome,
            "verification" | "verify" | "verified by" | "evidence" | "proof" => {
                &mut self.verification
            }
            "constraints" | "constraint" | "preserve" | "must not" | "do not change" => {
                &mut self.constraints
            }
            "boundaries" | "boundary" | "scope" | "allowed" | "files" => &mut self.boundaries,
            "stop when" | "stop_when" | "blocked" | "stop if blocked" | "give up when" => {
                &mut self.stop_when
            }
            _ => return None,
        })
    }

    pub fn record(self) -> Record<Self> {
        Record {
            class: format!("{MANAGER}:GoalContract"),
            fields: self,
        }
    }
}

/// A command that must pass before the goal can be done.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Gate {
    command: String,
    timeout_seconds: i64,
    max_retries: i64,
    attempts: i64,
    last_exit_code: Option<i64>,
    last_output_tail: String,
    /// The paths that must not change, and what was in them when the person added the gate.
    frozen: IndexMap<String, String>,
}

impl Gate {
    fn from(data: &Value) -> Step<Self> {
        let none = Map::new();
        let data = dict(data).unwrap_or(&none);
        let number = |name: &str, other: i64| {
            int(data.get(name)).map(|number| if number == 0 { other } else { number })
        };
        let code = data.get("last_exit_code").filter(|code| !code.is_null());
        let frozen = data.get("frozen").and_then(dict).into_iter().flatten();
        Ok(Self {
            command: data.get("command").map_or_default(text),
            timeout_seconds: number("timeout_seconds", GATE_TIMEOUT)?,
            max_retries: number("max_retries", GATE_RETRIES)?,
            attempts: int(data.get("attempts"))?,
            last_exit_code: code.map(|code| int(Some(code))).transpose()?,
            last_output_tail: data.get("last_output_tail").map_or_default(text),
            frozen: frozen
                .map(|(path, digest)| (path.clone(), to_text(digest)))
                .collect(),
        })
    }

    async fn failure(&self, near: &Live<'_>, goal: &str) -> Step<String> {
        let template: String = near
            .other("hermes_cli.goals.manager:CONTINUATION_PROMPT_GATE_FAILED_TEMPLATE")
            .field("")
            .await?;
        let code = self
            .last_exit_code
            .map_or_else(|| "None".to_owned(), |code| code.to_string());
        let output = if self.last_output_tail.is_empty() {
            "(no output)"
        } else {
            &self.last_output_tail
        };
        Ok(fill(
            &template,
            &[
                ("goal", goal),
                ("command", &self.command),
                ("exit_code", &code),
                ("attempt", &self.attempts.to_string()),
                ("max_retries", &self.max_retries.to_string()),
                ("output", output),
            ],
        ))
    }

    fn record(self) -> Record<Self> {
        Record {
            class: format!("{MANAGER}:GoalGate"),
            fields: self,
        }
    }
}

/// The state of a goal, as the database has it.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Goal {
    pub goal: String,
    pub status: String,
    pub turns_used: i64,
    pub max_turns: i64,
    created_at: f64,
    last_turn_at: f64,
    last_verdict: Option<String>,
    last_reason: Option<String>,
    paused_reason: Option<String>,
    consecutive_parse_failures: i64,
    consecutive_transport_failures: i64,
    subgoals: Vec<String>,
    waiting_on_pid: Option<i64>,
    waiting_on_session: Option<String>,
    waiting_until: f64,
    waiting_on_delegations: i64,
    waiting_reason: Option<String>,
    waiting_since: f64,
    contract: Option<Record<Contract>>,
    gates: Vec<Record<Gate>>,
    blocker_checks: i64,
    next_blocker_check_at: f64,
    blocker_verify_pending: bool,
    blocker_since: f64,
    blocker_seq: Option<i64>,
    round: i64,
    resumed_at: f64,
    edited_round_key: String,
    criteria_initialized: bool,
    evidence: IndexMap<String, Vec<Value>>,
}

impl Goal {
    fn new(goal: &str) -> Self {
        Self {
            goal: goal.to_owned(),
            status: "active".to_owned(),
            turns_used: 0,
            max_turns: MAX_TURNS,
            created_at: 0.0,
            last_turn_at: 0.0,
            last_verdict: None,
            last_reason: None,
            paused_reason: None,
            consecutive_parse_failures: 0,
            consecutive_transport_failures: 0,
            subgoals: Vec::new(),
            waiting_on_pid: None,
            waiting_on_session: None,
            waiting_until: 0.0,
            waiting_on_delegations: 0,
            waiting_reason: None,
            waiting_since: 0.0,
            contract: Some(Contract::default().record()),
            gates: Vec::new(),
            blocker_checks: 0,
            next_blocker_check_at: 0.0,
            blocker_verify_pending: false,
            blocker_since: 0.0,
            blocker_seq: None,
            round: 0,
            resumed_at: 0.0,
            edited_round_key: String::new(),
            criteria_initialized: false,
            evidence: IndexMap::new(),
        }
    }

    fn contract(&self) -> Option<&Contract> {
        let contract = self.contract.as_ref().map(|contract| &contract.fields);
        contract.filter(|contract| !contract.is_empty())
    }

    pub fn has_contract(&self) -> bool {
        self.contract().is_some()
    }

    fn shown_subgoals(&self) -> Vec<String> {
        let shown = self.subgoals.iter().map(|text| {
            let is_done = self
                .evidence
                .get(text)
                .and_then(|known| known.first())
                .is_some_and(|word| word == "done");
            match (self.evidence.is_empty(), is_done) {
                (true, _) => text.clone(),
                (false, true) => format!("✓ {text}"),
                (false, false) => format!("○ {text}"),
            }
        });
        shown.collect()
    }

    fn subgoals_block(&self) -> String {
        numbered(&self.shown_subgoals())
    }

    fn clear_wait(&mut self) {
        self.waiting_on_pid = None;
        self.waiting_on_session = None;
        self.waiting_until = 0.0;
        self.waiting_on_delegations = 0;
        self.waiting_reason = None;
        self.waiting_since = 0.0;
    }

    fn paused(&self) -> &str {
        self.paused_reason.as_deref().unwrap_or_default()
    }
}

fn numbered(texts: &[String]) -> String {
    let lines: Vec<_> = (1..)
        .zip(texts)
        .map(|(number, text): (usize, _)| format!("- {number}. {text}"))
        .collect();
    lines.join("\n")
}

fn extra_criteria(subgoals: &[String]) -> String {
    let lines = (1..)
        .zip(subgoals)
        .map(|(number, text): (usize, _)| format!("- Extra criterion {number}: {text}"));
    lines.collect::<Vec<_>>().join("\n")
}

/// The text for the database, with the fields as Python has them.
async fn to_json(goal: &Live<'_>) -> Step<String> {
    let fields = fields(goal).await.map(as_dict)?;
    Ok(json_dumps_utf8(&fields).unwrap_or_default())
}

async fn from_json<'a>(class: &Live<'a>, raw: String) -> Step<Option<Live<'a>>> {
    let data: Value = class
        .function("hermes_cli.goals.manager:json.loads", [raw])
        .await?;
    let none = Map::new();
    let data = dict(&data).unwrap_or(&none);
    let mut known = Map::new();
    for name in [
        "turns_used",
        "consecutive_parse_failures",
        "consecutive_transport_failures",
        "waiting_on_delegations",
        "blocker_checks",
        "round",
    ] {
        known.insert(name.to_owned(), int(data.get(name))?.into());
    }
    for name in [
        "created_at",
        "last_turn_at",
        "waiting_until",
        "waiting_since",
        "next_blocker_check_at",
        "resumed_at",
        "blocker_since",
    ] {
        known.insert(name.to_owned(), float(data.get(name))?.into());
    }
    for name in [
        "last_verdict",
        "last_reason",
        "paused_reason",
        "waiting_reason",
        "blocker_seq",
    ] {
        known.insert(name.to_owned(), data.get(name).cloned().unwrap_or_default());
    }
    for name in ["criteria_initialized", "blocker_verify_pending"] {
        known.insert(name.to_owned(), data.get(name).is_some_and(is_true).into());
    }
    let turns = int(data.get("max_turns"))?;
    let pid = data.get("waiting_on_pid").filter(|pid| is_true(pid));
    let session = data
        .get("waiting_on_session")
        .filter(|session| is_true(session));
    let subgoals = data
        .get("subgoals")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(to_text);
    let subgoals: Vec<_> = subgoals
        .map(|text| strip(&text).to_owned())
        .filter(|text| !text.is_empty())
        .collect();
    let gates = data
        .get("gates")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let gates = gates.filter(|gate| {
        dict(gate)
            .and_then(|gate| gate.get("command"))
            .is_some_and(|command| !strip(&text(command)).is_empty())
    });
    let gates = gates
        .map(|gate| Gate::from(gate).map(Gate::record))
        .collect::<Step<Vec<_>>>()?;
    let evidence = data
        .get("evidence")
        .filter(|evidence| is_true(evidence))
        .cloned();
    let contract = Contract::from(data.get("contract").unwrap_or(&Value::Null)).record();
    let more = json!({
        "goal": data.get("goal").cloned().unwrap_or_else(|| "".into()),
        "status": data.get("status").cloned().unwrap_or_else(|| "active".into()),
        "max_turns": if turns == 0 { MAX_TURNS } else { turns },
        "edited_round_key": data.get("edited_round_key").map_or_default(text),
        "evidence": evidence.unwrap_or_else(|| json!({})),
        "subgoals": subgoals,
        "waiting_on_pid": pid.map(|pid| int(Some(pid))).transpose()?,
        "waiting_on_session": session.map(to_text),
        "contract": contract,
        "gates": gates,
    });
    if let Value::Object(more) = more {
        known.extend(more);
    }
    class.make_named("", (), known.into()).await
}
