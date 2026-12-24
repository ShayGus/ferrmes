//! Who may answer a question of the agent in a chat, such as "May I run this command?". It is
//! `gateway/approval_actor.py` of Hermes.
//!
//! In a group all people see the buttons. Normally everybody who may write can press them, as long as the person may
//! use the command `/approve` in this chat. The owner can also name the people in `approvals.approvers`. Then only
//! they, the admins and the person who asked can answer.

use std::{collections::BTreeSet, fs};

use serde_json::{Map, Value, json};

use super::{
    adapters::text,
    command_rights::{Policy, Rights, keys, people, settings},
};
use crate::gateway::{
    python::{self, NoValue, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{AnyText, Dict, HermesPath, Object, Record, Tuple, is_true, members},
    },
};

/// Nobody knows who asked, so the refusal has no name. The first letter cannot be in the name of a person.
const NO_NAME: &str = "\0no-requester";
/// The person may not use the command, and its name follows.
const ADMIN_ONLY: &str = "\0admin-only:";

const PENDING: &str = "approval.gate:list_gateway_approval_authority";

/// The name for a refusal. `None` means that the person may answer.
type Refusal = Option<String>;

pub(super) const RULES: &[Rule] = &[
    Rule::flow("gateway.approval_actor:may_answer", &[], |call| {
        Box::pin(async move {
            let refusal = Question::of(&call).await?.of_authority(&call).await?;
            Some(Answer::result(refusal.map(|refusal| refusal.is_none())))
        })
    }),
    Rule::flow("gateway.approval_actor:_refusal", &[], |call| {
        Box::pin(async move {
            Some(Answer::result(
                Question::of(&call).await?.of_authority(&call).await?,
            ))
        })
    }),
    Rule::plain("gateway.approval_actor:approval_commands", &[], |call| {
        let choice: Option<String> = call.get("choice")?;
        let items = commands_of(choice.as_deref());
        Answer::of(&Tuple { items })
    }),
    Rule::plain("gateway.approval_actor:_refusal_name", &[], |call| {
        let Dict(authority) = call.get("authority")?;
        let Tuple { items: commands }: Tuple<Vec<String>> = call.get("commands")?;
        let is_open = people(authority.get("approvers").unwrap_or(&Value::Null))?.contains("*");
        Some(match commands.first() {
            Some(_) if is_list_only(&authority) => NO_NAME.into(),
            Some(command) if is_open => format!("{ADMIN_ONLY}{command}").into(),
            _ => name(&authority)?.into(),
        })
    }),
    Rule::flow("gateway.approval_actor:runner_answer_policy", &[], |call| {
        Box::pin(async move {
            let runner = Live::name(&call, "gateway.run:_gateway_runner_ref");
            let runner = match runner.make("", json!([])).await {
                Ok(runner) => runner,
                Err(error) => return Some(Answer::raises(error)),
            };
            let read = Live::name(&call, "gateway.slash_access:policy_for_runner_source");
            let args = json!([runner, Object::argument("source")]);
            Some(Answer::result(read.call::<Value>("", args).await))
        })
    }),
    Rule::flow(
        "gateway.approval_actor:answerable_request_ids",
        &[],
        |call| {
            Box::pin(async move {
                let all: bool = call.get("resolve_all")?;
                let answer = answerable(&call, all).await?;
                Some(Answer::result(answer.map(|(ids, refusal)| {
                    json!(Tuple {
                        items: (ids, refusal)
                    })
                })))
            })
        },
    ),
    Rule::flow("gateway.approval_actor:approval_refusal", &[], |call| {
        Box::pin(async move {
            let answer = answerable(&call, false).await?;
            Some(Answer::result(answer.map(|(_, refusal)| refusal)))
        })
    }),
    Rule::flow(
        "gateway.approval_actor:approval_is_list_only",
        &[],
        |call| {
            Box::pin(async move {
                let id: Option<String> = call.get("request_id")?;
                let Some(id) = id.filter(|id| !id.is_empty()) else {
                    return Some(false.into());
                };
                Some(Answer::result(pending(&call).await.map(|pending| {
                    pending.iter().any(|Dict(entry)| {
                        entry.get("request_id") == Some(&json!(id)) && is_list_only(entry)
                    })
                })))
            })
        },
    ),
    Rule::flow("gateway.approval_actor:_authority_refusal", &[], |call| {
        Box::pin(async move {
            let question = Question::of(&call).await?;
            let authority = call.get("authority")?;
            Some(Answer::result(question.of_any(&call, &authority).await?))
        })
    }),
    Rule::flow(
        "gateway.approval_actor:slash_confirm_refusal",
        &[],
        |call| {
            Box::pin(async move {
                let mut question = Question::of(&call).await?;
                let args = json!([Object::argument("session_key")]);
                let confirm = Live::name(&call, "approval.slash_confirm:get_pending");
                let confirm: Option<Dict> = match confirm.call("", args).await {
                    Ok(confirm) => confirm,
                    Err(error) => return Some(Answer::raises(error)),
                };
                let Dict(confirm) = confirm.unwrap_or_default();
                let field = |name| confirm.get(name).unwrap_or(&Value::Null);
                if *field("confirm_id") != call.get::<Value>("confirm_id")? {
                    return Some(Value::Null.into());
                }
                let AnyText(command) = serde_json::from_value(field("command").clone()).ok()?;
                match commands_of_line(&call, &command).await {
                    Ok(commands) => question.commands = commands,
                    Err(error) => return Some(Answer::raises(error)),
                }
                Some(Answer::result(
                    question.of_any(&call, field("authority")).await?,
                ))
            })
        },
    ),
    Rule::flow("gateway.approval_actor:clarify_refusal", &[], |call| {
        Box::pin(async move {
            let question = Question::of(&call).await?;
            let args = json!([Object::argument("clarify_id")]);
            let pending = Live::name(&call, "approval.clarify_gateway:get_pending");
            let authority = async {
                match pending.make("", args).await? {
                    Some(pending) => {
                        let authority: Option<Value> = pending.known_field("authority").await?;
                        Ok(Some(authority.unwrap_or_default()))
                    }
                    None => Ok(None),
                }
            };
            Some(match authority.await {
                Ok(Some(authority)) => Answer::result(question.of_any(&call, &authority).await?),
                Ok(None) => Value::Null.into(),
                Err(error) => Answer::raises(error),
            })
        })
    }),
    Rule::flow("gateway.approval_actor:refusal_text", &[], |call| {
        Box::pin(async move {
            let name: String = call.get("requester")?;
            let (text, named) = if name == NO_NAME {
                ("exec_approval.not_requester_admins_only", json!({}))
            } else if let Some(command) = name.strip_prefix(ADMIN_ONLY) {
                (
                    "unauthorized.admin_only",
                    json!({"command": command, "suffix": ""}),
                )
            } else {
                ("exec_approval.not_requester", json!({"requester": name}))
            };
            let write = Live::name(&call, "agent.i18n:t");
            let text: Result<String, _> = write
                .call_named("", json!([format!("gateway.{text}")]), named)
                .await;
            let is_command = name.starts_with(ADMIN_ONLY);
            Some(Answer::result(text.map(|text| {
                if is_command {
                    strip(&text).to_owned()
                } else {
                    text
                }
            })))
        })
    }),
    Rule::flow(
        "gateway.approval_actor:opener_authority",
        &[
            ".event.user_id",
            ".event.user_name",
            ".event.source.user_id",
            ".event.source.user_name",
            ".event.source.chat_type",
        ],
        |call| Box::pin(async move { Some(Answer::result(opener(&call).await)) }),
    ),
    Rule::flow(
        "gateway.approval_actor:picker_refusal",
        &[".on_selected.prompt_authority"],
        |call| {
            Box::pin(async move {
                let authority: Option<Value> = call.maybe(".on_selected.prompt_authority").ok()?;
                let question = Question::of(&call).await?;
                let authority = authority.unwrap_or_default();
                Some(Answer::result(question.of_any(&call, &authority).await?))
            })
        },
    ),
    Rule::flow(
        "gateway.approval_actor:update_prompt_refusal",
        &[],
        |call| {
            Box::pin(async move {
                let question = Question::of(&call).await?;
                // `/update` wrote the file there.
                let home = Live::name(&call, "hermes_constants:get_process_hermes_home");
                let home: HermesPath = match home.call("", json!([])).await {
                    Ok(home) => home,
                    Err(error) => return Some(Answer::raises(error)),
                };
                for name in [".update_pending.claimed.json", ".update_pending.json"] {
                    let Ok(text) = fs::read_to_string(home.path.join(name)) else {
                        continue;
                    };
                    let marker = match python::parse(&text) {
                        Ok(marker) => marker,
                        Err(NoValue::Broken) => continue,
                        Err(NoValue::OnlyPython) => return None,
                    };
                    let authority = marker.get("authority").unwrap_or(&Value::Null);
                    return Some(Answer::result(question.of_any(&call, authority).await?));
                }
                Some(Value::Null.into())
            })
        },
    ),
];

/// The command that an answer stands for. Before the answer is known, each of the two is enough.
fn commands_of(choice: Option<&str>) -> Vec<String> {
    let commands: &[&str] = match choice {
        None => &["approve", "deny"],
        Some("deny") => &["deny"],
        Some(_) => &["approve"],
    };
    commands.iter().copied().map(str::to_owned).collect()
}

/// The names of the right to a command with its arguments.
async fn commands_of_line(call: &Call, line: &str) -> Result<Vec<String>, HermesError> {
    let (name, args) = line.split_once(' ').unwrap_or((line, ""));
    let find = Live::name(call, "hermes_cli.commands:resolve_command");
    match find.make("", json!([name])).await? {
        Some(command) => keys(call, command.field("name").await?, args).await,
        None => Ok(vec![name.trim_start_matches('/').to_owned()]),
    }
}

/// Only the people of the list count, and not the person who asked.
fn is_list_only(authority: &Map<String, Value>) -> bool {
    authority.get("approvers_only") == Some(&Value::Bool(true))
}

/// The name of the person who asked. `None` is a name that only Python can write.
fn name(authority: &Map<String, Value>) -> Option<String> {
    for field in ["requester_name", "requester_id"] {
        let AnyText(name) = known(authority, field)?;
        if !name.is_empty() {
            return Some(name);
        }
    }
    Some(NO_NAME.to_owned())
}

fn known(authority: &Map<String, Value>, field: &str) -> Option<AnyText> {
    let value = authority.get(field).cloned().unwrap_or_default();
    serde_json::from_value(value).ok()
}

/// The person who wants to answer, and the rules of the chat.
struct Question {
    person: String,
    rights: Source,
    commands: Vec<String>,
    /// A list allowed the sender. The relay can bring an answer of somebody who is on no list.
    is_admitted: bool,
}

/// Where the admins come from. The kind of the chat is a part of the question, so the settings wait for it.
enum Source {
    Settings(Map<String, Value>),
    Known(Rights),
}

impl Question {
    /// `None` is something that only Python can read.
    async fn of(call: &Call) -> Option<Self> {
        let person: Value = call.get("actor_id")?;
        let person = if is_true(&person) {
            text(&Live::argument(call, "actor_id"), &person)
                .await
                .ok()?
        } else {
            String::new()
        };
        let rights = match call.get("extra") {
            None | Some(Value::Null) => Source::Known(Self::admins(call).await?),
            Some(extra) => Source::Settings(settings(extra)?),
        };
        let commands = match call.get::<Tuple<Vec<String>>>("commands") {
            Some(Tuple { items }) => items,
            None => Vec::new(),
        };
        Some(Self {
            person: strip(&person).to_owned(),
            rights,
            commands,
            is_admitted: call.get("admitted").is_none_or(|value| is_true(&value)),
        })
    }

    /// The parameter is a list of admins, or the rules of the chat.
    async fn admins(call: &Call) -> Option<Rights> {
        let admins: Value = call.get("admin_ids").unwrap_or_else(|| json!([]));
        if let Ok(Record { class, fields }) =
            serde_json::from_value::<Record<Policy>>(admins.clone())
            && class == "gateway.slash_access:SlashAccessPolicy"
        {
            return Some(fields.into());
        }
        let near = Live::argument(call, "admin_ids");
        let mut ids = BTreeSet::new();
        for id in members(&admins)? {
            ids.insert(text(&near, id).await.ok()?);
        }
        Some(Rights::of_admins(ids))
    }

    async fn of_authority(&self, call: &Call) -> Option<Result<Refusal, HermesError>> {
        let Dict(authority) = call.get("authority")?;
        self.refusal(call, &authority).await
    }

    /// Without any rule for the question, everybody who may write can answer.
    async fn of_any(&self, call: &Call, authority: &Value) -> Option<Result<Refusal, HermesError>> {
        match authority {
            Value::Object(authority) if authority.contains_key("$map") => None,
            Value::Object(authority) if is_true(&json!(authority)) => {
                if authority.keys().any(|key| key.starts_with('$')) {
                    return Some(Ok(self.without_rule()));
                }
                self.refusal(call, authority).await
            }
            _ => Some(Ok(self.without_rule())),
        }
    }

    fn without_rule(&self) -> Refusal {
        (!self.is_admitted).then(|| NO_NAME.to_owned())
    }

    /// `None` is a rule that only Python can read.
    async fn refusal(
        &self,
        call: &Call,
        authority: &Map<String, Value>,
    ) -> Option<Result<Refusal, HermesError>> {
        let person = self.person.as_str();
        let kind = authority.get("chat_type").unwrap_or(&Value::Null);
        let of_chat;
        let rights = match &self.rights {
            Source::Settings(settings) => {
                of_chat = Rights::of_chat(settings, kind)?;
                &of_chat
            }
            Source::Known(rights) => rights,
        };
        let list = people(authority.get("approvers").unwrap_or(&Value::Null))?;
        let is_named = list.contains(person) || rights.admins.contains(person);
        if is_list_only(authority)
            && let Some(command) = self.commands.first()
        {
            // Everybody who may write can say no.
            let says_no = self.commands.len() == 1 && command == "deny" && self.is_admitted;
            let may = !person.is_empty() && (says_no || (!list.contains("*") && is_named));
            return Some(Ok((!may).then(|| NO_NAME.to_owned())));
        }
        if list.contains("*") {
            let mut can_run = self.commands.is_empty();
            for command in &self.commands {
                match rights.can_run(call, person, command).await {
                    Ok(answer) => can_run |= answer,
                    Err(error) => return Some(Err(error)),
                }
            }
            if !can_run {
                return Some(Ok(Some(format!("{ADMIN_ONLY}{}", self.commands[0]))));
            }
            if self.is_admitted {
                return Some(Ok(None));
            }
        }
        let AnyText(asked) = known(authority, "requester_id")?;
        if !person.is_empty() && (person == asked || is_named) {
            return Some(Ok(None));
        }
        Some(Ok(Some(name(authority)?)))
    }
}

/// The open questions of a conversation, the oldest one first.
async fn pending(call: &Call) -> Result<Vec<Dict>, HermesError> {
    let args = json!([Object::argument("session_key")]);
    Live::name(call, PENDING).call("", args).await
}

/// The questions that an answer is for, or the refusal for the first one that the person may not answer. The answer
/// must go to exactly these questions, because another one can become the oldest one in the meantime.
async fn answerable(call: &Call, all: bool) -> Option<Result<(Vec<String>, Refusal), HermesError>> {
    let id: Option<String> = call.get("request_id")?;
    let choice: Option<String> = call.get("choice")?;
    let mut question = Question::of(call).await?;
    question.commands = commands_of(choice.as_deref());
    let mut pending = match pending(call).await {
        Ok(pending) => pending,
        Err(error) => return Some(Err(error)),
    };
    if let Some(id) = id.filter(|id| !id.is_empty()) {
        pending.retain(|Dict(entry)| entry.get("request_id") == Some(&json!(id)));
    } else if !all {
        pending.truncate(1);
    }
    let mut ids = Vec::new();
    for Dict(entry) in pending {
        match question.refusal(call, &entry).await? {
            Ok(None) => {}
            Ok(refusal) => return Some(Ok((Vec::new(), refusal))),
            Err(error) => return Some(Err(error)),
        }
        let id = entry.get("request_id").unwrap_or(&Value::Null);
        match text(&Live::argument(call, "session_key"), id).await {
            Ok(id) => ids.push(id),
            Err(error) => return Some(Err(error)),
        }
    }
    Some(Ok((ids, None)))
}

/// Only the person who opened a list of buttons can use it, and the admins. It is `None` when nobody knows the person,
/// because then nobody could use it.
async fn opener(call: &Call) -> Result<Value, HermesError> {
    let near = Live::argument(call, "event");
    let first = async |fields: &[&str]| {
        for field in fields {
            let value: Value = call.need(field).unwrap_or_default();
            if is_true(&value) {
                return text(&near, &value).await.map(Some);
            }
        }
        Ok(None)
    };
    let Some(person) = first(&[".event.user_id", ".event.source.user_id"]).await? else {
        return Ok(Value::Null);
    };
    let name = first(&[".event.user_name", ".event.source.user_name"]).await?;
    let kind = first(&[".event.source.chat_type"]).await?;
    Ok(json!({
        "requester_id": person,
        "requester_name": name.as_ref().unwrap_or(&person),
        "chat_type": kind.unwrap_or_default(),
        "approvers": [],
    }))
}
