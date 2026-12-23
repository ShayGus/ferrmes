//! Whether each thread of a private Telegram chat is a conversation of its own. It is `gateway/session_dm_threads.py`
//! of Hermes.
//!
//! Telegram can open a new thread for each question. With `dm_threads: shared` in the settings, the whole chat is one
//! conversation, and an answer still goes to the thread of its question. A thread that the person or the owner made on
//! purpose stays a conversation of its own.

use serde_json::{Value, json};

use super::{
    adapters::{get, method, text},
    dictionary::{field, is_dictionary},
    source::{App, Source, source_needs},
};
use crate::gateway::{
    python::{quoted, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, is_true, members},
    },
};

const TELEGRAM: &str = "telegram";
const NOT_READ: &str = "gateway.session_dm_threads:_warned_modes";

pub(super) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.session_dm_threads:_declared_topic_thread",
        &[],
        |call| {
            Box::pin(async move {
                let settings: Value = call.get("extra")?;
                let (chat, thread): (String, String) =
                    (call.get("chat_id")?, call.get("thread_id")?);
                let near = Live::argument(&call, "extra");
                Some(Answer::result(
                    is_topic(&near, &settings, &chat, &thread).await,
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.session_dm_threads:_topic_mode_enabled",
        source_needs!(".source"),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                let store = Live::argument(&call, "store");
                Some(has_topics(&store, &source).await.into())
            })
        },
    ),
    Rule::flow(
        "gateway.session_dm_threads:dm_thread_key_source",
        source_needs!(".source"),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                let settings: Value = call.get("extra")?;
                let store = Live::argument(&call, "db");
                Some(Answer::result(
                    match shares(&call, &source, &settings, Some(&store)).await {
                        Ok(true) => without_thread(&call).await,
                        Ok(false) => Ok(json!(Object::argument("source"))),
                        Err(error) => Err(error),
                    },
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.session_dm_threads:dm_thread_batch_suffix",
        source_needs!(".source"),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                let settings: Value = call.get("extra")?;
                let shares = shares(&call, &source, &settings, None).await;
                // Two questions of different threads must not become one message, because each needs an answer.
                Some(Answer::result(shares.map(|shares| {
                    let thread = source.thread_id.filter(|_| shares);
                    thread.map_or_else(String::new, |thread| format!(":thread:{thread}"))
                })))
            })
        },
    ),
    Rule::flow(
        "gateway.session_dm_threads:session_db_for_source",
        source_needs!(".source"),
        |call| {
            Box::pin(async move {
                let source = Source::of(&call, ".source")?;
                let store = Live::argument(&call, "store");
                Some(Answer::result(
                    store_of(&store, &source).await.map(|store| json!(store)),
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.session_dm_threads:telegram_extra_for",
        &[".source.platform", ".source.thread_id"],
        |call| {
            Box::pin(async move {
                let settings = settings_of(&call).await;
                let settings =
                    settings.map(|settings| settings.map_or_else(|| json!({}), |it| json!(it)));
                Some(Answer::result(settings))
            })
        },
    ),
];

/// Whether the owner named this thread in the settings.
async fn is_topic(
    near: &Live<'_>,
    settings: &Value,
    chat: &str,
    thread: &str,
) -> Result<bool, HermesError> {
    let list = |value: Option<&Value>| {
        let items = value.filter(|value| is_true(value)).and_then(members);
        items.cloned().unwrap_or_default()
    };
    let id = async |value: Option<&Value>| text(near, value.unwrap_or(&Value::Null)).await;
    for entry in list(field(settings, "dm_topics")) {
        if !is_dictionary(&entry) || id(field(&entry, "chat_id")).await? != chat {
            continue;
        }
        for topic in list(field(&entry, "topics")) {
            let known = field(&topic, "thread_id").filter(|thread| is_true(thread));
            if is_dictionary(&topic) && known.is_some() && id(known).await? == thread {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Whether the person turned on several conversations with `/topic`. After an error the threads stay apart.
async fn has_topics(store: &Live<'_>, source: &Source) -> bool {
    let known = async {
        let is_call = store.other("builtins:callable");
        if is_call.call("", json!([store]), json!({})).await? {
            store.make("", json!([]), json!({})).await
        } else {
            store.child("").await
        }
    };
    let Ok(store) = known.await else {
        tracing::debug!("dm_threads: no session store; keeping thread isolation");
        return true;
    };
    let answer = async {
        let check = "routing.is_topic_mode_enabled";
        let Some(check) = method(store.as_ref(), check).await? else {
            return Ok(false.into());
        };
        let id = |id: &Option<String>| id.clone().unwrap_or_else(|| "None".to_owned());
        let profile = strip(source.profile.as_deref().unwrap_or_default());
        let profile = if profile.is_empty() {
            "default"
        } else {
            profile
        };
        let chat = json!({"chat_id": id(&source.chat_id), "user_id": id(&source.user_id), "profile_name": profile});
        check.call::<Value>("", json!([]), chat).await
    };
    let answer: Result<Value, HermesError> = answer.await;
    answer.map_or_else(
        |_| {
            tracing::debug!("dm_threads: topic-mode read failed; keeping thread isolation");
            true
        },
        |answer| answer == true,
    )
}

/// Whether the message belongs to the one conversation of its chat, and not to the one of its thread.
async fn shares(
    call: &Call,
    source: &Source,
    settings: &Value,
    store: Option<&Live<'_>>,
) -> Result<bool, HermesError> {
    let is_set = |id: &Option<String>| id.as_ref().is_some_and(|id| !id.is_empty());
    if source.app() != TELEGRAM
        || source.chat_type.as_deref() != Some("dm")
        || !is_set(&source.thread_id)
        || is_set(&source.detached_route)
    {
        return Ok(false);
    }
    let near = Live::argument(call, "extra");
    let mode = match field(settings, "dm_threads").filter(|mode| is_true(mode)) {
        Some(mode) => strip(&text(&near, mode).await?).to_lowercase(),
        None => "per_thread".to_owned(),
    };
    if mode != "shared" {
        let warned = near.other(NOT_READ);
        if mode != "per_thread"
            && !warned
                .call("__contains__", json!([mode]), json!({}))
                .await?
        {
            warned
                .call::<Value>("add", json!([mode]), json!({}))
                .await?;
            tracing::warn!(
                "platforms.telegram.extra.dm_threads={} is not one of per_thread, shared; keeping per_thread",
                quoted(&mode)
            );
        }
        return Ok(false);
    }
    let id = |id: &Option<String>| id.clone().unwrap_or_else(|| "None".to_owned());
    if is_topic(
        &near,
        settings,
        &id(&source.chat_id),
        &id(&source.thread_id),
    )
    .await?
    {
        return Ok(false);
    }
    Ok(match store {
        Some(store) => !has_topics(store, source).await,
        None => true,
    })
}

async fn without_thread(call: &Call) -> Result<Value, HermesError> {
    let replace = Live::name(call, "gateway.session_identity:replace_source");
    let args = json!([Object::argument("source")]);
    let source = replace.make("", args, json!({"thread_id": null})).await?;
    Ok(json!(source))
}

/// The storage with the threads of the person. It is the one of the profile that answers.
async fn store_of<'a>(store: &Live<'a>, source: &Source) -> Result<Option<Live<'a>>, HermesError> {
    let is_free = match method(Some(store), "_pinned_db").await? {
        Some(pinned) => {
            let pinned = pinned.make("", json!([]), json!({})).await?;
            let no_pin = Object::name("gateway.session_persistence:_DB_UNPINNED");
            let is = store.other("operator:is_");
            is.call("", json!([pinned, no_pin]), json!({})).await?
        }
        None => true,
    };
    if let Some(bot) = source
        .identity
        .as_ref()
        .filter(|bot| is_free && bot.multiplexed)
        && let Some(open) = method(Some(store), "_open_persistence_for_active_scope").await?
    {
        return open
            .make("", json!([]), json!({"home": bot.runtime_home}))
            .await;
    }
    match method(Some(store), "_scoped_persistence").await? {
        Some(open) => open.make("", json!([]), json!({})).await,
        None => Ok(None),
    }
}

/// The settings of the bot that got the message, or else the ones of the gateway.
async fn settings_of(call: &Call) -> Result<Option<Live<'_>>, HermesError> {
    let source = Live::argument(call, "source");
    let telegram = json!(App(TELEGRAM.to_owned()));
    let mut adapter = match method(Some(&source), "_transport_adapter_ref").await? {
        Some(adapter) => adapter.make("", json!([]), json!({})).await?,
        None => None,
    };
    let is_telegram = call.need::<Value>(".source.platform") == Some(telegram.clone());
    let has_thread = call.need(".source.thread_id").is_some_and(|Truth(it)| it);
    if adapter.is_none() && is_telegram && has_thread {
        // A source of a saved conversation does not know its bot, so it is the bot that will answer.
        let runner = source.other("gateway.run:_gateway_runner_ref");
        let runner = runner.make("", json!([]), json!({})).await?;
        if let Some(find) = method(runner.as_ref(), "_delivery_adapter_for").await? {
            adapter = find.make("", json!([source]), json!({})).await?;
        }
    }
    let is_mapping = async |settings: &Live<'_>| {
        let args = json!([settings, Object::name("collections.abc:Mapping")]);
        let check = source.other("builtins:isinstance");
        check.call::<bool>("", args, json!({})).await
    };
    if let Some(adapter) = adapter
        && adapter.known_field::<Value>("platform").await?.as_ref() == Some(&telegram)
        && let Some(settings) = adapter.child("config.extra").await?
        && is_mapping(&settings).await?
    {
        return Ok(Some(settings));
    }
    let apps = Live::argument(call, "config").child("platforms").await?;
    if let Some(apps) = apps
        && is_mapping(&apps).await?
        && let Some(app) = get(Some(&apps), &telegram).await?
        && let Some(settings) = app.child("extra").await?
        && is_mapping(&settings).await?
    {
        return Ok(Some(settings));
    }
    Ok(None)
}
