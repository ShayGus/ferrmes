//! `/agents`: what works now, in this chat and in the others.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    agents::is_starting,
    command::Place,
    loose::{text, to_text, whole},
    step::{Step, except},
};
use crate::gateway::{
    python::words,
    rules::{Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[command!(
    "gateway.slash_commands_status:GatewayStatusCommandsMixin._handle_agents_command",
    show
)];

/// The list shows this many of each kind.
const SHOWN: usize = 12;

async fn show(place: &Place<'_>) -> Step<String> {
    let gateway = &place.gateway;
    let agents = agents(place).await?;
    let find = gateway.other("terminal_backends.process_registry:process_registry.list_sessions");
    let programs: Step<Vec<Program>> = find.call("", ()).await;
    let mut programs = except(programs)?.unwrap_or_default();
    programs.retain(|program| program.status == "running");
    let waiting = open_work(gateway).await?;
    let find = gateway.other("agent.subagents.background:list_async_delegations");
    let helpers: Step<Vec<Helper>> = find.call("", ()).await;
    let mut helpers = except(helpers)?.unwrap_or_default();
    let works = |helper: &Helper| {
        let status = helper.status.as_str().unwrap_or_default();
        ["running", "stalling", "finalizing"].contains(&status)
    };
    helpers.retain(works);
    let head = async |key, count: usize| place.text(key, json!({"count": count})).await;
    let mut lines = vec![
        place.text("gateway.agents.header", json!({})).await?,
        String::new(),
        head("gateway.agents.active_agents", agents.len()).await?,
    ];
    let mut shown = Vec::new();
    for (index, agent) in agents.iter().take(SHOWN).enumerate() {
        shown.push(agent.line(place, index + 1).await?);
    }
    lines.extend(shown);
    lines.extend(more(place, agents.len()).await?);
    lines.push(String::new());
    lines.push(head("gateway.agents.running_processes", programs.len()).await?);
    for program in programs.iter().take(SHOWN) {
        lines.push(program.line(place).await?);
    }
    lines.extend(more(place, programs.len()).await?);
    lines.push(String::new());
    lines.push(head("gateway.agents.async_jobs", waiting).await?);
    if !helpers.is_empty() {
        lines.push(String::new());
        lines.push(head("gateway.agents.background_delegations", helpers.len()).await?);
        for helper in helpers.iter().take(SHOWN) {
            lines.extend(helper.lines(place).await?);
        }
        lines.extend(more(place, helpers.len()).await?);
    }
    if agents.is_empty() && programs.is_empty() && waiting == 0 && helpers.is_empty() {
        lines.push(String::new());
        lines.push(place.text("gateway.agents.none", json!({})).await?);
    }
    Ok(lines.join("\n"))
}

/// The line that says how many are not in the list.
async fn more(place: &Place<'_>, count: usize) -> Step<Option<String>> {
    match count.checked_sub(SHOWN) {
        Some(more @ 1..) => {
            let values = json!({"count": more});
            place.text("gateway.agents.more", values).await.map(Some)
        }
        _ => Ok(None),
    }
}

/// How long something works, such as `2m`.
async fn duration(any: &Live<'_>, seconds: i64) -> Step<String> {
    let show = "terminal_backends.process_registry:format_uptime_short";
    any.function(show, [seconds]).await
}

/// The start of a text, with a sign that there is more.
fn clip(text: &str, longest: usize) -> String {
    if text.chars().count() <= longest {
        return text.to_owned();
    }
    text.chars().take(longest - 3).collect::<String>() + "..."
}

struct Agent {
    key: String,
    seconds: i64,
    state: String,
    chat: String,
    model: String,
    is_here: bool,
}

/// The agents, with the oldest one first.
async fn agents(place: &Place<'_>) -> Step<Vec<Agent>> {
    let gateway = &place.gateway;
    let now: f64 = place.function("time:time", ()).await?;
    let here = text(&place.chat_key().await?);
    let running = match gateway.child("_running_agents").await? {
        Some(running) => running.part_of("items", ()).await?,
        None => return Ok(Vec::new()),
    };
    let running = running
        .other("builtins:list")
        .part_of("", [running])
        .await?;
    let mut agents = Vec::new();
    for index in 0..running.length().await? {
        let Some(item) = running.item(index).await? else {
            continue;
        };
        let key: String = item.value(0).await?;
        let agent = item.item(1).await?;
        let is_waiting = match &agent {
            Some(agent) => is_starting(agent).await?,
            None => false,
        };
        let started: Option<f64> = match gateway.make("_peek_session_state", [&key]).await? {
            Some(state) => state.field("turn.started_ts").await?,
            None => None,
        };
        let started = started.filter(|time| *time != 0.0).unwrap_or(now);
        let state = if is_waiting {
            "gateway.agents.state_starting"
        } else {
            "gateway.agents.state_running"
        };
        let field = async |name| match &agent {
            Some(agent) if !is_waiting => {
                let value: Option<Value> = agent.known_field(name).await?;
                Step::Ok(text(&value.unwrap_or_default()))
            }
            _ => Ok(String::new()),
        };
        #[expect(
            clippy::cast_possible_truncation,
            reason = "Python cuts the number too"
        )]
        let seconds = (now - started).max(0.0) as i64;
        agents.push(Agent {
            seconds,
            state: place.text(state, json!({})).await?,
            chat: field("session_id").await?,
            model: field("model").await?,
            is_here: key == here,
            key,
        });
    }
    agents.sort_by_key(|agent| std::cmp::Reverse(agent.seconds));
    Ok(agents)
}

impl Agent {
    async fn line(&self, place: &Place<'_>, number: usize) -> Step<String> {
        let Self {
            key,
            state,
            seconds,
            ..
        } = self;
        let mut line = format!("{number}. `{key}` · {state} · ");
        line += &duration(&place.gateway, *seconds).await?;
        for value in [&self.chat, &self.model] {
            if !value.is_empty() {
                line = line + " · `" + value + "`";
            }
        }
        if self.is_here {
            line += &place.text("gateway.agents.this_chat", json!({})).await?;
        }
        Ok(line)
    }
}

/// A program that an agent started.
#[derive(Deserialize)]
struct Program {
    #[serde(default)]
    status: Value,
    #[serde(default)]
    command: Value,
    #[serde(default = "unknown")]
    session_id: Value,
    #[serde(default)]
    uptime_seconds: Value,
}

fn unknown() -> Value {
    "?".into()
}

impl Program {
    async fn line(&self, place: &Place<'_>) -> Step<String> {
        let command = to_text(&self.command);
        let command: Vec<_> = words(&command).collect();
        let command = clip(&command.join(" "), 90);
        let time = duration(&place.gateway, whole(&self.uptime_seconds)).await?;
        let id = to_text(&self.session_id);
        Ok(format!("- `{id}` · {time} · `{command}`"))
    }
}

/// How much work goes on without an agent.
async fn open_work(gateway: &Live<'_>) -> Step<usize> {
    let Some(tasks) = gateway.child("_background_tasks").await? else {
        return Ok(0);
    };
    let tasks = tasks.other("builtins:list").part_of("", [tasks]).await?;
    let mut count = 0;
    for index in 0..tasks.length().await? {
        if let Some(task) = tasks.item(index).await?
            && let Some(is_done) = task.child("done").await?
            && !is_true(&is_done.call("", ()).await?)
        {
            count += 1;
        }
    }
    Ok(count)
}

/// An agent that works for another agent.
#[derive(Deserialize)]
struct Helper {
    #[serde(default)]
    goal: Value,
    #[serde(default = "unknown")]
    status: Value,
    #[serde(default = "unknown")]
    delegation_id: Value,
    #[serde(default)]
    stalled_after_quiet_seconds: Option<f64>,
    #[serde(default)]
    seconds_since_progress: f64,
    #[serde(default)]
    children_activity: Option<Vec<Value>>,
}

#[derive(Deserialize)]
struct Activity {
    #[serde(default)]
    current_tool: Value,
    #[serde(default = "unknown")]
    api_calls: Value,
    #[serde(default)]
    #[serde(rename = "seconds_since_activity")]
    quiet_seconds: Option<f64>,
}

impl Helper {
    async fn lines(&self, place: &Place<'_>) -> Step<Vec<String>> {
        const QUIET: f64 = 60.0;
        let (id, status) = (to_text(&self.delegation_id), to_text(&self.status));
        let mut line = format!("- `{id}` · {status}");
        let quiet = if status == "stalling" {
            let quiet = self.stalled_after_quiet_seconds;
            quiet.map(|time| ("gateway.agents.no_progress", time))
        } else {
            let quiet = Some(self.seconds_since_progress).filter(|time| *time >= QUIET);
            quiet.map(|time| ("gateway.agents.quiet_for", time))
        };
        if let Some((key, time)) = quiet {
            let values = json!({"seconds": format!("{time:.0}")});
            line += &place.text(key, values).await?;
        }
        let goal = text(&self.goal);
        let goal: Vec<_> = words(&goal).collect();
        if !goal.is_empty() {
            line = line + " · " + &clip(&goal.join(" "), 70);
        }
        let mut lines = vec![line];
        for (index, part) in self.children_activity.iter().flatten().enumerate() {
            let Ok(part) = serde_json::from_value::<Activity>(part.clone()) else {
                continue;
            };
            let doing = if is_true(&part.current_tool) {
                format!("`{}`", to_text(&part.current_tool))
            } else {
                let key = "gateway.agents.between_turns";
                place.text(key, json!({})).await?
            };
            let values = json!({"index": index + 1, "calls": part.api_calls, "doing": doing});
            let mut line = place.text("gateway.agents.child_row", values).await?;
            if let Some(idle) = part.quiet_seconds {
                let values = json!({"seconds": format!("{idle:.0}")});
                line += &place.text("gateway.agents.active_ago", values).await?;
            }
            lines.push(line);
        }
        Ok(lines)
    }
}
