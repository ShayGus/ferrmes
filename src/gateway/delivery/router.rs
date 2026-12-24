//! Sends a text to a fixed place: a chat, the home chat of an app, or a file. A timed job uses it for its results.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

use super::{
    Result, caught,
    objects::shown,
    python_text::{len, strip},
    sent::Sent,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    files::make_folder,
    pattern::Pattern,
    python::{first_letters, integer},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Dict, HermesPath, Object, is_true},
    },
};

/// The most letters of a job's result for an app that cannot split a text. Telegram takes 4096, and the line with the
/// path of the full text needs some of them.
const MOST: usize = 4000;
/// Any of these says the topic already.
const TOPICS: [&str; 4] = [
    "thread_id",
    "message_thread_id",
    "direct_messages_topic_id",
    "telegram_direct_messages_topic_id",
];
const TIME: &str = "gateway.delivery:datetime";

/// A text that only says that there is nothing to say, such as `*(silent)*` or `🔇`.
static SILENT: Pattern = Pattern::new(
    r"[\s*_~`]*\(?\s*(silent|silence|no\s+response|no\s+reply)\s*\.?\)?[\s*_~`]*$|[\s*_~`]*[\x{1F507}.\x{2026}]+[\s*_~`]*$",
    "i",
);

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.delivery:_is_silence_narration",
        &[],
        |call, content: Option<String>| is_silent(&content.unwrap_or_default())
    ),
    flow!(
        "gateway.delivery:PartialDeliveryError.__init__",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            first_text(&this).await?;
            this.set("result", this.given("result")).await
        }
    ),
    flow!(
        "gateway.delivery:DeliverySendError.__init__",
        &[],
        |call, retryable: Value| async {
            let this = Live::argument(call, "self");
            first_text(&this).await?;
            this.set("send_retryable", retryable).await
        }
    ),
    flow!(
        "gateway.delivery:DeliveryTransport.is_relay",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let app: Value = this.field("transport_platform.value").await?;
            Ok(app == "relay")
        }
    ),
    flow!(
        "gateway.delivery:DeliveryTransport.send",
        &[],
        |call, chat_id: Value, content: Value, metadata: Value| async {
            let this = Live::argument(call, "self");
            let adapter = this.part("adapter").await?;
            let about = json!({ "metadata": metadata });
            if this.is_on("is_relay").await? {
                let app = this.given("logical_platform");
                let place = (app, chat_id, content);
                return adapter.make_named("send_for_platform", place, about).await;
            }
            adapter.make_named("send", (chat_id, content), about).await
        }
    ),
    flow!(
        "gateway.delivery:resolve_delivery_transport",
        &[],
        |call| async {
            let app = Live::argument(call, "platform");
            let Some((adapter, settings, app)) = way(&app).await? else {
                return Ok(None);
            };
            let transport = app.other("gateway.delivery:DeliveryTransport");
            transport.make("", (adapter, settings, &app)).await
        }
    ),
    flow!("gateway.delivery:prime_revived_egress", &[], |call| async {
        let adapter = Live::argument(call, "adapter");
        if let Some(prime) = adapter.method("prime_routing_cache").await? {
            prime.run("", [adapter.given("event")]).await?;
        }
        Ok(())
    }),
    plain!(
        "gateway.delivery:looks_like_telegram_private_chat_id",
        &[],
        |call, chat_id: Value| number_in(&chat_id).is_some_and(|number| number > 0)
    ),
    plain!(
        "gateway.delivery:_looks_like_int",
        &[],
        |call, value: Value| number_in(&value).is_some()
    ),
    flow!(
        "gateway.delivery:_result_field",
        &[],
        |call, name: String| async {
            let result = Live::argument(call, "result");
            let default = result.given("default");
            if result.is_one_of(&["builtins:dict"]).await? {
                return result.make("get", (name, default)).await;
            }
            let read = result.other("builtins:getattr");
            read.make("", (&result, name, default)).await
        }
    ),
    flow!("gateway.delivery:_send_result_error", &[], |call| async {
        problem(call, Live::optional(call, "result")).await
    }),
    flow!(
        "gateway.delivery:DeliveryTarget.parse",
        &[],
        |call, target: String| async { parse(&Live::argument(call, "cls"), strip(&target)).await }
    ),
    flow!(
        "gateway.delivery:DeliveryTarget.to_string",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            if this.is_on("is_origin").await? {
                return Ok("origin".to_owned());
            }
            let unknown: Option<String> = this.field("unknown_platform").await?;
            if let Some(name) = unknown {
                return Ok(name);
            }
            let app: String = this.field("platform.value").await?;
            let chat: Option<String> = this.field("chat_id").await?;
            let topic: Option<String> = this.field("thread_id").await?;
            let topic = topic.filter(|_| chat.as_ref().is_some_and(|chat| !chat.is_empty()));
            let parts = [Some(app), chat, topic].into_iter().flatten();
            let parts: Vec<_> = parts.filter(|part| !part.is_empty()).collect();
            Ok(parts.join(":"))
        }
    ),
    flow!(
        "gateway.delivery:_ensure_named_dm_topic",
        &[],
        |call, chat_id: Value, name: String, refresh: bool| async {
            topic(&Live::argument(call, "adapter"), &chat_id, &name, refresh).await
        }
    ),
    Rule::plain(
        "gateway.delivery:DeliveryRouter.__init__",
        &[
            "gateway.delivery:get_hermes_home()",
            "gateway.delivery:DeadTargetRegistry",
        ],
        |call| {
            let HermesPath { path } = call.need("gateway.delivery:get_hermes_home()")?;
            let path = path.join("cron").join("output");
            let given = |name: &str, or: Value| match call.get::<Value>(name) {
                Some(value) if is_true(&value) => json!(Object::argument(name)),
                _ => or,
            };
            let dead = json!({(NEW.as_str()): "gateway.delivery:DeadTargetRegistry", "args": [], "named": {}});
            Some(
                Answer::of(&Value::Null)?
                    .changes("self.config", Object::argument("config"))
                    .changes("self.adapters", given("adapters", json!({})))
                    .changes("self.output_dir", json!(HermesPath { path }))
                    .changes("self.dead_targets", given("dead_targets", dead)),
            )
        },
    ),
    flow!(
        "gateway.delivery:DeliveryRouter.deliver",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let mut results = Map::new();
            for target in this.given("targets").items().await? {
                let result = Target {
                    this: &this,
                    target,
                }
                .deliver()
                .await?;
                results.extend(result);
            }
            Ok(results)
        }
    ),
    flow!(
        "gateway.delivery:DeliveryRouter._deliver_local",
        &[],
        |call,
         content: String,
         job_id: Option<String>,
         job_name: Option<String>,
         metadata: Option<Dict>| async {
            let this = Live::argument(call, "self");
            let time = now(&this, "%Y%m%d_%H%M%S").await?;
            let job = job_id.filter(|job| !job.is_empty());
            let HermesPath { path } = this.field("output_dir").await?;
            let folder = path.join(job.as_deref().unwrap_or("misc"));
            let title = job_name.filter(|name| !name.is_empty());
            let title = title.unwrap_or_else(|| "Delivery Output".to_owned());
            let clock = now(&this, "%Y-%m-%d %H:%M:%S").await?;
            let mut lines = vec![
                format!("# {title}"),
                String::new(),
                format!("**Timestamp:** {clock}"),
            ];
            lines.extend(job.map(|job| format!("**Job ID:** {job}")));
            let more = metadata.map_or_else(Map::new, |metadata| metadata.0);
            let more = more.iter().map(|(name, value)| (name, shown(value)));
            lines.extend(more.map(|(name, value)| format!("**{name}:** {value}")));
            lines.push(format!("\n---\n\n{content}"));
            let path = write(&folder, &format!("{time}.md"), &lines.join("\n"))?;
            Ok(json!({"path": path.to_string_lossy(), "timestamp": time}))
        }
    ),
    flow!(
        "gateway.delivery:DeliveryRouter._save_full_output",
        &[],
        |call, content: String, job_id: Value| async {
            let this = Live::argument(call, "self");
            let home = this.other("gateway.delivery:get_hermes_home");
            let HermesPath { path: folder } = home.call("", ()).await?;
            let time = now(&this, "%Y%m%d_%H%M%S").await?;
            let name = format!("{}_{time}.txt", shown(&job_id));
            let path = write(&folder.join("cron").join("output"), &name, &content)?;
            Ok(HermesPath { path })
        }
    ),
    flow!(
        "gateway.delivery:DeliveryRouter._filter_silence_narration_enabled",
        &[],
        |call| async {
            let is_on = "config.filter_silence_narration";
            let is_on: Option<Value> = Live::argument(call, "self").known_field(is_on).await?;
            Ok(is_on.is_none_or(|is_on| is_true(&is_on)))
        }
    ),
    flow!(
        "gateway.delivery:DeliveryRouter._cap_oversized_output",
        &[],
        |call, content: String, job_id: Value| async {
            shorten(&Live::argument(call, "self"), content, &job_id).await
        }
    ),
    flow!(
        "gateway.delivery:DeliveryRouter._deliver_to_platform",
        &[],
        |call, content: String, metadata: Option<Dict>| async {
            let this = Live::argument(call, "self");
            let target = this.given("target");
            let metadata = metadata.map_or_else(Map::new, |metadata| metadata.0);
            Target {
                this: &this,
                target,
            }
            .send(call, content, metadata)
            .await
        }
    ),
];

fn is_silent(content: &str) -> bool {
    let text = strip(content);
    !text.is_empty() && len(text) <= 64 && SILENT.fits_at(text, 0).is_some()
}

/// `int(value)`.
fn number_in(value: &Value) -> Option<i64> {
    match value {
        Value::String(text) => integer(text),
        Value::Bool(is_true) => Some((*is_true).into()),
        #[expect(
            clippy::cast_possible_truncation,
            reason = "`int` cuts a float too, and here only the sign counts"
        )]
        value => value
            .as_i64()
            .or_else(|| value.as_f64().map(|number| number as i64)),
    }
}

/// `super().__init__(message)`.
async fn first_text(error: &Live<'_>) -> Result<()> {
    let init = error.other("builtins:RuntimeError.__init__");
    init.run("", (error, error.given("message"))).await
}

async fn now(any: &Live<'_>, form: &str) -> Result<String> {
    let now = any.other(TIME).part_of("now", ()).await?;
    now.call("strftime", [form]).await
}

fn write(folder: &Path, name: &str, text: &str) -> Result<PathBuf> {
    let path = folder.join(name);
    let folder = path.parent().unwrap_or(folder);
    let done = make_folder(folder).and_then(|()| fs::write(&path, text));
    done.map_err(|error| HermesError::os(&error))?;
    Ok(path)
}

/// The adapter for an app, its settings, and the app that really takes the message. The adapter of the app itself comes
/// first. A relay counts only when it says that it works for this app.
async fn way<'a>(app: &Live<'a>) -> Result<Option<(Live<'a>, Option<Live<'a>>, Live<'a>)>> {
    let Some(adapters) = Live::given(app, "adapters").child("").await? else {
        return Ok(None);
    };
    let settings = app.given("config").part("platforms").await?;
    let relay = app.other("gateway.delivery:Platform.RELAY");
    for app in [app.given("platform"), relay] {
        let Some(adapter) = adapters.make("get", [&app]).await? else {
            continue;
        };
        let settings = settings.make("get", [&app]).await?;
        if let Some(settings) = &settings
            && !settings.is_on("enabled").await?
        {
            continue;
        }
        if app.field::<Value>("value").await? == "relay" {
            let wanted = app.given("platform");
            let is_direct = wanted.same(&app).await?;
            let does = adapter.method("fronts_platform").await?;
            let does = match does {
                Some(does) => does.says("", [wanted]).await?,
                None => false,
            };
            if !does && !is_direct {
                continue;
            }
        }
        return Ok(Some((adapter, settings, app)));
    }
    Ok(None)
}

async fn parse<'a>(class: &Live<'a>, target: &str) -> Result<Option<Live<'a>>> {
    let new = async |fields: Value| class.make_named("", (), fields).await;
    let local = class.other("gateway.delivery:Platform.LOCAL");
    if target.to_lowercase() == "origin" {
        let origin = class.given("origin");
        if !origin.is_true().await? {
            return new(json!({"platform": local, "is_origin": true})).await;
        }
        let mut fields = json!({"is_origin": true});
        for name in ["platform", "chat_id", "thread_id"] {
            fields[name] = json!(origin.child(name).await?);
        }
        return new(fields).await;
    }
    let mut parts = target.splitn(3, ':');
    let app = parts.next().unwrap_or_default().to_lowercase();
    let app = match class
        .other("gateway.delivery:Platform")
        .make("", [app])
        .await
    {
        Err(error) if error.is("builtins:ValueError") => {
            return new(json!({"platform": local, "unknown_platform": target})).await;
        }
        app => app?,
    };
    let Some(chat) = parts.next() else {
        return new(json!({ "platform": app })).await;
    };
    let topic = parts.next();
    new(json!({"platform": app, "chat_id": chat, "thread_id": topic, "is_explicit": true})).await
}

/// The answer of an adapter. Some adapters give a plain dictionary.
async fn answer(call: &Call, result: Option<Live<'_>>) -> Result<Sent> {
    let mut sent = Sent::of(call, result.clone()).await?;
    if let Some(result) = result.filter(|_| sent.class == "builtins:dict") {
        Dict(sent.fields) = result.call("copy", ()).await?;
    }
    Ok(sent)
}

/// The error of a message that did not go out, or `None` if it did.
async fn problem(call: &Call, result: Option<Live<'_>>) -> Result<Option<String>> {
    let result = answer(call, result).await?;
    if result.get("success") != &Value::Bool(false) {
        return Ok(None);
    }
    let error = Some(result.get("error")).filter(|error| is_true(error));
    Ok(Some(error.map_or_else(String::new, shown)))
}

/// Makes a topic with this name in a private chat of Telegram, and gives its number.
async fn topic(adapter: &Live<'_>, chat: &Value, name: &str, is_new: bool) -> Result<String> {
    let verb = if is_new { "refresh" } else { "create" };
    let Some(make) = adapter.child("ensure_dm_topic").await? else {
        let text = format!("Telegram adapter cannot {verb} named private DM topics");
        return Err(HermesError::new("builtins:RuntimeError", text));
    };
    // The topic goes to the settings of the owner of the bot. Another profile can send with this bot.
    let owner: Option<Value> = adapter.known_field("_owner_profile").await?;
    let owner = owner.as_ref().and_then(Value::as_str).unwrap_or_default();
    let home = if owner.is_empty() {
        let home = adapter.other("hermes_constants:get_routing_process_hermes_home");
        home.make("", ()).await?
    } else {
        let home = adapter.other("hermes_cli.profiles:get_profile_dir");
        home.make("", [owner]).await?
    };
    let change = adapter.other("hermes_constants:set_hermes_home_override");
    let old = change.make("", [home]).await?;
    let about = if is_new {
        json!({"force_create": true})
    } else {
        json!({})
    };
    let number = make.call_named::<Value>("", (chat, name), about).await;
    let reset = adapter.other("hermes_constants:reset_hermes_home_override");
    reset.run("", [old]).await?;
    let number = number?;
    if !is_true(&number) {
        let text = format!("Failed to {verb} Telegram private DM topic '{name}'");
        return Err(HermesError::new("builtins:RuntimeError", text));
    }
    Ok(shown(&number))
}

/// Saves a very long result of a job, and cuts it for an app that cannot split it.
async fn shorten(this: &Live<'_>, content: String, job: &Value) -> Result<String> {
    let count = len(&content);
    if count <= MOST {
        return Ok(content);
    }
    let save = async || {
        this.call::<HermesPath>("_save_full_output", (&content, job))
            .await
    };
    let text_of = |saved: &HermesPath| saved.path.to_string_lossy().into_owned();
    let saved = match save().await {
        Err(error) if error.has("errno") => {
            let (job, error) = (shown(job), error.text());
            tracing::warn!(
                "Audit save failed for cron output ({count} chars, job={job}): {error} — delivery proceeds without \
                 audit copy"
            );
            None
        }
        saved => Some(text_of(&saved?)),
    };
    if this.given("adapter").is_on("splits_long_messages").await? {
        if let Some(saved) = saved {
            tracing::info!(
                "Cron output preserved for chunking adapter ({count} chars) — full output saved to {saved}"
            );
        }
        return Ok(content);
    }
    let saved = match saved {
        Some(saved) => saved,
        // The person needs the path now, so a second failure counts.
        None => text_of(&save().await?),
    };
    let footer = format!("\n\n... [truncated, full output saved to {saved}]");
    tracing::info!("Cron output truncated ({count} chars) — full output: {saved}");
    let rest = MOST.saturating_sub(len(&footer));
    Ok(format!("{}{footer}", first_letters(&content, rest)))
}

/// One place for a text.
struct Target<'a, 'b> {
    this: &'b Live<'a>,
    target: Live<'a>,
}

impl Target<'_, '_> {
    /// The result for this place, with the name of the place.
    async fn deliver(&self) -> Result<Option<(String, Value)>> {
        let Self { this, target } = self;
        let name = async || target.call::<String>("to_string", ()).await;
        let unknown: Option<String> = target.field("unknown_platform").await?;
        if let Some(unknown) = unknown {
            let error = format!("unknown_platform: {unknown}");
            return Ok(Some((
                name().await?,
                json!({"success": false, "error": error}),
            )));
        }
        let app: String = target.field("platform.value").await?;
        let chat: Option<Value> = target.field("chat_id").await?;
        let chat = chat.filter(is_true);
        // Some chats are gone for ever. The next message that arrives there ends the mark.
        let dead = this.part("dead_targets").await?;
        let marked = chat.as_ref().filter(|_| app != "local");
        if let Some(chat) = marked
            && dead.says("is_dead", (&app, chat)).await?
        {
            let place = shown(chat);
            tracing::info!(
                "Skipping delivery to known-dead target {app}:{place} (send to it again to clear)"
            );
            let result = json!({
                "success": false, "skipped": "dead_target", "error": "target previously confirmed unreachable",
            });
            return Ok(Some((name().await?, result)));
        }
        let work = async {
            let given = |name| this.given(name);
            let (content, about) = (given("content"), given("metadata"));
            let result = if app == "local" {
                let job = (content, given("job_id"), given("job_name"), about);
                this.make("_deliver_local", job).await?
            } else {
                let result = this
                    .make("_deliver_to_platform", (target, content, about))
                    .await?;
                if let Some(chat) = &chat {
                    let check = this.other("gateway.delivery:_send_result_error");
                    let error: Option<Value> = check.call("", [&result]).await?;
                    if error.is_none() {
                        dead.run("clear", (&app, chat)).await?;
                    }
                }
                result
            };
            Ok((name().await?, json!({"success": true, "result": result})))
        };
        let error = match caught(work.await)? {
            Ok(done) => return Ok(Some(done)),
            Err(error) => error.text(),
        };
        if let Some(chat) = marked {
            let check = "gateway.delivery:classify_dead_error";
            let kind: Option<String> = this.function(check, [&error]).await?;
            if let Some(kind) = kind.filter(|kind| !kind.is_empty()) {
                let reason = format!("{kind}: {}", first_letters(&error, 120));
                dead.run_named("mark_dead", (&app, chat), json!({ "reason": reason }))
                    .await?;
            }
        }
        Ok(Some((
            name().await?,
            json!({"success": false, "error": error}),
        )))
    }

    /// Sends the text to an app.
    async fn send(
        &self,
        call: &Call,
        content: String,
        metadata: Map<String, Value>,
    ) -> Result<Option<Value>> {
        let Self { this, target } = self;
        let app: String = target.field("platform.value").await?;
        let mut transport = this.given("transport").child("").await?;
        if transport.is_none() {
            let find = this.other("gateway.delivery:resolve_delivery_transport");
            let args = [
                target.part("platform").await?,
                this.part("config").await?,
                this.part("adapters").await?,
            ];
            transport = find.make("", args).await?;
        }
        let refuse = |text: String| HermesError::new("builtins:ValueError", text);
        let Some(transport) = transport else {
            return Err(refuse(format!("No adapter configured for {app}")));
        };
        let chat: Option<Value> = target.field("chat_id").await?;
        let Some(chat) = chat.filter(is_true) else {
            return Err(refuse(format!("No chat ID for {app} delivery")));
        };
        let adapter = transport.child("adapter").await?;
        let job = metadata.get("job_id");
        let known = job.cloned().unwrap_or_else(|| "unknown".into());
        let content: String = this
            .call("_cap_oversized_output", (&adapter, content, known))
            .await?;
        // Two bots in one chat can answer each other with "(silent)" again and again. The result of a job is no such
        // answer, also when it is only a point.
        if job.is_none()
            && this.says("_filter_silence_narration_enabled", ()).await?
            && is_silent(&content)
        {
            let (count, chat) = (len(&content), shown(&chat));
            tracing::warn!(
                "Dropped silence-narration outbound to {app} (chat={chat}, {count} chars)"
            );
            return Ok(Some(
                json!({"success": true, "filtered": "silence_narration", "delivered": false}),
            ));
        }
        let mut about = metadata;
        if transport.is_on("is_relay").await? {
            let config = this.part("config").await?;
            let home = config.make("get_home_channel", [target.part("platform").await?]);
            if let Some(home) = home.await?
                && home.field::<Value>("chat_id").await? == chat
            {
                for name in ["user_id", "scope_id"] {
                    let value: Value = home.field(name).await?;
                    if is_true(&value) {
                        about.insert(name.to_owned(), value);
                    }
                }
            }
        }
        let place = Place {
            open: this.other("gateway.delivery:_ensure_named_dm_topic"),
            adapter,
            app: &app,
            chat: &chat,
        };
        let topic: Option<Value> = target.field("thread_id").await?;
        let topic = topic.filter(is_true);
        let topic = topic.filter(|_| !TOPICS.iter().any(|name| about.contains_key(*name)));
        let new_topic = match topic {
            Some(topic) => place.choose(topic, &mut about).await?,
            None => None,
        };
        let logical = target.part("platform").await?;
        let send = async |about: &Map<String, Value>| {
            let about = json!({"metadata": Some(about).filter(|about| !about.is_empty())});
            let result = transport.make_named("send", (&logical, &chat, &content), about);
            let result = result.await?;
            let error = problem(call, result.clone()).await?;
            Result::<_>::Ok((result, error))
        };
        let (mut result, mut error) = send(&about).await?;
        if let (Some(name), Some(text)) = (&new_topic, &error)
            && text.to_lowercase().contains("thread not found")
        {
            // Somebody deleted the topic. It comes again one time.
            place.open(name, true, &mut about).await?;
            (result, error) = send(&about).await?;
        }
        let Some(error) = error else {
            return Ok(result.map(|result| json!(result)));
        };
        let is_part = "gateway.platforms.base:BasePlatformAdapter._is_partial_delivery";
        if this.other(is_part).says("", [&result]).await? {
            let error = HermesError::new("gateway.delivery:PartialDeliveryError", error);
            return Err(error.with("result", json!(result)));
        }
        let error = if error.is_empty() {
            format!("{app} delivery failed")
        } else {
            error
        };
        let result = answer(call, result).await?;
        let may_retry = result.get("retryable") == &Value::Bool(true);
        let error = HermesError::new("gateway.delivery:DeliverySendError", error);
        Err(error.with("send_retryable", may_retry))
    }
}

/// A chat of an app.
struct Place<'a, 'b> {
    /// Finds or makes a topic.
    open: Live<'a>,
    adapter: Option<Live<'a>>,
    app: &'b str,
    chat: &'b Value,
}

impl Place<'_, '_> {
    /// Puts the topic into the message. If the topic is a name, it makes the topic and gives the name.
    async fn choose(&self, topic: Value, about: &mut Map<String, Value>) -> Result<Option<Value>> {
        about.insert("thread_id".to_owned(), topic.clone());
        let is_private = number_in(self.chat).is_some_and(|number| number > 0);
        if self.app != "telegram" || !is_private {
            return Ok(None);
        }
        if number_in(&topic).is_none() {
            self.open(&topic, false, about).await?;
            return Ok(Some(topic));
        }
        // Telegram shows a message in an old topic only as an answer to another message.
        if about
            .get("telegram_reply_to_message_id")
            .is_none_or(Value::is_null)
        {
            return Err(HermesError::new(
                "builtins:RuntimeError",
                "Telegram private DM topic delivery requires telegram_reply_to_message_id; send to the bare chat or \
                 provide a reply anchor",
            ));
        }
        about.insert(
            "telegram_dm_topic_reply_fallback".to_owned(),
            Value::Bool(true),
        );
        Ok(None)
    }

    async fn open(&self, name: &Value, is_new: bool, about: &mut Map<String, Value>) -> Result<()> {
        let args = (&self.adapter, self.chat, name);
        let number: Value = self
            .open
            .call_named("", args, json!({ "refresh": is_new }))
            .await?;
        about.insert("thread_id".to_owned(), number);
        let mark = "telegram_dm_topic_created_for_send".to_owned();
        about.insert(mark, Value::Bool(true));
        Ok(())
    }
}
