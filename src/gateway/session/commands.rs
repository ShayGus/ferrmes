//! The commands of a person that start with `/` (`slash.exec`).
//!
//! The order of the checks and the texts are from Hermes: `execute_command` in `gateway/session_commands.py`, and
//! `gateway/slash_commands.py` (MIT, see test-kit/HERMES-LICENSE).

use std::sync::Arc;

use ferrmes_approval::{
    AnswerPolicy, Answerer, SlashAccessPolicy,
    commands::{approvals, approve, deny, yolo},
};
use ferrmes_prompt::personality_answer;
use ferrmes_storage::StoreError;
use ferrmes_types::StoredMessage;
use serde_json::{json, value::to_raw_value};
use tokio::{runtime::Handle, task::spawn_blocking};

use super::Session;
use crate::gateway::{
    agent::{ForContext, choices, permissions},
    plugins::live_settings,
    rpc::{Answer, Refusal},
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

impl Session {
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
        let output = if is_for_later && self.state().running.is_some() {
            format!(
                "⏳ Agent is running — `/{}` can't run mid-turn. Wait for the current response or `/stop` first.",
                command.name()
            )
        } else {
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
        let (state, route) = (self.approvals(), self.route());
        let home = &self.about.gateway.home;
        // Only the owner of a chat gets here.
        let policy = SlashAccessPolicy::default();
        let owner = Answerer {
            actor_id: &self.about.owner,
            policy: AnswerPolicy::Chat(&policy),
            admitted: true,
        };
        Ok(match command {
            Command::Approve => approve(&state, &route, &owner, args),
            Command::Deny => deny(&state, &route, &owner, args),
            Command::Yolo => {
                let runtime = Handle::current();
                let of_chat = route.clone();
                let saved = self.storage.read(move |reader| reader.yolo(&of_chat));
                let is_on = runtime.block_on(saved)? == Some(true);
                let of_chat = route.clone();
                let save = |is_on| {
                    let saved = self
                        .storage
                        .write(move |store| store.set_yolo(&of_chat, Some(is_on)));
                    runtime
                        .block_on(saved)
                        .map_err(|problem| problem.to_string())
                };
                yolo(&state, &route, &owner, is_on, save)
            }
            Command::Approvals => approvals(
                &owner,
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
