//! Sends a message to Signal without a bot, for example from a timed job, and says whether Signal is set up.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::{
    limits::{is_limit, longest, wait_of},
    outgoing::{new_id, styles_field, wait_text},
    text,
};
use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except},
    python::{str_of, strip},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Items, Object, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.signal.adapter:check_signal_requirements",
        &[],
        || true
    ),
    flow!(
        "plugins.platforms.signal.adapter:validate_signal_config",
        |call| async { is_set_up(&Live::argument(call, "config")).await }
    ),
    flow!(
        "plugins.platforms.signal.register:_is_connected",
        |call| async {
            let config = Live::argument(call, "config");
            if is_set_up(&config).await? {
                return Ok(json!(true));
            }
            let look = "plugins.platforms.signal.register:_env_configured";
            config.function::<Value>(look, [&config]).await
        }
    ),
    flow!(
        "plugins.platforms.signal.register:_validate_config",
        |call| async {
            let is_set_up = is_set_up(&Live::argument(call, "config")).await?;
            if !is_set_up {
                tracing::warn!("Signal: SIGNAL_HTTP_URL or SIGNAL_ACCOUNT not configured");
            }
            Ok(is_set_up)
        }
    ),
    Rule::plain(
        "plugins.platforms.signal.register:_parse_send_target",
        &[],
        |call| {
            let target: String = call.get("ref")?;
            let group = strip(&target).strip_prefix("group:").map(strip);
            Answer::of(&match group {
                None => Value::Null,
                Some("") => json!(Object::name("gateway.platforms.send_targets:NOT_EXPLICIT")),
                Some(group) => json!(Tuple {
                    items: (format!("group:{group}"), Value::Null)
                }),
            })
        },
    ),
    flow!(
        "plugins.platforms.signal.standalone:_signal_send_batch",
        |call,
         idx: usize,
         n_batches: usize,
         att_batch: Vec<Value>,
         batch_message: Value,
         target: String| async {
            let places = Live::argument(call, "scheduler");
            let post = Live::argument(call, "post");
            let batch = Batch {
                number: idx + 1,
                all: n_batches,
                size: i32::try_from(att_batch.len()).unwrap_or(i32::MAX),
                server: &target,
            };
            let send = || post.call("", (&att_batch, &batch_message));
            batch.send(&places, send).await
        }
    ),
    flow!(
        "plugins.platforms.signal.standalone:_send_signal",
        |call,
         extra: Dict,
         chat_id: String,
         message: String,
         media_files: Option<Vec<Items<Value>>>| async {
            let near = Live::name(call, "httpx:AsyncClient");
            whole(&near, &extra.0, &chat_id, &message, media_files).await
        }
    ),
    flow!(
        "plugins.platforms.signal.standalone:standalone_send",
        |call, chat_id: Value, message: Value, media_files: Value| async {
            let config = Live::argument(call, "pconfig");
            let extra: Option<Value> = config.known_field("extra").await?;
            let extra = extra.filter(|extra| !extra.is_null());
            let send = config.other("plugins.platforms.signal.standalone:_send_signal");
            let post = (extra.unwrap_or_else(|| json!({})), chat_id, message);
            let files = json!({"media_files": media_files});
            send.call_named::<Value>("", post, files).await
        }
    ),
];

const SERVER: &str = "http://127.0.0.1:8080";
const TRIES: usize = 2;
const FILES: usize = 32;
const LONG_WAIT: f64 = 10.0;

/// Whether the bot has an address of `signal-cli` and an account.
async fn is_set_up(config: &Live<'_>) -> Step<bool> {
    let extra: Option<Value> = config.known_field("extra").await?;
    let extra = extra.unwrap_or_default();
    for (name, variable) in [
        ("http_url", "SIGNAL_HTTP_URL"),
        ("account", "SIGNAL_ACCOUNT"),
    ] {
        let mut word = text_of(extra.get(name));
        if word.is_empty() {
            let read = "plugins.platforms.signal.adapter:_sig_secret";
            word = config.function(read, (variable, "")).await?;
        }
        if strip(&word).is_empty() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The text of an error without the password of a proxy.
async fn text_without_proxy(near: &Live<'_>, error: &HermesError, server: &str) -> Step<String> {
    let own = |name: &str| near.other(&format!("plugins.platforms.signal.standalone:{name}"));
    let proxy: Value = own("env_proxy_for_redaction").call("", [server]).await?;
    let describe = own("describe_proxy_error");
    let text: Option<String> = describe.call("", (json!(error), proxy)).await?;
    Ok(text
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| error.text()))
}

async fn refused(near: &Live<'_>, text: String) -> Step<Value> {
    near.function("plugins.platforms.signal.standalone:_error", [text])
        .await
}

/// One message with files, of the many messages that a large post needs.
struct Batch<'a> {
    number: usize,
    all: usize,
    size: i32,
    server: &'a str,
}

impl Batch<'_> {
    /// Nothing when the server took it, `false` when it is lost, and a dictionary for another problem.
    async fn send<F>(&self, places: &Live<'_>, post: impl Fn() -> F + Sync) -> Step<Value>
    where
        F: Future<Output = Step<Value>> + Send,
    {
        let name = format!("{}/{}", self.number, self.all);
        for attempt in 1..=TRIES {
            let error = match except(self.once(places, &post, attempt).await)? {
                Ok(Some(end)) => return Ok(end),
                Ok(None) => continue,
                Err(error) => text_without_proxy(places, &error, self.server).await?,
            };
            if attempt == TRIES {
                tracing::error!(
                    "Signal: send error on batch {name} after {attempt} attempts: {error}"
                );
                return Ok(json!(false));
            }
            tracing::warn!(
                "Signal: transient error on batch {name} (attempt {attempt}/{TRIES}): {error}; will retry"
            );
        }
        Ok(Value::Null)
    }

    /// One try. `None` means that the server has a limit and there is one more try.
    async fn once<F>(
        &self,
        places: &Live<'_>,
        post: &(impl Fn() -> F + Sync),
        attempt: usize,
    ) -> Step<Option<Value>>
    where
        F: Future<Output = Step<Value>> + Send,
    {
        let (name, size) = (format!("{}/{}", self.number, self.all), self.size);
        places.call::<Value>("acquire", [size]).await?;
        let timer = "plugins.platforms.signal.standalone:time.monotonic";
        let start: f64 = places.function(timer, ()).await?;
        let data = post().await?;
        let Some(error) = data.get("error") else {
            let time = places.function::<f64>(timer, ()).await? - start;
            places
                .call::<Value>("report_rpc_duration", (time, size))
                .await?;
            return Ok(Some(Value::Null));
        };
        if !is_limit(error) {
            let text = format!("Signal RPC error on batch {name}: {}", str_of(error));
            return refused(places, text).await.map(Some);
        }
        let wait = json!(wait_of(places, error).await?);
        places.call::<Value>("feedback", (&wait, size)).await?;
        let wait = wait_text(&wait);
        if attempt == TRIES {
            tracing::error!(
                "Signal: rate-limit retries exhausted on batch {name} ({size} attachments lost, server \
                 retry_after={wait})"
            );
            return Ok(Some(json!(false)));
        }
        tracing::warn!(
            "Signal: rate-limited on batch {name} (attempt {attempt}/{TRIES}, server retry_after={wait}); scheduler \
             will pace the retry"
        );
        Ok(None)
    }
}

async fn whole(
    near: &Live<'_>,
    extra: &Map<String, Value>,
    chat: &str,
    message: &str,
    files: Option<Vec<Items<Value>>>,
) -> Step<Value> {
    let server = extra.get("http_url").map_or(SERVER.into(), str_of);
    let post = Post {
        near,
        server: server.trim_end_matches('/').to_owned(),
        account: extra.get("account").cloned().unwrap_or_else(|| json!("")),
        chat,
    };
    match except(post.send(message, files.unwrap_or_default()).await)? {
        Ok(done) => Ok(done),
        Err(error) => {
            let error = text_without_proxy(near, &error, &server).await?;
            refused(near, format!("Signal send failed: {error}")).await
        }
    }
}

/// A message without a bot.
struct Post<'a, 'b> {
    near: &'a Live<'b>,
    server: String,
    account: Value,
    chat: &'a str,
}

impl<'b> Post<'_, 'b> {
    async fn send(&self, message: &str, files: Vec<Items<Value>>) -> Step<Value> {
        let near = self.near;
        if text_of(Some(&self.account)).is_empty() {
            return Ok(json!({"error": "Signal account not configured"}));
        }
        let count = files.len();
        let mut paths = Vec::new();
        for file in files {
            let path = file.0.first().map_or_default(str_of);
            if Path::new(&path).exists() {
                paths.push(path);
            } else {
                tracing::warn!("Signal media file not found, skipping: {path}");
            }
        }
        // A text without files is one message too.
        let mut batches: Vec<_> = paths.chunks(FILES).collect();
        if batches.is_empty() {
            batches.push(&[]);
        }
        let (plain, styles) = text::for_signal(near, message).await?;
        let places = near
            .other("plugins.platforms.signal.signal_rate_limit:get_scheduler")
            .part_of("", ())
            .await?;
        let state: Value = places.call("state", ()).await?;
        let all = batches.len();
        tracing::info!(
            "send_message Signal: scheduler state={}, {} attachment(s) in {all} batch(es)",
            str_of(&state),
            paths.len()
        );
        let mut lost = Vec::new();
        for (index, files) in batches.into_iter().enumerate() {
            let number = index + 1;
            self.tell_wait(&places, files.len(), number, all).await?;
            let batch = Batch {
                number,
                all,
                size: i32::try_from(files.len()).unwrap_or(i32::MAX),
                server: &self.server,
            };
            let mut fields = json!({"message": if index == 0 { &plain } else { "" }});
            if !files.is_empty() {
                fields["attachments"] = json!(files);
            }
            if index == 0
                && !plain.is_empty()
                && let Some((name, styles)) = styles_field(&styles)
            {
                fields[name] = styles;
            }
            let (fields, size) = (&fields, batch.size);
            let send = || async move {
                let answer = self.post("send", fields, longest(size)).await?;
                answer.call::<Value>("raise_for_status", ()).await?;
                answer.call::<Value>("json", ()).await
            };
            match batch.send(&places, send).await? {
                Value::Null => {}
                Value::Bool(false) => lost.push(format!("#{number}")),
                problem => return Ok(problem),
            }
        }
        if lost.len() == all {
            let text =
                format!("Signal: every batch ({all}) hit rate limit; no attachments delivered");
            return refused(near, text).await;
        }
        let mut warnings = Vec::new();
        if paths.len() < count {
            warnings.push("Some media files were skipped (not found on disk)".to_owned());
        }
        if !lost.is_empty() {
            let (count, lost) = (lost.len(), lost.join(", "));
            warnings.push(format!("Signal rate-limited {count} batch(es) ({lost})"));
        }
        // The log and the agent do not get the name of a group.
        let is_group = self.chat.starts_with("group:");
        let chat = if is_group { "group:***" } else { self.chat };
        near.function(
            "plugins.platforms.signal.standalone:_success",
            ("signal", chat, warnings),
        )
        .await
    }

    /// One order for `signal-cli`. The answer is the one of `httpx`.
    async fn post(&self, start: &str, fields: &Value, seconds: f64) -> Step<Live<'b>> {
        let mut message = json!({"account": self.account});
        match self.chat.strip_prefix("group:") {
            Some(group) => message["groupId"] = json!(group),
            None => message["recipient"] = json!([self.chat]),
        }
        for (name, value) in fields.as_object().into_iter().flatten() {
            message[name] = value.clone();
        }
        let id = new_id(self.near, start).await?;
        let order = json!({"jsonrpc": "2.0", "method": "send", "params": message, "id": id});
        let client = self.near.other("httpx:AsyncClient");
        let client = client.open("", (), json!({"timeout": seconds})).await?;
        let work = async {
            let url = format!("{}/api/v1/rpc", self.server);
            let post = client.object()?;
            post.part_of_named("post", [url], json!({"json": order}))
                .await
        };
        let done = work.await;
        client.leave(done).await
    }

    /// Tells the person that the next images come later.
    async fn tell_wait(
        &self,
        places: &Live<'_>,
        size: usize,
        number: usize,
        all: usize,
    ) -> Step<()> {
        if size == 0 {
            return Ok(());
        }
        let wait: f64 = places.call("estimate_wait", [size]).await?;
        if wait < LONG_WAIT {
            return Ok(());
        }
        let tell = async {
            let form = "plugins.platforms.signal.signal_rate_limit:_format_wait";
            let wait: Value = places.function(form, [wait]).await?;
            let text = format!(
                "(More images coming — pausing ~{} for Signal rate limit, batch {number}/{all}.)",
                str_of(&wait)
            );
            self.post("notice", &json!({"message": text}), 30.0).await
        };
        if let Err(error) = except(tell.await)? {
            let error = text_without_proxy(places, &error, &self.server).await?;
            tracing::warn!("Signal: inline notice failed: {error}");
        }
        Ok(())
    }
}
