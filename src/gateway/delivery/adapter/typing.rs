//! The words "is typing" in a chat while the agent works, and the small pictures (👀, ✅, ❌) that some apps put on the
//! message of the person.

use serde_json::{Value, json};

use super::{Result, caught, is_cancelled, is_true, shown, tag};
use crate::gateway::{
    delivery::values::dictionary,
    rules::{
        Rule,
        live::Live,
        values::{Dict, Member, Tuple, members},
    },
};

const PAUSED: &str = "_typing_paused";

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.send_typing",
        &[],
        |_call| Value::Null
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.stop_typing",
        &[],
        |_call| Value::Null
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._accepts_kwarg",
        &[],
        |call, name: String, var_kw: bool, unknown: bool| async {
            let known = takes(&Live::argument(call, "fn"), &name, var_kw).await?;
            Ok(known.unwrap_or(unknown))
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._stop_typing_with_metadata",
        &[],
        |call, chat_id: Value, metadata: Value| async {
            let this = Live::argument(call, "self");
            let mut named = json!({});
            if is_true(&metadata) {
                let stop = this.part("stop_typing").await?;
                let way = json!({"var_kw": true, "unknown": false});
                let does_take = this.call_named("_accepts_kwarg", (stop, "metadata"), way);
                if does_take.await? {
                    named = json!({"metadata": this.given("metadata")});
                }
            }
            this.run_named("stop_typing", [chat_id], named).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._keep_typing",
        &[],
        |call, chat_id: Value, interval: f64, metadata: Value| async {
            let typing = Typing::of(Live::argument(call, "self"), chat_id, &metadata);
            typing
                .keep(interval, Live::optional(call, "stop_event"))
                .await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._stop_typing_refresh",
        &[],
        |call, chat_id: Value, metadata: Value, timeout: Value, stop_attempts: i64| async {
            let typing = Typing::of(Live::argument(call, "self"), chat_id, &metadata);
            let task = Live::optional(call, "typing_task");
            typing.stop(task, timeout, stop_attempts).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._stop_typing_quietly",
        &[],
        |call, chat_id: Value| async {
            let this = Live::argument(call, "self");
            let args = (chat_id, this.given("metadata"));
            caught(this.run("_stop_typing_with_metadata", args).await).map(drop)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.pause_typing_for_chat",
        &[],
        |call, chat_id: Value| async {
            let paused = Live::argument(call, "self").part(PAUSED).await?;
            paused.run("add", [chat_id]).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.resume_typing_for_chat",
        &[],
        |call, chat_id: Value| async {
            let paused = Live::argument(call, "self").part(PAUSED).await?;
            paused.run("discard", [chat_id]).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.interrupt_session_activity",
        &[],
        |call, session_key: Value, chat_id: Value| async {
            let this = Live::argument(call, "self");
            if is_true(&session_key) {
                let sessions = this.part("_active_sessions").await?;
                if let Some(guard) = sessions.make("get", [session_key]).await? {
                    guard.run("set", ()).await?;
                }
            }
            let place = (chat_id, this.given("metadata"));
            this.run("_stop_typing_quietly", place).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._start_typing_refresh",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let event = this.given("event");
            let is_wanted = "gateway.platforms.base:typing_refresh_wanted";
            if !this.other(is_wanted).says("", (&this, &event)).await? {
                return Ok(None);
            }
            if event.is_on("voice_consult").await? && !event.is_on("voice_text_mirror").await? {
                // This answer is only for the voice call.
                return Ok(None);
            }
            let keep = this.part("_keep_typing").await?;
            let mut named = json!({"metadata": this.given("metadata")});
            let way = json!({"var_kw": false, "unknown": true});
            let does_take = this.call_named("_accepts_kwarg", (&keep, "stop_event"), way);
            if does_take.await? {
                named["stop_event"] = json!(this.given("interrupt_event"));
            }
            let chat: Value = event.field("source.chat_id").await?;
            let work = keep.later_named("", [chat], named).await?;
            this.other("asyncio:create_task").later("", [work]).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.on_processing_complete",
        &[],
        |call, outcome: Member<String>| async {
            mark(&Live::argument(call, "self"), &outcome.value).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._run_processing_hook",
        &[],
        |call, hook_name: String, args: Tuple<Vec<Value>>, kwargs: Dict| async {
            let this = Live::argument(call, "self");
            let Some(hook) = this.method(&hook_name).await? else {
                return Ok(());
            };
            if let Some(event) = args.items.first() {
                let may_see = "gateway.platforms.base:sender_may_see_activity";
                if !this.other(may_see).says("", (&this, event)).await? {
                    return Ok(());
                }
            }
            let done = hook.run_named("", args.items, kwargs.0.into()).await;
            if let Err(error) = caught(done)? {
                let (tag, error) = (tag(&this).await?, error.text());
                tracing::warn!("{tag} {hook_name} hook failed: {error}");
            }
            Ok(())
        }
    ),
];

/// Whether a function takes an argument with this name. `None` means that Python cannot say it.
pub(super) async fn takes(
    function: &Live<'_>,
    name: &str,
    or_any_name: bool,
) -> Result<Option<bool>> {
    let signature = function.other("gateway.platforms.base:inspect.signature");
    let signature = match signature.part_of("", [function]).await {
        Err(error) if error.is("builtins:TypeError") || error.is("builtins:ValueError") => {
            return Ok(None);
        }
        signature => signature?,
    };
    let parameters = signature.part("parameters").await?;
    if parameters.call("__contains__", [name]).await? {
        return Ok(Some(true));
    }
    if !or_any_name {
        return Ok(Some(false));
    }
    for parameter in parameters.part_of("values", ()).await?.items().await? {
        // `**kwargs`
        if parameter.field::<i64>("kind.value").await? == 4 {
            return Ok(Some(true));
        }
    }
    Ok(Some(false))
}

/// The words "is typing" in one chat.
struct Typing<'a> {
    this: Live<'a>,
    chat: Value,
    /// The chat with the topic. A pause for it leaves the other topics alone.
    topic: Value,
}

impl<'a> Typing<'a> {
    fn of(this: Live<'a>, chat: Value, metadata: &Value) -> Self {
        let topic = dictionary(metadata).and_then(|metadata| metadata.get("thread_id"));
        let topic = json!(Tuple {
            items: (&chat, topic),
        });
        Self { this, chat, topic }
    }

    /// Says it again and again, because an app forgets it after some seconds.
    async fn keep(&self, interval: f64, stop: Option<Live<'_>>) -> Result<()> {
        let done = self.repeat(interval, stop.as_ref()).await;
        // The last "is typing" can have started the words again.
        let ended = async {
            self.quiet().await?;
            self.end_pause().await?;
            if let Some(texts) = self.this.child("_status_text").await? {
                texts.run("pop", (shown(&self.chat), ())).await?;
            }
            Result::<()>::Ok(())
        };
        ended.await?;
        match done {
            Err(error) if is_cancelled(&error) => Ok(()),
            done => done,
        }
    }

    async fn repeat(&self, interval: f64, stop: Option<&Live<'_>>) -> Result<()> {
        let this = &self.this;
        let most = (interval - 0.25).clamp(0.25, 1.5);
        let is_stopped = async || match stop {
            Some(stop) => stop.says("is_set", ()).await,
            None => Ok(false),
        };
        let sleep = async |seconds: f64| this.other("asyncio:sleep").run("", [seconds]).await;
        while !is_stopped().await? {
            if !self.is_paused().await? {
                self.say(most).await?;
            }
            if stop.is_none() {
                sleep(interval).await?;
                continue;
            }
            let clock = this.other("asyncio:get_running_loop");
            let clock = clock.part_of("", ()).await?;
            let end = clock.call::<f64>("time", ()).await? + interval;
            while !is_stopped().await? {
                let rest = end - clock.call::<f64>("time", ()).await?;
                if rest <= 0.0 {
                    break;
                }
                sleep(rest.min(0.25)).await?;
            }
        }
        Ok(())
    }

    async fn is_paused(&self) -> Result<bool> {
        let paused: Value = self.this.field(PAUSED).await?;
        Ok(match members(&paused) {
            Some(paused) => paused.contains(&self.chat) || paused.contains(&self.topic),
            None => false,
        })
    }

    async fn end_pause(&self) -> Result<()> {
        let paused = self.this.part(PAUSED).await?;
        let both = [json!([self.chat, self.topic])];
        paused.run("difference_update", both).await
    }

    /// Says it one time. A slow app has less than one round for it.
    async fn say(&self, most: f64) -> Result<()> {
        let this = &self.this;
        let metadata = json!({"metadata": this.given("metadata")});
        let send = this.run_named("send_typing", [&self.chat], metadata);
        let limit = this.other("asyncio:timeout");
        let done = limit.within("", [most], send).await;
        if let Err(error) = caught(done)?
            && !error.is("builtins:TimeoutError")
        {
            let (tag, error) = (tag(this).await?, error.text());
            tracing::debug!("{tag} send_typing error (non-fatal): {error}");
        }
        Ok(())
    }

    async fn quiet(&self) -> Result<()> {
        let place = (&self.chat, self.this.given("metadata"));
        self.this.run("_stop_typing_quietly", place).await
    }

    /// Ends the task of [`Self::keep`] and the words in the app.
    async fn stop(&self, task: Option<Live<'_>>, timeout: Value, tries: i64) -> Result<()> {
        let this = &self.this;
        let paused = this.part(PAUSED).await?;
        paused.run("add", [&self.chat]).await?;
        let work = async {
            if let Some(task) = task
                && !task.says("done", ()).await?
            {
                task.run("cancel", ()).await?;
                // A slow app must not hold the answer or the end of the gateway.
                let end = this.other("asyncio:shield").later("", [task]).await?;
                let wait = this.other("asyncio:wait_for");
                match wait.run_named("", [end], json!({"timeout": timeout})).await {
                    Err(error) if !is_cancelled(&error) && !error.is("builtins:TimeoutError") => {
                        return Err(error);
                    }
                    _ => {}
                }
            }
            // The person who saw no "is typing" gets no end of it.
            let may_see = this.other("gateway.platforms.base:sender_may_see_activity");
            if !may_see.says("", (this, this.given("event"))).await? {
                return Ok(());
            }
            for index in 0..tries.max(1) {
                if index > 0 {
                    this.other("asyncio:sleep").run("", [0]).await?;
                }
                self.quiet().await?;
            }
            Ok(())
        };
        let done = work.await;
        self.end_pause().await?;
        done
    }
}

/// Puts ✅ or ❌ in the place of 👀 on the message of the person, when the app has these pictures.
async fn mark(this: &Live<'_>, outcome: &str) -> Result<()> {
    let good: Value = this.field("_OK_EMOJI").await?;
    let bad: Value = this.field("_FAIL_EMOJI").await?;
    if good.is_null() && bad.is_null() {
        return Ok(());
    }
    let event = this.given("event");
    let (Some(add), Some(remove)) = (
        this.method("_add_reaction").await?,
        this.method("_remove_reaction").await?,
    ) else {
        return Ok(());
    };
    if let Some(is_on) = this.method("_reactions_enabled").await?
        && !is_on.says("", ()).await?
    {
        return Ok(());
    }
    let chat: Option<Value> = event.known_field("source.chat_id").await?;
    let message: Option<Value> = event.known_field("message_id").await?;
    let (Some(chat), Some(message)) = (chat.filter(is_true), message.filter(is_true)) else {
        return Ok(());
    };
    remove.run("", (&chat, &message)).await?;
    let picture = match outcome {
        "success" => good,
        "failure" => bad,
        _ => return Ok(()),
    };
    if is_true(&picture) {
        add.run("", (chat, message, picture)).await?;
    }
    Ok(())
}
