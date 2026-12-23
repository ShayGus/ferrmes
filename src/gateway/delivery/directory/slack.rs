//! The rooms of Slack that the bot is in, and the people from the saved chats.

use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, PoisonError},
    time::{Duration, Instant},
};

use futures_util::future::try_join_all;
use serde_json::{Map, Value, json};

use super::{Chat, filled};
use crate::gateway::{
    delivery::{
        Result, caught,
        objects::{in_thread, shown},
        values::is_true,
    },
    rules::{HermesError, Rule, live::Live, values::Dict},
};

/// The same problem comes back at each new list, so the log has it only once in this time.
const PAUSE: Duration = Duration::from_hours(1);
const MOST_PAGES: usize = 20;
/// A name that is only a number of Slack.
const NUMBERS: [&str; 3] = ["C0", "D0", "G0"];

static WARNED: LazyLock<Mutex<HashMap<(String, String), Instant>>> = LazyLock::new(Mutex::default);

pub(super) const RULES: &[Rule] = &[flow!(
    "gateway.channel_directory:_build_slack",
    &[],
    |call| async {
        let adapter = Live::argument(call, "adapter");
        let saved = || {
            let saved = "gateway.channel_directory:_build_from_sessions";
            in_thread::<Vec<Map<String, Value>>>(call, saved, json!(["slack"]))
        };
        let teams = match adapter.child("_team_clients").await? {
            Some(teams) if teams.is_true().await? => teams,
            _ => return saved().await,
        };
        let teams = teams.part_of("items", ()).await?.items().await?;
        let mut chats: Vec<Chat> = Vec::new();
        let mut first = None;
        for team in teams {
            let id: Value = team.value(0).await?;
            let Some(client) = team.item(1).await? else {
                continue;
            };
            rooms(&shown(&id), &client, &mut chats).await?;
            first.get_or_insert(client);
        }
        let names: HashMap<String, Value> = chats
            .iter()
            .filter_map(|chat| Some((shown(chat.get("id")?), chat.get("name")?.clone())))
            .collect();
        for mut chat in saved().await? {
            let Some(id) = chat.get("id").and_then(Value::as_str).map(str::to_owned) else {
                continue;
            };
            if chats
                .iter()
                .any(|other| other.get("id").and_then(Value::as_str) == Some(&id))
            {
                continue;
            }
            if is_number(&chat)
                && let Some(name) = names.get(room_of(&id))
            {
                chat.insert("name".to_owned(), name.clone());
            }
            chats.push(chat);
        }
        if let Some(client) = first {
            find_names(&client, &mut chats).await?;
        }
        Ok(chats)
    }
)];

/// The number of a chat without its thread. `gateway.channel_directory:_slack_base_id` of Hermes.
fn room_of(id: &str) -> &str {
    id.split_once(':').map_or(id, |(room, _)| room)
}

/// `gateway.channel_directory:_slack_has_raw_name` of Hermes.
fn is_number(chat: &Chat) -> bool {
    let name = chat.get("name").and_then(Value::as_str).unwrap_or_default();
    NUMBERS.iter().any(|start| name.starts_with(start))
}

/// The answer of Slack: a `dict`, or an object with the same method `get`.
async fn answer(client: &Live<'_>, method: &str, about: Value) -> Result<Map<String, Value>> {
    let answer = client.part_of_named(method, (), about).await?;
    if let Some(Dict(data)) = answer.known_field::<Dict>("data").await? {
        return Ok(data);
    }
    Ok(answer.field::<Dict>("").await?.0)
}

/// Adds the rooms of one team. `gateway.channel_directory:_slack_team_channels` of Hermes.
async fn rooms(team: &str, client: &Live<'_>, chats: &mut Vec<Chat>) -> Result<()> {
    let mut next = Value::Null;
    for _ in 0..MOST_PAGES {
        let about = json!({
            "types": "public_channel,private_channel", "exclude_archived": true, "limit": 200,
            "cursor": next,
        });
        let page = match caught(answer(client, "users_conversations", about).await)? {
            Ok(page) => page,
            Err(error) => {
                report(team, code_of(&error).as_deref(), &error.text());
                break;
            }
        };
        if !page.get("ok").is_some_and(is_true) {
            let code = page
                .get("error")
                .map_or_else(|| "unknown".to_owned(), shown);
            let text = format!("users.conversations not ok: {code}");
            report(team, Some(&code), &text);
            break;
        }
        for room in super::entries(page.get("channels").cloned()) {
            let (Some(id), Some(name)) = (filled(&room, "id"), filled(&room, "name")) else {
                continue;
            };
            if chats.iter().any(|chat| chat.get("id") == Some(id)) {
                continue;
            }
            let is_private = filled(&room, "is_private").is_some();
            let kind = if is_private { "private" } else { "channel" };
            let room = json!({"id": id, "name": name, "type": kind});
            chats.extend(room.as_object().cloned());
        }
        next = match page.get("response_metadata") {
            Some(about) => about.get("next_cursor").cloned().unwrap_or_default(),
            None => Value::Null,
        };
        if !is_true(&next) {
            break;
        }
    }
    Ok(())
}

/// `gateway.channel_directory:_slack_api_error_code` of Hermes.
fn code_of(error: &HermesError) -> Option<String> {
    let answer = error.field("response");
    let code = answer.get("error").filter(|code| is_true(code))?;
    Some(shown(code))
}

/// A right that the bot does not have is normal: then the saved chats are the list.
/// It is `gateway.channel_directory:_report_slack_failure` of Hermes.
fn report(team: &str, code: Option<&str>, text: &str) {
    if code == Some("missing_scope") {
        tracing::debug!(
            "Channel directory: Slack team {team} lacks channels:read; using session history only"
        );
        return;
    }
    let mut warned = WARNED.lock().unwrap_or_else(PoisonError::into_inner);
    let name = (team.to_owned(), text.to_owned());
    if warned.get(&name).is_none_or(|last| last.elapsed() >= PAUSE) {
        warned.insert(name, Instant::now());
        tracing::warn!("Channel directory: failed to list Slack channels for team {team}: {text}");
    } else {
        tracing::debug!(
            "Channel directory: suppressed repeated Slack channel list failure for team {team}: \
             {text}"
        );
    }
}

/// Asks Slack for the names of the chats that have only a number, each room one time.
/// `gateway.channel_directory:_slack_resolve_raw_names` of Hermes.
async fn find_names(client: &Live<'_>, chats: &mut [Chat]) -> Result<()> {
    let id = |chat: &Chat| chat.get("id").map_or_else(String::new, shown);
    let mut rooms: Vec<String> = Vec::new();
    for chat in chats.iter().filter(|chat| is_number(chat)) {
        let room = room_of(&id(chat)).to_owned();
        if !rooms.contains(&room) {
            rooms.push(room);
        }
    }
    let work = rooms.iter().map(async |room| {
        let found = match caught(name_of(client, room).await)? {
            Ok(found) => found,
            Err(error) => {
                let error = error.text();
                tracing::debug!("Channel directory: failed to resolve {room}: {error}");
                None
            }
        };
        Ok::<_, HermesError>(found)
    });
    let found: Vec<Option<(Value, bool)>> = try_join_all(work).await?;
    for (room, found) in rooms.iter().zip(found) {
        let Some((name, is_person)) = found else {
            continue;
        };
        let same = chats
            .iter_mut()
            .filter(|chat| is_number(chat) && room_of(&id(chat)) == room);
        for chat in same {
            chat.insert("name".to_owned(), name.clone());
            if is_person {
                chat.insert("type".to_owned(), "dm".into());
            }
        }
    }
    Ok(())
}

/// The name of a room or of the person in it.
async fn name_of(client: &Live<'_>, room: &str) -> Result<Option<(Value, bool)>> {
    let is_good = |answer: &Chat| answer.get("ok").is_some_and(is_true);
    let first =
        |about: &Chat, names: &[&str]| names.iter().find_map(|name| filled(about, name)).cloned();
    let part = |answer: &Chat, name: &str| {
        answer
            .get(name)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    };
    let about = answer(client, "conversations_info", json!({ "channel": room })).await?;
    if !is_good(&about) {
        return Ok(None);
    }
    let about = part(&about, "channel");
    if filled(&about, "is_im").is_none() {
        return Ok(first(&about, &["name", "name_normalized"]).map(|name| (name, false)));
    }
    let Some(user) = filled(&about, "user") else {
        return Ok(None);
    };
    let person = answer(client, "users_info", json!({ "user": user })).await?;
    if !is_good(&person) {
        return Ok(None);
    }
    let person = part(&person, "user");
    let shown = first(&part(&person, "profile"), &["display_name"]);
    let name = shown.or_else(|| first(&person, &["real_name", "name"]));
    Ok(name.map(|name| (name, true)))
}
