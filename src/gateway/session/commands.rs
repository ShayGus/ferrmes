//! The commands of a person that start with `/` (`slash.exec`).
//!
//! The order of the checks and the texts are from Hermes: `execute_command` in `gateway/session_commands.py`, and
//! `gateway/slash_commands.py` (MIT, see test-kit/HERMES-LICENSE).

use std::sync::Arc;

use ferrmes_approval::{
    AnswerPolicy, Answerer, SlashAccessPolicy,
    commands::{approvals, approve, deny, yolo},
    toggle_session_yolo,
};
use ferrmes_prompt::{ContextPage, SavedContext, WindowSource, personality_answer};
use ferrmes_storage::StoreError;
use ferrmes_types::{ModelConfig, StoredMessage, Timestamp};
use serde_json::{Value, json, value::to_raw_value};
use tokio::{runtime::Handle, task::spawn_blocking};

use super::{Session, row::counted_answer};
use crate::gateway::{
    agent::{ForContext, choices, permissions},
    config::Route,
    plugin_hooks,
    plugins::live_settings,
    rpc::{Answer, Refusal},
    saved::{Past, to_value},
};

/// What a person can use in place of a command that this chat cannot run. A name can have the first word after it.
const HINTS: [(&str, &str); 10] = [
    (
        "backup export",
        "Run `hermes profile export [name] -o <file>` in a terminal.",
    ),
    (
        "backup import",
        "Run `hermes profile import <archive> [--name <name>]` in a terminal.",
    ),
    (
        "backup snapshot",
        "Run `hermes backup --quick` in a terminal (restore: `hermes --cli`, then /backup snapshot restore).",
    ),
    (
        "backup",
        "Run `hermes backup --quick` or `hermes profile export|import` in a terminal.",
    ),
    (
        "platforms pause",
        "Send `/platforms pause <name>` from a messaging chat: it acts on the running gateway.",
    ),
    (
        "platforms resume",
        "Send `/platforms resume <name>` from a messaging chat: it acts on the running gateway.",
    ),
    (
        "handoff",
        "Hand off from the classic CLI: `hermes --cli --resume <session>`, then /handoff <platform>.",
    ),
    (
        "pet hatch",
        "Generate a pet from the classic CLI (`hermes --cli`, then /pet hatch), or use /pet to pick one.",
    ),
    (
        "worktree",
        "Start in a fresh worktree with `hermes -w`, or use the classic CLI (`hermes --cli`).",
    ),
    (
        "palette",
        "Type / to search commands (the composer completes and filters them).",
    ),
];
/// The commands that only a chat of a messenger has.
const OF_MESSENGERS: [&str; 5] = ["start", "topic", "sethome", "mute", "restart"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Command {
    Approve,
    Deny,
    Yolo,
    Approvals,
    Personality,
    Context,
}

impl Command {
    /// The command with this name, or what the person has to know about it.
    fn find(name: &str, args: &str) -> Result<Self, Option<String>> {
        let name = name.to_lowercase().replace('_', "-");
        Ok(match name.as_str() {
            "approve" => Self::Approve,
            "deny" => Self::Deny,
            "yolo" => Self::Yolo,
            "approvals" => Self::Approvals,
            "personality" => Self::Personality,
            "context" | "ctx" => Self::Context,
            name => {
                let word = args.split_whitespace().next().unwrap_or_default();
                let long = format!("{name} {}", word.to_lowercase());
                let hint = |wanted: &str| HINTS.iter().find(|(name, _)| *name == wanted);
                let hint = hint(&long).or_else(|| hint(name));
                let hint = hint.map(|(_, hint)| (*hint).to_owned());
                let of_messengers = || {
                    format!(
                        "/{name} only runs in a messaging chat (Telegram, Discord, Slack, ...)."
                    )
                };
                let is_of_messengers = OF_MESSENGERS.contains(&name);
                return Err(hint.or_else(|| is_of_messengers.then(of_messengers)));
            }
        })
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Deny => "deny",
            Self::Yolo => "yolo",
            Self::Approvals => "approvals",
            Self::Personality => "personality",
            Self::Context => "context",
        }
    }
}

/// What a program does with `/yolo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gateway) enum YoloChange {
    Switch,
    To(bool),
}

/// The size of the window that Hermes found out in the last turn, if the chat still has the same model server.
///
/// Hermes: `_saved_window` in `gateway/session_tui_reads.py`.
fn known_window(last_turn: &Value, route: &Route) -> Option<u64> {
    let text = |name| last_turn.get(name).and_then(Value::as_str);
    let address = |address: &str| address.trim_end_matches('/').to_owned();
    let is_same = text("model") == Some(&route.model)
        && text("base_url").map(address) == Some(address(&route.base_url));
    last_turn
        .get("context_length")
        .filter(|_| is_same)
        .and_then(Value::as_u64)
}

impl Session {
    /// Whether this session currently has a running turn.
    pub(in crate::gateway) fn is_running(&self) -> bool {
        self.state().running.is_some()
    }

    /// Runs a command such as `/yolo`. `line` is what the person wrote.
    pub(in crate::gateway) async fn run_command(
        self: &Arc<Self>,
        line: &str,
        has_files: bool,
    ) -> Answer {
        let line = line.trim().trim_start_matches('/').trim_start();
        let (name, args) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if name.is_empty() {
            return Err(Refusal::InvalidValues);
        }
        let args = args.trim_start();
        let command = Command::find(name, args).map_err(Refusal::UnsupportedCommand)?;
        if command != Command::Context && self.drain.is_cancelled() {
            return Err(Refusal::Draining);
        }
        if has_files {
            return Err(Refusal::TakesNoFiles(command.name()));
        }
        let is_for_later = matches!(command, Command::Approvals | Command::Personality);
        let is_running = self.state().running.is_some();
        let output = if is_for_later && is_running {
            format!(
                "⏳ Agent is running — `/{}` can't run mid-turn. Wait for the current response or `/stop` first.",
                command.name()
            )
        } else {
            let is_escape = matches!(command, Command::Approve | Command::Deny);
            if !(is_escape && is_running) {
                plugin_hooks::await_local_pre_command(
                    &self.about.gateway.home,
                    &self.id().to_string(),
                    command.name(),
                    &name.to_ascii_lowercase(),
                    args,
                )
                .await;
            }
            let (session, args) = (Arc::clone(self), args.to_owned());
            let output = spawn_blocking(move || session.output_of(command, &args)).await;
            output.map_err(|_| Refusal::Unavailable)??
        };
        if matches!(command, Command::Approve | Command::Deny) {
            // All clients see now that the question has an answer.
            let mut state = self.state();
            let place = state.place();
            self.open_questions(&mut state, place);
        }
        Ok(to_raw_value(&json!({"type": "exec", "output": output}))?)
    }

    /// It runs on a thread that can wait for files.
    fn output_of(self: &Arc<Self>, command: Command, args: &str) -> Result<String, Refusal> {
        // Only the owner of a chat gets here.
        let policy = SlashAccessPolicy::default();
        let owner = Answerer {
            actor_id: &self.about.owner,
            policy: AnswerPolicy::Chat(&policy),
            admitted: true,
        };
        self.answer_to(command, args, &owner)
    }

    /// The answer to a command of a person in a chat app. `None`: this is no command of these.
    ///
    /// It waits for files.
    pub(in crate::gateway) fn command_of(
        self: &Arc<Self>,
        name: &str,
        args: &str,
        actor: &Answerer<'_>,
    ) -> Option<Result<String, Refusal>> {
        Some(self.answer_to(Command::find(name, args).ok()?, args, actor))
    }

    fn answer_to(
        self: &Arc<Self>,
        command: Command,
        args: &str,
        owner: &Answerer<'_>,
    ) -> Result<String, Refusal> {
        let (state, route) = (self.approvals(), self.route());
        let home = &self.about.gateway.home;
        Ok(match command {
            Command::Approve => approve(&state, &route, owner, args),
            Command::Deny => deny(&state, &route, owner, args),
            Command::Yolo => {
                let saved = self.saved_yolo()?;
                state.restore_gateway_yolo(&route, saved, self.is_yolo_from_start());
                let is_on = saved.unwrap_or_else(|| self.is_yolo_from_start());
                yolo(&state, &route, owner, is_on, |is_on| self.save_yolo(is_on))
            }
            Command::Approvals => approvals(
                owner,
                args,
                || permissions::config(home).mode,
                |mode| choices::save_mode(home, mode),
            ),
            Command::Personality => {
                let settings = live_settings().all(home);
                let keeps_mode = choices::is_managed(home);
                let file = home.join("config.yaml");
                personality_answer(&file, Some(&settings), args, keeps_mode).text
            }
            Command::Context => self.context(args),
        })
    }

    /// It waits for the file.
    fn save_yolo(&self, is_on: bool) -> Result<(), String> {
        let (route, scope) = (self.route(), self.scope());
        let saved = self
            .storage
            .write(move |store| store.set_yolo(&route, &scope, Some(is_on)));
        Handle::current()
            .block_on(saved)
            .map_err(|problem| problem.log_message())
    }

    /// `/yolo` for a program that has a switch of its own for it. It answers with the value that counts then.
    ///
    /// Hermes: `yolo_config` in `gateway/session_busy_controls.py`.
    pub(in crate::gateway) async fn yolo_setting(
        self: &Arc<Self>,
        change: Option<YoloChange>,
    ) -> Answer {
        let session = Arc::clone(self);
        let is_on = spawn_blocking(move || {
            let (state, route) = (session.approvals(), session.route());
            let saved = session.saved_yolo()?;
            state.restore_gateway_yolo(&route, saved, session.is_yolo_from_start());
            let is_saved = saved == Some(true);
            let wanted = match change {
                None => return Ok(is_saved || state.is_session_yolo_enabled(&route)),
                Some(YoloChange::Switch) => None,
                Some(YoloChange::To(wanted)) => Some(wanted),
            };
            let save = |is_on| session.save_yolo(is_on);
            Ok::<_, Refusal>(toggle_session_yolo(
                &state,
                &route,
                wanted,
                is_saved,
                Some(save),
            ))
        });
        let is_on = is_on.await.map_err(|_| Refusal::Unavailable)??;
        let value = if is_on { "1" } else { "0" };
        Ok(to_raw_value(
            &json!({"key": "yolo", "value": value, "scope": "session"}),
        )?)
    }

    /// The numbers of `/context` for a program that draws them itself.
    ///
    /// Hermes: `context_breakdown` in `gateway/session_tui_reads.py`.
    pub(in crate::gateway) async fn context_page(self: &Arc<Self>) -> Answer {
        let session = Arc::clone(self);
        let page = spawn_blocking(move || session.read_context_page());
        page.await.map_err(|_| Refusal::Unavailable)?
    }

    /// It waits for files.
    fn read_context_page(&self) -> Answer {
        let (part, usage) = {
            let state = self.state();
            (state.part.clone(), state.usage.context())
        };
        let id = part.id.clone();
        let saved = self.storage.read(move |reader| {
            let messages = reader.active_messages(&id)?;
            let messages = messages.ok_or_else(|| StoreError::NoSession(id.clone()))?;
            Ok((messages, reader.session(&id)?, reader.tool_pin(&id)?))
        });
        let (messages, chat, pin) = Handle::current().block_on(saved)?;
        let agent = self.about.agent.as_deref();
        let route = self.about.route.as_ref().ok();
        let live = ForContext {
            agent,
            part,
            route,
            messages: Some(&messages),
            usage,
        };
        if let Some(page) = live.page() {
            return page;
        }
        let details = |name| match &chat.as_ref()?.model_config {
            ModelConfig::Known(details) => details.get(name).map(to_value),
            ModelConfig::Damaged => None,
        };
        let chat_app = self.chat_app();
        let clock = chat_app.as_ref().and_then(|chat| chat.clock.as_ref());
        let last_answer = details("_usage_anchor").and_then(|anchor| {
            let before = Past::new(messages.clone(), Timestamp::now(), false, clock);
            counted_answer(&anchor, &before.messages)
        });
        // What only the table of Hermes could guess is no answer here, but the last turn can have asked the server.
        let window = route.and_then(|route| match route.window.source {
            WindowSource::Fallback => known_window(&details("_context_route")?, route),
            _ => Some(route.window.tokens),
        });
        let tools = agent.zip(pin).map(|(agent, pin)| agent.saved_tools(&pin));
        let page = ContextPage::of_saved(&SavedContext {
            prompt: chat
                .as_ref()
                .and_then(|chat| chat.details.system_prompt.as_deref()),
            tools: &tools.unwrap_or_default(),
            messages: &messages,
            last_answer,
            window: window.unwrap_or_default(),
        });
        Ok(to_raw_value(&page)?)
    }

    fn context(&self, args: &str) -> String {
        let part = self.state().part.clone();
        let id = part.id.clone();
        let messages = self.storage.read(move |reader| {
            let messages = reader.active_messages(&id)?;
            messages.ok_or(StoreError::NoSession(id))
        });
        let messages: Option<Vec<StoredMessage>> = Handle::current().block_on(messages).ok();
        let usage = self.state().usage.context();
        let chat = ForContext {
            agent: self.about.agent.as_deref(),
            part,
            route: self.about.route.as_ref().ok(),
            messages: messages.as_deref(),
            usage,
        };
        chat.answer(args)
    }
}

#[cfg(test)]
mod tests {
    use crate::gateway::{outbox::Outbox, rpc::tests::opened_chat};

    #[tokio::test]
    async fn yolo_off_after_restart_stays_off_when_save_fails() {
        let dir = tempfile::tempdir().unwrap();
        let (_gw, _client, session) = opened_chat(dir.path()).await;
        let outbox = Outbox::default();
        let _ = session.watch(&outbox).await.unwrap();
        let route = session.route();
        let db_path = dir.path().join("state.db");
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS gateway_routing (
                    scope TEXT NOT NULL,
                    session_key TEXT NOT NULL,
                    entry_json TEXT NOT NULL,
                    updated_at REAL NOT NULL,
                    PRIMARY KEY (scope, session_key)
                );",
            )
            .unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO gateway_routing (scope, session_key, entry_json, updated_at)
                 VALUES ('', ?1, ?2, 0.0)",
                (&route, r#"{"yolo": true, "yolo_toggle": true}"#),
            )
            .unwrap();
            conn.execute_batch(
                "CREATE TRIGGER fail_yolo_write BEFORE UPDATE ON gateway_routing
                 BEGIN SELECT RAISE(ABORT, 'simulated write failure'); END;",
            )
            .unwrap();
        }
        let reply = session.run_command("/yolo", false).await.unwrap();
        let body: serde_json::Value = serde_json::from_str(reply.get()).unwrap();
        assert!(
            body["output"].as_str().is_some_and(
                |o| o.to_lowercase().contains("off") || o.to_lowercase().contains("disabled")
            ),
            "expected /yolo to turn off, got: {body}"
        );
        let ctx = ferrmes_approval::ApprovalContext::gateway(route.clone(), "local");
        assert!(
            !session.approvals().is_yolo_active(&ctx),
            "yolo must stay off in memory even when persistence fails"
        );
        // On the next turn, `take_questions` reads the stale `saved = Some(true)` from state.db and calls
        // `restore_gateway_yolo`. Because `/yolo` restored before toggling off, yolo must NOT turn back on.
        session
            .approvals()
            .restore_gateway_yolo(&route, Some(true), false);
        assert!(
            !session.approvals().is_yolo_active(&ctx),
            "yolo must not turn back on at the next turn after a failed save"
        );
    }
}
