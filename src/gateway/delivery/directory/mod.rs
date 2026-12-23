//! The list of the chats that Hermes can write to. The gateway makes it at its start and again after some minutes, and
//! the agent can then send to `#general` in place of a number.

mod build;
mod slack;

use std::{collections::BTreeMap, path::Path};

use serde_json::{Map, Value, json};

use super::{Result, objects::shown, python_text::strip, values::is_true};
use crate::gateway::{
    files::read_object,
    python::title,
    rules::{
        Rule,
        live::Live,
        values::{Dict, HermesPath},
    },
};

pub(super) const RULES: [&[Rule]; 3] = [READ, build::RULES, slack::RULES];

/// What is known about one chat: `id`, `name`, `type`, and sometimes `guild` and `thread_id`.
type Chat = Map<String, Value>;

const READ: &[Rule] = &[
    flow!(
        "gateway.channel_directory:_directory_path",
        &[],
        |call| async {
            let any = Live::name(call, "gateway.channel_directory:DIRECTORY_PATH");
            file(&any, "channel_directory.json").await
        }
    ),
    flow!(
        "gateway.channel_directory:_aliases_path",
        &[],
        |call| async {
            let any = Live::name(call, "gateway.channel_directory:CHANNEL_ALIASES_PATH");
            file(&any, "channel_aliases.json").await
        }
    ),
    plain!(
        "gateway.channel_directory:_load_json_dict",
        &[],
        |_call, path: HermesPath| read_object(&path.path).unwrap_or_default()
    ),
    flow!(
        "gateway.channel_directory:_apply_channel_aliases",
        &[],
        |call, platforms: Dict| async {
            let given = Live::argument(call, "platforms");
            let mut all = platforms.0;
            name_chats(&given, &mut all).await?;
            given.run("update", [all]).await
        }
    ),
    plain!(
        "gateway.channel_directory:_normalize_channel_query",
        &[],
        |_call, value: String| tidy(&value)
    ),
    plain!(
        "gateway.channel_directory:_channel_target_name",
        &[],
        |_call, platform_name: String, channel: Dict| shown_name(&platform_name, &channel.0)
    ),
    flow!(
        "gateway.channel_directory:load_directory",
        &[],
        |call| async { saved(&Live::name(call, "builtins:str")).await }
    ),
    flow!(
        "gateway.channel_directory:lookup_channel_type",
        &[],
        |call, platform_name: String, chat_id: Value| async {
            let any = Live::argument(call, "platform_name");
            let chats = chats_of(&any, &platform_name).await?;
            let mut chats = chats.into_iter();
            let chat = chats.find(|chat| chat.get("id") == Some(&chat_id));
            Ok(chat.and_then(|mut chat| chat.shift_remove("type")))
        }
    ),
    flow!(
        "gateway.channel_directory:resolve_channel_name",
        &[],
        |call, platform_name: String, name: String| async {
            let any = Live::argument(call, "platform_name");
            let chats = chats_of(&any, &platform_name).await?;
            Ok(find(&platform_name, &chats, &name).cloned())
        }
    ),
    flow!(
        "gateway.channel_directory:format_directory_for_display",
        &[],
        |call, platforms: Option<Dict>| async {
            let all = match platforms {
                Some(Dict(all)) => all,
                None => all_chats(&Live::argument(call, "platforms")).await?,
            };
            Ok(shown_list(all))
        }
    ),
];

/// The path in the settings of a test, or a file in the home of Hermes.
async fn file(any: &Live<'_>, name: &str) -> Result<HermesPath> {
    if let Some(path) = any.field("").await? {
        return Ok(path);
    }
    let home = "gateway.channel_directory:get_hermes_home";
    let HermesPath { path } = any.function(home, ()).await?;
    Ok(HermesPath {
        path: path.join(name),
    })
}

/// Gives the chats the names that the user wrote into the file for names. A chat that is not in the list yet gets a
/// place in it, so that its name works before its first message.
async fn name_chats(any: &Live<'_>, all: &mut Map<String, Value>) -> Result<()> {
    let path = "gateway.channel_directory:_aliases_path";
    let HermesPath { path }: HermesPath = any.function(path, ()).await?;
    for (app, names) in read_object(&path).unwrap_or_default() {
        let Value::Object(names) = names else {
            continue;
        };
        let chats = all.entry(app).or_insert_with(|| json!([]));
        let Some(chats) = chats.as_array_mut() else {
            continue;
        };
        for (id, name) in names {
            let name = strip(name.as_str().unwrap_or_default()).to_owned();
            if name.is_empty() {
                continue;
            }
            let mut is_known = false;
            for chat in chats.iter_mut().filter_map(Value::as_object_mut) {
                if chat.get("id").and_then(Value::as_str) == Some(&id) {
                    chat.insert("name".to_owned(), name.clone().into());
                    is_known = true;
                }
            }
            if !is_known {
                let kind = if id.ends_with("@g.us") { "group" } else { "dm" };
                chats.push(json!({"id": id, "name": name, "thread_id": null, "type": kind}));
            }
        }
    }
    Ok(())
}

/// The name as the search compares it: `#General` is `general`.
fn tidy(name: &str) -> String {
    strip(name.trim_start_matches('#')).to_lowercase()
}

fn name(chat: &Chat) -> String {
    chat.get("name").map_or_else(String::new, shown)
}

fn filled<'c>(chat: &'c Chat, field: &str) -> Option<&'c Value> {
    chat.get(field).filter(|value| is_true(value))
}

/// The name that a person sees in the list, and can also use.
fn shown_name(app: &str, chat: &Chat) -> String {
    let name = name(chat);
    if app == "discord" {
        return match filled(chat, "guild") {
            Some(_) => format!("#{name}"),
            None => name,
        };
    }
    match filled(chat, "type") {
        Some(kind) => format!("{name} ({})", shown(kind)),
        None => name,
    }
}

/// The saved list. New names in the file for names count at once.
async fn saved(any: &Live<'_>) -> Result<Map<String, Value>> {
    let path = "gateway.channel_directory:_directory_path";
    let HermesPath { path }: HermesPath = any.function(path, ()).await?;
    let empty = || json!({"updated_at": null, "platforms": {}});
    let mut list = read_list(&path)
        .or_else(|| empty().as_object().cloned())
        .unwrap_or_default();
    let all = list.entry("platforms").or_insert_with(|| json!({}));
    if let Some(all) = all.as_object_mut() {
        name_chats(any, all).await?;
    }
    Ok(list)
}

/// The list in the file, if its chats are in order. `read_object` is `gateway.channel_directory:_read_json` of Hermes.
fn read_list(path: &Path) -> Option<Map<String, Value>> {
    let list = read_object(path)?;
    let is_good = list.get("platforms").is_none_or(Value::is_object);
    is_good.then_some(list)
}

async fn all_chats(any: &Live<'_>) -> Result<Map<String, Value>> {
    let list = "gateway.channel_directory:load_directory";
    let Dict(mut list) = any.function(list, ()).await?;
    Ok(match list.shift_remove("platforms") {
        Some(Value::Object(all)) => all,
        _ => Map::new(),
    })
}

async fn chats_of(any: &Live<'_>, app: &str) -> Result<Vec<Chat>> {
    Ok(entries(all_chats(any).await?.shift_remove(app)))
}

fn entries(chats: Option<Value>) -> Vec<Chat> {
    let Some(Value::Array(chats)) = chats else {
        return Vec::new();
    };
    let chats = chats.into_iter().filter_map(|chat| match chat {
        Value::Object(chat) => Some(chat),
        _ => None,
    });
    chats.collect()
}

/// The number of the chat with this name: the number itself, the exact name, the name with its server on Discord, or
/// the start of only one name.
fn find<'c>(app: &str, chats: &'c [Chat], wanted: &str) -> Option<&'c Value> {
    let exact = strip(wanted);
    let is_exact = |chat: &&Chat| chat.get("id").and_then(Value::as_str) == Some(exact);
    if let Some(chat) = chats.iter().find(is_exact) {
        return chat.get("id");
    }
    let wanted = tidy(wanted);
    let is_named =
        |chat: &&Chat| tidy(&name(chat)) == wanted || tidy(&shown_name(app, chat)) == wanted;
    if let Some(chat) = chats.iter().find(is_named) {
        return chat.get("id");
    }
    if let Some((server, wanted)) = wanted.rsplit_once('/') {
        let is_there = |chat: &&Chat| {
            let guild = chat.get("guild").map_or_else(String::new, shown);
            strip(&guild).to_lowercase() == server && tidy(&name(chat)) == wanted
        };
        if let Some(chat) = chats.iter().find(is_there) {
            return chat.get("id");
        }
    }
    let mut found = chats
        .iter()
        .filter(|chat| tidy(&name(chat)).starts_with(&wanted));
    match (found.next(), found.next()) {
        (Some(chat), None) => chat.get("id"),
        _ => None,
    }
}

/// The list as a text for the model.
fn shown_list(all: Map<String, Value>) -> String {
    if all.is_empty() {
        return "No messaging platforms connected or no channels discovered yet.".to_owned();
    }
    let mut lines = vec!["Available messaging targets:\n".to_owned()];
    let all: BTreeMap<_, _> = all.into_iter().collect();
    for (app, chats) in all {
        let chats = entries(Some(chats));
        if chats.is_empty() {
            lines.push(format!("{}:", title(&app)));
            lines.push(format!(
                "  (no channels discovered yet — send directly with {app}:<chat_id>, or bare \
                 '{app}' for the home channel)"
            ));
        } else if app == "discord" {
            let mut servers: BTreeMap<String, Vec<Chat>> = BTreeMap::new();
            let mut people = Vec::new();
            for chat in chats {
                match filled(&chat, "guild").map(shown) {
                    Some(server) => servers.entry(server).or_default().push(chat),
                    None => people.push(chat),
                }
            }
            for (server, mut chats) in servers {
                chats.sort_by_key(name);
                lines.push(format!("Discord ({server}):"));
                lines.extend(targets(&app, &chats));
            }
            if !people.is_empty() {
                lines.push("Discord (DMs):".to_owned());
                lines.extend(targets(&app, &people));
            }
        } else {
            lines.push(format!("{}:", title(&app)));
            lines.extend(targets(&app, &chats));
        }
        lines.push(String::new());
    }
    lines.push("Use these as the \"target\" parameter when sending.".to_owned());
    lines.push("Bare platform name (e.g. \"telegram\") sends to home channel.".to_owned());
    lines.join("\n")
}

fn targets(app: &str, chats: &[Chat]) -> Vec<String> {
    let lines = chats
        .iter()
        .map(|chat| format!("  {app}:{}", shown_name(app, chat)));
    lines.collect()
}
