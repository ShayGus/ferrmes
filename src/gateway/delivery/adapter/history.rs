//! Which files the chat has already from the answers before. The agent can name an old file again, and nobody wants it
//! a second time.

use serde_json::{Value, json};

use super::{Result, caught, is_true, shown, tag};
use crate::gateway::rules::{HermesError, Rule, live::Live};

const WORK: &str = "gateway.platforms.base:BasePlatformAdapter._bounded_history_media_paths_for_session.<locals>._worker";
const FINISH: &str = "gateway.platforms.base:BasePlatformAdapter._bounded_history_media_paths_for_session.<locals>.\
                      _publish_result";
/// Only so many lookups run at the same time. One that hangs must not take all threads.
const PLACES: &str = "gateway.platforms.base:_HISTORY_MEDIA_LOOKUP_ADMISSION";
const LONGEST_WAIT: &str = "gateway.platforms.base:_HISTORY_MEDIA_LOOKUP_TIMEOUT_SECONDS";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._history_media_paths_for_session",
        &[],
        |call, session_key: Value| async {
            files_before(&Live::argument(call, "self"), session_key).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._bounded_history_media_paths_for_session",
        &[],
        |call, session_key: Value| async {
            find_in_thread(&Live::argument(call, "self"), &shown(&session_key)).await
        }
    ),
    inner!(
        "gateway.platforms.base:BasePlatformAdapter._bounded_history_media_paths_for_session.<locals>._worker",
        &[],
        |call, session_key: Value| async {
            let this = Live::argument(call, "self");
            let found = this
                .make("_history_media_paths_for_session", [session_key])
                .await;
            let result = match found {
                Ok(found) => (json!(found), Value::Null),
                Err(error) => (Value::Null, json!(error)),
            };
            let finish = (this.given("finish"), result.0, result.1);
            let told = this
                .given("clock")
                .run("call_soon_threadsafe", finish)
                .await;
            this.given("places").run("release", ()).await?;
            match told {
                // The gateway ended in between.
                Err(error) if error.is("builtins:RuntimeError") => Ok(()),
                told => told,
            }
        }
    ),
    inner!(
        "gateway.platforms.base:BasePlatformAdapter._bounded_history_media_paths_for_session.<locals>._publish_result",
        &[],
        |call, error: Value| async {
            let end = Live::argument(call, "end");
            if end.says("done", ()).await? {
                return Ok(());
            }
            if error.is_null() {
                end.run("set_result", [end.given("result")]).await
            } else {
                end.run("set_exception", [error]).await
            }
        }
    ),
];

async fn files_before<'a>(this: &Live<'a>, session: Value) -> Result<Option<Live<'a>>> {
    let store = this.child("_session_store").await?;
    let Some(store) = store else {
        return Ok(None);
    };
    if !store.is_true().await? {
        return Ok(None);
    }
    let read = async {
        // The store knows a chat by another name.
        let id = match store.method("peek_session_id").await? {
            Some(peek) => peek.call("", [&session]).await?,
            None => Value::Null,
        };
        let id = if is_true(&id) { &id } else { &session };
        store.make("load_transcript", [id]).await
    };
    let messages = match caught(read.await)? {
        Ok(messages) => messages,
        Err(error) => {
            if error.class_name() == "TranscriptReadError" {
                let session = shown(&session);
                tracing::warn!(
                    "Transcript read failed for session {session}; media dedup runs with no history this turn (#100788)"
                );
            }
            return Ok(None);
        }
    };
    let Some(messages) = messages else {
        return Ok(None);
    };
    if !messages.is_true().await? {
        return Ok(None);
    }
    let messages = messages.made_by("builtins:list", [&messages]).await?;
    let Some(messages) = messages else {
        return Ok(None);
    };
    // The turn that runs now does not count, because its own file is there too.
    let count = messages.length().await?;
    let (mut question, mut answer) = (None, None);
    for index in (0..count).rev() {
        let Some(message) = messages.item(index).await? else {
            continue;
        };
        let role: Value = message.call("get", ["role"]).await?;
        if role == "user" {
            question = Some(index);
            break;
        }
        if role == "assistant" && answer.is_none() {
            answer = Some(index);
        }
    }
    let messages = if let Some(end) = question {
        let before = messages.made_by("builtins:slice", [end]).await?;
        messages.part_of("__getitem__", [before]).await?
    } else {
        if let Some(answer) = answer {
            messages.later("pop", [answer]).await?;
        }
        messages
    };
    if !messages.is_true().await? {
        return Ok(None);
    }
    let collect = "gateway.run_media_append:_collect_history_media_paths";
    messages.made_by(collect, [&messages]).await
}

/// Looks for the files in a thread of its own, and not longer than some seconds. Without an answer, all files go out.
async fn find_in_thread<'a>(this: &Live<'a>, session: &str) -> Result<Option<Live<'a>>> {
    let warn = async |reason: &str| {
        let tag = tag(this).await?;
        tracing::warn!(
            "{tag} {reason} {session}; delivering bare local file path(s) without history dedup"
        );
        Ok::<_, HermesError>(None)
    };
    let places = this.other(PLACES).part("").await?;
    let is_free = places.call_named::<bool>("acquire", (), json!({"blocking": false}));
    if !is_free.await? {
        return warn("Media-delivery history lookup capacity exhausted for").await;
    }
    let clock = this.other("asyncio:get_running_loop");
    let clock = clock.part_of("", ()).await?;
    let end = clock.later("create_future", ()).await?;
    let known = json!({"end": end});
    let finish = this.callback(FINISH, known, &["result", "error"]).await?;
    let known = json!({
        "self": this, "session_key": this.given("session_key"), "clock": clock, "finish": finish, "places": places,
    });
    let work = this.callback(WORK, known, &[]).await?;
    let start = async {
        let thread = this.other("threading:Thread");
        let about = json!({"target": work, "name": "media-history-lookup", "daemon": true});
        let thread = thread.part_of_named("", (), about).await?;
        thread.run("start", ()).await
    };
    if caught(start.await)?.is_err() {
        // The thread did not start, so it cannot give its place back.
        places.run("release", ()).await?;
        return warn("Could not start media-delivery history lookup worker for").await;
    }
    let most: Value = this.other(LONGEST_WAIT).field("").await?;
    let wait = this.other("asyncio:wait_for");
    let found = wait.make_named("", [end], json!({"timeout": most})).await;
    match caught(found)? {
        Ok(found) => Ok(found),
        Err(error) if error.is("builtins:TimeoutError") => {
            warn("Timed out loading media-delivery history for").await
        }
        Err(_) => warn("Media-delivery history lookup failed for").await,
    }
}
