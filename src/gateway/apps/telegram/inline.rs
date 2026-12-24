//! The list of all commands and skills, which opens when a person writes the name of the bot in any chat.
//!
//! Only a person who may use the bot sees the names. The menu of the bot has room for only a part of them.

use serde_json::{Map, Value, json};

use super::{
    Done,
    adapter::{Adapter, settings},
    gates::GATES,
    message::needs,
    people::RIGHTS,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    delivery::caught,
    python::{first_letters, integer, is_space, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Object, Tuple, is_true, to_text},
    },
};

const MODULE: &str = "plugins.platforms.telegram.inline_picker";
/// How many seconds Telegram may keep an answer. The list can be another one for each person.
const KEPT: u32 = 10;

type Dictionary = Map<String, Value>;

/// `item.get(name) or ""`.
fn get<'v>(item: &'v Dictionary, name: &str) -> Done<&'v str> {
    match item.get(name) {
        Some(value) if is_true(value) => value.as_str().ok_or_else(for_python),
        _ => Ok(""),
    }
}

/// The commands for a word: first the names that start with it, then the names that have it, then the descriptions.
fn matching(commands: Vec<Dictionary>, word: &str) -> Done<Vec<Dictionary>> {
    let word = strip(word).to_lowercase();
    let word = word.trim_start_matches('/');
    if word.is_empty() {
        return Ok(commands);
    }
    let mut found = [const { Vec::new() }; 3];
    let same = word.replace('-', "_");
    for command in commands {
        let name = get(&command, "name")?.to_lowercase().replace('-', "_");
        let rank = if name.starts_with(&same) {
            0
        } else if name.contains(&same) {
            1
        } else if get(&command, "description")?.to_lowercase().contains(word) {
            2
        } else {
            continue;
        };
        found[rank].push(command);
    }
    Ok(found.concat())
}

/// Adds the commands with a new name. A row has the name, the description and more.
fn add(all: &mut Vec<Dictionary>, rows: Vec<Value>) {
    for row in rows {
        let row = row.get("$tuple").unwrap_or(&row);
        let [name, about] =
            [0, 1].map(|column| row.get(column).and_then(Value::as_str).unwrap_or_default());
        let is_known = all
            .iter()
            .any(|known| known.get("name").is_some_and(|known| known == name));
        if !name.is_empty() && !is_known {
            let item = [("name", name), ("description", about)];
            all.push(
                item.map(|(field, text)| (field.to_owned(), text.into()))
                    .into_iter()
                    .collect(),
            );
        }
    }
}

/// All commands: the ones of the bot, then the skills and plugins. The first one with a name wins.
async fn commands(near: &Live<'_>) -> Done<Vec<Dictionary>> {
    const COMMANDS: &str = "hermes_cli.commands_platforms";
    let mut all: Vec<Dictionary> = Vec::new();
    match caught(
        near.function(&format!("{COMMANDS}:telegram_bot_commands"), ())
            .await,
    )? {
        Ok(rows) => add(&mut all, rows),
        Err(error) if ["ModuleNotFoundError", "ImportError"].contains(&error.class_name()) => {
            tracing::debug!("inline picker: commands registry unavailable");
            return Ok(all);
        }
        Err(_) => tracing::debug!("inline picker: core command collection failed"),
    }
    let taken: Vec<Value> = all
        .iter()
        .filter_map(|item| item.get("name").cloned())
        .collect();
    let named = json!({
        "platform": "telegram",
        "max_slots": null,
        "reserved_names": {(NEW.as_str()): "builtins:set", "args": [taken], "named": {}},
        "desc_limit": 100,
        "sanitize_name": Object::name(&format!("{COMMANDS}:_sanitize_telegram_name")),
    });
    let skills = near.other(&format!("{COMMANDS}:_collect_gateway_skill_entries"));
    if let Ok(Tuple { items: (rows, _) }) = caught(
        skills
            .call_named::<Tuple<(Vec<Value>, Value)>>("", (), named)
            .await,
    )? {
        add(&mut all, rows);
    } else {
        tracing::debug!("inline picker: skill/plugin collection failed");
    }
    Ok(all)
}

/// The results of one page, and where the next page starts. The words after the command go with it.
async fn results(
    near: &Live<'_>,
    wish: &str,
    offset: &str,
    most: usize,
) -> Done<(Vec<Dictionary>, String)> {
    let wish = strip(wish);
    let (word, rest) = wish.split_once(is_space).unwrap_or((wish, ""));
    let rest = strip(rest);
    let all: Vec<Dictionary> = near
        .function(&format!("{MODULE}:collect_inline_catalog"), ())
        .await?;
    let found = matching(all, word)?;
    // The text comes from the phone of a person, so it can be anything.
    let start = integer(offset)
        .and_then(|start| usize::try_from(start).ok())
        .unwrap_or(0);
    let end = start.saturating_add(most);
    let next = if found.len() > end {
        end.to_string()
    } else {
        String::new()
    };
    let page = found.iter().skip(start).take(most);
    let page = page.map(|command| {
        let name = get(command, "name")?;
        let text = if rest.is_empty() {
            format!("/{name}")
        } else {
            format!("/{name} {rest}")
        };
        let fields = [
            // Two pages must not have the same number.
            (
                "id",
                first_letters(&format!("{start}:{name}"), 64).to_owned(),
            ),
            ("title", format!("/{name}")),
            (
                "description",
                first_letters(get(command, "description")?, 100).to_owned(),
            ),
            ("message_text", first_letters(&text, 4096).to_owned()),
        ];
        Ok(fields
            .map(|(field, text)| (field.to_owned(), text.into()))
            .into_iter()
            .collect())
    });
    Ok((page.collect::<Done<_>>()?, next))
}

impl Adapter<'_> {
    /// Whether the person may see the list. The chat is not known here, so only the person counts.
    async fn may_look(&self) -> Done<bool> {
        let get = |name: &str| {
            self.outside::<Value>(&format!(".update.inline_query.{name}"))
                .unwrap_or_default()
        };
        let person = get("from_user.id");
        let person = if is_true(&person) {
            to_text(&person).ok_or_else(for_python)?
        } else {
            String::new()
        };
        let person = strip(&person);
        if person.is_empty() {
            return Ok(false);
        }
        self.wait_for_rights().await?;
        let place = (Some(person.to_owned()), Some("private".to_owned()), None);
        self.is_known(person, &get("from_user.username"), place)
            .await
    }

    async fn answer_inline(&self) -> Done<()> {
        let (near, name) = (&self.it, self.name());
        let query = near.given("update.inline_query");
        let is_allowed = caught(self.may_look().await)?.unwrap_or_else(|_| {
            tracing::debug!("[{name}] inline picker auth check failed");
            false
        });
        if !is_allowed {
            let answer = async {
                near.call::<()>("_accept_update", ()).await?;
                let named = json!({"cache_time": KEPT, "is_personal": true});
                query.call_named::<()>("answer", [json!([])], named).await
            };
            if caught(answer.await)?.is_err() {
                near.call::<()>("_fail_update_preparation", ()).await?;
                tracing::debug!("[{name}] inline picker empty answer failed");
            }
            return Ok(());
        }
        let answer = async {
            let text = |name: &str| {
                let value = self
                    .outside::<Value>(&format!(".update.inline_query.{name}"))
                    .unwrap_or_default();
                if is_true(&value) { value } else { "".into() }
            };
            // This reads all skills from the disk, so it must not stop the other chats.
            let build = Object::name(&format!("{MODULE}:build_inline_results"));
            let named = json!({"offset": text("offset")});
            let threads = near.other("asyncio:to_thread");
            let found = threads
                .call_named("", (build, text("query")), named)
                .await?;
            let Tuple {
                items: (found, next),
            }: Tuple<(Vec<Dictionary>, String)> = found;
            let rows: Vec<Value> = found
                .iter()
                .map(|row| {
                    let text = json!({
                        (NEW.as_str()): "telegram:InputTextMessageContent", "args": [row.get("message_text")], "named": {},
                    });
                    json!({
                        (NEW.as_str()): "telegram:InlineQueryResultArticle",
                        "args": [],
                        "named": {
                            "id": row.get("id"),
                            "title": row.get("title"),
                            "description": row.get("description"),
                            "input_message_content": text,
                        },
                    })
                })
                .collect();
            let rows = near.other("builtins:list").part_of("", [rows]).await?;
            near.call::<()>("_accept_update", ()).await?;
            let named = json!({"cache_time": KEPT, "is_personal": true, "next_offset": next});
            query.call_named::<()>("answer", [rows], named).await
        };
        if caught(answer.await)?.is_err() {
            near.call::<()>("_fail_update_preparation", ()).await?;
            tracing::debug!("[{name}] inline picker answer failed");
        }
        Ok(())
    }
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.inline_picker:collect_inline_catalog",
        |call| async { commands(&Live::name(call, MODULE)).await }
    ),
    plain!(
        "plugins.platforms.telegram.inline_picker:filter_catalog",
        &[],
        |call, catalog: Vec<Dictionary>, term: Option<String>| matching(
            catalog,
            &term.unwrap_or_default()
        )
        .ok()?
    ),
    flow!(
        "plugins.platforms.telegram.inline_picker:build_inline_results",
        |call, query: Option<String>, offset: Value, page_size: usize| async {
            let offset = if is_true(&offset) {
                to_text(&offset).ok_or_else(for_python)?
            } else {
                String::new()
            };
            let near = Live::name(call, MODULE);
            let (found, next) =
                results(&near, &query.unwrap_or_default(), &offset, page_size).await?;
            Ok::<_, crate::gateway::rules::HermesError>(Tuple {
                items: (found, next),
            })
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_inline_query",
        needs!(
            settings!(""),
            GATES,
            RIGHTS,
            &[
                ".update.inline_query",
                ".update.inline_query.from_user.id",
                ".update.inline_query.from_user.username",
                ".update.inline_query.offset",
                ".update.inline_query.query",
            ]
        ),
        |call| async {
            let adapter = Adapter::of(call);
            if adapter
                .outside::<Value>(".update.inline_query")
                .is_none_or(|query| query.is_null())
            {
                return Ok(());
            }
            adapter.answer_inline().await
        }
    ),
];
