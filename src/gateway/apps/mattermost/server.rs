//! The orders for the server of Mattermost: its address, its answers, and the posts with their thread.

use serde_json::{Map, Value, json};

use super::{app, seconds, server_of};
use crate::gateway::{
    apps::kit::{failed, sent, text_of},
    commands::step::{Step, except, is_a},
    python::{first_letters, is_true, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.mattermost.adapter:_with_mentions_disabled",
        |call| async {
            let post = Live::argument(call, "payload");
            let extra: Option<Value> = post.call("get", ["props"]).await?;
            post.call::<Value>("__setitem__", ("props", quiet(extra)))
                .await?;
            Ok(post)
        }
    ),
    plain!(
        "plugins.platforms.mattermost.adapter:_post_result",
        &[],
        |call, data: Option<Value>, error: String| result(data.as_ref(), &error)
    ),
    flow!(
        "plugins.platforms.mattermost.adapter:_url_and_token",
        |call| async {
            let items = server_of(&Live::argument(call, "config")).await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "plugins.platforms.mattermost.adapter:check_mattermost_requirements",
        |call| async {
            let load = Live::name(call, "importlib:import_module");
            match except(load.part_of("", ["aiohttp"]).await)? {
                Ok(_) => Ok(true),
                Err(error) if is_a(&load, &error, &["builtins:ImportError"]).await? => {
                    tracing::warn!("Mattermost: aiohttp not installed");
                    Ok(false)
                }
                Err(error) => Err(error),
            }
        }
    ),
    flow!(
        "plugins.platforms.mattermost.adapter:validate_mattermost_config",
        |call| async {
            let (url, token) = server_of(&Live::argument(call, "config")).await?;
            if strip(&token).is_empty() {
                tracing::debug!("Mattermost: MATTERMOST_TOKEN not set");
                return Ok(false);
            }
            if strip(&url).is_empty() {
                tracing::warn!("Mattermost: MATTERMOST_URL not set");
                return Ok(false);
            }
            Ok(true)
        }
    ),
    app!("_headers", |bot| async {
        let mut headers: Dict = bot.call("_auth_header", ()).await?;
        headers
            .0
            .insert("Content-Type".to_owned(), json!("application/json"));
        Ok(headers.0)
    }),
    app!("_auth_header", |bot| async {
        let token: Value = bot.field("_token").await?;
        Ok(json!({"Authorization": format!("Bearer {}", str_of(&token))}))
    }),
    app!("_api", |bot,
                  method: String,
                  path: String,
                  payload: Value| async {
        let order = Order {
            method: &method,
            path: &path,
            content: payload,
        };
        order.send(bot).await
    }),
    app!("_api_get", |bot, path: Value| async {
        bot.call::<Value>("_api", ("GET", path)).await
    }),
    app!("_api_post", |bot, path: Value, payload: Value| async {
        bot.call::<Value>("_api", ("POST", path, payload)).await
    }),
    app!("_last_post_failure_is_broken_thread_root", |bot| {
        has_no_thread(bot)
    }),
    app!(
        "_post_preserving_thread",
        |bot, chat_id: Value, payload: Dict, metadata: Value| async {
            post_in_thread(bot, &chat_id, payload.0, &metadata).await
        }
    ),
    app!(
        "_post_message",
        |bot, chat_id: Value, message: Value, reply_to: Value, metadata: Value, file_ids: Value| async {
            let mut post = Map::from_iter([
                ("channel_id".to_owned(), chat_id.clone()),
                ("message".to_owned(), message),
            ]);
            if !file_ids.is_null() {
                post.insert("file_ids".to_owned(), file_ids);
            }
            post.insert("props".to_owned(), quiet(None));
            let mode: Value = bot.field("_reply_mode").await?;
            let place = |name: &str| metadata.get(name).filter(|id| is_true(id));
            let given = Some(&reply_to).filter(|id| is_true(id));
            let place = given
                .or_else(|| place("thread_id"))
                .or_else(|| place("root_id"));
            if mode == "thread"
                && let Some(place) = place
            {
                let root = bot.call("_resolve_root_id", [str_of(place)]).await?;
                post.insert("root_id".to_owned(), root);
            }
            bot.call::<Value>("_post_preserving_thread", (chat_id, post, metadata))
                .await
        }
    ),
    app!(
        "_post_with_file",
        |bot, chat_id: Value, file_id: Value, caption: Value, reply_to: Value, metadata: Value| async {
            let text = if is_true(&caption) {
                caption
            } else {
                json!("")
            };
            let post = (chat_id, text, reply_to, metadata, [file_id]);
            let answer: Value = bot.call("_post_message", post).await?;
            Ok(result(Some(&answer), "Failed to post with file"))
        }
    ),
    app!("_resolve_root_id", |bot, post_id: Value| async {
        if !is_true(&post_id) {
            return Ok(post_id);
        }
        let post: Value = bot
            .call("_api_get", [format!("posts/{}", str_of(&post_id))])
            .await?;
        let root = post.get("root_id").filter(|root| is_true(root));
        Ok(root.cloned().unwrap_or(post_id))
    }),
];

/// The most letters of an error in the log.
const LONGEST: usize = 200;

/// The extra fields of a post that tells nobody by name.
pub(super) fn quiet(extra: Option<Value>) -> Value {
    let mut extra = match extra {
        Some(Value::Object(extra)) => extra,
        _ => Map::new(),
    };
    extra.insert("disable_mentions".to_owned(), json!(true));
    json!(extra)
}

/// What happened to a post. An answer without an id means that the server did not take it.
pub(super) fn result(answer: Option<&Value>, problem: &str) -> Value {
    match answer.and_then(|answer| answer.get("id")) {
        Some(id) => sent(&json!({"success": true, "message_id": id})),
        None => failed(problem),
    }
}

/// An order for the server.
struct Order<'a> {
    method: &'a str,
    path: &'a str,
    content: Value,
}

impl Order<'_> {
    /// The answer of the server. An empty one means a problem, which is in the log.
    async fn send(self, bot: &Live<'_>) -> Step<Value> {
        let Self {
            method,
            path,
            content,
        } = self;
        if path.contains("..") {
            tracing::error!("MM API path traversal blocked: {path}");
            return Ok(json!({}));
        }
        let server: Value = bot.field("_base_url").await?;
        let url = format!(
            "{}/api/v4/{}",
            str_of(&server),
            path.trim_start_matches('/')
        );
        let is_post = method == "POST";
        if is_post {
            bot.set("_last_post_status", Value::Null).await?;
            bot.set("_last_post_error", "").await?;
        }
        let mut named = json!({"headers": bot.call::<Value>("_headers", ()).await?});
        if !content.is_null() {
            named["json"] = content;
        }
        if method != "PUT" {
            named["timeout"] = seconds(30);
        }
        let work = async {
            let send = format!("_session.{}", method.to_lowercase());
            let scope = bot.open(&send, [url], named).await?;
            let answer = scope.object()?;
            let read = async {
                let status: i64 = answer.field("status").await?;
                if is_post {
                    bot.set("_last_post_status", status).await?;
                }
                if status < 400 {
                    return answer.call::<Value>("json", ()).await;
                }
                let text = text_of(answer.call::<Option<Value>>("text", ()).await?.as_ref());
                if is_post {
                    bot.set("_last_post_error", text.as_str()).await?;
                }
                let text = first_letters(&text, LONGEST);
                tracing::error!("MM API {method} {path} → {status}: {text}");
                Ok(json!({}))
            };
            scope.leave(read.await).await
        };
        match work.await {
            Err(error) if is_a(bot, &error, &["aiohttp:ClientError"]).await? => {
                let error = error.text();
                if is_post {
                    bot.set("_last_post_error", error.as_str()).await?;
                }
                tracing::error!("MM API {method} {path} network error: {error}");
                Ok(json!({}))
            }
            answer => answer,
        }
    }
}

/// Whether the server refused the last post because its thread is not there.
async fn has_no_thread(bot: &Live<'_>) -> Step<bool> {
    let error: Option<String> = bot.field("_last_post_error").await?;
    let error = error.unwrap_or_default().to_lowercase();
    let status: Option<i64> = bot.field("_last_post_status").await?;
    let has = |words: &[&str]| words.iter().any(|word| error.contains(word));
    Ok(matches!(status, Some(400 | 404))
        && has(&["root_id", "rootid", "root id", "thread", "post"])
        && has(&["invalid", "not found", "does not exist", "missing"]))
}

/// Posts one time. The last answer of the agent goes into the channel itself when its thread is not there any more.
async fn post_in_thread(
    bot: &Live<'_>,
    chat: &Value,
    mut post: Map<String, Value>,
    metadata: &Value,
) -> Step<Value> {
    let answer: Value = bot.call("_api_post", ("posts", &post)).await?;
    let is_last = metadata.get("notify").is_some_and(is_true);
    if is_true(&answer)
        || !post.contains_key("root_id")
        || !is_last
        || !bot
            .call::<bool>("_last_post_failure_is_broken_thread_root", ())
            .await?
    {
        return Ok(answer);
    }
    post.shift_remove("root_id");
    let text = text_of(post.get("message"));
    let warning =
        format!("⚠️ Mattermost thread delivery failed; posting final reply in channel.\n\n{text}");
    let text = bot.call("warning_text", (strip(&warning), &text)).await?;
    post.insert("message".to_owned(), text);
    tracing::warn!(
        "Mattermost: falling back to flat channel delivery for notify-worthy post in {}",
        str_of(chat)
    );
    bot.call("_api_post", ("posts", post)).await
}
