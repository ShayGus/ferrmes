//! Who may write to a bot. It is a part of `gateway/authz_mixin.py` of Hermes.
//!
//! The agent can use the computer of the owner, so the answer is no as long as nothing says yes. These things say yes:
//! the relay that already checked the sender, a list of chats, a rule for other bots, a role in the chat app, a pairing
//! code, a list of people, and a setting that allows everybody. All lists come from the profile with the bot, and not
//! from the profile that answers.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::{
    adapters::{Gateway, flag, get, method, object, or_empty, text},
    nostr,
    people::{is_whatsapp, split},
    source::{App, Source, source_needs},
    whatsapp::{self, Names},
};
use crate::gateway::{
    python::{self, NoValue, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Set, Truth, is_true, members},
    },
};

type Ids = BTreeSet<String>;
type Yes = Result<bool, HermesError>;

const ALL_PEOPLE: &str = "GATEWAY_ALLOWED_USERS";
const EVERYBODY: &str = "GATEWAY_ALLOW_ALL_USERS";
/// The people who may write in groups. Only Telegram has such a list.
const TELEGRAM_GROUP_PEOPLE: &str = "TELEGRAM_GROUP_ALLOWED_USERS";
/// The names of a plugin's settings are in its entry, so a plugin has the same rights as an app of Hermes.
const FIELD: &str = "gateway.platform_env:authz_field";

pub(super) const RULES: &[Rule] = &[
    Rule::flow("gateway.authz_mixin:_env_truthy", &[], |call| {
        Box::pin(async move {
            let name: String = call.get("name")?;
            Some(Answer::result(Gateway::of(&call).is_on(&name).await))
        })
    }),
    Rule::flow("gateway.authz_mixin:authz_field", &[], |call| {
        Box::pin(async move {
            let args = ["name", "field", "entry"].map(Object::argument);
            let read = Live::name(&call, FIELD);
            Some(object(read.make("", json!(args), json!({})).await))
        })
    }),
    Rule::flow(
        "gateway.authz_mixin:_group_chat_env",
        &[".platform.value"],
        |call| {
            Box::pin(async move {
                let gateway = Gateway::of(&call);
                let app = call.need(".platform.value").map(App);
                let entry = Live::argument(&call, "entry").child("").await;
                Some(Answer::result(match entry {
                    Ok(None) => match gateway.entry(app.as_ref()).await {
                        Ok(entry) => gateway.chats_setting(app.as_ref(), entry.as_ref()).await,
                        Err(error) => Err(error),
                    },
                    Ok(entry) => gateway.chats_setting(app.as_ref(), entry.as_ref()).await,
                    Err(error) => Err(error),
                }))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:_registry_entry",
        &[".platform.value"],
        |call| {
            Box::pin(async move {
                let app = call.need(".platform.value").map(App);
                Some(object(Gateway::of(&call).entry(app.as_ref()).await))
            })
        },
    ),
    Rule::flow("gateway.authz_mixin:_coerce_allow_set", &[], |call| {
        Box::pin(async move {
            let raw = call.get("raw")?;
            let ids = ids_of(&Live::argument(&call, "raw"), &raw).await;
            Some(Answer::result(ids.map(set)))
        })
    }),
    Rule::plain("gateway.authz_mixin:_allows", &[], |call| {
        let Set { items, .. }: Set<String> = call.get("allowed")?;
        let id: Option<String> = call.get("candidate")?;
        Some(allows(&items.into_iter().collect(), id.as_deref()).into())
    }),
    Rule::flow("gateway.authz_mixin:_adapter_config_extra", &[], |call| {
        Box::pin(async move {
            let adapter = Live::argument(&call, "adapter");
            Some(or_empty(adapter.child("config.extra").await))
        })
    }),
    Rule::plain(
        "gateway.authz_mixin:_principal_matches_allowlist",
        source_needs!(
            ".source",
            whatsapp::FOLDERS,
            whatsapp::HOME,
            whatsapp::LAUNCH_HOME
        ),
        |call| {
            let source = Source::of(call, ".source")?;
            let person: String = call.get("user_id")?;
            let Set { items, .. }: Set<String> = call.get("allowed_ids")?;
            Some(is_in(call, &source, &person, items.into_iter().collect())?.into())
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._adapter_flag",
        &[],
        |call| {
            Box::pin(async move {
                let (app, name): (Value, String) = (call.get("platform")?, call.get("name")?);
                let profile: Option<String> = call.get("profile")?;
                let gateway = Gateway::of(&call);
                Some(Answer::result(
                    gateway.adapter_says(&app, &name, profile.as_deref()).await,
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._config_extra",
        &[],
        |call| {
            Box::pin(async move {
                let settings = Gateway::of(&call).settings_of(&call.get("platform")?).await;
                Some(or_empty(settings.map(|(settings, _)| settings)))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._adapter_setting",
        &[],
        |call| {
            Box::pin(async move {
                let (field, key): (String, String) = (call.get("attr")?, call.get("extra_key")?);
                let profile: Option<String> = call.get("profile")?;
                let gateway = Gateway::of(&call);
                let app = call.get("platform")?;
                let value = gateway.setting_of(&app, &field, &key, profile.as_deref());
                Some(Answer::result(value.await))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._adapter_policy",
        &[],
        |call| {
            Box::pin(async move {
                let (app, kind): (Value, String) = (call.get("platform")?, call.get("kind")?);
                let profile: Option<String> = call.get("profile")?;
                let gateway = Gateway::of(&call);
                Some(Answer::result(
                    gateway.policy(&app, &kind, profile.as_deref()).await,
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._adapter_group_has_sender_allowlist",
        &[],
        |call| {
            Box::pin(async move {
                let (app, chat): (Value, Option<String>) =
                    (call.get("platform")?, call.get("chat_id")?);
                let profile: Option<String> = call.get("profile")?;
                let gateway = Gateway::of(&call);
                let answer = gateway.group_has_list(&app, chat.as_deref(), profile.as_deref());
                Some(Answer::result(answer.await))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._pairing_store_for",
        &[".source.profile"],
        |call| {
            Box::pin(async move {
                let profile: Option<Option<String>> = call.maybe(".source.profile").ok()?;
                let store = Gateway::of(&call)
                    .pairing_store(profile.flatten().as_deref())
                    .await;
                Some(object(store))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._adapter_extra_for_source",
        &[],
        |call| Box::pin(async move { Some(or_empty(Gateway::of(&call).bot_settings().await)) }),
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._own_policy_authorizes",
        source_needs!(".source"),
        |call| {
            Box::pin(async move {
                let sender = Sender::of(&call)?;
                let is_group: Truth = call.get("is_group")?;
                let profile: Option<String> = call.get("adapter_profile")?;
                let gateway = Gateway::of(&call);
                let answer = gateway.bot_rule(&sender, is_group.0, profile.as_deref());
                Some(Answer::result(answer.await))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._own_policy_authorizes_scope",
        source_needs!(".source"),
        |call| {
            Box::pin(async move {
                let sender = Sender::of(&call)?;
                let is_group: Truth = call.get("is_group")?;
                let profile: Option<String> = call.get("adapter_profile")?;
                let gateway = Gateway::of(&call);
                let answer = gateway.bot_rule_in(&sender, is_group.0, profile.as_deref());
                Some(Answer::result(answer.await))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._adapter_extra_allowlist_authorizes",
        source_needs!(".source"),
        |call| {
            Box::pin(async move {
                let sender = Sender::of(&call)?;
                let is_group: Truth = call.get("is_group")?;
                let gateway = Gateway::of(&call);
                Some(Answer::result(
                    gateway.bot_list_allows(&sender, is_group.0).await,
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._adapter_resolved_allowlist_ids",
        &[],
        |call| {
            Box::pin(async move {
                Some(Answer::result(
                    Gateway::of(&call).ids_found_by_bot().await.map(set),
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._adapter_allowlist_aliases",
        &[],
        |call| {
            Box::pin(async move {
                let Set { items, .. }: Set<String> = call.get("entries")?;
                let ids = Gateway::of(&call)
                    .ids_in(&items.into_iter().collect())
                    .await;
                Some(Answer::result(ids.map(set)))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._chat_scoped_grant",
        source_needs!(".source"),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                let profile: Option<String> = call.get("adapter_profile")?;
                let asks_bot: Truth = call.get("allow_adapter_delegation")?;
                let is_group: Truth = call.get("is_group")?;
                let gateway = Gateway::of(&call);
                let answer =
                    gateway.chat_allows(&source, profile.as_deref(), is_group.0, asks_bot.0);
                Some(Answer::result(answer.await))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._legacy_telegram_chat_grant",
        source_needs!(".source"),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                let list: String = call.get("group_user_allowlist")?;
                let gateway = Gateway::of(&call);
                let answer = gateway.old_list_allows(source.chat_id.as_deref(), &list);
                Some(Answer::result(answer.await))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._principal_authorized",
        source_needs!(
            ".source",
            whatsapp::FOLDERS,
            whatsapp::HOME,
            whatsapp::LAUNCH_HOME
        ),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                let asks_bot: Truth = call.get("allow_adapter_delegation")?;
                Gateway::of(&call).may_write(&source, asks_bot.0).await
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._get_unauthorized_dm_behavior",
        &[],
        |call| {
            Box::pin(async move {
                let app: Option<App> = call.get("platform")?;
                let profile: Option<String> = call.get("profile")?;
                let gateway = Gateway::of(&call);
                Some(object(
                    gateway
                        .answer_to_strangers(app.as_ref(), profile.as_deref())
                        .await,
                ))
            })
        },
    ),
];

fn set(items: impl IntoIterator<Item = String>) -> Value {
    json!(Set {
        items: items.into_iter().collect(),
        is_frozen: false
    })
}

/// The ids of a list in the settings. It is a list of YAML, a list in the form of JSON, or a text with commas.
pub(super) async fn ids_of(near: &Live<'_>, raw: &Value) -> Result<Ids, HermesError> {
    let list = match raw {
        Value::Null => return Ok(Ids::new()),
        Value::String(list) if list.trim_start_matches(python::is_space).starts_with('[') => {
            match python::parse(list) {
                Ok(list @ Value::Array(_)) => Some(list),
                Ok(_) | Err(NoValue::Broken) => None,
                Err(NoValue::OnlyPython) => {
                    let read = near.other("gateway.platforms._shared:decode_json_list_literal");
                    Some(read.call("", json!([raw]), json!({})).await?)
                }
            }
        }
        _ => None,
    };
    let raw = list.as_ref().unwrap_or(raw);
    if let Value::Array(items) = raw {
        let mut ids = Ids::new();
        for item in items {
            let id = text(near, item).await?;
            ids.extend(Some(strip(&id).to_owned()).filter(|id| !id.is_empty()));
        }
        return Ok(ids);
    }
    Ok(split(&text(near, raw).await?).map(str::to_owned).collect())
}

/// `*` allows everybody.
fn allows(list: &Ids, id: Option<&str>) -> bool {
    list.contains("*") || id.is_some_and(|id| list.contains(id))
}

/// Whether a list has the person, with any of the names of the person. The name that a person chose does not count,
/// because everybody can choose the same one. `None` is a home that only Python can read.
fn is_in(call: &Call, source: &Source, person: &str, mut list: Ids) -> Option<bool> {
    let mut ids = Ids::from([person.to_owned()]);
    if is_whatsapp(source.app()) {
        let names = Names::of(call, source.receiver_home())?;
        let all: Ids = list.iter().flat_map(|id| names.all(id)).collect();
        if !all.is_empty() {
            list = all;
        }
        ids.extend(names.all(person));
        ids.extend(Some(whatsapp::normalize(person)).filter(|id| !id.is_empty()));
    }
    if source.app() == "buzz" {
        // A message has the form for programs, and the owner can write the other form into the list.
        let more = nostr::hex_forms(&list);
        list.extend(more);
        ids.extend(
            person
                .starts_with("npub")
                .then(|| nostr::to_hex(person))
                .flatten(),
        );
    }
    Some(!ids.is_disjoint(&list))
}

/// Whether the value is a dictionary, and not another thing that JSON writes in the same way.
fn is_dictionary(value: &Value) -> bool {
    value.as_object().is_some_and(|content| {
        let tag = content.keys().next().filter(|key| key.starts_with('$'));
        tag.is_none_or(|tag| tag == "$map")
    })
}

/// The rows of a dictionary that have a text as the key.
fn rows(dictionary: &Value) -> Vec<(&str, &Value)> {
    let Some(content) = dictionary.as_object() else {
        return Vec::new();
    };
    match content.get("$map").and_then(Value::as_array) {
        Some(rows) => rows
            .iter()
            .filter_map(|row| Some((row.get(0)?.as_str()?, row.get(1)?)))
            .collect(),
        None => content
            .iter()
            .map(|(key, value)| (key.as_str(), value))
            .collect(),
    }
}

/// The rules of the bot for one group. The name of the group can have other capital letters in the settings.
fn group<'a>(groups: &'a Value, chat: &str) -> Option<&'a Value> {
    let rows = rows(groups);
    let find = |name: &str| {
        rows.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, group)| *group)
    };
    if let Some(group) = find(chat).filter(|group| is_dictionary(group)) {
        return Some(group);
    }
    let name = chat.to_lowercase();
    let same = rows
        .iter()
        .find(|(key, group)| key.to_lowercase() == name && is_dictionary(group));
    let group = same.map(|(_, group)| *group).or_else(|| find("*"));
    group.filter(|group| is_dictionary(group))
}

struct Sender {
    source: Source,
    /// The id of the person.
    id: String,
}

impl Sender {
    fn of(call: &Call) -> Option<Self> {
        let source = Source::of(call, ".source")?;
        let id = call.get("user_id")?;
        Some(Self { source, id })
    }

    /// Without the kind of the chat, it can be a group or a private chat.
    fn has_no_kind(&self) -> bool {
        self.source.kind().is_empty()
    }
}

impl<'a> Gateway<'a> {
    /// A setting of the profile with the bot. A profile without this setting does not get the one of another profile.
    async fn setting(&self, name: &str) -> Result<String, HermesError> {
        if name.is_empty() {
            return Ok(String::new());
        }
        let read = self.name("gateway.authz_mixin:_auth_env");
        read.call("", json!([name]), json!({})).await
    }

    async fn is_on(&self, name: &str) -> Yes {
        let value = self.setting(name).await?.to_lowercase();
        Ok(["true", "1", "yes"].contains(&value.as_str()))
    }

    /// What the app says about itself. The plugins must be there, because an app without an entry has no lists.
    async fn entry(&self, app: Option<&App>) -> Result<Option<Live<'a>>, HermesError> {
        let Some(App(app)) = app else {
            return Ok(None);
        };
        let find = self.name("hermes_cli.plugins:discover_plugins");
        find.make("", json!([]), json!({})).await.ok();
        let entries = self.name("gateway.platform_registry:platform_registry");
        let entry = entries.make("get", json!([app]), json!({})).await;
        Ok(entry.unwrap_or_default())
    }

    async fn field_of(
        &self,
        App(app): &App,
        field: &str,
        entry: Option<&Live<'a>>,
    ) -> Result<Value, HermesError> {
        let read = self.name(FIELD);
        read.call("", json!([app, field, entry]), json!({})).await
    }

    /// The name of a setting of this app. It is empty if the app does not have it.
    async fn name_of_setting(
        &self,
        app: &App,
        field: &str,
        entry: Option<&Live<'a>>,
    ) -> Result<String, HermesError> {
        let name = self.field_of(app, field, entry).await?;
        Ok(name.as_str().unwrap_or_default().to_owned())
    }

    /// The name of the setting with the chats where everybody may write.
    async fn chats_setting(
        &self,
        app: Option<&App>,
        entry: Option<&Live<'a>>,
    ) -> Result<String, HermesError> {
        match app {
            Some(app) => {
                self.name_of_setting(app, "group_allowed_chats_env", entry)
                    .await
            }
            None => Ok(String::new()),
        }
    }

    async fn rights_adapter(
        &self,
        app: &Value,
        profile: Option<&str>,
    ) -> Result<Option<Live<'a>>, HermesError> {
        let args = json!([app, profile]);
        self.this
            .make("_authorization_adapter", args, json!({}))
            .await
    }

    /// The adapter that answers this message.
    async fn answering(&self) -> Result<Option<Live<'a>>, HermesError> {
        let args = json!([Object::argument("source")]);
        self.this
            .make("_delivery_adapter_for", args, json!({}))
            .await
    }

    async fn bot_settings(&self) -> Result<Option<Live<'a>>, HermesError> {
        match self.answering().await? {
            Some(adapter) => adapter.child("config.extra").await,
            None => Ok(None),
        }
    }

    async fn adapter_says(&self, app: &Value, name: &str, profile: Option<&str>) -> Yes {
        if !is_true(app) {
            return Ok(false);
        }
        match self.rights_adapter(app, profile).await? {
            Some(adapter) => flag(&adapter, name).await,
            None => Ok(false),
        }
    }

    /// The settings of an app, as the object and as its value.
    async fn settings_of(&self, app: &Value) -> Result<(Option<Live<'a>>, Value), HermesError> {
        let apps = self.this.child("config.platforms").await?;
        let app = get(apps.as_ref(), app).await?;
        let settings = match app {
            Some(app) => app.child("extra").await?,
            None => None,
        };
        let value: Value = match &settings {
            Some(settings) => settings.field("").await?,
            None => Value::Null,
        };
        Ok(if is_dictionary(&value) {
            (settings, value)
        } else {
            (None, Value::Null)
        })
    }

    async fn known_setting(&self, app: &Value, key: &str) -> Result<Value, HermesError> {
        let (_, settings) = self.settings_of(app).await?;
        let value = rows(&settings).into_iter().find(|(name, _)| *name == key);
        Ok(value.map_or(Value::Null, |(_, value)| value.clone()))
    }

    /// A setting as the adapter uses it, or else the one of the file.
    async fn setting_of(
        &self,
        app: &Value,
        field: &str,
        key: &str,
        profile: Option<&str>,
    ) -> Result<Value, HermesError> {
        if let Some(adapter) = self.rights_adapter(app, profile).await?
            && let Some(value) = adapter.known_field::<Value>(field).await?
        {
            return Ok(value);
        }
        self.known_setting(app, key).await
    }

    /// `kind` is `dm` or `group`. The answer is `open`, `allowlist`, `disabled` or `pairing`, or an empty text.
    async fn policy(
        &self,
        app: &Value,
        kind: &str,
        profile: Option<&str>,
    ) -> Result<String, HermesError> {
        if !is_true(app) {
            return Ok(String::new());
        }
        let field = format!("_{kind}_policy");
        let value = self.setting_of(app, &field, &field[1..], profile).await?;
        self.small_text(&value).await
    }

    /// `str(value or "").strip().lower()`.
    async fn small_text(&self, value: &Value) -> Result<String, HermesError> {
        if !is_true(value) {
            return Ok(String::new());
        }
        Ok(strip(&text(&self.this, value).await?).to_lowercase())
    }

    /// Whether the bot has a list of senders for this group. Then the bot already checked the sender.
    async fn group_has_list(&self, app: &Value, chat: Option<&str>, profile: Option<&str>) -> Yes {
        let Some(chat) = chat.filter(|chat| is_true(app) && !chat.is_empty()) else {
            return Ok(false);
        };
        let groups = self.setting_of(app, "_groups", "groups", profile).await?;
        let Some(group) = group(&groups, chat).filter(|_| is_dictionary(&groups)) else {
            return Ok(false);
        };
        let rows = rows(group);
        let list = ["allow_from", "allowFrom"].iter().find_map(|name| {
            let list = rows.iter().find(|(key, _)| key == name)?.1;
            is_true(list).then_some(list)
        });
        match list {
            Some(Value::String(list)) => Ok(!strip(list).is_empty()),
            Some(list) if list.get("frozen") != Some(&Value::Bool(true)) => {
                for id in members(list).into_iter().flatten() {
                    if !strip(&text(&self.this, id).await?).is_empty() {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            _ => Ok(false),
        }
    }

    /// The list of the people with a pairing code. A profile whose list is not ready yet has none, because the people
    /// of another profile have no rights here.
    async fn pairing_store(&self, profile: Option<&str>) -> Result<Option<Live<'a>>, HermesError> {
        if let Some(profile) = profile.filter(|profile| !profile.is_empty()) {
            if let Some(stores) = self.this.child("pairing_stores").await?
                && stores
                    .call("__contains__", json!([profile]), json!({}))
                    .await?
            {
                return stores
                    .make("__getitem__", json!([profile]), json!({}))
                    .await;
            }
            let own: Option<Value> = self.this.known_field("_primary_profile_name").await?;
            if own.filter(is_true).unwrap_or_else(|| "default".into()) != profile {
                return Ok(None);
            }
        }
        self.this.child("pairing_store").await
    }

    /// What the rules of the bot say. `None` means that they say nothing. Without the kind of the chat, both rules
    /// must allow it.
    async fn bot_rule(
        &self,
        sender: &Sender,
        is_group: bool,
        profile: Option<&str>,
    ) -> Result<Option<bool>, HermesError> {
        if !sender.has_no_kind() {
            return self.bot_rule_in(sender, is_group, profile).await;
        }
        let answers = (
            self.bot_rule_in(sender, true, profile).await?,
            self.bot_rule_in(sender, false, profile).await?,
        );
        Ok(match answers {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (Some(true), Some(true)) => Some(true),
            _ => None,
        })
    }

    /// Only a list counts. A bot that is open for everybody does not give the right to use the agent.
    async fn bot_rule_in(
        &self,
        sender: &Sender,
        is_group: bool,
        profile: Option<&str>,
    ) -> Result<Option<bool>, HermesError> {
        let app = json!(sender.source.platform);
        let chat = sender.source.chat_id.as_deref();
        if is_group && self.group_has_list(&app, chat, profile).await? {
            return Ok(Some(true));
        }
        let kind = if is_group { "group" } else { "dm" };
        if self.policy(&app, kind, profile).await? != "allowlist" {
            return Ok(None);
        }
        if !is_group {
            // The bot can have the list of its start, and the owner can have changed it.
            let named = json!({"profile": profile});
            let adapter = self
                .this
                .make("_authorization_adapter", json!([app]), named)
                .await?;
            if let Some(check) = method(adapter.as_ref(), "_is_dm_allowed").await? {
                let Truth(answer) = check.call("", json!([sender.id]), json!({})).await?;
                return Ok(Some(answer));
            }
        }
        Ok(Some(true))
    }

    /// Whether a list in the settings of the bot has the person. Without the kind of the chat, both lists must have
    /// the person.
    async fn bot_list_allows(&self, sender: &Sender, is_group: bool) -> Yes {
        let Some(adapter) = self.answering().await? else {
            return Ok(false);
        };
        if sender.has_no_kind() {
            return Ok(self.bot_list_has(&adapter, sender, true).await?
                && self.bot_list_has(&adapter, sender, false).await?);
        }
        self.bot_list_has(&adapter, sender, is_group).await
    }

    async fn bot_list_has(&self, adapter: &Live<'a>, sender: &Sender, is_group: bool) -> Yes {
        let settings = adapter.child("config.extra").await?;
        let list = async |key: &str| match &settings {
            Some(settings) => settings.call("get", json!([key]), json!({})).await,
            None => Ok(Value::Null),
        };
        let covers_groups: Option<Value> = adapter.known_field("allow_from_covers_groups").await?;
        let app = sender.source.app();
        let keys: &[&str] = match (is_group, covers_groups == Some(Value::Bool(true))) {
            (true, true) if app == "telegram" => &["allow_from", "group_allow_from"],
            (true, false) => &["group_allow_from"],
            _ => &["allow_from"],
        };
        let mut ids = Ids::new();
        for key in keys {
            ids.extend(ids_of(adapter, &list(key).await?).await?);
        }
        if ids.is_empty()
            && let Some(app) = &sender.source.platform
        {
            // An app of a plugin can have its list under another name.
            let entry = self.entry(Some(app)).await?;
            let field = self
                .field_of(app, "allowed_users_env", entry.as_ref())
                .await?;
            if is_true(&field) {
                let list = list("allowed_users").await?;
                if is_true(&list) {
                    ids = ids_of(adapter, &list).await?;
                }
            }
        }
        if ids.is_empty() {
            return Ok(false);
        }
        ids.extend(self.ids_in(&ids).await?);
        if let Some(write) = method(Some(adapter), "normalize_user_id").await? {
            let mut clean = Ids::new();
            for id in ids {
                match write.call("", json!([id]), json!({})).await? {
                    Value::String(id) if !id.is_empty() => clean.insert(id),
                    same if !is_true(&same) => clean.insert(id),
                    // Something else is never the same as an id.
                    _ => false,
                };
            }
            ids = clean;
        }
        Ok(allows(&ids, Some(&sender.id)))
    }

    /// The ids that the bot found for the names in the list, for example in Discord.
    async fn ids_found_by_bot(&self) -> Result<Ids, HermesError> {
        let adapter = self.answering().await.unwrap_or_default();
        let Some(find) = method(adapter.as_ref(), "resolved_allowlist_user_ids").await? else {
            return Ok(Ids::new());
        };
        let found: Value = find
            .call("", json!([]), json!({}))
            .await
            .unwrap_or_default();
        let mut ids = Ids::new();
        for id in members(&found).into_iter().flatten() {
            if matches!(id, Value::String(_) | Value::Bool(_)) || id.is_i64() || id.is_u64() {
                let id = text(&self.this, id).await?;
                ids.extend(Some(strip(&id).to_owned()).filter(|id| !id.is_empty()));
            }
        }
        Ok(ids)
    }

    /// The ids in entries such as `<@123>` or `user:123`. `*` only counts as it is.
    async fn ids_in(&self, entries: &Ids) -> Result<Ids, HermesError> {
        let adapter = self.answering().await.unwrap_or_default();
        let mut ids = Ids::new();
        if let Some(read) = method(adapter.as_ref(), "allowlist_user_id_alias").await? {
            for entry in entries {
                let id: Value = read.call("", json!([entry]), json!({})).await?;
                let id = id.as_str().filter(|id| !["", "*"].contains(id));
                ids.extend(id.map(str::to_owned));
            }
        }
        Ok(ids)
    }

    /// The rights that do not need the id of the person.
    async fn chat_allows(
        &self,
        source: &Source,
        profile: Option<&str>,
        is_group: bool,
        asks_bot: bool,
    ) -> Yes {
        // The relay checks the sender before it sends a message to this gateway.
        if asks_bot
            && (source.delivered_via_upstream_relay.0
                || self
                    .adapter_says(
                        &json!(source.platform),
                        "authorization_is_upstream",
                        profile,
                    )
                    .await?)
        {
            return Ok(true);
        }
        let chat = source.chat_id.as_deref().filter(|chat| !chat.is_empty());
        if is_group && chat.is_some() {
            let entry = self.entry(source.platform.as_ref()).await?;
            let name = self
                .chats_setting(source.platform.as_ref(), entry.as_ref())
                .await?;
            if !name.is_empty() {
                let chats = self.setting(&name).await?.into();
                if allows(&ids_of(&self.this, &chats).await?, chat) {
                    return Ok(true);
                }
            }
            // Python hides an error here too. Then the other rules decide.
            if self.bot_settings_allow_chat(chat).await.unwrap_or(false) {
                return Ok(true);
            }
        }
        if source.is_bot.0 {
            return self.allows_bots(source).await;
        }
        Ok(false)
    }

    async fn bot_settings_allow_chat(&self, chat: Option<&str>) -> Yes {
        let Some(settings) = self.bot_settings().await? else {
            return Ok(false);
        };
        let chats: Value = settings
            .call("get", json!(["group_allowed_chats"]), json!({}))
            .await?;
        Ok(is_true(&chats) && allows(&ids_of(&self.this, &chats).await?, chat))
    }

    /// Whether other bots may write. The message of a bot does not always have an id.
    async fn allows_bots(&self, source: &Source) -> Yes {
        let app = source.platform.as_ref().ok_or_else(no_app)?;
        let entry = self.entry(Some(app)).await?;
        let name = self
            .name_of_setting(app, "allow_bots_env", entry.as_ref())
            .await?;
        if name.is_empty() {
            return Ok(false);
        }
        let settings = self.bot_settings().await.unwrap_or_default();
        let settings = settings.map_or_else(|| json!({}), |settings| json!(settings));
        let read = self.name("gateway.authz_mixin:_extra_or_secret");
        let args = json!([settings, "allow_bots", name, "none"]);
        let mode: Value = read.call("", args, json!({})).await?;
        let mode = text(&self.this, &mode).await?.to_lowercase();
        Ok(["mentions", "all"].contains(&strip(&mode)))
    }

    /// The list of people in Telegram groups once also had the ids of chats. They start with `-`.
    async fn old_list_allows(&self, chat: Option<&str>, list: &str) -> Yes {
        let chats: Ids = split(list)
            .filter(|id| id.starts_with('-'))
            .map(str::to_owned)
            .collect();
        if chats.is_empty() {
            return Ok(false);
        }
        let warned = "_warned_telegram_group_users_legacy";
        if !flag(&self.this, warned).await? {
            let text = "TELEGRAM_GROUP_ALLOWED_USERS contains chat-ID-shaped values \
                        (%s). Treating them as chat IDs for backward compatibility. \
                        Move chat IDs to TELEGRAM_GROUP_ALLOWED_CHATS — the _USERS var \
                        is now for sender user IDs.";
            let ids = chats
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(",");
            let log = self.name("gateway.run:logger");
            log.make("warning", json!([text, ids]), json!({})).await?;
            self.this.set(warned, true).await?;
        }
        Ok(chat.is_some_and(|chat| chats.contains(chat)))
    }

    /// Whether the sender may write. The limit for bots that answer each other comes later. `None` means that only
    /// Python can read the ids.
    async fn may_write(&self, source: &Source, asks_bot: bool) -> Option<Answer> {
        match self.rights(source, asks_bot).await {
            Ok(Decision::Known(answer)) => Some(answer.into()),
            Ok(Decision::InList { id, list }) => Some(is_in(self.call, source, &id, list)?.into()),
            Err(error) => Some(Answer::raises(error)),
        }
    }

    async fn rights(&self, source: &Source, asks_bot: bool) -> Result<Decision, HermesError> {
        let known = |answer| Ok(Decision::Known(answer));
        // The app of Hermes on this computer has its own rules.
        let local = self.name("gateway.session_local:authorize_local_source");
        let args = json!([self.this, Object::argument("source")]);
        if let Some(Truth(answer)) = local.call("", args, json!({})).await? {
            return known(answer);
        }
        // A webhook has a signature. Some services send only events, and there is no person to check.
        let entry = self.entry(source.platform.as_ref()).await?;
        let is_trusted = match &entry {
            Some(entry) => entry.known_field::<Value>("trusted_inbound").await?,
            None => None,
        };
        if source.app() == "webhook" || is_trusted == Some(Value::Bool(true)) {
            return known(true);
        }
        let args = json!([Object::argument("source")]);
        let profile = self
            .this
            .call("_adapter_profile_for_source", args, json!({}));
        let profile: Option<String> = profile.await?;
        let profile = profile.as_deref();
        let kind = source.kind();
        let is_group = ["group", "forum", "channel"].contains(&kind.as_str());
        let has_group_lists = ["group", "forum"].contains(&kind.as_str());
        if self
            .chat_allows(source, profile, is_group, asks_bot)
            .await?
        {
            return known(true);
        }
        let Some(id) = source.user_id.clone().filter(|id| !id.is_empty()) else {
            return known(false);
        };
        let app = source.platform.as_ref().ok_or_else(no_app)?;
        let entry = entry.as_ref();
        let everybody = self.name_of_setting(app, "allow_all_env", entry).await?;
        if self.is_on(&everybody).await? || (asks_bot && source.role_authorized.0) {
            return known(true);
        }
        if self.has_code(app, &id).await? {
            return known(true);
        }
        let lists = self.lists(app, entry, has_group_lists).await?;
        if !lists.are_empty() {
            return self.rights_of_lists(source, id, lists).await;
        }
        let sender = Sender {
            source: source.clone(),
            id,
        };
        let own_rules = "enforces_own_access_policy";
        if asks_bot
            && self.adapter_says(&json!(app), own_rules, profile).await?
            && let Some(answer) = self.bot_rule(&sender, is_group, profile).await?
        {
            return known(answer);
        }
        known(self.bot_list_allows(&sender, is_group).await? || self.is_on(EVERYBODY).await?)
    }

    async fn lists(
        &self,
        app: &App,
        entry: Option<&Live<'a>>,
        has_group_lists: bool,
    ) -> Result<Lists, HermesError> {
        let people = self
            .name_of_setting(app, "allowed_users_env", entry)
            .await?;
        let mut lists = Lists {
            people: self.setting(&people).await?,
            all_people: self.setting(ALL_PEOPLE).await?,
            ..Lists::default()
        };
        if has_group_lists {
            if app.0 == "telegram" {
                lists.group_people = self.setting(TELEGRAM_GROUP_PEOPLE).await?;
            }
            let chats = self.chats_setting(Some(app), entry).await?;
            lists.group_chats = self.setting(&chats).await?;
        }
        Ok(lists)
    }

    async fn rights_of_lists(
        &self,
        source: &Source,
        id: String,
        lists: Lists,
    ) -> Result<Decision, HermesError> {
        let chat = source.chat_id.as_deref().filter(|chat| !chat.is_empty());
        if chat.is_some() {
            let chats = ids_of(&self.this, &lists.group_chats.into()).await?;
            if allows(&chats, chat) || self.old_list_allows(chat, &lists.group_people).await? {
                return Ok(Decision::Known(true));
            }
        }
        let app_has_list = !lists.people.is_empty();
        let app_people = ids_of(&self.this, &lists.people.into()).await?;
        let mut list = app_people.clone();
        for more in [lists.group_people, lists.all_people] {
            list.extend(ids_of(&self.this, &more.into()).await?);
        }
        if app_has_list {
            list.extend(self.ids_found_by_bot().await?);
            list.extend(self.ids_in(&app_people).await?);
        }
        if list.contains("*") {
            return Ok(Decision::Known(true));
        }
        Ok(Decision::InList { id, list })
    }

    /// Whether the owner accepted a pairing code of the person.
    async fn has_code(&self, App(app): &App, id: &str) -> Yes {
        let args = json!([Object::argument("source")]);
        match self
            .this
            .make("_pairing_store_for", args, json!({}))
            .await?
        {
            Some(store) => {
                let Truth(answer) = store
                    .call("is_approved", json!([app, id]), json!({}))
                    .await?;
                Ok(answer)
            }
            None => Ok(false),
        }
    }

    /// What happens with the private message of a person without rights: `pair` sends a code, `ignore` says nothing, and
    /// `decline` says no. An owner with a list knows the people, so a stranger gets no answer then.
    async fn answer_to_strangers(
        &self,
        app: Option<&App>,
        profile: Option<&str>,
    ) -> Result<Option<Live<'a>>, HermesError> {
        let word = async |word: &str| {
            self.name("builtins:str")
                .make("", json!([word]), json!({}))
                .await
        };
        let config = self.this.child("config").await?;
        let platform = json!(app);
        let (_, settings) = match app {
            Some(_) => self.settings_of(&platform).await?,
            None => (None, Value::Null),
        };
        if let Some(config) = &config
            && rows(&settings)
                .iter()
                .any(|(name, _)| *name == "unauthorized_dm_behavior")
            && let Some(read) = config.child("get_unauthorized_dm_behavior").await?
        {
            return read.make("", json!([platform]), json!({})).await;
        }
        // Everybody can write a mail, so there is no code for strangers.
        if app.is_some_and(|App(app)| app == "email") {
            return word("ignore").await;
        }
        if let Some(config) = &config
            && let Some(behavior) = config
                .known_field::<Value>("unauthorized_dm_behavior")
                .await?
            && behavior != "pair"
        {
            return config.child("unauthorized_dm_behavior").await;
        }
        let mut lists = vec![ALL_PEOPLE.to_owned()];
        if let Some(app) = app {
            let mut policy = self.policy(&platform, "dm", profile).await?;
            if policy.is_empty() {
                let setting = self.known_setting(&platform, "dm_policy").await?;
                policy = self.small_text(&setting).await?;
            }
            match policy.as_str() {
                "pairing" => return word("pair").await,
                "allowlist" | "disabled" => return word("ignore").await,
                _ => {}
            }
            let entry = self.entry(Some(app)).await?;
            let entry = entry.as_ref();
            // In some apps a list for groups alone says nothing about private messages.
            if is_true(
                &self
                    .field_of(app, "allowlist_suppresses_pairing", entry)
                    .await?,
            ) {
                lists.push(
                    self.name_of_setting(app, "allowed_users_env", entry)
                        .await?,
                );
                if app.0 == "telegram" {
                    lists.push(TELEGRAM_GROUP_PEOPLE.to_owned());
                }
                lists.push(self.chats_setting(Some(app), entry).await?);
            }
        }
        for list in lists {
            if !strip(&self.setting(&list).await?).is_empty() {
                return word("ignore").await;
            }
        }
        word("pair").await
    }
}

/// The lists in the settings of the profile with the bot.
#[derive(Default)]
struct Lists {
    /// The people who may write in this app.
    people: String,
    /// The people who may write in its groups.
    group_people: String,
    /// The groups where everybody may write.
    group_chats: String,
    /// The people who may write in all apps.
    all_people: String,
}

impl Lists {
    fn are_empty(&self) -> bool {
        let Self {
            people,
            group_people,
            group_chats,
            all_people,
        } = self;
        [people, group_people, group_chats, all_people]
            .iter()
            .all(|list| list.is_empty())
    }
}

/// What [`Gateway::rights`] found.
enum Decision {
    Known(bool),
    /// The person has the right if the list has one of the names of the person.
    InList {
        id: String,
        list: Ids,
    },
}

/// Hermes also breaks here.
fn no_app() -> HermesError {
    let text = "'NoneType' object has no attribute 'value'";
    HermesError::new("builtins:AttributeError", text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_star_allows_everybody() {
        let list = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Ids>();
        assert!(allows(&list(&["*"]), Some("1")));
        assert!(allows(&list(&["*"]), None));
        assert!(allows(&list(&["1", "2"]), Some("2")));
        assert!(!allows(&list(&["1", "2"]), Some("3")));
        assert!(!allows(&list(&["1"]), None));
        assert!(!allows(&list(&[]), Some("")));
    }

    #[test]
    fn the_name_of_a_group_can_have_other_letters() {
        let groups = json!({"GroupA": {"allow_from": ["1"]}, "b": 1, "*": {"allow_from": []}});
        assert_eq!(group(&groups, "groupa"), Some(&groups["GroupA"]));
        assert_eq!(group(&groups, "b"), Some(&groups["*"]));
        assert_eq!(group(&json!({"a": {}}), "b"), None);
        let groups = json!({"$map": [["a", {"x": 1}], [5, {}]]});
        assert_eq!(group(&groups, "A"), Some(&json!({"x": 1})));
        assert_eq!(group(&groups, "5"), None);
    }

    #[test]
    fn only_a_dictionary_has_rows() {
        for value in [
            json!([]),
            json!(null),
            json!({"$ref": 5}),
            json!({"$tuple": []}),
        ] {
            assert!(!is_dictionary(&value), "{value}");
        }
        assert!(is_dictionary(&json!({})) && is_dictionary(&json!({"$map": []})));
    }
}
