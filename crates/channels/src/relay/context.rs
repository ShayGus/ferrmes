//! Routing learnt from inbound messages belongs to the adapter, so it
//! survives an ordinary websocket reconnect.

use futures_util::future::BoxFuture;
use indexmap::{IndexMap, IndexSet};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
};

use super::{
    RelayDescriptor, RelayIdentity, RelaySettings,
    event::Incoming,
    media::{self, Media},
    settings::{flag, nonempty, truth},
};
use crate::{
    Admission, Gateway, MessageEvent, Platform, SessionSource,
    python::{parse_int, strip},
    text::command_name,
};

#[derive(Clone, Default)]
pub(super) struct Route {
    pub platform: Option<String>,
    pub chat_type: Option<String>,
    pub user: Option<String>,
    pub scope: Option<String>,
    pub profile: Option<String>,
    pub last_inbound: Option<String>,
}

type Labels = (Option<String>, Option<String>);

/// The Discord authors whose message the connector brought here. Every other Discord sender is a stranger, because the
/// connector passes a press of a button on to each gateway. All connections of a profile share this record.
#[derive(Clone, Default)]
pub(super) struct Admitted(Arc<Mutex<IndexSet<String>>>);

impl Admitted {
    pub fn note(&self, user: &str) {
        let mut users = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        users.shift_remove(user);
        users.insert(user.to_owned());
        if users.len() > 4096 {
            users.shift_remove_index(0);
        }
    }

    pub fn has(&self, user: &str) -> bool {
        let users = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        users.contains(user)
    }
}

#[derive(Default)]
pub(super) struct Routing {
    chats: HashMap<String, Route>,
    seen: IndexSet<String>,
    labels: IndexMap<(String, String), Labels>,
    recorded: IndexMap<(String, String), Labels>,
    pub drafts: IndexMap<String, i64>,
    pub sealed: IndexMap<String, i64>,
    pub swallowed: IndexMap<String, i64>,
    pub prompts: super::prompts::Prompts,
    pub waiters: HashMap<String, tokio::sync::watch::Sender<Option<(String, String)>>>,
    pub threads: IndexMap<String, (String, String)>,
}

fn message_id(event: &MessageEvent) -> Option<String> {
    nonempty(&event.message_id)
        .or_else(|| event.source.message_id.clone().filter(|id| !id.is_empty()))
}

fn label_key(src: &SessionSource) -> (String, String) {
    let scope = src
        .relay
        .as_ref()
        .and_then(|r| r.scope_id.clone())
        .unwrap_or_default();
    (scope, src.chat_id.clone())
}

impl Routing {
    pub fn capture(&mut self, event: &MessageEvent, fill_only: bool) {
        let src = &event.source;
        if src.chat_id.is_empty() {
            return;
        }
        let route = self.chats.entry(src.chat_id.clone()).or_default();
        if (!fill_only || route.platform.is_none()) && src.platform != Platform::Relay {
            route.platform = Some(src.platform.as_str().to_owned());
        }
        let relay = src.relay.as_ref();
        for (slot, value) in [
            (
                &mut route.chat_type,
                relay.and_then(|r| r.chat_type.clone()),
            ),
            (&mut route.user, src.user_id.clone()),
            (&mut route.scope, relay.and_then(|r| r.scope_id.clone())),
            (&mut route.profile, relay.and_then(|r| r.profile.clone())),
            (&mut route.last_inbound, message_id(event)),
        ] {
            if (!fill_only || slot.is_none())
                && value.as_ref().is_some_and(|value| !value.is_empty())
            {
                *slot = value;
            }
        }
    }

    fn remember_labels(&mut self, src: &SessionSource) {
        if src.platform != Platform::Discord {
            return;
        }
        if !src.chat_id.is_empty() {
            self.labels.insert(
                label_key(src),
                (src.chat_name.clone(), src.chat_topic.clone()),
            );
            if self.labels.len() > 2048 {
                self.labels.shift_remove_index(0);
            }
        }
    }
}

/// What became of a message. The connector keeps it until the relay says that it is safe.
pub(super) enum Arrival {
    Taken,
    Refused,
    Admitting(BoxFuture<'static, Admission>),
}

pub(super) struct Context {
    pub settings: RelaySettings,
    pub gateway: Arc<dyn Gateway>,
    pub identities: Vec<RelayIdentity>,
    pub initial: RelayDescriptor,
    routing: Mutex<Routing>,
    media: OnceLock<Media>,
}

impl Context {
    pub fn new(settings: RelaySettings, gateway: Arc<dyn Gateway>) -> Self {
        let identities = settings.identities();
        let initial = RelayDescriptor::initial(identities[0].platform.clone());
        Self {
            settings,
            gateway,
            identities,
            initial,
            routing: Mutex::default(),
            media: OnceLock::new(),
        }
    }

    pub fn media(&self) -> Option<&Media> {
        if self.media.get().is_none()
            && let Some(media) = Media::new(&self.settings)
        {
            drop(self.media.set(media));
        }
        self.media.get()
    }

    pub fn bot(&self, platform: &str) -> Option<&str> {
        self.identities
            .iter()
            .find(|id| id.platform == platform)
            .map(|id| id.bot_id.as_str())
    }

    pub fn routing(&self) -> MutexGuard<'_, Routing> {
        self.routing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn route(&self, chat: &str) -> Route {
        self.routing().chats.get(chat).cloned().unwrap_or_default()
    }

    fn capture(&self, event: &mut MessageEvent) {
        self.routing().capture(event, false);
        if self.settings.session_authority
            && !flag(&self.settings.config["multiplex_profiles"], false)
            && let Some(source) = &mut event.source.relay
        {
            source.profile = None;
        }
    }

    fn slack_thread(&self, event: &mut MessageEvent) {
        if event.source.platform != Platform::Slack
            || event
                .source
                .thread_id
                .as_ref()
                .is_some_and(|s| !s.is_empty())
        {
            return;
        }
        let slack = self.settings.extra("slack");
        if flag(&slack["reply_in_thread"], true)
            && flag(&slack["dm_top_level_threads_as_sessions"], true)
        {
            event.source.thread_id = message_id(event);
        }
    }

    async fn labels(&self, src: &SessionSource, save: bool) -> Option<Labels> {
        if src.platform != Platform::Discord || src.chat_id.is_empty() {
            return None;
        }
        let key = label_key(src);
        let current = self.routing().labels.get(&key).cloned();
        if !save && current.is_some() {
            return current;
        }
        let path = self.settings.home.join("state.db");
        if !self.settings.session_authority {
            return None;
        }
        if save {
            let mut state = self.routing();
            if state.recorded.get(&key) == current.as_ref() {
                return current;
            }
            state.recorded.shift_remove(&key);
        }
        let write = current.clone();
        let db_key = format!("gateway_chat_labels:discord:{}:{}", key.0, key.1);
        // The gateway shares this store, so both take the settings of the file. JSON is YAML too.
        let options = ferrmes_storage::StoreOptions {
            home: Some(self.settings.home.clone()),
            database: ferrmes_storage::DatabaseSettings::from_config(
                &self.settings.config.to_string(),
                |text| text,
            )
            .following(self.settings.home.join("config.yaml"), {
                let settings = self.settings.clone();
                move || {
                    let settings = settings.clone();
                    Some(move |name: &str| settings.variable(name))
                }
            }),
            opened_by: Some("labels"),
            ..ferrmes_storage::StoreOptions::default()
        };
        let result =
            tokio::task::spawn_blocking(move || -> Result<_, ferrmes_storage::StoreError> {
                let mut store = ferrmes_storage::Store::open(&path, options)?;
                if save {
                    store.record_chat_labels(&db_key, &crate::wire_json::ascii(&json!(write)))?;
                    Ok(None)
                } else {
                    store.chat_labels(&db_key)
                }
            })
            .await;
        let recorded: Option<Labels> = match result {
            Ok(Ok(Some(raw))) => Some(serde_json::from_str(&raw).inspect_err(|_|tracing::debug!(target:super::INTERACTION_LOG,"relay: recorded Discord chat labels unreadable")).ok()?),
            Ok(Ok(None)) => current,
            _ => {
                tracing::debug!(target:super::INTERACTION_LOG,"{}",if save {"relay: Discord chat labels not recorded"}else{"relay: recorded Discord chat labels unreadable"});
                return None;
            }
        };
        let mut state = self.routing();
        if let Some(labels) = &recorded {
            state.recorded.insert(key.clone(), labels.clone());
            if state.recorded.len() > 2048 {
                state.recorded.shift_remove_index(0);
            }
        }
        if !save {
            state
                .labels
                .insert(key, recorded.clone().unwrap_or_default());
            if state.labels.len() > 2048 {
                state.labels.shift_remove_index(0);
            }
        }
        recorded
    }

    pub async fn inbound(&self, Incoming { mut event, prompt }: Incoming) -> Arrival {
        // Only commands use this FIFO when the runner owns session admission.
        let dedupe = !self.settings.session_authority
            || (event.allow_gateway_control
                && command_name(&event.text).is_some_and(|name| !name.is_empty()));
        if !dedupe {
            event.timestamp = std::time::UNIX_EPOCH;
        }
        let Some(mut receipt) = Receipt::start(self, &event, dedupe) else {
            return Arrival::Taken;
        };
        let owner = event.source.relay.as_ref().and_then(|r| r.profile.clone());
        self.capture(&mut event);
        let source = &event.source;
        if let Some(user) = source.user_id.as_deref().filter(|user| !user.is_empty())
            && source.platform == Platform::Discord
        {
            self.settings.admitted.note(user);
        }
        self.routing().remember_labels(source);
        self.slack_thread(&mut event);
        drop(self.labels(&event.source, true).await);
        if let Some(answer) = prompt.filter(|(id, option)| !id.is_empty() && !option.is_empty()) {
            self.answer(&event, answer, owner);
        } else {
            media::localize(&self.settings, self.media(), &mut event).await;
            if !dedupe {
                return Arrival::Admitting(self.gateway.admit_relayed(event));
            }
            if self.gateway.admit_message(event) == Admission::Retry {
                return Arrival::Refused;
            }
        }
        receipt.commit();
        Arrival::Taken
    }

    pub(super) fn answer_policy(&self, source: &SessionSource) -> crate::RelayAnswerPolicy {
        self.gateway
            .relay_answer_policy(source)
            .unwrap_or_else(|| self.settings.answer_policy(source))
    }

    pub async fn interaction(&self, Incoming { mut event, prompt }: Incoming) {
        let owner = event.source.relay.as_ref().and_then(|r| r.profile.clone());
        if let Some(answer) = prompt.filter(|(id, option)| !id.is_empty() && !option.is_empty()) {
            self.capture(&mut event);
            self.answer(&event, answer, owner);
            return;
        }
        let sender = event.source.user_id.as_deref().unwrap_or_default();
        let known = !sender.is_empty()
            && (self.settings.admitted.has(sender)
                || self
                    .answer_policy(&event.source)
                    .admins
                    .iter()
                    .any(|id| id == sender));
        self.capture(&mut event);
        let command = strip(&event.text)
            .split(crate::python::is_whitespace)
            .next()
            .unwrap_or_default();
        let admitted = known || matches!(command, "/approve" | "/deny");
        if !admitted {
            tracing::info!(target:super::INTERACTION_LOG,"relay: Discord interaction from a sender not admitted here dropped");
            return;
        }
        event.timestamp = std::time::UNIX_EPOCH;
        event.message_id = event.source.message_id.clone().unwrap_or_default();
        if let Some((name, topic)) = self.labels(&event.source, false).await {
            event.source.chat_name = name;
            event.source.chat_topic = topic;
        }
        self.gateway.handle_message(event);
    }
}

/// Cancellation while localizing media releases the key so replay can succeed.
struct Receipt<'a> {
    context: &'a Context,
    key: Option<String>,
}

impl<'a> Receipt<'a> {
    fn start(context: &'a Context, event: &MessageEvent, enabled: bool) -> Option<Self> {
        let source = &event.source;
        let mut key = None;
        if enabled && !event.message_id.is_empty() && !source.chat_id.is_empty() {
            let id = format!(
                "{}:{}:{}",
                source.platform.as_str(),
                source.chat_id,
                event.message_id
            );
            let mut state = context.routing();
            if !state.seen.insert(id.clone()) {
                tracing::info!(target: super::ADAPTER_LOG, "relay inbound dropped as replay (dedupe key={id})");
                return None;
            }
            if state.seen.len() > 512 {
                state.seen.shift_remove_index(0);
            }
            key = Some(id);
        }
        Some(Self { context, key })
    }
    fn commit(&mut self) {
        self.key = None;
    }
}

impl Drop for Receipt<'_> {
    fn drop(&mut self) {
        if let Some(key) = &self.key {
            self.context.routing().seen.shift_remove(key);
        }
    }
}

impl Route {
    pub fn scope(&self, chat: &str, metadata: &mut Value, platform: Option<&str>) {
        for (key, value) in [
            ("scope_id", &self.scope),
            ("user_id", &self.user),
            ("profile", &self.profile),
        ] {
            if !truth(&metadata[key])
                && let Some(value) = value
            {
                metadata[key] = json!(value);
            }
        }
        if !truth(&metadata["user_id"])
            && platform == Some("telegram")
            && parse_int(chat).is_ok_and(|s| s != "0" && !s.starts_with('-'))
        {
            metadata["user_id"] = json!(chat);
        }
    }

    pub fn is_slack(&self) -> bool {
        self.platform.as_deref() == Some("slack")
    }

    pub fn slack_dm(&self) -> bool {
        self.is_slack() && self.chat_type.as_deref() == Some("dm")
    }
}

#[test]
fn hermes_slack_routes_keep_last_truthy_literal_chat_type() {
    let mut routing = Routing::default();
    for (kind, dm) in [
        (serde_json::json!("dm"), true),
        (serde_json::Value::Null, true),
        (serde_json::json!(""), true),
        (serde_json::json!("private"), false),
        (serde_json::json!("DM"), false),
    ] {
        let raw = serde_json::json!({"source":{"platform":"slack","chat_id":"D","chat_type":kind}});
        let input = super::event::Incoming::decode(&raw);
        routing.capture(&input.event, false);
        assert_eq!(routing.chats["D"].slack_dm(), dm);
    }
}
