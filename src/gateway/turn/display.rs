//! What a chat shows while the agent works: the tools, the notes between the answers, and the thread for them.

use serde_json::{Value, json};

use super::tools::{all_of, attributes, or_log, quiet, some};
use crate::gateway::{
    access::{
        ask::{Done, except, must},
        dictionary::Dictionary,
        steps::member,
    },
    busy::{NONE, made},
    delivery::objects::translated,
    python::{str_of, strip, whole_number},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Object, Tuple, is_true, is_word, members},
    },
};

const SETTING: &str = "gateway.display_config:resolve_display_setting";
const AUTHORITY: &str = "gateway.session_authorities:active_authority";
const MODE: &str =
    "gateway.run_turn:GatewayTurnMixin._run_agent_display_settings.<locals>._display_surface_mode";
const PHRASE: &str =
    "gateway.run_turn:GatewayTurnMixin._run_agent_display_settings.<locals>._generic_status_phrase";
/// These settings go from the display of a turn to its other data, with the same name.
const COPIED: &str = "_DISPLAY_TO_TURN_CTX";

pub(super) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_display_settings",
        |call| async {
            let [run, source] = ["self", "source"].map(|name| Live::argument(call, name));
            settings(&run, &source).await
        }
    ),
    inner!(MODE, |call, setting: String| async {
        let app = Live::argument(call, "source");
        let only: Option<Value> = call.get("require_platform_override_for");
        let only = members(&only.unwrap_or_default())
            .cloned()
            .unwrap_or_default();
        let default: Value = call.get("default").unwrap_or_else(|| false.into());
        let allows: Value = call.get("allow_generic").unwrap_or_default();
        let view = View::of(call);
        view.mode(&app, &setting, default, &only, is_true(&allows))
            .await
    }),
    inner!(PHRASE, |call, kind: Value| async {
        let near = Live::name(call, "gateway.status_phrases:choose_status_phrase");
        let given = |name: &str| call.get::<Value>(name).map(|_| Object::argument(name));
        let named = json!({
            "tool_name": given("tool_name"), "preview": given("preview"), "args": given("args"),
            "recent": given("recent"), "catalog": given("catalog"),
        });
        match except(near.call_named::<Value>("", [&kind], named).await)? {
            Ok(phrase) => Ok(phrase),
            Err(error) => {
                let error = error.text();
                tracing::debug!("generic status phrase selection failed: {error}");
                let is_long = ["heartbeat", "waiting", "long_running", "status"];
                let is_long = is_long.iter().any(|long| kind == *long);
                let key = if is_long {
                    "gateway.progress.status_fallback_long"
                } else {
                    "gateway.progress.status_fallback_short"
                };
                translated(&near, key, json!({})).await.map(Value::from)
            }
        }
    }),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_build_turn_context",
        |call| async {
            Ok(Tuple {
                items: context(call).await?,
            })
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._thread_metadata_for_progress",
        |call, _progress_thread_id: Value, _relay_prospective_thread_id: Value| async {
            let place = Place::of(call);
            place
                .metadata(&_progress_thread_id, &_relay_prospective_thread_id)
                .await
        }
    ),
    turn!(
        "gateway.run_turn:GatewayTurnMixin._run_agent_progress_threading",
        |call, _native_slack_task_cards: Value| async {
            let place = Place::of(call);
            let items = place.threads(is_true(&_native_slack_task_cards)).await?;
            Ok(Tuple { items })
        }
    ),
];

/// The settings of the display for one app.
struct View<'a> {
    settings: Live<'a>,
    app: Value,
}

impl<'a> View<'a> {
    fn of(call: &'a Call) -> Self {
        Self {
            settings: Live::argument(call, "user_config"),
            app: call.get("platform_key").unwrap_or_default(),
        }
    }

    async fn setting(&self, name: &str, default: Value) -> Done<Value> {
        let args = (&self.settings, &self.app, name, default);
        self.settings.function(SETTING, args).await
    }

    /// Whether the chat shows a kind of note as it is (`raw`), only as a general phrase (`generic`), or not at all
    /// (`off`). An app in `only` needs a setting of its own for it, because everybody can read its threads.
    async fn mode(
        &self,
        app: &Live<'_>,
        name: &str,
        default: Value,
        only: &[Value],
        allows_phrases: bool,
    ) -> Done<&'static str> {
        const OFF: &str = "off";
        let near = &self.settings;
        if !only.is_empty() {
            let value = near.other("gateway.run:_gateway_platform_value");
            let app: Value = value.call("", [app]).await?;
            let mut is_only = false;
            for only in only {
                is_only |= value.call::<Value>("", [only]).await? == app;
            }
            if is_only {
                let has_own = near.other("gateway.run:_has_platform_display_override");
                if !has_own.says("", (near, &self.app, name)).await? {
                    return Ok(OFF);
                }
            }
        }
        let value = self.setting(name, default).await?;
        let word = value.as_str().map(|word| strip(word).to_lowercase());
        Ok(match word.as_deref() {
            Some("generic") if allows_phrases => "generic",
            Some("generic") => OFF,
            _ if is_true(&value) => "raw",
            _ => OFF,
        })
    }

    /// How the chat names a tool: the most letters of what the tool gets, and whether it has an easy name.
    async fn name_tools(&self, run: &Live<'_>) -> Done<()> {
        let set_length = async {
            let length = self.setting("tool_preview_length", 0.into()).await?;
            let length = if is_true(&length) {
                let bad = || HermesError::new("builtins:ValueError", "no number");
                whole_number(&length).ok_or_else(bad)?
            } else {
                0
            };
            let set = "agent.display:set_tool_preview_max_len";
            run.function::<()>(set, [length]).await
        };
        quiet(set_length.await)?;
        let set_names = async {
            let is_on = self.setting("friendly_tool_labels", true.into()).await?;
            let set = "agent.display:set_friendly_tool_labels";
            run.function::<()>(set, [is_true(&is_on)]).await
        };
        quiet(set_names.await).map(drop)
    }

    /// The two functions of a turn that use these settings: [`MODE`] and [`PHRASE`].
    async fn functions(&self, app: &Live<'_>) -> Done<(Option<Live<'a>>, Option<Live<'a>>)> {
        let near = &self.settings;
        let phrases = "gateway.status_phrases:resolve_status_phrase_catalog";
        let phrases = near.made_by(phrases, (&self.settings, &self.app)).await?;
        let known = json!({"source": app, "user_config": self.settings, "platform_key": self.app});
        let mode = near.callback(MODE, known, &["setting"]).await?;
        let recent = near.made_by("builtins:list", ()).await?;
        let known = json!({"recent": recent, "catalog": phrases});
        let phrase = near.callback(PHRASE, known, &["kind"]).await?;
        Ok((mode, phrase))
    }
}

async fn settings<'a>(run: &Live<'a>, source: &Live<'a>) -> Done<Live<'a>> {
    let policy = "gateway.session_policy:policy_for_source";
    let policy = run.made_by(policy, (run, source)).await?;
    let app_name = source.part("platform").await?;
    let find = "_resolve_turn_toolsets";
    let (view, on, off) = if let Some(policy) = &policy {
        let authority = run.made_by(AUTHORITY, [run]).await?;
        let named = json!({"secrets": false});
        let settings = policy.part_of_named("config", [&authority], named).await?;
        let app: Value = policy.field("platform").await?;
        let tools: Tuple<(Value, Value)> = run.call(find, (&settings, source, &app)).await?;
        let chat = source.part("chat_id").await?;
        let on = "gateway.session_policy:policy_turn_toolsets";
        let on: Value = run
            .function(on, (authority, policy, &settings, chat))
            .await?;
        (View { settings, app }, on, tools.items.1)
    } else {
        let settings = run.made_by("gateway.run:_load_gateway_config", ()).await?;
        let settings = must(settings)?;
        let app = "gateway.run:_platform_config_key";
        let app: Value = run.function(app, [&app_name]).await?;
        let tools: Tuple<(Value, Value)> = run.call(find, (&settings, source, &app)).await?;
        let (on, off) = tools.items;
        (View { settings, app }, on, off)
    };
    let adapter = run.make("_delivery_adapter_for", [source]).await?;
    view.name_tools(run).await?;
    let own: Value = run
        .function(
            "agent.secret_scope:get_secret",
            ["HERMES_TOOL_PROGRESS_MODE"],
        )
        .await?;
    let find = "gateway.display_config:resolve_tool_progress";
    let progress: Tuple<(Value, Value)> =
        run.function(find, (&view.settings, &view.app, own)).await?;
    let (progress, is_chosen) = progress.items;
    let grouping = view.setting("tool_progress_grouping", Value::Null).await?;
    let grouping = some(&grouping).cloned();
    let (mode, phrase) = view.functions(&app_name).await?;

    let app = member(source, "platform").await?;
    let is_webhook = app == "webhook";
    let may_tell = "gateway.run_turn:automatic_notices_allowed";
    let is_bot = !run.other(may_tell).says("", [source]).await?;
    let is_quiet = is_webhook || is_bot;
    let is_off = is_word(&progress, "off");
    let is_log = is_word(&progress, "log");
    let shows_tools = !is_off && !is_log && !is_quiet;
    let live_status = view.setting("live_status", "full".into()).await?;
    let mut status_adapter = None;
    let mut has_cards = false;
    if let Some(adapter) = &adapter {
        if adapter.is_on("supports_status_text").await? && live_status != "off" {
            status_adapter = Some(adapter);
        }
        // Cards show the tools too, so a written `off` counts for them. The normal value `off` of Slack does not.
        if app == "slack"
            && !(is_true(&is_chosen) && is_off)
            && !is_bot
            && adapter.child("native_task_cards_enabled").await?.is_some()
        {
            let has = adapter.says("native_task_cards_enabled", ()).await;
            let has = or_log(has, "Slack native task-card config check failed")?;
            has_cards = has.unwrap_or_default();
        }
    }
    let only = [json!("mattermost")];
    let notes = "interim_assistant_messages";
    let notes = view
        .mode(&app_name, notes, true.into(), &only, false)
        .await?;
    let thoughts = "thinking_progress";
    let thoughts = view
        .mode(&app_name, thoughts, false.into(), &only, false)
        .await?;
    let shows_thoughts = thoughts != "off" && !is_bot;
    let has_log = is_log && !is_webhook;
    let named = json!({
        "user_config": view.settings,
        "platform_key": view.app,
        "enabled_toolsets": on,
        "disabled_toolsets": off,
        "resolve_display_setting": Object::name(SETTING),
        "progress_mode": progress,
        "progress_grouping": grouping.unwrap_or_else(|| "accumulate".into()),
        "_display_surface_mode": mode,
        "tool_progress_enabled": shows_tools,
        "_live_status_mode": live_status,
        "_live_status_adapter": status_adapter,
        "log_mode_enabled": has_log,
        "log_queue": has_log.then(|| made("queue:Queue", &NONE)),
        "interim_assistant_messages_enabled": !is_quiet && notes != "off",
        "_thinking_enabled": shows_thoughts,
        "_native_slack_task_cards": has_cards,
        "needs_progress_queue": shows_tools || shows_thoughts || has_cards,
        "_generic_status_phrase": phrase,
    });
    run.part_of_named("_RunAgentDisplay", (), named).await
}

type Context<'a> = (Live<'a>, Live<'a>, Option<Live<'a>>);

/// All data of one turn, the object that runs it, and the adapter that removes the notes about the tools at the end.
async fn context(call: &Call) -> Done<Context<'_>> {
    let [run, disp, source] = ["self", "disp", "source"].map(|name| Live::argument(call, name));
    let guild: Value = run.call("_voice_ack_guild_for", [&source]).await?;
    let settings = disp.child("user_config").await?;
    let app = disp.child("platform_key").await?;
    let args = (settings, app, "cleanup_progress");
    let mut cleans = disp.says("resolve_display_setting", args).await?;
    let mut cleaner = None;
    if cleans {
        cleaner = run.make("_delivery_adapter_for", [&source]).await?;
    }
    if let Some(adapter) = &cleaner {
        // Most adapters only have the method of the base class, and that one can remove nothing.
        let class = must(run.made_by("builtins:type", [adapter]).await?)?;
        let delete = class.child("delete_message").await?;
        let base = run.other("gateway.run_turn:BasePlatformAdapter");
        let base = base.part("delete_message").await?;
        cleans = match delete {
            Some(delete) => !delete.same(&base).await?,
            None => false,
        };
        if !cleans {
            cleaner = None;
        }
    }
    let is_current = "_run_still_current_fn";
    let (key, generation) = (
        Object::argument("session_key"),
        Object::argument("run_generation"),
    );
    let is_current = run.make(is_current, (&key, &generation)).await?;
    let needs_queue = disp.is_on("needs_progress_queue").await?;
    let events = run.made_by("asyncio:get_running_loop", ()).await?;
    let mut named = Dictionary::default();
    for name in ["source", "message", "AIAgent"] {
        named.put(name, json!(Object::argument(name)));
    }
    named.put("session_key", json!(key));
    named.put("run_generation", json!(generation));
    named.put("_cleanup_progress", cleans);
    named.put("_cleanup_adapter", json!(cleaner));
    named.put("_run_still_current", json!(is_current));
    let queue = needs_queue.then(|| made("queue:Queue", &NONE));
    named.put("progress_queue", json!(queue));
    named.put("_voice_ack_guild", json!([guild]));
    named.put("_voice_ack_loop", json!(events));
    let copied: Value = run.field(COPIED).await?;
    for name in members(&copied).into_iter().flatten().map(str_of) {
        let value = Object::argument(&format!("disp.{name}"));
        named.put(&name, json!(value));
    }
    named.update(all_of(call, "turn_params").await?);
    let class = run.other("gateway.run_turn:TurnContext");
    let context = class.part_of_named("", (), named.into()).await?;
    let class = run.other("gateway.run_turn_runner:TurnRunner");
    let runner = class.part_of("", (&run, &context)).await?;
    let fields = ["persist_user_display_metadata", "user_config"];
    let args = (
        context.child(fields[0]).await?,
        source.part("platform").await?,
        context.child(fields[1]).await?,
    );
    let is_muted: Value = run
        .function("gateway.run_turn:diagnostic_turn_muted", args)
        .await?;
    context.set("mute_notification_reply", is_muted).await?;
    for (field, method) in [
        ("progress_callback", "progress_callback"),
        ("voice_ack_callback", "voice_ack_callback"),
        ("native_tool_start_callback", "combined_tool_start_callback"),
        (
            "native_tool_complete_callback",
            "native_tool_complete_callback",
        ),
    ] {
        context.set(field, runner.part(method).await?).await?;
    }
    Ok((context, runner, cleaner))
}

/// The place in a chat for the notes about the work of the agent.
struct Place<'a> {
    run: Live<'a>,
    source: Live<'a>,
    /// The message that the turn answers.
    message: Value,
}

type Threads = (Value, Option<Value>, Value);

impl<'a> Place<'a> {
    fn of(call: &'a Call) -> Self {
        Self {
            run: Live::argument(call, "self"),
            source: Live::argument(call, "source"),
            message: call.get("event_message_id").unwrap_or_default(),
        }
    }

    async fn metadata(&self, thread: &Value, future_thread: &Value) -> Done<Value> {
        let (run, source) = (&self.run, &self.source);
        let fields = ["thread_id", "chat_id", "chat_type"];
        let [own, chat, kind] = attributes(source, fields).await?;
        let place: Value = if !is_true(thread) {
            Value::Null
        } else if *thread == own {
            let find = "_thread_metadata_for_source";
            run.call(find, (source, &self.message)).await?
        } else {
            let app = source.part("platform").await?;
            let named = json!({"chat_type": kind, "reply_to_message_id": self.message});
            let find = "_thread_metadata_for_target";
            run.call_named(find, (app, chat, thread), named).await?
        };
        if place.is_null() && is_true(future_thread) {
            return Ok(json!({"reply_to_message_id": self.message}));
        }
        Ok(place)
    }

    /// Where the notes about the tools go, the message that they answer, and where all other notes go. If the person
    /// wants no threads in Slack or Buzz, the notes open none.
    async fn threads(&self, has_cards: bool) -> Done<Threads> {
        let (run, source, message) = (&self.run, &self.source, &self.message);
        let app = member(source, "platform").await?;
        let is_buzz = app.to_lowercase() == "buzz";
        let in_thread = (app == "slack" || is_buzz).then_some(self.allows_threads(is_buzz));
        let in_thread = match in_thread {
            Some(allows) => quiet(allows.await)?.unwrap_or(true),
            None => true,
        };
        let fields = [
            "thread_id",
            "prospective_thread_id",
            "delivered_via_upstream_relay",
            "scope_id",
            "user_id",
        ];
        let [own, future, is_relayed, team, person] = attributes(source, fields).await?;
        let platform = source.part("platform").await?;
        let find = run.other("gateway.run:_resolve_progress_thread_id");
        let named = json!({"reply_in_thread": in_thread});
        let thread: Value = find
            .call_named("", (&platform, &own, message), named)
            .await?;
        // The server between Discord and Hermes opens the thread with the first message.
        let opens_thread =
            app == "discord" && is_true(&is_relayed) && is_true(&future) && !is_true(&own);
        let future: Value = opens_thread.then(|| str_of(&future)).into();
        let metadata = "_thread_metadata_for_progress";
        let args = (source, message, &thread, &future);
        let place = run.make(metadata, &args).await?;
        let mark = run.other("gateway.run:_non_conversational_metadata");
        let mut place: Value = mark
            .call_named("", [place], json!({"platform": platform}))
            .await?;
        if has_cards {
            let mut all = Dictionary::or_empty(Some(&place));
            for (name, value) in [
                ("recipient_team_id", &team),
                ("slack_team_id", &team),
                ("recipient_user_id", &person),
            ] {
                if is_true(value) && !all.has(name) {
                    all.put(name, value.clone());
                }
            }
            place = all.into();
        }
        let trait_of = "gateway.run_turn:registered_trait";
        let args_of_trait = (&platform, "thread_reply_anchor", false);
        let is_anchored = run.other(trait_of).says("", args_of_trait).await?;
        let (has_thread, has_message) = (is_true(&own), is_true(message));
        let answers = ((is_anchored || app == "mattermost") && has_thread && has_message)
            || (is_buzz && has_message && in_thread)
            || is_true(&future);
        let status = if is_anchored && has_thread && has_message {
            json!({"thread_id": thread, "reply_to_message_id": message})
        } else {
            run.call(metadata, &args).await?
        };
        Ok((place, answers.then(|| message.clone()), status))
    }

    async fn allows_threads(&self, is_buzz: bool) -> Done<bool> {
        let find = "_delivery_adapter_for";
        let Some(adapter) = self.run.make(find, [&self.source]).await? else {
            return Ok(true);
        };
        if is_buzz {
            let mode: Option<Value> = adapter.known_field("_reply_to_mode").await?;
            return Ok(mode.is_none_or(|mode| mode != "off"));
        }
        if let Some(mode) = adapter.method("_effective_reply_in_thread").await? {
            return mode.says("", ()).await;
        }
        adapter
            .says("config.extra.get", ("reply_in_thread", true))
            .await
    }
}
