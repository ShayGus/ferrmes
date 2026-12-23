//! What an adapter has at its start, what it can do, and the functions that the gateway gives it.

use serde_json::{Value, json};

use super::{Result, are_same, caught, change, is_true, shown, tag};
use crate::gateway::{
    delivery::chunks::{Measure, messages},
    python::{title, whole_number},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        values::{Object, Set, Tuple},
    },
};

const COUNTS: &[&str] = &["builtins:len", "gateway.platforms.base:utf16_len"];
const LONGEST: &str = "MAX_MESSAGE_LENGTH";
/// The most letters of a message when the adapter does not say it.
const DEFAULT_LONGEST: i64 = 4096;

/// A function that only puts an argument into a field.
macro_rules! keeps {
    ($name:expr, $argument:literal as $field:literal) => {
        Rule::plain($name, &[], |_call| {
            let answer = Answer::of(&Value::Null)?;
            let field = concat!("self.", $field);
            Some(answer.changes(field, Object::argument($argument)))
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.platforms.base:_or_default", &[], |call| async {
        let any = Live::argument(call, "exc");
        match any.given("thunk").make("", ()).await {
            Err(error)
                if any
                    .other("builtins:isinstance")
                    .says("", (&error, &any))
                    .await? =>
            {
                Ok(Some(any.given("default")))
            }
            value => value,
        }
    }),
    plain!("gateway.platforms.base:_any_in", &[], |_call,
                                                   blob: String,
                                                   needles: Tuple<
        Vec<String>,
    >| {
        needles
            .items
            .iter()
            .any(|part| blob.contains(part.as_str()))
    }),
    Rule::plain(
        "gateway.platforms.base:BasePlatformAdapter.__init__",
        &[],
        |_call| {
            let answer = Answer::of(&Value::Null)?
                .changes("self.config", Object::argument("config"))
                .changes("self.platform", Object::argument("platform"));
            let fields = first_fields().into_iter();
            Some(fields.fold(answer, |answer, (name, value)| {
                answer.changes(&format!("self.{name}"), value)
            }))
        },
    ),
    // What the gateway gives it.
    keeps!(
        "gateway.platforms.base:BasePlatformAdapter.set_fatal_error_handler",
        "handler" as "_fatal_error_handler"
    ),
    keeps!(
        "gateway.platforms.base:BasePlatformAdapter.set_message_handler",
        "handler" as "_message_handler"
    ),
    keeps!(
        "gateway.platforms.base:BasePlatformAdapter.set_platform_event_handler",
        "handler" as "_platform_event_handler"
    ),
    keeps!(
        "gateway.platforms.base:BasePlatformAdapter.set_topic_recovery_fn",
        "fn" as "_topic_recovery_fn"
    ),
    keeps!(
        "gateway.platforms.base:BasePlatformAdapter.set_busy_session_handler",
        "handler" as "_busy_session_handler"
    ),
    keeps!(
        "gateway.platforms.base:BasePlatformAdapter.set_reaction_handler",
        "handler" as "_reaction_handler"
    ),
    keeps!(
        "gateway.platforms.base:BasePlatformAdapter.set_authorization_check",
        "callback" as "_authorization_check"
    ),
    keeps!(
        "gateway.platforms.base:BasePlatformAdapter.set_session_store",
        "session_store" as "_session_store"
    ),
    // What it can do. An app with more says so in its own code.
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.name",
        &["platform.value"],
        |call| title(&call.need::<String>("platform.value")?)
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.is_connected",
        &["_running"],
        |call| call.need::<Value>("_running")?
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.message_len_fn",
        &[],
        |_call| Object::name("builtins:len")
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.message_len_fn_for_chat",
        &["message_len_fn"],
        |_call| Object::need("message_len_fn")
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.max_message_length_for_chat",
        &[LONGEST],
        |call| {
            let most: Option<Value> = call.maybe(LONGEST).ok()?;
            match most.filter(is_true) {
                // Only Python knows the number of an object.
                Some(Value::Object(_)) => return None,
                Some(most) => whole_number(&most).unwrap_or(DEFAULT_LONGEST),
                None => DEFAULT_LONGEST,
            }
        }
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.enforces_own_access_policy",
        &[],
        |_call| false
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.authorization_is_upstream",
        &[],
        |_call| false
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.supports_draft_streaming",
        &[],
        |_call| false
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.prefers_fresh_final_streaming",
        &[],
        |_call| false
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.streaming_overflow_limit",
        &[],
        |_call| Value::Null
    ),
    Rule::plain(
        "gateway.platforms.base:BasePlatformAdapter.send_draft",
        &["__class__.__name__"],
        |call| {
            let class: String = call.need("__class__.__name__")?;
            let text = format!("{class} does not implement send_draft");
            let error = HermesError::new("builtins:NotImplementedError", text);
            Some(Answer::raises(error))
        },
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.format_tool_preview",
        &[".preview.text"],
        |_call| Object::need(".preview.text")
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.format_message",
        &[],
        |_call| Object::argument("content")
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.truncate_message",
        COUNTS,
        |call, content: String, max_length: i64| {
            messages(&content, max_length, Measure::of(call, "len_fn")?)
        }
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.toolsets_for_source",
        &[],
        |_call| Value::Null
    ),
    // An abstract class has these functions only for their names. The code of an app has its own.
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.connect",
        &[],
        |_call| Value::Null
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.disconnect",
        &[],
        |_call| Value::Null
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.send",
        &[],
        |_call| Value::Null
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.get_chat_info",
        &[],
        |_call| Value::Null
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.create_handoff_thread",
        &[],
        |_call| Value::Null
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.delete_message",
        &[],
        |_call| false
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.on_processing_start",
        &[],
        |_call| Value::Null
    ),
    // Plugins.
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._wire_plugin_handlers",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let factories = match caught(factories(&this).await)? {
                Ok(factories) => factories,
                Err(error) => {
                    let (tag, error) = (tag(&this).await?, error.text());
                    tracing::warn!("{tag} Could not load plugin handler factories: {error}");
                    return Ok(());
                }
            };
            let native = Live::optional(call, "native");
            let known = this.child("_plugin_handler_native").await?;
            if !are_same(known.as_ref(), native.as_ref()).await?
                || this.child("_plugin_handlers_wired").await?.is_none()
            {
                let fields =
                    json!({"_plugin_handler_native": native, "_plugin_handlers_wired": {}});
                change(call, fields).await?;
            }
            let wire = "gateway.platforms.base:wire_platform_handlers";
            let done = this.function::<Value>(wire, (&this, native, factories));
            done.await.map(drop)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.rewire_plugin_handlers",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            if this.child("_plugin_handlers_wired").await?.is_none() {
                return Ok(());
            }
            let native = this.child("_plugin_handler_native").await?;
            this.run("_wire_plugin_handlers", [native]).await
        }
    ),
];

/// The functions of the plugins for this app.
async fn factories<'a>(this: &Live<'a>) -> Result<Option<Live<'a>>> {
    let manager = "hermes_cli.plugins:get_plugin_manager";
    let manager = this.made_by(manager, ()).await?;
    let app = match this.known_field("platform.value").await? {
        Some(app) => app,
        None => shown(&this.field("platform").await?),
    };
    let find = "gateway.platforms.base:snapshot_platform_factories";
    this.made_by(find, (manager, app)).await
}

/// The other fields of a new adapter. The comments of `__init__` in Hermes say what each one is.
fn first_fields() -> Vec<(&'static str, Value)> {
    const NONE: [&str; 13] = [
        "_message_handler",
        "_reaction_handler",
        "_platform_event_handler",
        "_topic_recovery_fn",
        "_fatal_error_code",
        "_fatal_error_message",
        "_fatal_error_handler",
        "_platform_lock_own_home_code",
        "_human_delay_range_ms",
        "_busy_session_handler",
        "_owner_profile",
        "_shared_listener_profile",
        "_authorization_check",
    ];
    const FALSE: [&str; 5] = [
        "_no_message_handler_logged",
        "_running",
        "_platform_lock_takeover_allowed",
        "_platform_lock_takeover_attempted",
        "_auto_tts_default",
    ];
    const DICTIONARIES: [&str; 9] = [
        "_active_sessions",
        "_pending_messages",
        "_requeue_counts",
        "_pending_text_batches",
        "_pending_text_batch_tasks",
        "_session_tasks",
        "_text_debounce",
        "_post_delivery_callbacks",
        "_status_text",
    ];
    const SETS: [&str; 7] = [
        "_detached_fatal_tasks",
        "_background_tasks",
        "_expected_cancelled_tasks",
        "_auto_tts_enabled_chats",
        "_auto_tts_disabled_chats",
        "_streaming_tts_completed_turns",
        "_typing_paused",
    ];
    let nothing = Set::<Value> {
        items: Vec::new(),
        is_frozen: false,
    };
    let mut fields = vec![
        ("_fatal_error_retryable", json!(true)),
        // The gateway puts the settings of the profile here later.
        ("_busy_text_mode", json!("interrupt")),
        ("_busy_text_debounce_seconds", json!(0.35)),
        ("_busy_text_hard_cap_seconds", json!(1.0)),
        ("_auto_tts_mode", json!("all")),
    ];
    fields.extend(NONE.map(|name| (name, Value::Null)));
    fields.extend(FALSE.map(|name| (name, json!(false))));
    fields.extend(DICTIONARIES.map(|name| (name, json!({}))));
    fields.extend(SETS.map(|name| (name, json!(nothing))));
    fields
}
