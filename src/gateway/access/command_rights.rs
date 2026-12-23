//! Who may use which command in a chat app. It is `gateway/slash_access.py` of Hermes.
//!
//! The owner can name admins. Then an admin may use all commands, and the other people only the commands of a list. A
//! private chat and a group have their own admins. Without admins, everybody who may write may use all commands.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize, de::IgnoredAny};
use serde_json::{Map, Value, json};

use super::source::{Source, source_needs};
use crate::gateway::{
    python::{strip, words},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{AnyText, Object, Record, Set, Tuple, is_true, members, to_text},
    },
};

const FORMS: &str = "hermes_cli.commands:FOLDED_PERMISSION_FORMS";
const IS_SUBGOAL: &str = "hermes_cli.goal_command:is_subgoal_form";
const RUNTIME_FLAG: &str = "hermes_cli.codex_runtime_switch:runtime_flag_args";
const SAME_PERSON: &str = "gateway.slash_access:_whatsapp_principal_matcher";

const COMMANDS: &str = "user_allowed_commands";

/// Everybody may use these, so that a person can find out what else there is.
const ALWAYS: [&str; 2] = ["help", "whoami"];

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.slash_access:display_command", &[FORMS], |call| {
        let key: String = call.get("key")?;
        let forms: Map<String, Value> = call.need(FORMS)?;
        let form = forms.get(&key).cloned();
        Some(form.unwrap_or_else(|| format!("/{key}").into()).into())
    }),
    Rule::flow("gateway.slash_access:invocation_keys", &[], |call| {
        Box::pin(async move {
            let (command, args): (String, String) = (call.get("canonical")?, call.get("args")?);
            Some(match keys(&call, command, &args).await {
                Ok(keys) => Answer::of(&Tuple { items: keys })?,
                Err(error) => Answer::raises(error),
            })
        })
    }),
    Rule::flow(
        "gateway.slash_access:SlashAccessPolicy.is_admin",
        &[],
        |call| {
            Box::pin(async move {
                let AnyText(person) = call.get("user_id")?;
                let rights = Rights::from(call.get::<Record<Policy>>("self")?.fields);
                Some(Answer::result(rights.has_admin(&call, &person).await))
            })
        },
    ),
    Rule::plain(
        "gateway.slash_access:SlashAccessPolicy.user_runnable_commands",
        &[COMMANDS],
        |call| {
            let Set { items, .. } = call.need(COMMANDS)?;
            Answer::of(&frozen(with_deny(BTreeSet::from_iter(items))))
        },
    ),
    Rule::flow(
        "gateway.slash_access:SlashAccessPolicy.can_run",
        &[],
        |call| {
            Box::pin(async move {
                let AnyText(person) = call.get("user_id")?;
                let command = call.get::<Option<String>>("canonical_cmd")?;
                let command = command.unwrap_or_default();
                let rights = Rights::from(call.get::<Record<Policy>>("self")?.fields);
                let answer = rights.can_run(&call, &person, &command).await;
                Some(Answer::result(answer))
            })
        },
    ),
    Rule::plain("gateway.slash_access:_coerce_id_list", &[], |call| {
        Answer::of(&frozen(people(&call.get("raw")?)?))
    }),
    Rule::plain("gateway.slash_access:policy_from_extra", &[], |call| {
        let extra = settings(call.get("extra")?)?;
        let is_private = call.get::<String>("scope")? != "group";
        Rights::of_scope(&extra, is_private)?.answer()
    }),
    Rule::plain("gateway.slash_access:policy_for_chat_type", &[], |call| {
        let extra = settings(call.get("extra")?)?;
        Rights::of_chat(&extra, &call.get("chat_type")?)?.answer()
    }),
    Rule::flow(
        "gateway.slash_access:policy_for_source",
        source_needs!(".source"),
        |call| {
            Box::pin(async move {
                if is_none(&call, "gateway_config")? || is_none(&call, "source")? {
                    return Rights::default().answer();
                }
                let config = Live::argument(&call, "gateway_config");
                answer(of_source(&call, &config).await?)
            })
        },
    ),
    Rule::flow(
        "gateway.slash_access:policy_for_runner_source",
        source_needs!(
            ".source",
            CONFIG,
            ".runner.config.multiplex_profiles",
            ".runner._primary_profile_name",
        ),
        |call| {
            Box::pin(async move {
                if is_none(&call, "source")?
                    || call
                        .need::<Value>(CONFIG)
                        .is_none_or(|config| config.is_null())
                {
                    return Rights::default().answer();
                }
                answer(of_receiver(&call).await?)
            })
        },
    ),
];

const CONFIG: &str = ".runner.config";

fn is_none(call: &Call, name: &str) -> Option<bool> {
    call.get::<Option<IgnoredAny>>(name)
        .map(|value| value.is_none())
}

fn answer(rights: Result<Rights, HermesError>) -> Option<Answer> {
    match rights {
        Ok(rights) => rights.answer(),
        Err(error) => Some(Answer::raises(error)),
    }
}

/// The names that give the right to a command, and one of them is enough. A part of a command can have its own name.
/// Then the right to the whole command does not give the right to the part.
pub(super) async fn keys(
    call: &Call,
    command: String,
    args: &str,
) -> Result<Vec<String>, HermesError> {
    let ask = async |function: &str| {
        let function = Object::name(function);
        let answer = call.python::<Value>(&function, "", json!([args]), json!({}));
        answer.await
    };
    let key = match command.as_str() {
        "goal" if is_true(&ask(IS_SUBGOAL).await?) => "goal-add",
        "model" if !ask(RUNTIME_FLAG).await?.is_null() => "model-runtime",
        "status" => return Ok(vec![command, "status-egress".to_owned()]),
        "reload" => {
            let part = words(args).next().unwrap_or_default().to_lowercase();
            let key = match part.as_str() {
                "mcp" => "reload-mcp",
                "skills" => "reload-skills",
                _ => return Ok(vec![command]),
            };
            return Ok(vec![command, key.to_owned()]);
        }
        _ => return Ok(vec![command]),
    };
    Ok(vec![key.to_owned()])
}

fn frozen(items: BTreeSet<String>) -> Set<String> {
    let items = Vec::from_iter(items);
    Set {
        items,
        is_frozen: true,
    }
}

/// Who may say yes to a question may say no too.
fn with_deny(mut commands: BTreeSet<String>) -> BTreeSet<String> {
    if commands.contains("approve") {
        commands.insert("deny".to_owned());
    }
    commands
}

/// The rights for one kind of chat.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Rights {
    /// There are admins, so the lists count.
    is_on: bool,
    pub(super) admins: BTreeSet<String>,
    commands: BTreeSet<String>,
    /// A function that knows the other ids of a person.
    same_person: Option<Object>,
}

/// The same for Python.
#[derive(Deserialize, Serialize)]
pub(super) struct Policy {
    enabled: bool,
    admin_user_ids: Set<String>,
    user_allowed_commands: Set<String>,
    same_principal: Option<Object>,
}

impl From<Policy> for Rights {
    fn from(policy: Policy) -> Self {
        Self {
            is_on: policy.enabled,
            admins: policy.admin_user_ids.items.into_iter().collect(),
            commands: policy.user_allowed_commands.items.into_iter().collect(),
            same_person: policy.same_principal,
        }
    }
}

impl Rights {
    /// Admins, but no rule for the commands.
    pub(super) fn of_admins(admins: BTreeSet<String>) -> Self {
        Self {
            admins,
            ..Self::default()
        }
    }

    /// Whether the person is an admin. Without admins, everybody counts as one.
    /// It is `gateway.slash_access:_whatsapp_principal_matcher` of Hermes.
    async fn has_admin(&self, call: &Call, person: &str) -> Result<bool, HermesError> {
        if !self.is_on {
            return Ok(true);
        }
        if person.is_empty() || self.admins.contains(person) {
            return Ok(!person.is_empty());
        }
        // A person in WhatsApp can have another id than the one in the list.
        let Some(same_person) = &self.same_person else {
            return Ok(false);
        };
        let args = json!([person, frozen(self.admins.clone())]);
        let answer = call.python::<Value>(same_person, "", args, json!({}));
        Ok(is_true(&answer.await?))
    }

    pub(super) async fn can_run(
        &self,
        call: &Call,
        person: &str,
        command: &str,
    ) -> Result<bool, HermesError> {
        if self.has_admin(call, person).await? {
            return Ok(true);
        }
        let is_open =
            || ALWAYS.contains(&command) || with_deny(self.commands.clone()).contains(command);
        Ok(!command.is_empty() && is_open())
    }

    fn of_scope(extra: &Map<String, Value>, is_private: bool) -> Option<Self> {
        let list = |name| extra.get(name).unwrap_or(&Value::Null);
        let of_group = list("group_user_allowed_commands");
        let (admins, commands) = if is_private {
            let own = commands(list("user_allowed_commands"))?;
            let commands = if own.is_empty() {
                commands(of_group)?
            } else {
                own
            };
            (list("allow_admin_from"), commands)
        } else {
            (list("group_allow_admin_from"), commands(of_group)?)
        };
        let admins = people(admins)?;
        Some(Self {
            is_on: !admins.is_empty(),
            admins,
            commands,
            same_person: None,
        })
    }

    /// A chat without a kind can be private or a group. Then a person has only the rights that both kinds give.
    pub(super) fn of_chat(extra: &Map<String, Value>, kind: &Value) -> Option<Self> {
        let kind = match kind {
            Value::Null => String::new(),
            kind => strip(&to_text(kind)?).to_lowercase(),
        };
        if !kind.is_empty() {
            return Self::of_scope(extra, ["dm", "direct", "private"].contains(&kind.as_str()));
        }
        let (private, group) = (Self::of_scope(extra, true)?, Self::of_scope(extra, false)?);
        if private.is_on && group.is_on {
            return Some(Self {
                is_on: true,
                admins: &private.admins & &group.admins,
                commands: &private.commands & &group.commands,
                same_person: None,
            });
        }
        Some(if private.is_on { private } else { group })
    }

    fn answer(self) -> Option<Answer> {
        Answer::of(&Record {
            class: "gateway.slash_access:SlashAccessPolicy".to_owned(),
            fields: Policy {
                enabled: self.is_on,
                admin_user_ids: frozen(self.admins),
                user_allowed_commands: frozen(self.commands),
                same_principal: self.same_person,
            },
        })
    }
}

/// The settings of a chat app. Something that is no dictionary counts as empty.
pub(super) fn settings(extra: Value) -> Option<Map<String, Value>> {
    match extra {
        // Only Python can look into a dictionary with numbers as keys.
        Value::Object(extra) if extra.contains_key("$map") => None,
        Value::Object(extra) if !extra.keys().any(|key| key.starts_with('$')) => Some(extra),
        _ => Some(Map::new()),
    }
}

/// The ids in a list of the settings. It can be a list, a text with commas or one number.
pub(super) fn people(list: &Value) -> Option<BTreeSet<String>> {
    coerce(list, str::to_owned)
}

/// The commands in a list, without `/`. A command that got a new name counts under the new one.
/// It is `gateway.slash_access:_coerce_command_list` of Hermes.
fn commands(list: &Value) -> Option<BTreeSet<String>> {
    coerce(list, |name| {
        let name = name.trim_start_matches('/').to_lowercase();
        match name.replace('_', "-").as_str() {
            "subgoal" => "goal-add",
            "codex-runtime" => "model-runtime",
            "egress" => "status-egress",
            "commands" => "help-pages",
            "topup" => "billing",
            "reload-mcp" => "reload-mcp",
            "reload-skills" => "reload-skills",
            _ => return name,
        }
        .to_owned()
    })
}

/// It is `gateway.slash_access:_coerce_list` of Hermes.
fn coerce(list: &Value, clean: impl Fn(&str) -> String) -> Option<BTreeSet<String>> {
    let items: Vec<String> = match list {
        Value::Null => return Some(BTreeSet::new()),
        Value::String(text) => text.split(',').map(str::to_owned).collect(),
        list => match members(list) {
            Some(items) => items.iter().map(to_text).collect::<Option<_>>()?,
            None => vec![to_text(list)?],
        },
    };
    let items = items.iter().map(|item| clean(strip(item)));
    Some(items.filter(|item| !item.is_empty()).collect())
}

/// The rights in the chat of `source`, with the settings of `config`.
async fn of_source(call: &Call, config: &Live<'_>) -> Option<Result<Rights, HermesError>> {
    // A list that the gateway cannot read gives no rights, and it is no reason to stop.
    let app = async {
        let platforms = config.child("platforms").await.ok()??;
        let platform = json!([Object::argument("source.platform")]);
        platforms.make("get", platform).await.ok()?
    };
    let extra = match app.await {
        None => Value::Null,
        Some(app) => match app.known_field::<Value>("extra").await {
            Ok(Some(extra)) if extra.is_object() && extra.get("$ref").is_none() => extra,
            // Some tests give the dictionary itself.
            Ok(_) => app.field("").await.unwrap_or_default(),
            Err(error) => return Some(Err(error)),
        },
    };
    let kind = call.need(".source.chat_type").unwrap_or_default();
    let mut rights = Rights::of_chat(&settings(extra)?, &kind)?;
    let app: Option<Value> = call.need(".source.platform");
    let app = app.as_ref().and_then(|app| app.get("v")?.as_str());
    if rights.is_on && matches!(app, Some("whatsapp" | "whatsapp_cloud")) {
        let home = Source::of(call, ".source")?.receiver_home();
        let find = Live::name(call, SAME_PERSON);
        match find.make("", json!([home])).await {
            Ok(same) => {
                let same = serde_json::to_value(same).and_then(serde_json::from_value);
                rights.same_person = same.ok()?;
            }
            Err(error) => return Some(Err(error)),
        }
    }
    Some(Ok(rights))
}

/// The rights come from the settings of the profile whose bot got the message. If these settings are not there, only
/// the commands for everybody work.
async fn of_receiver(call: &Call) -> Option<Result<Rights, HermesError>> {
    let runner = Live::argument(call, "runner");
    let is_shared = call.need(".runner.config.multiplex_profiles");
    if is_shared.as_ref().is_some_and(is_true) {
        let source = Source::of(call, ".source")?;
        let owner = source.identity.map(|identity| identity.transport_profile);
        let owner = owner.or(source.profile).filter(|owner| !owner.is_empty());
        let AnyText(own) = call
            .maybe(".runner._primary_profile_name")
            .ok()?
            .unwrap_or_default();
        let own = if own.is_empty() { "default" } else { &own };
        if let Some(owner) = owner.filter(|owner| owner != own) {
            let configs = match runner.child("_profile_configs").await {
                Ok(configs) => configs,
                Err(error) => return Some(Err(error)),
            };
            let config = match configs {
                Some(configs) => configs.make("get", json!([owner])).await,
                None => Ok(None),
            };
            return match config {
                Ok(Some(config)) => of_source(call, &config).await,
                Ok(None) => Some(Ok(Rights {
                    is_on: true,
                    ..Rights::default()
                })),
                Err(error) => Some(Err(error)),
            };
        }
    }
    match runner.child("config").await {
        Ok(Some(config)) => of_source(call, &config).await,
        Ok(None) => Some(Ok(Rights::default())),
        Err(error) => Some(Err(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().copied().map(str::to_owned).collect()
    }

    #[test]
    fn a_chat_without_a_kind_gives_only_the_rights_of_both_kinds() {
        let extra = json!({
            "allow_admin_from": ["1", 2], "group_allow_admin_from": "2, 3",
            "user_allowed_commands": ["/New", "egress"], "group_user_allowed_commands": "new",
        });
        let extra = settings(extra).unwrap();
        let rights = Rights::of_chat(&extra, &Value::Null).unwrap();
        assert_eq!(
            (rights.admins, rights.commands),
            (set(&["2"]), set(&["new"]))
        );
        let rights = Rights::of_chat(&extra, &"DM ".into()).unwrap();
        assert_eq!(rights.commands, set(&["new", "status-egress"]));
        let rights = Rights::of_chat(&extra, &"channel".into()).unwrap();
        assert_eq!(rights.admins, set(&["2", "3"]));
    }

    #[test]
    fn the_admins_of_one_kind_close_a_chat_without_a_kind() {
        let extra = settings(json!({"group_allow_admin_from": 7})).unwrap();
        let rights = Rights::of_chat(&extra, &"".into()).unwrap();
        assert_eq!((rights.is_on, rights.admins), (true, set(&["7"])));
        assert!(!Rights::of_chat(&extra, &"dm".into()).unwrap().is_on);
    }
}
