//! Which saved chat a conversation of a chat app goes on in, also after ferrmes stopped, and how it starts new.
//!
//! The log lines are from Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::sync::{Arc, PoisonError};

use chrono::Local;
use ferrmes_approval::{OsFamily, python_path::expanduser};
use ferrmes_channels::{ChatKind, MessageEvent, Platform, RelaySource, SessionSource};
use ferrmes_storage::{ChannelOpen, OpenedChannel, Store, StoreError};
use ferrmes_types::{Content, NewMessage, SessionId as SavedId, Source, Timestamp, UserMessage};
use serde_json::{Map, Value, json};
use tracing::{info, warn};

use super::{
    live::Moment,
    own_model::{Own, recall},
    queue,
    rooms::Room,
    session_context::SessionContext,
    strip,
    talk::Talk,
    telegram::topics,
};
use crate::gateway::{
    Gateway,
    agent::Start,
    config::Route,
    home_of_the_person,
    ids::random_hex,
    saved,
    session::{About, ChatApp, Part, Request, Session, scope_in},
    storage::StorageError,
};

const RUN: &str = "gateway.run";

/// Why a message has no chat.
#[derive(Debug, thiserror::Error)]
pub(super) enum ChatError {
    #[error("{0}")]
    Storage(#[from] StorageError),
    #[error("{0}")]
    Agent(String),
    #[error("the chat is not in state.db")]
    Gone,
}

/// The conversation that a message belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) route: String,
    pub(super) scope: String,
}

impl Place {
    pub(super) fn of(
        gateway: &Gateway,
        now: &Moment,
        source: &SessionSource,
        splits_threads: bool,
    ) -> Self {
        let profile = gateway.home.name();
        Self {
            route: now
                .profile
                .session_key(source, Some(profile), now.people().as_ref(), || {
                    splits_threads
                }),
            scope: scope_in(gateway.home.path()),
        }
    }
}

/// An open chat, ready for a turn.
pub(super) struct Chat {
    pub(super) session: Arc<Session>,
    /// What `state.db` has of the route.
    pub(super) entry: Value,
    /// The chat has no messages yet.
    pub(super) is_empty: bool,
    /// The server that a person chose, which this turn cannot use.
    pub(super) missing: Option<Missing>,
}

/// The server that a person chose with `/model` is gone from the settings or turned off. The turn goes to the usual
/// server, and the choice stays for the next one.
#[derive(Debug)]
pub(super) struct Missing {
    pub(super) provider: String,
    pub(super) problem: String,
    /// What the person reads. `None`: they know it already, or the place has a server of its own.
    pub(super) notice: Option<String>,
}

/// Opens the chat of a conversation, or makes one. `talk` has what the person chose for its next turn.
pub(super) async fn open(
    gateway: &Arc<Gateway>,
    now: &Moment,
    talk: &Talk,
    place: &Place,
    source: &SessionSource,
) -> Result<Chat, ChatError> {
    let made = found(gateway, place, source).await?;
    let entry = entry_of(&made);
    let (id, first) = (made.id.clone(), made.id.clone());
    let (saved, count) = gateway
        .storage
        .read(move |reader| {
            let messages = reader.shown_messages(&first)?;
            Ok((
                reader.session(&id)?,
                messages.map_or(0, |messages| messages.len()),
            ))
        })
        .await?;
    let saved = saved.ok_or(ChatError::Gone)?;
    let room = Room::of(&now.choices.settings, source);
    let own = recall(gateway, talk, place, &entry).await;
    let (mut route, mut missing) = next_route(gateway, &place.route, room, own).await;
    if let Ok(route) = &mut route {
        let thinking = talk.thinking.lock();
        let thinking = thinking.unwrap_or_else(PoisonError::into_inner);
        if let Some(thinking) = &*thinking {
            route.thinking = thinking.clone();
        }
    }
    let id = made.id.to_string().into();
    let session = match gateway.any_session(&id) {
        Some(session) if session.goes_to(&route) || session.has_work(|_| false) => {
            if let Some(missing) = missing.as_mut().filter(|_| session.has_run()) {
                missing.notice = None;
            }
            session
        }
        _ => {
            gateway.remove_session(&id);
            let cwd = folder_of(now);
            let app = match source.relay {
                Some(_) => Platform::Relay,
                None => source.platform,
            };
            let connection = gateway.bots.connection(app);
            let toolsets = match connection {
                Some(connection) => connection.toolsets_for_source(source).await,
                None => None,
            };
            let start = Start::New {
                wanted: None,
                toolsets,
                has_named_folder: false,
            };
            let agent = gateway
                .chat_agent(
                    made.id.clone(),
                    source.platform.as_str(),
                    cwd.clone(),
                    start,
                )
                .await
                .map_err(ChatError::Agent)?;
            let about = About {
                id,
                part: Part {
                    id: made.id.clone(),
                    started_at: saved.started_at.as_secs_f64(),
                },
                saved_id: made.id,
                request: Request::Known(Map::new()),
                gateway: Arc::clone(&gateway.identity),
                owner: gateway.identity.user.clone(),
                source: source.platform.as_str().to_owned(),
                cwd,
                route,
                agent: Some(agent),
            };
            let turns = (saved.generation.into(), saved.revision.into());
            gateway.add_session(about, turns, Vec::new())
        }
    };
    // A turn that runs keeps the person and the text that it began with.
    if !session.has_work(|_| false) {
        session.set_chat_app(chat_app(gateway, now, place, source, &entry));
    }
    Ok(Chat {
        session,
        entry,
        is_empty: count == 0,
        missing,
    })
}

async fn found(
    gateway: &Gateway,
    place: &Place,
    source: &SessionSource,
) -> Result<OpenedChannel, ChatError> {
    let wanted = new_open(place, source, None)?;
    let made = gateway
        .storage
        .write(move |store| store.open_channel_session(&wanted));
    Ok(made.await?)
}

/// What `state.db` has of a conversation, which gets a chat if it has none. Nothing gets ready for a turn.
pub(super) async fn enter(
    gateway: &Gateway,
    place: &Place,
    source: &SessionSource,
) -> Result<Value, ChatError> {
    Ok(entry_of(&found(gateway, place, source).await?))
}

/// The chat of a conversation and what `state.db` has of its route. A conversation without a chat gets one.
pub(super) async fn route(
    gateway: &Gateway,
    place: &Place,
    source: &SessionSource,
) -> Result<(SavedId, Value), ChatError> {
    let made = found(gateway, place, source).await?;
    let entry = entry_of(&made);
    Ok((made.id, entry))
}

/// Puts the text of a message into the chat of its conversation, without a turn. Returns `false` if it has no chat.
pub(super) async fn append_text(
    gateway: &Gateway,
    place: &Place,
    event: &MessageEvent,
) -> Result<bool, StorageError> {
    let Some(id) = id_of(entry(gateway, place).await?) else {
        return Ok(false);
    };
    let message = NewMessage::from(UserMessage {
        content: Content::Text(event.text.clone()),
    });
    let storage = &gateway.storage;
    storage
        .write(move |store| store.append(&id, &message))
        .await?;
    Ok(true)
}

/// Leads a conversation from the chat `old` to the chat `to`. What the person chose for the conversation stays.
/// Returns `false` if it has another chat by now.
pub(super) async fn switch(
    gateway: &Gateway,
    place: &Place,
    source: &SessionSource,
    entry: &Value,
    old: SavedId,
    to: SavedId,
) -> Result<bool, ChatError> {
    let mut wanted = open_from(place, origin_in(entry, source), false)?;
    let mut new: Value = serde_json::from_str(&wanted.entry_json).unwrap_or_default();
    new["session_id"] = to.to_string().into();
    for kept in ["origin", "display_name", "model_override", "yolo"] {
        if let Some(value) = entry.get(kept) {
            new[kept] = value.clone();
        }
    }
    if let Some(folder) = entry.pointer("/metadata/terminal_cwd") {
        new["metadata"]["terminal_cwd"] = folder.clone();
    }
    wanted.entry_json = new.to_string();
    wanted.id = to;
    let left = old.clone();
    let switched = gateway
        .storage
        .write(move |store| store.switch_channel_session(&wanted, &left))
        .await?;
    if switched.is_none() {
        return Ok(false);
    }
    gateway.remove_session(&old.to_string().into());
    Ok(true)
}

/// Where a chat works: `terminal.cwd`, or the variable for all commands, or the one for chat apps, or the home folder.
pub(in crate::gateway) fn folder_of(now: &Moment) -> Option<String> {
    let home = home_of_the_person();
    let is_a_word = |text: &str| [".", "auto", "cwd"].contains(&text);
    let set = match now.choices.settings.pointer("/terminal/cwd") {
        None | Some(Value::Null) => None,
        Some(Value::String(folder)) if is_a_word(strip(folder)) => None,
        Some(Value::String(folder)) => Some(folder.clone()),
        Some(other) => Some(other.to_string()),
    };
    // An empty setting also hides the variable.
    let set = set.or_else(|| now.variable("TERMINAL_CWD").map(str::to_owned));
    set.filter(|folder| !folder.is_empty() && !is_a_word(folder))
        .or_else(|| {
            let folder = strip(now.variable("MESSAGING_CWD")?);
            (!folder.is_empty()).then(|| folder.to_owned())
        })
        .map(|folder| match &home {
            Some(home) => expanduser(&folder, home, OsFamily::current()),
            None => folder,
        })
        .or(home)
}

/// The model and the server that a conversation asks for. What is not here is as in the settings for all.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Wanted {
    pub(super) model: Option<String>,
    pub(super) provider: Option<String>,
    /// The address of the provider `custom` when a person chose it.
    pub(super) base_url: Option<String>,
}

impl Wanted {
    /// What a person chose for the chat with `/model`.
    pub(super) fn of_chat(entry: &Value) -> Option<Self> {
        let text = |name: &str| {
            let text = entry.get("model_override")?.get(name)?.as_str()?;
            (!text.is_empty()).then(|| text.to_owned())
        };
        Some(Self {
            model: Some(text("model")?),
            provider: text("provider"),
            base_url: text("base_url"),
        })
    }
}

impl From<Room> for Wanted {
    fn from(room: Room) -> Self {
        Self {
            model: room.model,
            provider: room.provider,
            base_url: None,
        }
    }
}

/// The model server for the next turn. The settings are read for each message, as in Hermes.
pub(super) async fn route_for(gateway: &Gateway, wanted: &Wanted) -> Result<Route, String> {
    let config = gateway.read_settings().await;
    let config = config.map_err(|error| error.to_string())?;
    let (model, provider) = (wanted.model.as_deref(), wanted.provider.as_deref());
    let route = config.route_to(model, provider, wanted.base_url.as_deref());
    route.map_err(|error| error.to_string())
}

/// The same for the next turn of a conversation. Its last model goes on when the settings name none now.
pub(super) async fn route_for_turn(
    gateway: &Gateway,
    chat: &str,
    mut wanted: Wanted,
) -> Result<Route, String> {
    let models = &gateway.last_models;
    let mut named = wanted.model.take();
    if named.is_none() {
        let config = gateway.read_settings().await;
        named = config.map_err(|error| error.to_string())?.usual_model().0;
    }
    wanted.model = named.clone().or_else(|| models.recover(chat));
    let route = route_for(gateway, &wanted).await?;
    if let Some(named) = named {
        models.note(chat, &named);
    }
    Ok(route)
}

/// The server for the next turn: the one of `own`, the choice of a person, or else the one of the place
/// (`_resolve_session_agent_runtime`).
pub(super) async fn next_route(
    gateway: &Gateway,
    chat: &str,
    room: Room,
    own: Option<Own>,
) -> (Result<Route, String>, Option<Missing>) {
    let Some(own) = own else {
        return (route_for_turn(gateway, chat, room.into()).await, None);
    };
    let route = own.route(gateway, chat).await;
    let problem = match &route {
        Err(problem) if !own.provider.is_empty() => problem.clone(),
        _ => return (route, None),
    };
    let has_server = room.provider.is_some();
    let route = route_for_turn(gateway, chat, room.into()).await;
    let notice = route.as_ref().ok().filter(|_| !has_server).map(|route| {
        format!(
            "⚠️ Provider fallback: {}/{} unavailable; using {}/{} for this response.",
            own.provider.trim(),
            own.model.trim(),
            route.provider,
            route.model
        )
    });
    let missing = Missing {
        provider: own.provider,
        problem,
        notice,
    };
    (route, Some(missing))
}

/// What `state.db` has of a route. `None`: the conversation has no chat yet.
pub(super) async fn entry(gateway: &Gateway, place: &Place) -> Result<Option<Value>, StorageError> {
    let (route, scope) = (place.route.clone(), place.scope.clone());
    let found = gateway
        .storage
        .read(move |reader| reader.routing_entry(&route, &scope))
        .await?;
    let entry = found.and_then(|found| serde_json::from_str(&found.entry_json).ok());
    Ok(entry.filter(Value::is_object))
}

/// The chat of a conversation, if it has one.
pub(super) async fn id(gateway: &Gateway, place: &Place) -> Option<SavedId> {
    id_of(entry(gateway, place).await.ok()?)
}

fn id_of(entry: Option<Value>) -> Option<SavedId> {
    SavedId::new(entry?["session_id"].as_str()?).ok()
}

fn entry_of(opened: &OpenedChannel) -> Value {
    serde_json::from_str(&opened.entry_json).unwrap_or_default()
}

/// Ends the chat of a conversation and starts a new one. Returns the old id and the new one, or `None` if the
/// conversation has no chat yet.
pub(super) async fn reset(
    gateway: &Arc<Gateway>,
    place: &Place,
    source: &SessionSource,
    is_fresh: bool,
) -> Result<Option<(SavedId, SavedId)>, ChatError> {
    let last = entry(gateway, place).await?.unwrap_or_default();
    let origin = origin_in(&last, source);
    let Some(old) = id_of(Some(last)) else {
        return Ok(None);
    };
    let mut wanted = open_from(place, origin, is_fresh)?;
    let mut entry: Value = serde_json::from_str(&wanted.entry_json).unwrap_or_default();
    entry["is_fresh_reset"] = is_fresh.into();
    wanted.entry_json = entry.to_string();
    let ended = old.clone();
    let made = gateway
        .storage
        .write(move |store| store.reset_channel_session(&wanted, &ended))
        .await?;
    gateway.remove_session(&old.to_string().into());
    gateway.agent.approvals().clear_session(&place.route);
    gateway.last_models.forget(&place.route);
    topics::follow_new_chat(gateway, place, source, &made.id).await;
    Ok(Some((old, made.id)))
}

/// Makes the first chat of a conversation that has no route. An older chat of the same place does not come back.
pub(super) async fn start(
    gateway: &Gateway,
    place: &Place,
    source: &SessionSource,
) -> Result<SavedId, ChatError> {
    let wanted = new_open(place, source, None)?;
    let made = gateway
        .storage
        .write(move |store| store.start_channel_session(&wanted))
        .await?;
    topics::follow_new_chat(gateway, place, source, &made.id).await;
    Ok(made.id)
}

/// Repairs the saved routes, once before the first message: a crash can leave them on a chat that ended.
pub(super) async fn restore(gateway: &Gateway, apps: Vec<String>) {
    let scope = scope_in(gateway.home.path());
    let now = Timestamp::now().as_secs_f64();
    let restored = gateway.storage.write(move |store| {
        let mut apps = apps.iter();
        apps.try_for_each(|app| restore_in(store, &scope, app, now))
    });
    if let Err(problem) = restored.await {
        warn!(
            target: "gateway.session",
            "gateway.session: stale-entry pruning skipped due to DB error: {}",
            problem.log_message()
        );
    }
}

fn restore_in(store: &mut Store, scope: &str, app: &str, now: f64) -> Result<(), StoreError> {
    store.restore_channel_routes(scope, app, now, |route, origin| {
        let place = Place {
            route: route.to_owned(),
            scope: scope.to_owned(),
        };
        open_from(&place, origin.clone(), false).ok()
    })
}

/// After a turn that was too large for the model server, the next message starts a new chat.
pub(super) async fn reset_exhausted(
    gateway: &Arc<Gateway>,
    place: &Place,
    source: &SessionSource,
    session: &Session,
) -> usize {
    info!(target: RUN, "Auto-resetting session {} after compression exhaustion.", session.id());
    match reset(gateway, place, source, false).await {
        Ok(Some((old, new))) => {
            let app = source.platform.log_name();
            queue::rehome_queued_after_reset(gateway, app, &old, &new).await
        }
        Ok(None) => 0,
        Err(problem) => {
            warn!(target: RUN, "Auto-resetting session failed: {problem}");
            0
        }
    }
}

/// Changes fields of the saved route. A conversation without a chat has none.
pub(super) async fn change_entry(
    gateway: &Gateway,
    place: &Place,
    change: impl FnOnce(&mut Map<String, Value>) + Send + 'static,
) -> Result<bool, StorageError> {
    let Some(Value::Object(mut entry)) = entry(gateway, place).await? else {
        return Ok(false);
    };
    change(&mut entry);
    let (route, scope) = (place.route.clone(), place.scope.clone());
    let when = Timestamp::now().as_secs_f64();
    let text = Value::Object(entry).to_string();
    gateway
        .storage
        .write(move |store: &mut Store| store.upsert_routing_entry(&route, &scope, &text, when))
        .await?;
    Ok(true)
}

/// Whether the next turn starts new after a chat that the person stopped. Such a turn also takes away what the person
/// chose since then (`_hmwa_open_session`); here goes the model of the route.
pub(super) async fn forget_model_after_stop(gateway: &Gateway, place: &Place) -> bool {
    let found = entry(gateway, place).await.ok().flatten();
    let is_new = found.as_ref().is_some_and(|entry| {
        ["suspended", "was_auto_reset"]
            .iter()
            .any(|mark| entry[*mark] == true)
    });
    if is_new && found.is_some_and(|entry| entry["model_override"].is_object()) {
        let changed = change_entry(gateway, place, |entry| {
            entry.insert("model_override".to_owned(), Value::Null);
        });
        if let Err(problem) = changed.await {
            warn!(target: "gateway.session", "Session store save failed: {}", problem.log_message());
        }
    }
    is_new
}

/// The row that Hermes writes after the first turn of a chat. It is no message: nobody reads it, but the counts of a
/// chat have it.
pub(super) async fn mark_first_turn(gateway: &Gateway, chat: SavedId) {
    let id = chat.clone();
    let saved = gateway
        .storage
        .write(move |store| store.append(&id, &saved::first_note()));
    if let Err(problem) = saved.await {
        warn!(
            target: "gateway.session",
            "Session DB transcript append failed for {chat}: {}", problem.log_message()
        );
    }
}

/// The size of the last request, and the time of the last message.
pub(super) async fn note_turn(gateway: &Gateway, place: &Place, context_tokens: u64) {
    let noted = change_entry(gateway, place, move |entry| {
        entry.insert("updated_at".to_owned(), local_time().into());
        entry.insert("last_prompt_tokens".to_owned(), context_tokens.into());
        entry.insert("is_fresh_reset".to_owned(), false.into());
    });
    if let Err(problem) = noted.await {
        warn!(target: "gateway.session", "Session store save failed: {}", problem.log_message());
    }
}

fn local_time() -> String {
    Local::now()
        .naive_local()
        .format("%Y-%m-%dT%H:%M:%S%.6f")
        .to_string()
}

fn new_id() -> Result<SavedId, ChatError> {
    let digits: String = random_hex().chars().take(8).collect();
    SavedId::new(format!("{}_{digits}", Local::now().format("%Y%m%d_%H%M%S")))
        .map_err(|_| ChatError::Gone)
}

fn new_open(
    place: &Place,
    source: &SessionSource,
    is_fresh: Option<bool>,
) -> Result<ChannelOpen, ChatError> {
    open_from(place, origin_of(source), is_fresh.unwrap_or(false))
}

/// `origin` is the sender in the form of `SessionSource.to_dict`.
fn open_from(
    place: &Place,
    origin: Map<String, Value>,
    is_fresh: bool,
) -> Result<ChannelOpen, ChatError> {
    let id = new_id()?;
    let text = |name: &str| origin.get(name).and_then(Value::as_str).map(str::to_owned);
    let [platform, chat_name, chat_type, chat_id, thread_id, user_id] = [
        "platform",
        "chat_name",
        "chat_type",
        "chat_id",
        "thread_id",
        "user_id",
    ]
    .map(text);
    let when = local_time();
    let entry = json!({
        "session_key": place.route,
        "session_id": id.to_string(),
        "created_at": when,
        "updated_at": when,
        "display_name": chat_name,
        "platform": platform,
        "chat_type": chat_type,
        "metadata": {},
        "input_tokens": 0,
        "output_tokens": 0,
        "cache_read_tokens": 0,
        "cache_write_tokens": 0,
        "total_tokens": 0,
        "last_prompt_tokens": 0,
        "estimated_cost_usd": 0.0,
        "cost_status": "unknown",
        "expiry_finalized": false,
        "suspended": false,
        "resume_pending": false,
        "resume_reason": null,
        "yolo": false,
        "yolo_toggle": null,
        "last_resume_marked_at": null,
        "active_turn_token": null,
        "active_turn_started_at": null,
        "is_fresh_reset": is_fresh,
        "was_auto_reset": false,
        "auto_reset_reason": null,
        "reset_had_activity": false,
        "prev_session_id": null,
        "origin": Value::Object(origin.clone()),
    });
    Ok(ChannelOpen {
        id,
        platform: Source::new(platform.unwrap_or_default()).map_err(|_| ChatError::Gone)?,
        route_key: place.route.clone(),
        scope: place.scope.clone(),
        chat_type,
        chat_id,
        thread_id,
        user_id,
        display_name: chat_name,
        origin_json: Some(Value::Object(origin).to_string()),
        profile_name: None,
        transport_profile: None,
        entry_json: entry.to_string(),
        updated_at: Timestamp::now().as_secs_f64(),
    })
}

/// The sender that began the conversation. The saved chat and its route keep this one, whoever writes later.
fn origin_in(entry: &Value, source: &SessionSource) -> Map<String, Value> {
    let origin = entry["origin"].as_object().cloned();
    origin.unwrap_or_else(|| origin_of(source))
}

/// The chat of a program, as `state.db` gets it: the sender, and the entry of its route. `None`: the sender has no usable
/// name of a platform.
pub(in crate::gateway) fn entry_of_program(
    route: &str,
    source: &SessionSource,
    id: &SavedId,
) -> Option<(Value, Value)> {
    let open = open_of_program(route, "", source)?;
    let mut entry: Value = serde_json::from_str(&open.entry_json).ok()?;
    entry["session_id"] = id.to_string().into();
    Some((origin_of(source).into(), entry))
}

/// A new chat in the place of a program.
pub(in crate::gateway) fn open_of_program(
    route: &str,
    scope: &str,
    source: &SessionSource,
) -> Option<ChannelOpen> {
    let place = Place {
        route: route.to_owned(),
        scope: scope.to_owned(),
    };
    new_open(&place, source, None).ok()
}

/// `SessionSource.to_dict`.
pub(in crate::gateway) fn origin_of(source: &SessionSource) -> Map<String, Value> {
    let mut origin = json!({
        "platform": source.platform.as_str(),
        "chat_id": source.chat_id,
        "chat_name": source.chat_name,
        "chat_type": source.chat_type(),
        "user_id": source.user_id,
        "user_name": source.user_name,
        "thread_id": source.thread_id,
        "chat_topic": source.chat_topic,
    });
    let none = RelaySource::default();
    let relay = source.relay.as_ref().unwrap_or(&none);
    let text = |id: &Option<String>| match id {
        Some(id) if !id.is_empty() => Value::from(id.as_str()),
        _ => Value::Null,
    };
    let made_thread = if relay.auto_thread_created {
        Value::Bool(true)
    } else {
        Value::Null
    };
    let more = [
        ("user_id_alt", text(&relay.user_id_alt)),
        ("chat_id_alt", text(&relay.chat_id_alt)),
        ("scope_id", text(&relay.scope_id)),
        ("guild_id", text(&relay.scope_id)),
        ("parent_chat_id", text(&relay.parent_chat_id)),
        ("message_id", text(&source.message_id)),
        ("profile", text(&relay.profile)),
        ("auto_thread_created", made_thread),
        (
            "auto_thread_initial_name",
            text(&relay.auto_thread_initial_name),
        ),
        ("prospective_thread_id", text(&relay.prospective_thread_id)),
    ];
    for (name, value) in more.into_iter().filter(|(_, value)| !value.is_null()) {
        origin[name] = value;
    }
    if source.shared_session {
        origin["shared_session"] = true.into();
    }
    match origin {
        Value::Object(origin) => origin,
        _ => Map::new(),
    }
}

/// `SessionSource.from_dict`. `relay` has what only a relay tells of a sender, also when the sender came without one.
pub(super) fn source_of(saved: &Map<String, Value>) -> Option<SessionSource> {
    let text = |name: &str| saved.get(name).and_then(Value::as_str).map(str::to_owned);
    let has = |name: &str| saved.get(name).is_some_and(|is| *is == true);
    let platform = Platform::from_name(saved.get("platform")?.as_str()?)?;
    let chat_type = text("chat_type").unwrap_or_else(|| "dm".to_owned());
    Some(SessionSource {
        chat_name: text("chat_name"),
        chat_kind: ChatKind::from_name(&chat_type),
        chat_topic: text("chat_topic"),
        thread_id: text("thread_id"),
        user_id: text("user_id"),
        user_name: text("user_name"),
        shared_session: has("shared_session"),
        message_id: text("message_id"),
        relay: Some(RelaySource {
            chat_type: Some(chat_type),
            user_id_alt: text("user_id_alt"),
            chat_id_alt: text("chat_id_alt"),
            scope_id: text("scope_id").or_else(|| text("guild_id")),
            parent_chat_id: text("parent_chat_id"),
            profile: text("profile"),
            auto_thread_initial_name: text("auto_thread_initial_name"),
            prospective_thread_id: text("prospective_thread_id"),
            auto_thread_created: has("auto_thread_created"),
        }),
        ..SessionSource::new(platform, text("chat_id")?)
    })
}

pub(super) fn chat_app(
    gateway: &Gateway,
    now: &Moment,
    place: &Place,
    source: &SessionSource,
    entry: &Value,
) -> ChatApp {
    let home = crate::gateway::shown_path(gateway.home.path());
    let (connected, homes) = gateway.bots.places();
    let context = SessionContext {
        source,
        is_shared: now.profile.is_shared(source),
        connected: &connected,
        home_channels: &homes,
        home: &home,
        hides_ids: now.hides_ids(),
    }
    .prompt();
    let text = |value: &Option<String>| value.clone().unwrap_or_default();
    ChatApp {
        route: place.route.clone(),
        scope: place.scope.clone(),
        platform: source.platform.as_str().to_owned(),
        chat_type: source.chat_type().to_owned(),
        chat_id: source.chat_id.clone(),
        chat_name: text(&source.chat_name),
        thread_id: source.thread_id.clone(),
        user_id: text(&source.user_id),
        user_name: text(&source.user_name),
        is_automated: !now.app.is_for_people(),
        actor_id: text(&source.user_id),
        actor_name: text(&source.user_name),
        has_many_actors: Arc::default(),
        message_id: text(&source.message_id),
        origin: origin_in(entry, source),
        context,
        own_prompt: Room::of(&now.choices.settings, source).system_prompt,
        inbound: None,
        words: None,
        on_title: None,
        separates_overheard: false,
        clock: None,
        api: None,
    }
}

#[cfg(test)]
mod tests;
