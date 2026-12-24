//! The answer to a message for a paused profile. It is `gateway/parked_route_refusal.py` of Hermes.
//!
//! Hermes pauses a profile whose storage it cannot trust. The chat app does not send the message again, so the sender
//! must know that nothing happened. One chat gets this answer only one time a minute.

use serde_json::{Value, json};

use super::{adapters::text, ask::is_a, dictionary::is_dictionary};
use crate::{
    python::known_repr,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true, to_text},
    },
};

const NOTICE: &str = "gateway.parked_route_refusal:PARKED_ROUTE_NOTICE";
/// Seconds between two answers to one chat.
const PAUSE: &str = ":PARKED_NOTICE_WINDOW_S";
const TOLD: &str = "_parked_notice_sent_at";

const FIELDS: &[&str] = &[
    ".adapter.name",
    ".source.platform.value",
    ".source.chat_id",
    ".source.message_id",
    ".source._rejected_route_profile",
    PAUSE,
];

/// The work on a message that the app can still send again. A task that runs longer than this work must see that.
async fn while_not_taken(call: &Call) -> Result<(), HermesError> {
    let class = Live::name(call, "gateway.parked_route_refusal:_RetryableIngress");
    let scope = class.part_of("", ()).await?;
    let now = class.other("gateway.parked_route_refusal:_retryable_ingress");
    let token = now.part_of("set", [&scope]).await?;
    let done = call.give::<Value>(&scope).await;
    scope.set("open", false).await?;
    now.run("reset", [token]).await?;
    done.map(drop)
}

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.parked_route_refusal:ParkedRouteRefused.__init__",
        &[],
        |call| {
            let error = Live::argument(&call, "self");
            let text = "The routed profile is not being served right now; retry this delivery";
            let init = error.other("builtins:Exception.__init__");
            init.run("", (&error, text)).await.map(|()| Value::Null)
        }
    ),
    function!(
        "gateway.parked_route_refusal:ParkedProfileRefusal.__init__",
        &[],
        |call| async {
            let error = Live::argument(&call, "self");
            let init = error.other("persistence.core.errors:AuthorityRefusal.__init__");
            let named = json!({"field": "profile", "detail": "the routed profile is parked"});
            init.run_named("", (&error, "runtime_draining"), named)
                .await?;
            error.set("profile", error.given("profile")).await?;
            Ok::<_, HermesError>(Value::Null)
        }
        .await
    ),
    Rule::plain(
        "gateway.parked_route_refusal:_RetryableIngress.__init__",
        &[],
        |_| {
            let done = Answer::from(Value::Null).changes("self.open", true);
            Some(done.changes("self.refused", false))
        },
    ),
    function!(
        "gateway.parked_route_refusal:retryable_ingress",
        &[],
        |call| while_not_taken(&call).await.map(|()| Value::Null)
    ),
    Rule::flow(
        "gateway.parked_route_refusal:_notice_due",
        &[PAUSE],
        |call| {
            Box::pin(async move {
                let key = ["profile", "platform", "chat_id"].map(Object::argument);
                let [profile, app, chat] = key.map(|key| json!(key));
                let adapter = Live::argument(&call, "adapter");
                let pause = call.need(PAUSE)?;
                let is_due = is_due(
                    &adapter,
                    json!(Tuple {
                        items: (profile, app, chat)
                    }),
                    pause,
                );
                Some(Answer::result(is_due.await))
            })
        },
    ),
    Rule::flow(
        "gateway.parked_route_refusal:drop_rejected_route",
        FIELDS,
        |call| {
            Box::pin(async move {
                let event = Event::of(&call, Object::argument("source._rejected_route_profile"))?;
                Some(Answer::result(event.drop().await))
            })
        },
    ),
    Rule::flow(
        "gateway.parked_route_refusal:refuse_parked_route",
        FIELDS,
        |call| {
            Box::pin(async move {
                let mut event = Event::of(&call, Object::argument("profile"))?;
                event.profile = call.get("profile")?;
                Some(Answer::result(event.refuse().await))
            })
        },
    ),
    Rule::flow(
        "gateway.parked_route_refusal:_send_refusal",
        &[".adapter.name", ".source.chat_id"],
        |call| {
            Box::pin(async move {
                let field = |name| {
                    let value: Option<Value> = call.need(name);
                    value.map_or(Some("?".to_owned()), |value| to_text(&value))
                };
                let (name, chat) = (field(".adapter.name")?, field(".source.chat_id")?);
                if send(&call, &name, &chat).await.is_err() {
                    tracing::warn!("[{name}] Could not send the parked-profile refusal to {chat}");
                }
                Some(Value::Null.into())
            })
        },
    ),
];

/// Whether the chat gets an answer now. The adapter keeps the time of the last one for each chat.
async fn is_due(adapter: &Live<'_>, key: Value, pause: f64) -> Result<bool, HermesError> {
    let known = adapter.child(TOLD).await?;
    let is_known = match &known {
        Some(known) => is_dictionary(&known.field("").await?),
        None => false,
    };
    let times = if let Some(times) = known.filter(|_| is_known) {
        times
    } else {
        let new = adapter.other("builtins:dict");
        let Some(new) = new.make("", json!([])).await? else {
            return Ok(true);
        };
        match adapter.set(TOLD, &new).await {
            Err(error) if is_a(adapter, &error, &["builtins:AttributeError"]).await? => {
                return Ok(true);
            }
            done => done?,
        }
        new
    };
    let now = adapter.other("gateway.parked_route_refusal:_monotonic");
    let now: f64 = now.call("", json!([])).await?;
    let list = adapter.other("builtins:list");
    let rows = times.make("items", json!([])).await?;
    let rows: Vec<Tuple<(Value, f64)>> = list.call("", json!([rows])).await?;
    for Tuple { items: (key, time) } in rows {
        if now - time >= pause {
            times.make("pop", json!([key, null])).await?;
        }
    }
    if times.call("__contains__", json!([key])).await? {
        return Ok(false);
    }
    let args = json!([key, now]);
    times.call::<Value>("__setitem__", args).await?;
    Ok(true)
}

/// A message for a profile that does not work now.
struct Event<'a> {
    call: &'a Call,
    adapter: Live<'a>,
    /// The name of the bot for the log.
    bot: String,
    app: Option<String>,
    chat: Value,
    profile: Value,
    profile_name: Object,
}

impl<'a> Event<'a> {
    fn of(call: &'a Call, profile_name: Object) -> Option<Self> {
        let name: Value = call.need(".adapter.name").unwrap_or_default();
        let app: Option<String> = call.maybe(".source.platform.value").ok()?;
        let unknown = || "?".to_owned();
        let bot = if is_true(&name) {
            to_text(&name)?
        } else {
            app.clone().unwrap_or_else(unknown)
        };
        Some(Self {
            call,
            adapter: Live::argument(call, "adapter"),
            bot,
            app,
            chat: call.need(".source.chat_id").unwrap_or_else(|| "?".into()),
            profile: call
                .need(".source._rejected_route_profile")
                .unwrap_or_default(),
            profile_name,
        })
    }

    async fn drop(&self) -> Result<(), HermesError> {
        let is_parked = match self.adapter.child("").await? {
            Some(adapter) => {
                let runner = adapter.child("gateway_runner").await?;
                let check = adapter.other("gateway.run_runtime:profile_parked");
                let Truth(is_parked) = check.call("", json!([runner, self.profile])).await?;
                is_parked
            }
            None => false,
        };
        if is_parked {
            let refuse = self
                .adapter
                .other("gateway.parked_route_refusal:refuse_parked_route");
            let args = json!([self.adapter, Object::argument("source"), self.profile]);
            return refuse.call::<Value>("", args).await.map(drop);
        }
        let (bot, chat) = (&self.bot, text(&self.adapter, &self.chat).await?);
        tracing::warn!(
            "[{bot}] Dropping inbound event for {chat}: explicit profile route targets an unserved profile"
        );
        Ok(())
    }

    /// Nothing starts. If the chat app still waits for an answer, it gets an error and sends the message again.
    async fn refuse(&self) -> Result<(), HermesError> {
        let app = self
            .app
            .as_deref()
            .filter(|app| !app.is_empty())
            .unwrap_or("?");
        let profile = if let Some(profile) = known_repr(&self.profile) {
            profile
        } else {
            let write = self.adapter.other("builtins:repr");
            let args = json!([self.profile_name]);
            write.call("", args).await?
        };
        let (bot, chat) = (&self.bot, text(&self.adapter, &self.chat).await?);
        let refused = format!(
            "[{bot}] Refusing inbound event for {chat}: routed profile {profile} on {app} is parked \
             (reason=profile_parked); nothing was admitted,"
        );
        let waiting = self
            .adapter
            .other("gateway.parked_route_refusal:_retryable_ingress");
        if let Some(waiting) = waiting.make("get", json!([])).await?
            && waiting.field("open").await?
        {
            waiting.set("refused", true).await?;
            tracing::warn!("{refused} the delivery is answered retryably");
            return Ok(());
        }
        let is_due = self
            .adapter
            .other("gateway.parked_route_refusal:_notice_due");
        let args = json!([
            self.adapter,
            self.profile_name,
            app,
            Object::argument("source.chat_id")
        ]);
        let args = if self.call.need::<Value>(".source.chat_id").is_some() {
            args
        } else {
            json!([self.adapter, self.profile_name, app, "?"])
        };
        let Truth(is_due) = is_due.call("", args).await?;
        if !is_due {
            let pause: f64 = self.call.need(PAUSE).unwrap_or_default();
            tracing::info!("{refused} the chat was already told within {pause:.0}s");
            return Ok(());
        }
        tracing::warn!("{refused} a resend notice to the sender is scheduled");
        self.schedule(&chat).await
    }

    /// The caller can be the reader of the connection that the answer needs, so it does not wait.
    async fn schedule(&self, chat: &str) -> Result<(), HermesError> {
        let near = &self.adapter;
        let Ok(Some(clock)) = near
            .other("asyncio:get_running_loop")
            .make("", json!([]))
            .await
        else {
            let bot = &self.bot;
            tracing::warn!(
                "[{bot}] Could not refuse the parked-profile event for {chat}: no running loop"
            );
            return Ok(());
        };
        let reply = Object::argument("reply_to");
        let named: Value = self.call.get("reply_to").unwrap_or_default();
        let message: Option<Value> = self.call.need(".source.message_id");
        let reply = if is_true(&named) {
            json!(reply)
        } else {
            json!(message)
        };
        let send = near.other("gateway.parked_route_refusal:_send_refusal");
        let work = send
            .make("", json!([self.adapter, Object::argument("source"), reply]))
            .await?;
        let task = clock.make("create_task", json!([work])).await?;
        let args = json!([
            near.child("_background_tasks").await?,
            Object::name("builtins:set")
        ]);
        if near.other("builtins:isinstance").call("", args).await?
            && let (Some(task), Some(tasks)) = (task, near.child("_background_tasks").await?)
        {
            tasks.make("add", json!([task])).await?;
            let forget = json!([tasks.child("discard").await?]);
            task.make("add_done_callback", forget).await?;
        }
        Ok(())
    }
}

/// Hermes marks the text as a note, because it is not the answer of a turn.
async fn send(call: &Call, name: &str, chat: &str) -> Result<(), HermesError> {
    let adapter = Live::argument(call, "adapter");
    let source = json!([Object::argument("source")]);
    let place = adapter
        .child("gateway_runner")
        .await?
        .unwrap_or_else(|| adapter.clone())
        .make("_thread_metadata_for_source", source)
        .await?;
    let note = adapter.other("gateway.run:_interim_metadata");
    let note = note.make("", json!([place])).await?;
    let args = json!([Object::argument("source.chat_id"), Object::name(NOTICE)]);
    let named = json!({"reply_to": Object::argument("reply_to"), "metadata": note});
    let sent = adapter.make_named("send", args, named).await?;
    if let Some(sent) = sent
        && sent.known_field::<Value>("success").await? == Some(Value::Bool(false))
    {
        // The text of the error can have a secret or a message in it.
        let field = async |name| {
            let value: Option<Value> = sent.known_field(name).await?;
            text(&sent, &value.unwrap_or_default()).await
        };
        let (kind, can_retry) = (field("error_kind").await?, field("retryable").await?);
        tracing::warn!(
            "[{name}] The parked-profile refusal to {chat} was not delivered (error_kind={kind}, \
             retryable={can_retry})"
        );
    }
    Ok(())
}
