//! A turn whose agent runs on another computer. The gateway sends the messages to the API server of the other Hermes
//! and gives its answer to the chat.

use serde_json::{Value, json};

use super::tools::{attributes, or_nothing, quiet, some, tell};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must, variable},
        dictionary::Dictionary,
        steps::member,
    },
    delivery::objects::translated,
    python::{first_letters, number, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Bytes, Object, Tuple, is_true},
    },
};

const PAUSE_TYPING: &str = "gateway.run_turn:GatewayTurnMixin._build_stream_consumer_config.<locals>.\
    _pause_typing_before_finalize";
const SETTINGS: &str = "gateway.run:_load_gateway_config";
const TOO_SLOW: &str = "builtins:TimeoutError";

pub(super) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn:GatewayTurnMixin._get_proxy_url",
        |call| async { address(&Live::argument(call, "self")).await }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._build_stream_consumer_config",
        |call, on_missing_cursor: String| async {
            let [source, scfg, adapter] =
                ["source", "scfg", "adapter"].map(|name| Live::argument(call, name));
            let must_edit = on_missing_cursor == "raise";
            let items = live_answer(&source, &scfg, &adapter, must_edit).await?;
            Ok(Tuple { items })
        }
    )
    .keeps(&["source", "scfg", "adapter"]),
    inner!(PAUSE_TYPING, |call| async {
        let chat = call.get::<Value>("_chat_id");
        tell(
            &Live::argument(call, "_adapter"),
            "pause_typing_for_chat",
            [chat],
        )
        .await
    }),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._proxy_error_result",
        |call, text: Value| async { Ok(problem(text)) }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._proxy_stream_consumer",
        |call| async {
            let [run, source] = ["self", "source"].map(|name| Live::argument(call, name));
            writer(&run, &source).await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_via_proxy",
        |call,
         message: Value,
         context_prompt: Value,
         session_id: Value,
         session_key: Value,
         run_generation: Value,
         event_message_id: Value,
         scheduled_heartbeat: bool| async {
            let turn = Turn {
                run: Live::argument(call, "self"),
                source: Live::argument(call, "source"),
                history: Live::argument(call, "history"),
                message,
                prompt: context_prompt,
                id: session_id,
                key: session_key,
                generation: run_generation,
                answered: event_message_id,
                is_quiet: scheduled_heartbeat,
            };
            Box::pin(turn.answer()).await
        }
    ),
];

/// The address of the other Hermes. Each profile has its own, and no profile may use the one of another.
async fn address(run: &Live<'_>) -> Done<Option<String>> {
    const NAME: &str = "GATEWAY_PROXY_URL";
    let read = run.function::<Value>("agent.secret_scope:get_secret", [NAME]);
    let text = match read.await {
        Err(error) if is_a(run, &error, &["agent.secret_scope:UnscopedSecretError"]).await? => {
            variable(run, NAME).await?.unwrap_or_default()
        }
        read => or_nothing(&read?),
    };
    let mut text = strip(&text).to_owned();
    if text.is_empty() {
        let settings: Dictionary = run.function(SETTINGS, ()).await?;
        let own = or_nothing(&settings.part("gateway").value("proxy_url"));
        strip(&own).clone_into(&mut text);
    }
    let text = text.trim_end_matches('/');
    let is_there = !text.is_empty();
    Ok(is_there.then(|| text.to_owned()))
}

/// How the chat shows an answer while the agent writes it, and the function that hides `typing` before the end.
async fn live_answer<'a>(
    source: &Live<'a>,
    settings: &Live<'_>,
    adapter: &Live<'_>,
    must_edit: bool,
) -> Done<(Live<'a>, Option<Live<'a>>)> {
    let app = member(source, "platform").await?;
    let is_telegram = app == "telegram";
    let fields = ["chat_id", "chat_type"];
    let [chat, kind] = attributes(source, fields).await?;
    let mut pause = None;
    if is_telegram && adapter.child("pause_typing_for_chat").await?.is_some() {
        let known = json!({"_adapter": adapter, "_chat_id": chat});
        pause = source
            .callback(PAUSE_TYPING, known, &["_adapter", "_chat_id"])
            .await?;
    }
    let edits = adapter
        .known_field::<Value>("SUPPORTS_MESSAGE_EDITING")
        .await?;
    let edits = edits.is_none_or(|edits| is_true(&edits));
    if !edits && must_edit && !adapter.is_on("SUPPORTS_NATIVE_STREAMING").await? {
        return Err(HermesError::new(
            "builtins:RuntimeError",
            "skip streaming for non-editable platform",
        ));
    }
    let fields = [
        "edit_interval",
        "buffer_threshold",
        "cursor",
        "transport",
        "fresh_final_after_seconds",
    ];
    let [interval, size, cursor, transport, fresh] = attributes(settings, fields).await?;
    // Some clients of Matrix show the sign for "more comes" as a broken letter.
    let cursor = if edits && app != "matrix" {
        cursor
    } else {
        "".into()
    };
    let fresh = number(&fresh).filter(|_| is_telegram).unwrap_or_default();
    let named = json!({
        "edit_interval": interval, "buffer_threshold": size, "cursor": cursor,
        "fresh_final_after_seconds": fresh,
        "transport": some(&transport).cloned().unwrap_or_else(|| "edit".into()),
        "chat_type": some(&kind).cloned().unwrap_or_else(|| "".into()),
    });
    let settings = source.other("gateway.stream_consumer:StreamConsumerConfig");
    Ok((settings.part_of_named("", (), named).await?, pause))
}

/// The result of a turn that did not reach the agent.
fn problem(text: impl Into<Value>) -> Value {
    let text: Value = text.into();
    json!({"final_response": text, "messages": [], "api_calls": 0, "tools": []})
}

/// The object that shows the answer while it comes, if the settings want it.
async fn writer<'a>(run: &Live<'a>, source: &Live<'a>) -> Done<Option<Live<'a>>> {
    let settings = "gateway.run_config_loaders:streaming_config_for_source";
    let settings = must(run.made_by(settings, (run, source)).await?)?;
    if !settings.is_on("globally_enabled").await? {
        return Ok(None);
    }
    let all = run.made_by(SETTINGS, ()).await?;
    let app = source.part("platform").await?;
    let app: Value = run
        .function("gateway.run:_platform_config_key", [app])
        .await?;
    let find = "gateway.display_config:resolve_display_setting";
    let own: Value = run.function(find, (all, app, "streaming")).await?;
    if !settings.says("enabled_for", [own]).await? {
        return Ok(None);
    }
    let make = async {
        let Some(adapter) = run.make("_delivery_adapter_for", [source]).await? else {
            return Ok(None);
        };
        let shape = "_build_stream_consumer_config";
        let named = json!({"on_missing_cursor": "fallback"});
        let args = (source, &settings, &adapter);
        let built = run.part_of_named(shape, args, named).await?;
        let named = json!({
            "adapter": adapter,
            "chat_id": source.part("chat_id").await?,
            "config": built.item(0).await?,
            "metadata": Object::argument("_thread_metadata"),
            "on_before_finalize": built.item(1).await?,
            "initial_reply_to_id": Object::argument("event_message_id"),
            "run_still_current": Object::argument("_run_still_current"),
        });
        let class = run.other("gateway.stream_consumer:GatewayStreamConsumer");
        class.make_named("", (), named).await
    };
    match except(make.await)? {
        Ok(writer) => Ok(writer),
        Err(error) => {
            let error = error.text();
            tracing::debug!("Proxy: could not set up stream consumer: {error}");
            Ok(None)
        }
    }
}

struct Turn<'a> {
    run: Live<'a>,
    source: Live<'a>,
    history: Live<'a>,
    message: Value,
    prompt: Value,
    id: Value,
    key: Value,
    generation: Value,
    /// The message that the answer belongs to.
    answered: Value,
    /// A regular message of Hermes itself. Nobody sees that the agent works on it.
    is_quiet: bool,
}

/// What came from the other Hermes until now.
#[derive(Default)]
struct Answer {
    text: String,
    is_complete: bool,
}

impl<'a> Turn<'a> {
    async fn say(&self, key: &str, named: Value) -> Done<String> {
        translated(&self.run, &format!("gateway.proxy.{key}"), named).await
    }

    async fn answer(&self) -> Done<Value> {
        let run = &self.run;
        let limits = json!({"total": 0, "sock_read": 1800, "sock_connect": 30});
        let make = run.other("aiohttp:ClientTimeout");
        let limits = match make.part_of_named("", (), limits).await {
            Err(error) if is_a(run, &error, &["builtins:ImportError"]).await? => {
                let hint = "gateway.run_turn:install_hint";
                let hint: Value = run.function(hint, ["messaging"]).await?;
                let text = self.say("requires_aiohttp", json!({"hint": hint})).await?;
                return Ok(problem(text));
            }
            limits => limits?,
        };
        let url: Value = run.call("_get_proxy_url", ()).await?;
        if !is_true(&url) {
            return Ok(problem(self.say("url_missing", json!({})).await?));
        }
        let url = str_of(&url);
        let secret = "agent.secret_scope:get_secret_str";
        let secret: String = run.function(secret, ["GATEWAY_PROXY_KEY"]).await?;
        let is_current = "_run_still_current_fn";
        let is_current = run
            .part_of(is_current, (&self.key, &self.generation))
            .await?;
        let mut headers = Dictionary::default();
        headers.put("Content-Type", "application/json");
        let secret = strip(&secret);
        if !secret.is_empty() {
            headers.put("Authorization", format!("Bearer {secret}"));
        }
        if is_true(&self.id) {
            headers.put("X-Hermes-Session-Id", self.id.clone());
        }
        let body =
            json!({"model": "hermes-agent", "messages": self.messages().await?, "stream": true});

        let place = "_thread_metadata_for_source";
        let place = run.make(place, (&self.source, &self.answered)).await?;
        let (writer, writing) = self.start(place.as_ref(), &is_current).await?;
        let clock = run.other("time:time");
        let began: f64 = clock.call("", ()).await?;
        let mut answer = Answer::default();
        let request = Request {
            url: &url,
            body,
            headers,
            limits,
            is_current: &is_current,
            writer: writer.as_ref(),
        };
        let mut end = self.read(request, &mut answer).await;
        if let Err(error) = &end
            && !error.is_cancel()
        {
            end = self.describe(error, &url, &answer).await;
        }
        if let Some(writer) = &writer {
            tell(writer, "finish", ()).await?;
        }
        if let Some(writing) = &writing {
            let wait = run.other("asyncio:wait_for");
            let named = json!({"timeout": 5.0});
            if let Err(error) = wait.call_named::<()>("", [writing], named).await {
                if !error.is_cancel() && !is_a(run, &error, &[TOO_SLOW]).await? {
                    return Err(error);
                }
                tell(writing, "cancel", ()).await?;
            }
        }
        if let Some(end) = end? {
            return Ok(end);
        }
        let seconds = clock.call::<f64>("", ()).await? - began;
        if !is_current.says("", ()).await? {
            return self.old("result").await;
        }
        let count = answer.text.chars().count();
        let url = self.safe(&url).await?;
        let id = or_nothing(&self.id);
        let id = first_letters(&id, 20);
        tracing::info!(
            "proxy response: url={url} session={id} time={seconds:.1}s response={count} chars"
        );
        let text = if answer.text.is_empty() {
            self.say("no_response", json!({})).await?
        } else {
            answer.text.clone()
        };
        Ok(json!({
            "final_response": text,
            "messages": [
                {"role": "user", "content": self.message}, {"role": "assistant", "content": answer.text},
            ],
            "api_calls": 1,
            "tools": [],
            "history_offset": self.history.length().await?,
            "session_id": self.id,
            "response_previewed": writer.is_some() && !answer.text.is_empty(),
        }))
    }

    /// Shows that the work began. The first value is the object that shows the answer while it comes, and the second one
    /// is its task.
    async fn start(
        &self,
        place: Option<&Live<'_>>,
        is_current: &Live<'_>,
    ) -> Done<(Option<Live<'a>>, Option<Live<'a>>)> {
        let run = &self.run;
        let mut writer = None;
        if !self.is_quiet {
            let args = (&self.source, &self.answered, place, is_current);
            writer = run.make("_proxy_stream_consumer", args).await?;
        }
        let mut writing = None;
        if let Some(writer) = &writer {
            let work = writer.later("run", ()).await?;
            let task = run.other("asyncio:create_task");
            writing = task.later("", [work]).await?;
        }
        let adapter = run.make("_delivery_adapter_for", [&self.source]).await?;
        if let Some(adapter) = &adapter
            && !self.is_quiet
        {
            quiet(self.show_typing(adapter, place).await)?;
        }
        Ok((writer, writing))
    }

    /// The conversation as the other Hermes takes it. It has its own copy, and needs this one only for the first
    /// message.
    async fn messages(&self) -> Done<Vec<Value>> {
        let mut messages = Vec::new();
        if is_true(&self.prompt) {
            messages.push(json!({"role": "system", "content": self.prompt}));
        }
        for message in self.history.field::<Vec<Dictionary>>("").await? {
            let role = message.value("role");
            if (role == "user" || role == "assistant")
                && let Some(content) = message.some("content")
            {
                messages.push(json!({"role": role, "content": content}));
            }
        }
        messages.push(json!({"role": "user", "content": self.message}));
        Ok(messages)
    }

    async fn show_typing(&self, adapter: &Live<'_>, place: Option<&Live<'_>>) -> Done<()> {
        let chat = self.source.part("chat_id").await?;
        let about = "gateway.run_turn:typing_metadata_for_turn";
        let args = (adapter, &chat, &self.answered, place);
        let about = json!({"metadata": self.run.made_by(about, args).await?});
        adapter.call_named("send_typing", [&chat], about).await
    }

    /// The address without its secrets.
    async fn safe(&self, url: &str) -> Done<String> {
        let safe = "gateway.run_turn:safe_proxy_url_for_log";
        self.run.function(safe, [url]).await
    }

    /// The end of a turn that a newer one replaced.
    async fn old(&self, what: &str) -> Done<Value> {
        let key = some(&self.key).map_or_else(|| "?".to_owned(), str_of);
        let number = some(&self.generation).map_or_else(|| "0".to_owned(), str_of);
        tracing::info!(
            "Discarding stale proxy {what} for {key} — generation {number} is no longer current"
        );
        let mut end = problem("");
        end["history_offset"] = self.history.length().await?.into();
        end["session_id"] = self.id.clone();
        end["response_previewed"] = false.into();
        Ok(end)
    }

    /// The text for an error of the connection. A part of an answer is better than an error.
    async fn describe(
        &self,
        error: &HermesError,
        url: &str,
        answer: &Answer,
    ) -> Done<Option<Value>> {
        let describe = "gateway.run_turn:describe_proxy_error";
        let known: Value = self.run.function(describe, (error, url)).await?;
        let text = some(&known).map_or_else(|| error.text(), str_of);
        let url = self.safe(url).await?;
        tracing::error!("Proxy connection error to {url}: {text}");
        if !answer.text.is_empty() {
            return Ok(None);
        }
        let known = some(&known).cloned().unwrap_or_else(|| json!(error));
        let text = self.say("connection_error", json!({"error": known}));
        Ok(Some(problem(text.await?)))
    }

    /// Sends the request and reads the answer. The value is the result of a turn that ends here.
    async fn read(&self, request: Request<'_>, answer: &mut Answer) -> Done<Option<Value>> {
        let session = self.run.other("aiohttp:ClientSession");
        let named = json!({"timeout": request.limits});
        let session = session.open("", (), named).await?;
        let work = async {
            let session = session.object()?;
            let url = format!("{}/v1/chat/completions", request.url);
            let named = json!({"json": request.body, "headers": request.headers});
            let response = session.open("post", [url], named).await?;
            let work = async {
                let response = response.object()?;
                self.read_response(&request, &response, answer).await
            };
            let done = work.await;
            response.leave(done).await
        };
        let done = work.await;
        session.leave(done).await
    }

    async fn read_response(
        &self,
        request: &Request<'_>,
        response: &Live<'_>,
        answer: &mut Answer,
    ) -> Done<Option<Value>> {
        let status: Value = response.field("status").await?;
        if status != 200 {
            let text: String = response.call("text", ()).await?;
            let url = self.safe(request.url).await?;
            let (number, start) = (str_of(&status), first_letters(&text, 500));
            tracing::warn!("Proxy error ({number}) from {url}: {start}");
            let named = json!({"status": status, "error": first_letters(&text, 300)});
            return Ok(Some(problem(self.say("http_error", named).await?)));
        }
        let most = self
            .run
            .other("gateway.run:_GATEWAY_PROXY_SSE_BUFFER_MAX_CHARS");
        let most: usize = most.field("").await?;
        let parts = response.part_of("content.iter_any", ()).await?;
        let parts = parts.part_of("__aiter__", ()).await?;
        let mut rest = String::new();
        while !answer.is_complete {
            let part = match parts.call::<Bytes>("__anext__", ()).await {
                Err(error) if error.is("builtins:StopAsyncIteration") => break,
                part => part?,
            };
            if !request.is_current.says("", ()).await? {
                return self.old("stream").await.map(Some);
            }
            rest.push_str(&String::from_utf8_lossy(&part.0));
            while !answer.is_complete
                && let Some((line, after)) = rest.split_once('\n')
            {
                let (line, after) = (line.to_owned(), after.to_owned());
                rest = after;
                answer.take(&line, request.writer).await?;
            }
            if !answer.is_complete && rest.chars().count() > most {
                return Err(HermesError::new(
                    "builtins:ValueError",
                    "Proxy SSE stream exceeded max buffer size without a line boundary",
                ));
            }
        }
        if !answer.is_complete && !rest.is_empty() {
            answer.take(&rest, request.writer).await?;
        }
        if !answer.is_complete {
            let (url, count) = (self.safe(request.url).await?, answer.text.chars().count());
            tracing::warn!(
                "Proxy SSE stream from {url} ended without [DONE] — response may be truncated ({count} chars received)"
            );
            if answer.text.is_empty() {
                return Ok(Some(problem(self.say("closed_early", json!({})).await?)));
            }
        }
        Ok(None)
    }
}

struct Request<'r> {
    url: &'r str,
    body: Value,
    headers: Dictionary,
    limits: Live<'r>,
    /// Whether no newer turn replaced this one.
    is_current: &'r Live<'r>,
    /// The object that shows the answer while it comes.
    writer: Option<&'r Live<'r>>,
}

impl Answer {
    /// Reads one line of the stream. A broken one does not end the answer.
    async fn take(&mut self, line: &str, writer: Option<&Live<'_>>) -> Done<()> {
        let Some(data) = strip(line).strip_prefix("data: ") else {
            return Ok(());
        };
        if strip(data) == "[DONE]" {
            self.is_complete = true;
            return Ok(());
        }
        let Some(text) = new_text(data) else {
            return Ok(());
        };
        self.text.push_str(&text);
        if let Some(writer) = writer {
            tell(writer, "on_delta", [text]).await?;
        }
        Ok(())
    }
}

/// The next letters of the answer.
fn new_text(data: &str) -> Option<String> {
    let data: Value = serde_json::from_str(data).ok()?;
    let text = data.pointer("/choices/0/delta/content")?.as_str()?;
    (!text.is_empty()).then(|| text.to_owned())
}
