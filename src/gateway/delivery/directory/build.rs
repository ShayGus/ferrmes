//! Makes the list of chats: asks the apps for their chats, and looks into the saved chats for the other apps.

use std::collections::HashSet;

use chrono::Local;
use serde_json::{Map, Value, json};

use super::{Chat, filled, name, name_chats, shown_name, tidy};
use crate::gateway::{
    delivery::{
        Result, caught,
        media::is_missing_module,
        objects::{fields_of, in_thread, shown},
        python_text::strip,
        values::is_true,
    },
    files::read_object,
    rules::{
        Call, Rule,
        live::Live,
        values::{HermesPath, Member},
    },
    time::clock_text,
};

/// An app without people, whose old chats are no place to send to.
const NO_CHATS: [&str; 3] = ["local", "api_server", "webhook"];
const SAVED: &str = "gateway.channel_directory:_build_from_sessions";

type Chats = Map<String, Value>;

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.channel_directory:build_channel_directory",
        &[],
        |call| async {
            let adapters = apps(&Live::argument(call, "adapters")).await?;
            let mut all = Chats::new();
            for app in &adapters {
                match caught(app.chats(call).await)? {
                    Ok(Some(chats)) => {
                        all.insert(app.name.clone(), chats);
                    }
                    Ok(None) => {}
                    Err(error) => {
                        let (app, error) = (&app.name, error.text());
                        tracing::warn!("Channel directory: failed to build {app}: {error}");
                    }
                }
            }
            // Only for the apps that are connected now: an old chat of another app is no place to send to.
            for app in order(call, &adapters).await? {
                if !NO_CHATS.contains(&app.as_str()) && !all.contains_key(&app) {
                    let chats: Value = in_thread(call, SAVED, json!([app])).await?;
                    all.insert(app, chats);
                }
            }
            add_set_chats(&adapters, &mut all).await?;
            let any = Live::argument(call, "adapters");
            name_chats(&any, &mut all).await?;
            let now = clock_text(Local::now().naive_local());
            let list = json!({"updated_at": now, "platforms": all});
            let path = "gateway.channel_directory:_directory_path";
            let work = async {
                let path: Value = any.function(path, ()).await?;
                let write = "gateway.channel_directory:atomic_json_write";
                in_thread::<Value>(call, write, json!([path, list])).await
            };
            if let Err(error) = caught(work.await)? {
                let error = error.text();
                tracing::warn!("Channel directory: failed to write: {error}");
            }
            Ok(list)
        }
    ),
    flow!(
        "gateway.channel_directory:_build_discord",
        &[],
        |call| async { on_discord(&Live::argument(call, "adapter")).await }
    ),
    plain!(
        "gateway.channel_directory:_normalize_adapter_channels",
        &[],
        |_call, raw_channels: Value| checked(raw_channels)
    ),
    flow!(
        "gateway.channel_directory:_build_from_sessions",
        &[],
        |call, platform_name: Value| async {
            let any = Live::argument(call, "platform_name");
            for place in ["_build_from_sessions_db", "_build_from_sessions_json"] {
                let work = format!("gateway.channel_directory:{place}");
                let chats: Vec<Value> = any.function(&work, [&platform_name]).await?;
                if !chats.is_empty() {
                    return Ok(chats);
                }
            }
            Ok(Vec::new())
        }
    ),
    flow!(
        "gateway.channel_directory:_build_from_sessions_db",
        &[],
        |call, platform_name: String| async {
            let any = Live::argument(call, "platform_name");
            Ok(match caught(from_store(&any, &platform_name).await)? {
                Ok(places) => entries(places),
                Err(error) => {
                    let error = error.text();
                    tracing::debug!(
                        "Channel directory: state.db session read failed for {platform_name}: \
                         {error}"
                    );
                    Vec::new()
                }
            })
        }
    ),
    flow!(
        "gateway.channel_directory:_build_from_sessions_json",
        &[],
        |call, platform_name: String| async {
            let home = "gateway.channel_directory:get_hermes_home";
            let any = Live::argument(call, "platform_name");
            let HermesPath { path } = any.function(home, ()).await?;
            let path = path.join("sessions").join("sessions.json");
            let chats = read_object(&path).unwrap_or_default();
            let places = chats.into_iter().filter_map(|(name, chat)| {
                let origin = chat.get("origin").and_then(Value::as_object)?.clone();
                // A name with `_` first is a note in the file and not a chat.
                let is_here = !name.starts_with('_')
                    && origin.get("platform").and_then(Value::as_str) == Some(&platform_name);
                let kind = chat.get("chat_type").cloned();
                is_here.then(|| (origin, kind.unwrap_or_else(|| "dm".into())))
            });
            Ok(entries(places))
        }
    ),
];

/// One connected app.
struct App<'a> {
    name: String,
    adapter: Live<'a>,
}

async fn apps<'a>(adapters: &Live<'a>) -> Result<Vec<App<'a>>> {
    let mut all = Vec::new();
    let pairs = adapters.part_of("items", ()).await?;
    for pair in pairs.items().await? {
        let (Some(app), Some(adapter)) = (pair.item(0).await?, pair.item(1).await?) else {
            continue;
        };
        let name: Option<Value> = app.known_field("value").await?;
        let name = match name {
            Some(name) => shown(&name),
            None => app.function("builtins:str", [app.clone()]).await?,
        };
        all.push(App { name, adapter });
    }
    Ok(all)
}

impl App<'_> {
    /// The chats that the app itself can name. `None`: it cannot.
    async fn chats(&self, call: &Call) -> Result<Option<Value>> {
        if let Some(list) = self.adapter.method("list_channels").await?
            && let Some(chats) = list.make("", ()).await?
        {
            return Ok(Some(json!(checked(chats.field("").await?))));
        }
        let build = |name: &str| format!("gateway.channel_directory:{name}");
        Ok(match self.name.as_str() {
            "discord" => {
                let args = json!([self.adapter]);
                Some(in_thread(call, &build("_build_discord"), args).await?)
            }
            "slack" => {
                let build = self.adapter.other(&build("_build_slack"));
                Some(build.call("", [&self.adapter]).await?)
            }
            _ => None,
        })
    }
}

/// The names of the connected apps, in the order in which Hermes knows them.
async fn order(call: &Call, adapters: &[App<'_>]) -> Result<Vec<String>> {
    if adapters.is_empty() {
        return Ok(Vec::new());
    }
    let any = Live::name(call, "gateway.config:Platform");
    let known: Vec<Member<String>> = any.function("builtins:list", [&any]).await?;
    let mut names: Vec<String> = known.into_iter().map(|app| app.value).collect();
    // The apps of plugins that are not loaded are not in the list: a look must not load them.
    let loaded = async {
        let loaded = any.other("gateway.platform_registry:platform_registry");
        let loaded = loaded.part_of("loaded_entries", ()).await?;
        fields_of::<Value>(&loaded, &["name", "name"]).await
    };
    for app in caught(loaded.await)?.unwrap_or_default() {
        names.extend(app.get(0).map(shown));
    }
    let mut found = Vec::new();
    for name in names {
        if adapters.iter().any(|app| app.name == name) && !found.contains(&name) {
            found.push(name);
        }
    }
    Ok(found)
}

/// Adds the chats from the settings of an app. `gateway.channel_directory:_merge_configured_channels` of Hermes.
async fn add_set_chats(adapters: &[App<'_>], all: &mut Chats) -> Result<()> {
    for App { name: app, adapter } in adapters {
        let Some(set) = adapter.method("configured_channels").await? else {
            continue;
        };
        let set = match caught(set.call::<Value>("", ()).await)? {
            Ok(set) => checked(set),
            Err(error) => {
                let error = error.text();
                tracing::warn!("Channel directory: configured channels for {app} failed: {error}");
                continue;
            }
        };
        let chats = all.entry(app.clone()).or_insert_with(|| json!([]));
        let mut chats = super::entries(Some(chats.take()));
        let known: Vec<_> = chats.iter().map(|chat| chat.get("id").cloned()).collect();
        let old = chats.len();
        chats.extend(
            set.into_iter()
                .filter(|chat| !known.contains(&chat.get("id").cloned())),
        );
        name_apart(app, &mut chats, old);
        all.insert(app.clone(), json!(chats));
    }
    Ok(())
}

/// Two chats with one name, and one of them is new: each gets its number before its name. Then the name alone does not
/// send to the wrong one. `gateway.channel_directory:_qualify_label_clashes` of Hermes.
fn name_apart(app: &str, chats: &mut [Chat], old: usize) {
    let labels: Vec<[String; 2]> = chats
        .iter()
        .map(|chat| [tidy(&name(chat)), tidy(&shown_name(app, chat))])
        .collect();
    let have = |label: &String| {
        let places = labels.iter().enumerate();
        let places = places.filter(|(_, labels)| labels.contains(label));
        places.map(|(place, _)| place).collect::<Vec<_>>()
    };
    let mut same = Vec::new();
    for label in labels.iter().flatten() {
        let places = have(label);
        let ids: HashSet<String> = places
            .iter()
            .filter_map(|place| Some(shown(chats[*place].get("id")?)))
            .collect();
        if ids.len() > 1 && places.iter().any(|place| *place >= old) {
            same.extend(places);
        }
    }
    same.sort_unstable();
    same.dedup();
    for place in same {
        let chat = &mut chats[place];
        let id = chat.get("id").map_or_else(String::new, shown);
        // A Telegram name that starts with `chat:topic` would mean a topic with that name.
        let id = if app == "telegram" && id.contains(':') {
            format!("[{id}]")
        } else {
            id
        };
        let name = format!("{id} / {}", name(chat));
        chat.insert("name".to_owned(), name.into());
    }
}

/// The good chats of an app, each one time.
fn checked(chats: Value) -> Vec<Chat> {
    let mut found: Vec<Chat> = Vec::new();
    for chat in super::entries(Some(chats)) {
        let text = |field: &str| filled(&chat, field).map(shown);
        let id = strip(&text("id").unwrap_or_default()).to_owned();
        let name = strip(&text("name").unwrap_or_else(|| id.clone())).to_owned();
        let is_known = found
            .iter()
            .any(|other| other.get("id") == Some(&json!(id)));
        if id.is_empty() || name.is_empty() || is_known {
            continue;
        }
        let mut new = Chat::new();
        new.insert("id".to_owned(), id.into());
        new.insert("name".to_owned(), name.into());
        new.insert(
            "type".to_owned(),
            text("type").unwrap_or_else(|| "dm".to_owned()).into(),
        );
        for field in ["thread_id", "guild"] {
            if let Some(value) = text(field) {
                new.insert(field.to_owned(), value.into());
            }
        }
        found.push(new);
    }
    found
}

/// The rooms and forums of Discord that the bot can see, and the people from the saved chats.
async fn on_discord(adapter: &Live<'_>) -> Result<Vec<Value>> {
    let mut chats = Vec::new();
    let Some(client) = adapter.child("_client").await? else {
        return Ok(chats);
    };
    if !client.is_true().await? {
        return Ok(chats);
    }
    match adapter
        .made_by("importlib:import_module", ["discord"])
        .await
    {
        Err(error) if is_missing_module(&error) => return Ok(chats),
        _ => {}
    }
    for server in client.part("guilds").await?.items().await? {
        let guild: Value = server.field("name").await?;
        let rooms = server.part("text_channels").await?;
        let forums = server.child("forum_channels").await?;
        for (rooms, kind) in [(Some(rooms), "channel"), (forums, "forum")] {
            let Some(rooms) = rooms else {
                continue;
            };
            for room in rooms.items().await? {
                let hidden = "gateway.platforms.helpers:is_discord_channel_obfuscated";
                if adapter.function(hidden, [&room]).await? {
                    continue;
                }
                let (id, name): (Value, Value) =
                    (room.field("id").await?, room.field("name").await?);
                let id = shown(&id);
                chats.push(json!({"id": id, "name": name, "guild": guild, "type": kind}));
            }
        }
    }
    let people: Vec<Value> = adapter.function(SAVED, ["discord"]).await?;
    chats.extend(people);
    Ok(chats)
}

/// The places of the saved chats of an app, with their kind.
async fn from_store(any: &Live<'_>, app: &str) -> Result<Vec<(Chat, Value)>> {
    let open = any.other("persistence_assembly:open_persistence");
    let place = any
        .other("persistence_assembly:profile_scope")
        .part_of("", ())
        .await?;
    let store = open.open("", [place], json!({})).await?;
    let work = async {
        let about = json!({"platform": app, "active_only": false});
        let list = "sessions.list_gateway_sessions";
        let list = store.object()?.part_of_named(list, (), about).await?;
        let fields = [
            "origin",
            "chat_type",
            "chat_id",
            "thread_id",
            "display_name",
        ];
        let fields = fields.map(|field| format!("session.{field}"));
        let fields: Vec<_> = fields.iter().map(String::as_str).collect();
        fields_of::<(Value, Value, Value, Value, Value)>(&list, &fields).await
    };
    let rows = work.await;
    let rows = store.leave(rows).await?;
    let places = rows.into_iter().map(|(origin, kind, chat, topic, name)| {
        let origin = match origin {
            Value::Object(origin) if !origin.is_empty() => origin,
            _ => {
                let place = json!({"chat_id": chat, "thread_id": topic, "chat_name": name});
                place.as_object().cloned().unwrap_or_default()
            }
        };
        (origin, if is_true(&kind) { kind } else { "dm".into() })
    });
    Ok(places.collect())
}

/// Each place one time, as a chat of the list. `gateway.channel_directory:_entries_from_origins` of Hermes.
fn entries(places: impl IntoIterator<Item = (Chat, Value)>) -> Vec<Value> {
    let mut found: Vec<(String, Value)> = Vec::new();
    for (origin, kind) in places {
        let Some(id) = id_of(&origin) else {
            continue;
        };
        if found.iter().any(|(other, _)| *other == id) {
            continue;
        }
        let chat = json!({
            "id": id, "name": name_of(&origin), "type": kind,
            "thread_id": origin.get("thread_id"),
        });
        found.push((id, chat));
    }
    found.into_iter().map(|(_, chat)| chat).collect()
}

/// `gateway.channel_directory:_session_entry_id` of Hermes.
fn id_of(origin: &Chat) -> Option<String> {
    let chat = shown(filled(origin, "chat_id")?);
    Some(match filled(origin, "thread_id") {
        Some(topic) => format!("{chat}:{}", shown(topic)),
        None => chat,
    })
}

/// `gateway.channel_directory:_session_entry_name` of Hermes.
fn name_of(origin: &Chat) -> String {
    let names = ["chat_name", "user_name", "chat_id"];
    let name = names.iter().find_map(|field| filled(origin, field));
    let name = name.map_or_else(String::new, shown);
    match filled(origin, "thread_id") {
        Some(topic) => {
            let title = filled(origin, "chat_topic").map(shown);
            let title = title.unwrap_or_else(|| format!("topic {}", shown(topic)));
            format!("{name} / {title}")
        }
        None => name,
    }
}
