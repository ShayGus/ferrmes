//! What the bot keeps in files: how many messages came in each thread, and its own number.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::HERE;
use crate::gateway::{
    commands::{
        function,
        step::{Step, is_a},
    },
    python::{NoValue, is_true, json_dumps, json_dumps_compact, parse, str_of, strip},
    rules::{HermesError, Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.google_chat.adapter:_ThreadCountStore.load",
        |call| {
            let me = Live::argument(&call, "self");
            match counts_in_file(&me).await? {
                Ok(counts) => me.set("_counts", counts).await,
                Err(error) => Err(error),
            }
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:_ThreadCountStore.get",
        |call| {
            let (chat, thread): (String, String) = (call.get("chat_id")?, call.get("thread_name")?);
            let me = Live::argument(&call, "self");
            async {
                let counts: Option<Map<String, Value>> = me.call("_counts.get", [chat]).await?;
                let count = counts.and_then(|counts| counts.get(&thread).cloned());
                Step::Ok(count.unwrap_or_else(|| 0.into()))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:_ThreadCountStore.incr",
        |call| {
            let (chat, thread): (String, String) = (call.get("chat_id")?, call.get("thread_name")?);
            let me = Live::argument(&call, "self");
            async {
                let counts = me.part_of("_counts.setdefault", (chat, json!({}))).await?;
                let old: i64 = counts.call("get", (&thread, 0)).await?;
                counts.put("", thread, old + 1).await?;
                me.call::<IgnoredAny>("_save", ()).await?;
                Step::Ok(old)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:_ThreadCountStore.decr",
        |call| {
            let (chat, thread): (String, String) = (call.get("chat_id")?, call.get("thread_name")?);
            let me = Live::argument(&call, "self");
            async {
                if let Some(counts) = me.make("_counts.get", [chat]).await? {
                    let old: i64 = counts.call("get", (&thread, 0)).await?;
                    if old > 0 {
                        counts.put("", thread, old - 1).await?;
                        me.call::<IgnoredAny>("_save", ()).await?;
                    }
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:_ThreadCountStore._save",
        |call| { save_counts(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._bot_id_cache_path",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                me.other("hermes_constants:get_hermes_home")
                    .part_of("", ())
                    .await?
                    .part_of("__truediv__", ["google_chat_bot_id.json"])
                    .await
                    .map(|path| json!(path))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._load_cached_bot_id",
        |call| {
            let me = Live::argument(&call, "self");
            let known = async {
                let path = me.part_of("_bot_id_cache_path", ()).await?;
                let named = json!({"encoding": "utf-8-sig"});
                path.call_named::<String>("read_text", (), named).await
            };
            match known.await {
                Ok(text) => match parse(&text) {
                    Ok(known) => {
                        let id = known.get("bot_user_id").filter(|id| is_true(id));
                        Ok(id.cloned().unwrap_or_default())
                    }
                    Err(NoValue::OnlyPython) => return None,
                    Err(_) => Ok(Value::Null),
                },
                Err(error) => nothing_after(&me, error).await,
            }
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._save_cached_bot_id",
        |call| {
            let id: Value = call.get("bot_user_id")?;
            let me = Live::argument(&call, "self");
            let work = async {
                let path = me.part_of("_bot_id_cache_path", ()).await?;
                make_folder(&me, &path).await?;
                let text = json_dumps(&json!({"bot_user_id": id})).map_err(no_text)?;
                let named = json!({"encoding": "utf-8"});
                path.call_named::<IgnoredAny>("write_text", [text], named)
                    .await
            };
            match work.await {
                Err(error) => {
                    tracing::debug!(
                        "[GoogleChat] Could not persist bot_user_id cache: {}",
                        error.text()
                    );
                    nothing_after(&me, error).await
                }
                Ok(_) => Ok(Value::Null),
            }
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._resolve_bot_user_id",
        |call| { own_number(&Live::argument(&call, "self")).await }
    ),
];

/// `None` after a problem with a file, and else the error.
async fn nothing_after(me: &Live<'_>, error: HermesError) -> Step<Value> {
    if is_a(me, &error, &["builtins:OSError"]).await? {
        Ok(Value::Null)
    } else {
        Err(error)
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "`map_err` gives the error away"
)]
fn no_text(error: serde_json::Error) -> HermesError {
    HermesError::new("builtins:ValueError", error.to_string())
}

/// Makes the folder for a file, unless the profile is gone.
async fn make_folder(me: &Live<'_>, path: &Live<'_>) -> Step<()> {
    let folder = path.part("parent").await?;
    me.function::<IgnoredAny>("hermes_constants:mkdir_under_hermes_home", [folder])
        .await
        .map(|_| ())
}

/// The counts of the last gateway. A broken file counts as empty.
async fn counts_in_file(me: &Live<'_>) -> Option<Step<Value>> {
    let work = async {
        let path = me.part("_path").await?;
        if !path.call::<bool>("exists", ()).await? {
            return Ok(None);
        }
        let named = json!({"encoding": "utf-8-sig"});
        path.call_named::<String>("read_text", (), named)
            .await
            .map(Some)
    };
    let none = || Some(Ok(json!({})));
    let place = async || {
        let path = me.function::<String>("builtins:str", [me.given("self._path")]);
        path.await.unwrap_or_default()
    };
    let text = match work.await {
        Ok(Some(text)) if !strip(&text).is_empty() => text,
        Ok(_) => return none(),
        Err(error) => {
            match is_a(me, &error, &["builtins:OSError"]).await {
                Ok(true) => {}
                Ok(false) => return Some(Err(error)),
                Err(error) => return Some(Err(error)),
            }
            tracing::warn!(
                "[GoogleChat] could not read thread-count store at {}: {}",
                place().await,
                error.text()
            );
            return none();
        }
    };
    let data = match parse(&text) {
        Ok(data) => data,
        Err(NoValue::OnlyPython) => return None,
        Err(_) => {
            tracing::warn!(
                "[GoogleChat] thread-count store at {} is corrupt; starting fresh: it is no JSON",
                place().await
            );
            return none();
        }
    };
    let mut counts = Map::new();
    for (chat, threads) in data.as_object().into_iter().flatten() {
        let threads: Map<String, Value> = threads
            .as_object()
            .into_iter()
            .flatten()
            // `True` is a whole number for Python too.
            .filter(|(_, count)| count.is_i64() || count.is_u64() || count.is_boolean())
            .map(|(thread, count)| (thread.clone(), count.clone()))
            .collect();
        if !threads.is_empty() {
            counts.insert(chat.clone(), threads.into());
        }
    }
    Some(Ok(counts.into()))
}

/// Writes the counts into a new file and puts it into the place of the old one.
async fn save_counts(me: &Live<'_>) -> Step<()> {
    let path = me.part("_path").await?;
    let work = async {
        make_folder(me, &path).await?;
        let end: String = path.field("suffix").await?;
        let new = path.part_of("with_suffix", [format!("{end}.tmp")]).await?;
        let counts: Value = me.field("_counts").await?;
        let text = json_dumps_compact(&counts).map_err(no_text)?;
        let named = json!({"encoding": "utf-8"});
        new.call_named::<IgnoredAny>("write_text", [text], named)
            .await?;
        me.function::<IgnoredAny>(&format!("{HERE}os.replace"), (new, &path))
            .await
    };
    match work.await {
        Err(error) if is_a(me, &error, &["builtins:OSError"]).await? => {
            let path: String = me.function("builtins:str", [path]).await?;
            tracing::warn!(
                "[GoogleChat] could not persist thread-count store to {path}: {}",
                error.text()
            );
            Ok(())
        }
        done => done.map(|_| ()),
    }
}

/// Finds the number of the bot in the list of people of a room.
async fn own_number(me: &Live<'_>) -> Step<Value> {
    let mut rooms: Vec<Value> = Vec::new();
    if let Some(home) = me.child("config.home_channel").await?
        && home.is_true().await?
    {
        let chat: Value = home.field("chat_id").await?;
        rooms.extend(Some(chat).filter(is_true));
    }
    let more: Value = me.field("_bootstrap_spaces").await?;
    let more = str_of(&more);
    let more = more.split(',').map(strip).filter(|room| !room.is_empty());
    rooms.extend(more.map(Value::from));
    for room in rooms {
        let named = json!({"parent": room, "pageSize": 50});
        let people = me
            .part_of("_chat_api.spaces", ())
            .await?
            .part_of("members", ())
            .await?
            .part_of_named("list", (), named)
            .await?;
        let people = super::send::execute(me, &people).await;
        let people: Map<String, Value> = match people {
            Ok(people) => people,
            Err(error) if super::problems::is_an_answer(me, &error).await? => {
                let text: String = me.function(&format!("{HERE}_exc_text"), [&error]).await?;
                tracing::debug!(
                    "[GoogleChat] members.list failed on {}: {text}",
                    str_of(&room)
                );
                continue;
            }
            Err(error) => return Err(error),
        };
        let people = people.get("memberships").and_then(Value::as_array);
        for person in people.into_iter().flatten() {
            let person = &person["member"];
            if person["type"] == "BOT" && is_true(&person["name"]) {
                return Ok(person["name"].clone());
            }
        }
    }
    Ok(Value::Null)
}
