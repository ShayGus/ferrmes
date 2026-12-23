//! One message to a place that a person, a job or a program names. It checks the place and the settings first, sends the
//! message, and writes it into the saved chat too.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::{Outcome, Result, caught, entry, find_plugins, is_known, is_true, shown};
use crate::gateway::{
    python::{json_dumps, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{HermesPath, Tuple},
    },
};

const EGRESS: &str = "gateway.relay.egress";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.outbound.send:prepare_send_message_platforms",
        &[],
        |call| async {
            find_plugins(&Live::name(call, "hermes_cli.plugins:discover_plugins")).await
        }
    ),
    flow!(
        "gateway.outbound.send:send_message_tool",
        &[],
        |call| async {
            let args = Live::argument(call, "args");
            let action: Value = args.call("get", ("action", "send")).await?;
            if action != "send" {
                let action = shown(&action);
                let text = format!(
                    "Unknown action '{action}': send_message only sends. List targets with `hermes send --list`."
                );
                return no(&args, &text).await;
            }
            args.function("gateway.outbound.send:_handle_send", [&args])
                .await
        }
    ).keeps(&["args"]),
    flow!(
        "gateway.outbound.send:_resolve_tool_target",
        &[],
        |call, target: String, pass_unresolved_references: Value| async {
            let any = Live::argument(call, "target");
            let (app, place) = target.split_once(':').unwrap_or((&target, ""));
            let (app, place) = (strip(app).to_lowercase(), strip(place));
            any.other("gateway.outbound.send:prepare_send_message_platforms")
                .run("", ())
                .await?;
            let (chat, topic, error) = if place.is_empty() {
                (Value::Null, Value::Null, Value::Null)
            } else {
                let find = any.other("gateway.outbound.send:resolve_send_target");
                let about = json!({ "pass_unresolved_references": pass_unresolved_references });
                let found: Tuple<(Value, Value, Value)> =
                    find.call_named("", (&app, place), about).await?;
                found.items
            };
            Ok(Tuple {
                items: (app, chat, topic, error),
            })
        }
    ),
    flow!(
        "gateway.outbound.send:_authorize_relay_target",
        &[],
        |call, platform_name: String| async {
            refusal(&Live::argument(call, "platform_name"), &platform_name).await
        }
    ),
    flow!(
        "gateway.outbound.send:_handle_send",
        &[],
        |call| async { handle(&Live::argument(call, "args")).await }
    ).keeps(&["args"]),
    flow!(
        "gateway.outbound.send:_platform_enum",
        &[],
        |call, platform_name: Value| async {
            let any = Live::argument(call, "platform_name");
            let class = any.other("gateway.config:Platform");
            let items = match class.make("", [&platform_name]).await {
                Err(error) if error.is("builtins:ValueError") || error.is("builtins:KeyError") => {
                    let app = shown(&platform_name);
                    (None, Some(format!("Unknown platform: {app}")))
                }
                platform => (platform?, None),
            };
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.outbound.send:_resolve_platform_config",
        &[],
        |call, platform_name: String| async {
            let any = Live::argument(call, "platform_name");
            let no = |error: String| Tuple {
                items: (None, None, None, Some(error)),
            };
            let entry = entry(&any, &platform_name).await?;
            if entry.is_none() && !is_known(&any, &platform_name).await? {
                let text = "gateway.outbound.send:unknown_platform_error";
                return Ok(no(any.function(text, [platform_name]).await?));
            }
            let platform = any.other("gateway.outbound.send:_platform_enum");
            let platform = platform.part_of("", [&platform_name]).await?;
            if let Some(error) = platform.value::<Option<String>>(1).await? {
                return Ok(no(error));
            }
            let platform = platform.item(0).await?;
            let all = any.given("config").part("platforms").await?;
            let mut settings = all.make("get", [&platform]).await?;
            let is_on = match &settings {
                Some(settings) => settings.is_on("enabled").await?,
                None => false,
            };
            if !is_on {
                let only = any.other("gateway.outbound.send:_send_only_pconfig");
                settings = only.make("", (&entry, settings)).await?;
            }
            if settings.is_none() {
                let text = "gateway.outbound.send:_not_configured_error";
                let args = (platform_name, platform, entry);
                return Ok(no(any.function(text, args).await?));
            }
            Ok(Tuple {
                items: (platform, settings, entry, None),
            })
        }
    ),
    flow!(
        "gateway.outbound.send:_send_only_pconfig",
        &[],
        |call| async {
            let Some(entry) = Live::optional(call, "entry") else {
                return Ok(None);
            };
            let Some(policy) = entry.child("standalone_send").await? else {
                return Ok(None);
            };
            let check = entry.child("is_connected").await?;
            let (true, Some(check)) = (
                policy.is_on("sends_while_disabled").await?
                    && policy.is_on("all_sends").await?
                    && entry.child("standalone_sender_fn").await?.is_some(),
                check,
            ) else {
                return Ok(None);
            };
            let on = json!({"enabled": true});
            let settings = if let Some(old) = Live::optional(call, "pconfig") {
                let change = entry.other("dataclasses:replace");
                change.part_of_named("", [old], on).await?
            } else {
                let new = entry.other("gateway.config:PlatformConfig");
                new.part_of_named("", (), on).await?
            };
            match caught(check.says("", [&settings]).await)? {
                Ok(is_connected) => Ok(is_connected.then_some(settings)),
                Err(error) => {
                    let name: Value = entry.field("name").await?;
                    let (name, error) = (shown(&name), error.text());
                    tracing::debug!("is_connected for {name} raised: {error}");
                    Ok(None)
                }
            }
        }
    ),
    flow!(
        "gateway.outbound.send:_not_configured_error",
        &[],
        |call, platform_name: String| async {
            Search {
                any: Live::argument(call, "platform_name"),
                app: platform_name,
            }
            .text()
            .await
        }
    ),
    flow!(
        "gateway.outbound.send:_secret_sources_state",
        &[],
        |call, user_config: Value| async {
            let any = Live::argument(call, "user_config");
            let settings = user_config.get("secrets").and_then(Value::as_object);
            let work = async {
                let all = any.other("agent.secret_sources.registry:list_sources");
                let mut states = Vec::new();
                for source in all.part_of("", ()).await?.items().await? {
                    let name: String = source.field("name").await?;
                    let settings = settings.and_then(|settings| settings.get(&name));
                    if let Some(settings) = settings.filter(|settings| settings.is_object()) {
                        let is_on = source.says("is_enabled", [settings]).await?;
                        let state = if is_on { "enabled" } else { "disabled" };
                        states.push(format!("{name}: {state}"));
                    }
                }
                Result::<_>::Ok(states.join(", "))
            };
            let states = caught(work.await)?.unwrap_or_default();
            Ok(if states.is_empty() {
                "none configured".to_owned()
            } else {
                states
            })
        }
    ),
    flow!(
        "gateway.outbound.send:_home_chat_id",
        &[],
        |call, platform_name: String| async {
            let platform = Live::argument(call, "platform");
            let config = platform.given("config");
            if let Some(home) = config.make("get_home_channel", [&platform]).await?
                && home.is_true().await?
            {
                let topic: Option<Value> = home.known_field("thread_id").await?;
                let chat: Value = home.field("chat_id").await?;
                return Ok(Tuple {
                    items: (chat, topic.filter(is_true), None),
                });
            }
            let setting = if platform_name == "email" {
                "EMAIL_HOME_ADDRESS".to_owned()
            } else {
                format!("{}_HOME_CHANNEL", platform_name.to_uppercase())
            };
            let text = format!(
                "No home channel set for {platform_name} to determine where to send the message. Either specify a \
                 channel directly with '{platform_name}:CHANNEL_NAME', or set a home channel via: hermes config set \
                 {setting} <channel_id>"
            );
            Ok(Tuple {
                items: (Value::Null, None, Some(text)),
            })
        }
    ),
    flow!(
        "gateway.outbound.send:_mirror_sent_message",
        &[],
        |call, thread_id: Value| async {
            let any = Live::argument(call, "platform_name");
            let work = async {
                let from = chat_setting(&any, "HERMES_SESSION_PLATFORM", "cli").await?;
                let user = chat_setting(&any, "HERMES_SESSION_USER_ID", "").await?;
                let user = Some(user).filter(|user| !user.is_empty());
                let named = json!({"thread_id": thread_id, "source_label": from, "user_id": user});
                let args = (&any, any.given("chat_id"), any.given("mirror_text"));
                let save = any.other("gateway.mirror:mirror_to_session");
                let saved: Value = save.call_named("", args, named).await?;
                Ok(is_true(&saved))
            };
            Ok(caught(work.await)?.unwrap_or(false))
        }
    ),
    flow!(
        "gateway.outbound.send:_maybe_skip_cron_duplicate_send",
        &[],
        |call, platform_name: String, chat_id: Value, thread_id: Option<Value>| async {
            let any = Live::argument(call, "platform_name");
            let job = async |name: &str| {
                let name = format!("HERMES_CRON_AUTO_DELIVER_{name}");
                let value = chat_setting(&any, &name, "").await?;
                Result::<_>::Ok(strip(&value).to_owned())
            };
            let app = job("PLATFORM").await?.to_lowercase();
            let chat = job("CHAT_ID").await?;
            if app.is_empty() || app != platform_name || chat.is_empty() || chat != shown(&chat_id)
            {
                return Ok(None);
            }
            let topic = Some(job("THREAD_ID").await?).filter(|topic| !topic.is_empty());
            if topic.map(Value::from) != thread_id {
                return Ok(None);
            }
            let topic = thread_id.map_or_else(String::new, |topic| format!(":{}", shown(&topic)));
            let place = format!("{app}:{chat}{topic}");
            let note = format!(
                "Skipped send_message to {place}. This cron job will already auto-deliver its final response to that \
                 same target. Put the intended user-facing content in your final response instead, or use a different \
                 target if you want an additional message."
            );
            Ok(Some(json!({
                "success": true, "skipped": true, "reason": "cron_auto_delivery_duplicate_target", "target": place,
                "note": note,
            })))
        }
    ),
];

/// The answer of a tool that did not work.
async fn no(any: &Live<'_>, text: &str) -> Result<String> {
    any.function("gateway.outbound.send:tool_error", [text])
        .await
}

fn json_text(value: &Value) -> Result<String> {
    json_dumps(value).map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))
}

/// A setting of the chat that works now.
async fn chat_setting(any: &Live<'_>, name: &str, default: &str) -> Result<String> {
    any.function("gateway.session_context:get_session_env", (name, default))
        .await
}

/// Why this message must not go through the relay, or `None` if it may.
///
/// Without the module of the relay there is no relay, and so nothing to check. Any other error means that nobody
/// checked it, and then the message does not go.
async fn refusal(any: &Live<'_>, app: &str) -> Result<Option<String>> {
    let load = any.other("builtins:__import__");
    let names = (EGRESS, (), (), ["authorize_relay_target"]);
    let load = load.part_of("", names).await;
    let check = match caught(async { load?.part("authorize_relay_target").await }.await)? {
        Ok(check) => check,
        Err(error) => {
            let missing = error.field("name").as_str();
            let is_missing = missing
                .is_some_and(|name| name == EGRESS || EGRESS.starts_with(&format!("{name}.")));
            if error.is("builtins:ModuleNotFoundError") && is_missing {
                tracing::debug!("relay target authorization unavailable");
                return Ok(None);
            }
            tracing::error!("relay egress module failed to import for {app} — refusing the send");
            return Ok(Some(format!(
                "Refusing to send to relay target '{app}': the egress authorization module could not be loaded, so \
                 this destination could not be verified."
            )));
        }
    };
    let token = any.given("native_token");
    let unset = any.other("gateway.outbound.send:_TOKEN_UNSET");
    // Without a word about the token the check must not think that there is none.
    let about = if token.same(&unset).await? {
        json!({})
    } else {
        json!({ "native_token": token })
    };
    let place = (app, any.given("chat_id"), any.given("thread_id"));
    if let Ok(refusal) = caught(check.call_named("", place, about).await)? {
        return Ok(refusal);
    }
    tracing::error!("relay target authorization FAILED for {app} — refusing the send");
    Ok(Some(format!(
        "Refusing to send to relay target '{app}': the egress authorization check failed, so this destination \
                 could not be verified. This is a bug — the send was blocked rather than allowed through unchecked."
    )))
}

/// The end of the work before the message goes out: an answer for the caller, or an error of Python.
enum Stop {
    Answer(String),
    Error(HermesError),
}

impl From<HermesError> for Stop {
    fn from(error: HermesError) -> Self {
        Self::Error(error)
    }
}

/// `tool_error(text)`, when there is a text.
async fn stop_with(args: &Live<'_>, problem: Option<String>) -> std::result::Result<(), Stop> {
    match problem.filter(|problem| !problem.is_empty()) {
        Some(problem) => Err(Stop::Answer(no(args, &problem).await?)),
        None => Ok(()),
    }
}

async fn handle(args: &Live<'_>) -> Result<String> {
    let work = async {
        let mut message = Message::read(args).await?;
        message.find_chat().await?;
        Ok(message.send().await?)
    };
    match work.await {
        Ok(text) | Err(Stop::Answer(text)) => Ok(text),
        Err(Stop::Error(error)) => Err(error),
    }
}

fn name<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.outbound.send:{name}"))
}

/// The answer with an error that can have a password in it.
async fn clean_error(any: &Live<'_>, text: String) -> Result<String> {
    let error: Value = name(any, "_error").call("", [text]).await?;
    json_text(&error)
}

/// A message on its way.
struct Message<'a> {
    args: &'a Live<'a>,
    app: String,
    config: Live<'a>,
    platform: Option<Live<'a>>,
    settings: Option<Live<'a>>,
    /// What the plugin says about the app.
    entry: Option<Live<'a>>,
    chat: Value,
    topic: Value,
    text: String,
    files: Value,
    /// The files that must not go.
    dropped: Vec<Value>,
    is_document: bool,
    /// The caller gave no chat, so it goes to the home chat of the app.
    is_home: bool,
}

impl<'a> Message<'a> {
    async fn read(args: &'a Live<'a>) -> std::result::Result<Self, Stop> {
        let target = args.part_of("get", ("target", "")).await?;
        let message = args.part_of("get", ("message", "")).await?;
        if !target.is_true().await? || !message.is_true().await? {
            let text = "Both 'target' and 'message' are required".to_owned();
            stop_with(args, Some(text)).await?;
        }
        // A text from the command line can have broken letters, and the libraries of the apps stop at them.
        let mend = "agent.message_sanitization:_sanitize_surrogates";
        let message: String = args.function(mend, [message]).await?;
        let found = name(args, "_resolve_tool_target");
        let found: Tuple<(String, Value, Value, Option<String>)> = found.call("", [target]).await?;
        let (app, chat, topic, problem) = found.items;
        stop_with(args, problem).await?;
        let is_stopped = args.other("tools.context:is_interrupted");
        let is_stopped = is_stopped.says("", ()).await?;
        stop_with(args, is_stopped.then(|| "Interrupted".to_owned())).await?;
        let config = args.other("gateway.config:load_gateway_config");
        let config = match caught(config.part_of("", ()).await)? {
            Ok(config) => config,
            Err(error) => {
                let text = format!("Failed to load gateway config: {}", error.text());
                return Err(Stop::Answer(clean_error(args, text).await?));
            }
        };
        let about = name(args, "_resolve_platform_config");
        let about = about.part_of("", (&app, &config)).await?;
        stop_with(args, about.value(3).await?).await?;
        let base = args.other("gateway.platforms.base:BasePlatformAdapter");
        let files: Tuple<(Value, String)> = base.call("extract_media", [&message]).await?;
        let (files, text) = files.items;
        let dropped = args.other("builtins:list").part_of("", ()).await?;
        let keep = json!({ "dropped": dropped });
        let filter = "filter_media_delivery_paths";
        Ok(Self {
            args,
            config,
            platform: about.item(0).await?,
            settings: about.item(1).await?,
            entry: about.item(2).await?,
            is_home: !is_true(&chat),
            chat,
            topic,
            text,
            files: base.call_named(filter, [files], keep).await?,
            dropped: dropped.field("").await?,
            // The images go as they are, when the model asks for that.
            is_document: message.contains("[[as_document]]"),
            app,
        })
    }

    /// Finds the number of the chat, and checks that the message may go there.
    async fn find_chat(&mut self) -> std::result::Result<(), Stop> {
        let args = self.args;
        if self.is_home {
            let home = name(args, "_home_chat_id");
            let home: Tuple<(Value, Value, Option<String>)> = home
                .call("", (&self.config, &self.platform, &self.app))
                .await?;
            let (chat, topic, problem) = home.items;
            stop_with(args, problem).await?;
            self.chat = chat;
            if self.topic.is_null() {
                self.topic = topic;
            }
        }
        let double = name(args, "_maybe_skip_cron_duplicate_send");
        let double: Value = double
            .call("", (&self.app, &self.chat, &self.topic))
            .await?;
        if is_true(&double) {
            return Err(Stop::Answer(json_text(&double)?));
        }
        if self.app == "slack" && is_true(&self.chat) {
            let find = name(args, "_slack_dm_chat_id");
            let found: Tuple<(Value, Value)> = find.call("", (&self.settings, &self.chat)).await?;
            let (chat, problem) = found.items;
            if is_true(&problem) {
                return Err(Stop::Answer(json_text(&problem)?));
            }
            self.chat = chat;
        }
        // This comes after Slack gave the number of the chat, because the relay knows only the numbers. The topic is a
        // part of the place: in Discord it is the place.
        let token = match &self.settings {
            Some(settings) => settings.child("token").await?,
            None => None,
        };
        let check = name(args, "_authorize_relay_target");
        let place = (&self.app, &self.chat, &self.topic);
        let token = json!({ "native_token": token });
        stop_with(args, check.call_named("", place, token).await?).await
    }

    async fn send(&self) -> Result<String> {
        let work = async {
            let send = name(self.args, "_send_to_platform");
            let args = (&self.platform, &self.settings, &self.chat, &self.text);
            let send = send.later_named("", args, self.about().await?).await?;
            let result = name(self.args, "run_async").make("", [send]).await?;
            let mut result = Outcome::of(result).await?;
            if let Outcome::Fields(result) = &mut result {
                self.complete(result).await?;
            }
            self.args.function("json:dumps", [result.value()]).await
        };
        match caught(work.await)? {
            Ok(text) => Ok(text),
            Err(error) => {
                let text = format!("Send failed: {}", error.text());
                clean_error(self.args, text).await
            }
        }
    }

    /// The other arguments for the sender. Only a few plugins take the whole request or the names of people.
    async fn about(&self) -> Result<Value> {
        let mut about = json!({
            "thread_id": self.topic, "media_files": self.files, "force_document": self.is_document,
        });
        let Some(entry) = &self.entry else {
            return Ok(about);
        };
        if entry.child("send_message_handler").await?.is_some() {
            about["args"] = json!(self.args);
        }
        let people: Value = self.args.call("get", ["mentions"]).await?;
        if is_true(&people) && entry.is_on("standalone_send.mentions").await? {
            about["mentions"] = if people.is_string() {
                json!([people])
            } else {
                self.args.function("builtins:list", [people]).await?
            };
        }
        Ok(about)
    }

    /// Writes a message that went out into the saved chat, and says in the answer what is missing.
    async fn complete(&self, result: &mut Map<String, Value>) -> Result<()> {
        if result.get("success").is_some_and(is_true) {
            if self.is_home {
                let (app, chat) = (&self.app, shown(&self.chat));
                let note = format!("Sent to {app} home channel (chat_id: {chat})");
                result.insert("note".to_owned(), note.into());
            }
            let mut copy = strip(&self.text).to_owned();
            if copy.is_empty() {
                let describe = name(self.args, "_describe_media_for_mirror");
                copy = describe.call("", [&self.files]).await?;
            }
            let save = name(self.args, "_mirror_sent_message");
            let args = (&self.app, &self.chat, &copy, &self.topic);
            if !copy.is_empty() && save.says("", args).await? {
                result.insert("mirrored".to_owned(), true.into());
            }
            if !self.dropped.is_empty() {
                // A program that reads only `success` must not think that the file is there.
                result.insert("success".to_owned(), false.into());
                result.insert("partial_success".to_owned(), true.into());
                let text = format!(
                    "Delivery incomplete: {} requested MEDIA attachment(s) dropped before delivery (see media_dropped)",
                    self.dropped.len()
                );
                result.insert("error".to_owned(), text.into());
            }
        }
        if !self.dropped.is_empty() {
            result.insert("media_dropped".to_owned(), json!(self.dropped));
        }
        if let Some(error) = result.get("error") {
            let clean = name(self.args, "_sanitize_error_text");
            let clean: Value = clean.call("", [error]).await?;
            result.insert("error".to_owned(), clean);
        }
        Ok(())
    }
}

/// Looks where the password of an app can be, for the text of an error. It says names only, never a value.
struct Search<'a> {
    any: Live<'a>,
    app: String,
}

impl Search<'_> {
    async fn text(&self) -> Result<String> {
        let Self { any, app } = self;
        let home = any.other("hermes_constants:get_hermes_home");
        let home = home.part_of("", ()).await?;
        let HermesPath { path } = home.field("").await?;
        let (passwords, settings) = (path.join(".env"), path.join("config.yaml"));
        let names = self.names().await?;
        let all = if names.is_empty() {
            "credentials".to_owned()
        } else {
            names.join("/")
        };
        let known = "gateway.outbound.send:load_env_file";
        let file = HermesPath {
            path: passwords.clone(),
        };
        let known: Map<String, Value> = any.function(known, [file]).await?;
        let is_there = names.iter().any(|name| known.contains_key(name));
        let in_file = match (passwords.exists(), is_there) {
            (false, _) => "missing".to_owned(),
            (true, true) => format!("{all} present"),
            (true, false) => format!("no {all}"),
        };
        let (config, in_config) = self.in_config(&settings).await?;
        let mut is_set = false;
        for name in &names {
            is_set = is_set || any.other("gateway.config:_getenv").says("", [name]).await?;
        }
        let state = if is_set { "set" } else { "unset" };
        let more = "gateway.outbound.send:_secret_sources_state";
        let more: String = any.function(more, [config]).await?;
        let (passwords, settings) = (passwords.display(), settings.display());
        let mut text = format!(
            "Platform '{app}' is not configured. Looked in: {passwords} ({in_file}), {settings} ({in_config}), \
             environment ({all} {state}), external secret sources ({more})."
        );
        if !in_file.contains("present") {
            let gateways = caught(self.gateways(&home, &mut text, &all).await)?;
            gateways.ok();
        }
        Ok(text)
    }

    /// The names of the settings with the password of the app.
    async fn names(&self) -> Result<Vec<String>> {
        let Self { any, .. } = self;
        let all = any.other("gateway.config_env:_ENV_ENABLE_CREDENTIALS");
        let names = all.make("get", [any.given("platform")]).await?;
        if let Some(names) = names
            && names.is_true().await?
        {
            return any.function("builtins:list", [names]).await;
        }
        match any.given("entry").child("").await? {
            Some(entry) if entry.is_true().await? => {
                let names = entry.part("required_env").await?;
                any.function("builtins:list", [names]).await
            }
            _ => Ok(Vec::new()),
        }
    }

    /// The settings of the user, and what they say about the app.
    async fn in_config(&self, path: &Path) -> Result<(Value, String)> {
        let Self { any, app } = self;
        let file = HermesPath {
            path: path.to_owned(),
        };
        let read = "hermes_cli.config_effective:load_user_config_effective";
        let config = caught(any.function::<Value>(read, [&file]).await)?;
        let config = config.ok().filter(Value::is_object);
        let config = config.unwrap_or_else(|| json!({}));
        let exists = any.other("hermes_cli.config_backend:config_exists");
        let about = config.get("platforms").and_then(|all| all.get(app));
        let text = if !exists.says("", [file]).await? {
            "missing".to_owned()
        } else if !about.is_some_and(Value::is_object) {
            format!("no platforms.{app} block")
        } else if about.and_then(|about| about.get("enabled")) == Some(&Value::Bool(false)) {
            format!("platforms.{app}.enabled: false")
        } else {
            format!("platforms.{app} has no token")
        };
        Ok((config, text))
    }

    /// A gateway can have the password only in its own environment, or it can run with the home of all profiles.
    async fn gateways(&self, home: &Live<'_>, text: &mut String, names: &str) -> Result<()> {
        let Self { any, app } = self;
        let read = any.other("gateway.status:read_runtime_status");
        let root = any.other("hermes_constants:get_default_hermes_root");
        let root = root.part_of("", ()).await?;
        let HermesPath { path: root_path } = root.field("").await?;
        let HermesPath { path: home_path } = home.field("").await?;
        let key = "hermes_constants:hermes_home_key";
        let mut gateways = vec![(&home_path, read.make("", ()).await?)];
        let root_key: Value = any.function(key, [&root]).await?;
        if root_key != any.function::<Value>(key, [home]).await? {
            let file = HermesPath {
                path: root_path.join("gateway_state.json"),
            };
            gateways.push((&root_path, read.make("", [file]).await?));
        }
        for (index, (path, record)) in gateways.into_iter().enumerate() {
            let Some(record) = record else {
                continue;
            };
            let about: Value = record.field("").await?;
            let state = about
                .get("platforms")
                .and_then(|all| all.get(app)?.get("state"));
            let is_live = any.other("gateway.status:runtime_status_pid_is_live");
            if state != Some(&json!("connected")) || !is_live.says("", [&record]).await? {
                continue;
            }
            let pid = about.get("pid").map_or_else(|| "None".to_owned(), shown);
            let (path, home) = (path.display(), home_path.display());
            let hint = if index == 0 {
                format!(
                    ", so its credentials live only in that process's environment; add {names} to {home}/.env."
                )
            } else {
                format!("; this shell is scoped to profile home {home} whose .env has no {names}.")
            };
            let found =
                format!(" A gateway (pid {pid}) running from {path} has {app} connected{hint}");
            text.push_str(&found);
        }
        Ok(())
    }
}
