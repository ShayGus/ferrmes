//! Messages to Slack: send, change, delete, and the private answer to a command.

use serde::{Serialize, de::IgnoredAny};
use serde_json::{Map, Value, json};
use tokio::sync::{Mutex, MutexGuard};

use super::{
    HERE, RESULT,
    cards::say,
    kit, message, not_sent, sent,
    state::marker,
    values::{first, previews},
};
use crate::gateway::{
    apps::text::{length, strip_end, text_of},
    commands::{
        function,
        loose::to_text,
        step::{Step, except, new, read},
    },
    python::{first_letters, is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._resolve_thread_ts",
        &[".self.config.extra"],
        |call| {
            let settings: Map<String, Value> = call.need(".self.config.extra")?;
            let metadata: Option<Map<String, Value>> = call.get("metadata")?;
            Some(
                thread(
                    &settings,
                    call.get("reply_to")?,
                    &metadata.unwrap_or_default(),
                )
                .into(),
            )
        },
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._suppressed_ignored",
        |call| {
            let (chat, what, level): (Value, String, i64) =
                (call.get("chat_id")?, call.get("what")?, call.get("level")?);
            let me = Live::argument(&call, "self");
            async {
                let is_ignored = me.call("_is_ignored_channel", [&chat]).await?;
                if is_ignored {
                    const WARNING: i64 = 30;
                    let chat = str_of(&chat);
                    if level >= WARNING {
                        tracing::warn!(
                            "[Slack] Suppressed {what} configured ignored channel {chat}"
                        );
                    } else {
                        tracing::debug!(
                            "[Slack] Suppressed {what} configured ignored channel {chat}"
                        );
                    }
                }
                Step::Ok(is_ignored)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._outbound_blocked",
        |call| {
            let (chat, what): (Value, String) = (call.get("chat_id")?, call.get("what")?);
            refusal(&Live::argument(&call, "self"), &chat, &what)
                .await
                .map(|refusal| json!(refusal))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._call_with_block_fallback",
        |call| {
            let (method, named, verb): (String, Value, String) =
                (call.get("method")?, call.get("kwargs")?, call.get("verb")?);
            let client = Client {
                owner: Live::argument(&call, "client_fn"),
                method: "",
                args: json!([]),
                named: json!({}),
            };
            client
                .ask(&method, named, &verb)
                .await
                .map(|answer| json!(answer))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.send",
        |call| { send(&Live::argument(&call, "self"), &call.get("content")?).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._post_chunks",
        |call| {
            let (chat, team, thread): (Value, Value, Value) = (
                call.get("chat_id")?,
                call.get("team_id")?,
                call.get("thread_ts")?,
            );
            let (content, text): (Value, Value) = (call.get("content")?, call.get("formatted")?);
            post(
                &Live::argument(&call, "self"),
                [&chat, &team, &thread],
                &content,
                &text,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._retry_after_from_exc",
        |call| {
            let error = Live::argument(&call, "e");
            async {
                let answer = error.child("response").await?;
                let head = match answer {
                    Some(answer) => answer.child("headers").await?,
                    None => None,
                };
                error
                    .function::<Value>(&format!("{HERE}parse_retry_after_seconds"), [head])
                    .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._format_chunks",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let text: Value = me.call("format_message", [me.given("content")]).await?;
                let parts: Vec<Value> = me
                    .call(
                        "truncate_message",
                        (&text, me.given("self.MAX_MESSAGE_LENGTH")),
                    )
                    .await?;
                Step::Ok(if parts.is_empty() { vec![text] } else { parts })
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._send_slash_reply",
        |call| { private_answer(&Live::argument(&call, "self"), &call.get("chat_id")?).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._send_slash_ephemeral",
        |call| {
            let mut count = 0;
            let parts: Vec<Value> = call.get("chunks")?;
            let me = Live::argument(&call, "self");
            let turn = TURN.lock().await;
            let done = to_address(&me, &me.given("ctx"), &parts, &mut count, turn).await;
            with_count(done, count, "[Slack] response_url POST failed").map(|done| json!(done))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._post_ephemeral_fallback",
        |call| {
            let (chat, parts): (Value, Vec<Value>) = (call.get("chat_id")?, call.get("chunks")?);
            let context: Map<String, Value> = call.get("ctx")?;
            let mut count = 0;
            let done = to_person(
                &Live::argument(&call, "self"),
                &chat,
                &context,
                &parts,
                &mut count,
            )
            .await;
            with_count(done, count, "").map(|done| json!(done))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.send_private_notice",
        |call| { private_notice(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.send_or_update_status",
        |call| { status(&Live::argument(&call, "self"), &call.get("content")?).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.edit_message",
        |call| {
            edit(
                &Live::argument(&call, "self"),
                &call.get("content")?,
                call.get("finalize")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.delete_message",
        |call| {
            let (chat, time): (Value, Value) = (call.get("chat_id")?, call.get("message_id")?);
            delete(&Live::argument(&call, "self"), &chat, &time).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._clear_thread_status_quietly",
        |call| {
            let me = Live::argument(&call, "self");
            let named = json!({"metadata": me.given("metadata")});
            let done = me
                .call_named::<IgnoredAny>("stop_typing", [me.given("chat_id")], named)
                .await;
            except(done).map(|done| {
                if let Err(error) = done {
                    tracing::debug!("[Slack] status cleanup failed: {}", error.text());
                }
            })
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._is_block_payload_rejection",
        |call| { is_about_blocks(&Live::argument(&call, "error")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:_is_transient_transport_error",
        |call| { is_short(&Live::argument(&call, "e")).await }
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._markdown_block_payload",
        &[],
        |call| {
            let content: Option<String> = call.get("content")?;
            Some(markdown_block(&content.unwrap_or_default()).into())
        },
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._feedback_block",
        |call| { feedback(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._append_feedback_block",
        |call| {
            let blocks: Option<Vec<Value>> = call.get("blocks")?;
            with_feedback(&Live::argument(&call, "self"), blocks).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._maybe_blocks",
        |call| {
            let content: Option<String> = call.get("content")?;
            blocks(&Live::argument(&call, "self"), &content.unwrap_or_default()).await
        }
    )
    .alone(),
];

/// The thread of an answer. The owner can choose that an answer in a channel stands below the message and not in a
/// thread. Then a thread with the number of the message itself is no thread.
fn thread(settings: &Map<String, Value>, answered: Value, metadata: &Map<String, Value>) -> Value {
    let is_flat = settings
        .get("reply_in_thread")
        .is_some_and(|is_on| !is_true(is_on));
    match first(metadata, &["thread_id", "thread_ts"]) {
        Some(known) if is_flat && is_true(&answered) && *known == answered => Value::Null,
        Some(known) => known.clone(),
        None if is_flat => Value::Null,
        None => answered,
    }
}

/// The result for a message that cannot go to this chat.
pub(super) async fn refusal(
    me: &Live<'_>,
    chat: impl Serialize,
    what: &str,
) -> Step<Option<Value>> {
    if is_true(&me.call("_suppressed_ignored", (chat, what)).await?) {
        return Ok(Some(not_sent("ignored_channel")));
    }
    Ok((!is_connected(me).await?).then(|| not_sent("Not connected")))
}

pub(super) async fn is_connected(me: &Live<'_>) -> Step<bool> {
    match me.child("_app").await? {
        Some(app) => app.is_true().await,
        None => Ok(false),
    }
}

/// How to get the client of Slack. Each try gets it again, because the bot can connect again in between.
struct Client<'c, 'a> {
    owner: Live<'a>,
    method: &'c str,
    args: Value,
    named: Value,
}

impl<'a> Client<'_, 'a> {
    async fn call(&self, method: &str, named: Value) -> Step<Option<Live<'a>>> {
        let client = self
            .owner
            .part_of_named(self.method, &self.args, self.named.clone())
            .await?;
        client.make_named(method, (), named).await
    }

    /// Sends a message to Slack. When Slack does not take its layout, the text goes out without it.
    async fn ask(&self, method: &str, mut named: Value, verb: &str) -> Step<Option<Live<'a>>> {
        let error = match self.call(method, named.clone()).await {
            Err(error) if !error.is_cancel() && named.get("blocks").is_some_and(is_true) => error,
            done => return done,
        };
        let is_ours = self
            .owner
            .other(&format!("{HERE}SlackAdapter._is_block_payload_rejection"));
        if !is_ours.call("", [&error]).await? {
            return Err(error);
        }
        tracing::info!(
            "[Slack] Block Kit payload rejected; retrying {verb} without blocks: {}",
            error.text()
        );
        if verb == "edit" {
            // Without this, the message would keep its old layout.
            named["blocks"] = json!([]);
        } else {
            named
                .as_object_mut()
                .and_then(|named| named.shift_remove("blocks"));
        }
        self.call(method, named).await
    }
}

/// Sends an answer of the agent.
async fn send(me: &Live<'_>, content: &Value) -> Step<Value> {
    let metadata = me.given("metadata");
    if let Some(refusal) = blocked(me, "outbound generic send to").await? {
        return Ok(refusal);
    }
    let chat: Value = me
        .call("_dm_target", (me.given("chat_id"), &metadata))
        .await?;
    match except(answer(me, &chat, content, &metadata).await)? {
        Ok(result) => Ok(result),
        Err(error) => {
            // The person must not see "is thinking" after an error.
            me.call::<()>("_clear_thread_status_quietly", (&chat, &metadata))
                .await?;
            let text = error.text();
            tracing::error!("[Slack] Send error: {text}");
            let can_retry: Value = me.call("_is_retryable_upload_error", [&error]).await?;
            let after: Value = if is_true(&can_retry) {
                me.call("_retry_after_from_exc", [&error]).await?
            } else {
                Value::Null
            };
            let named = json!({"success": false, "error": text, "retryable": can_retry, "retry_after": after});
            Ok(new(RESULT, (), named))
        }
    }
}

async fn blocked(me: &Live<'_>, what: &str) -> Step<Option<Value>> {
    let refusal = me
        .make("_outbound_blocked", (me.given("chat_id"), what))
        .await?;
    Ok(refusal.map(|refusal| json!(refusal)))
}

async fn answer(me: &Live<'_>, chat: &Value, content: &Value, metadata: &Live<'_>) -> Step<Value> {
    let team: Value = me.call("_metadata_team_id", [metadata]).await?;
    // The answer to a command goes only to the person who wrote it.
    let owner = me
        .other(&format!("{HERE}slash_reply_owner"))
        .make("", (chat, &team))
        .await?;
    if let Some(owner) = owner
        && owner.is_true().await?
    {
        return Ok(json!(
            me.part_of("_send_slash_reply", (chat, owner, content, metadata))
                .await?
        ));
    }
    // The live text can be the answer already.
    if let Some(result) = me
        .make("_try_finalize_stream", (chat, content, metadata))
        .await?
    {
        return Ok(json!(result));
    }
    let text: Value = me.call("format_message", [content]).await?;
    if strip(&text_of(Some(&text))).is_empty() {
        me.call::<()>("_clear_thread_status_quietly", (chat, metadata))
            .await?;
        return Ok(new(RESULT, (), json!({"success": true})));
    }
    let thread: Value = me
        .call("_resolve_thread_ts", (me.given("reply_to"), metadata))
        .await?;
    let last = me
        .make("_post_chunks", (chat, &team, content, text, &thread))
        .await?;
    if is_true(&thread) {
        me.call_named::<IgnoredAny>("stop_typing", [chat], json!({"metadata": metadata}))
            .await?;
    }
    let time: Value = match &last {
        Some(last) if last.is_true().await? => last.call("get", ["ts"]).await?,
        _ => Value::Null,
    };
    if is_true(&time) {
        // The bot answers in this thread from now on, also without its name.
        me.call::<()>("_bot_message_ts.add", [marker(&team, &time)])
            .await?;
        if is_true(&thread) {
            me.call::<()>("_bot_message_ts.add", [marker(&team, &thread)])
                .await?;
        }
        me.call::<()>("_trim_bot_message_timestamps", ()).await?;
    }
    Ok(new(
        RESULT,
        (),
        json!({"success": true, "message_id": time, "raw_response": last}),
    ))
}

/// Posts a text in as many messages as it needs. Only a text in one message gets a layout.
async fn post(
    me: &Live<'_>,
    [chat, team, thread]: [&Value; 3],
    content: &Value,
    text: &Value,
) -> Step<Value> {
    let parts: Vec<Value> = me
        .call(
            "truncate_message",
            (text, me.given("self.MAX_MESSAGE_LENGTH")),
        )
        .await?;
    let settings: Map<String, Value> = me.field("config.extra").await?;
    let is_shown_in_channel = settings.get("reply_broadcast").is_some_and(is_true);
    let blocks = if parts.len() == 1 {
        me.call("_maybe_blocks", [content]).await?
    } else {
        Value::Null
    };
    let client = Client {
        owner: me.clone(),
        method: "_get_client",
        args: json!([chat]),
        named: json!({"team_id": team}),
    };
    let mut last = None;
    for (index, part) in parts.iter().enumerate() {
        let mut named = json!({"channel": chat, "text": part, "mrkdwn": true});
        if let Some(named) = named.as_object_mut() {
            named.extend(previews(&settings));
        }
        if index == 0 && is_true(&blocks) {
            named["blocks"] = blocks.clone();
        }
        if is_true(thread) {
            named["thread_ts"] = thread.clone();
            if index == 0 && is_shown_in_channel {
                named["reply_broadcast"] = true.into();
            }
        }
        last = client.ask("chat_postMessage", named, "send").await?;
    }
    Ok(json!(last))
}

/// Slack takes only a few messages for one command, and the first one takes the place of "Running …". Two answers can
/// go out at the same time, so each one counts its message before the other reads the number.
static TURN: Mutex<()> = Mutex::const_new(());

/// Sends the answer to a command, which only one person may see. When no private way works, the answer goes away: it
/// never goes to all persons in the channel.
async fn private_answer(me: &Live<'_>, chat: &Value) -> Step<Value> {
    let (context, metadata) = (me.given("slash_ctx"), me.given("metadata"));
    let turn = TURN.lock().await;
    let all: Vec<String> = me.call("_format_chunks", [me.given("content")]).await?;
    let most: usize = me.field("_SLASH_URL_POSTS").await?;
    let used: usize = context.call("__getitem__", ["posts"]).await?;
    let room = most.saturating_sub(used);
    let mut first = all[..all.len().min(room)].to_vec();
    if room < all.len()
        && let Some(last) = first.last_mut()
    {
        let named = json!({"count": (all.len() - room).to_string()});
        *last = strip_end(last).to_owned()
            + &say(me, "platform.slack.slash.reply_truncated", named).await?;
    }
    let (mut count, mut problem) = (0, String::new());
    if first.is_empty() {
        drop(turn);
    } else {
        let parts: Vec<Value> = first.iter().map(|part| part.as_str().into()).collect();
        let done = to_address(me, &context, &parts, &mut count, turn).await;
        problem = with_count(done, count, "[Slack] response_url POST failed")?
            .items
            .1;
    }
    let mut is_done = !first.is_empty() && count == first.len();
    if !is_done {
        if !problem.is_empty() {
            tracing::warn!(
                "[Slack] response_url slash reply failed ({problem}); retrying via chat.postEphemeral"
            );
        }
        let rest = &all[count.min(all.len())..];
        let result: Tuple<(usize, String)> = me
            .call("_post_ephemeral_fallback", (chat, &context, rest))
            .await?;
        count += result.items.0;
        problem = result.items.1;
        is_done = count == all.len();
    }
    if is_done {
        me.call::<()>("_clear_thread_status_quietly", (chat, metadata))
            .await?;
        return Ok(new(
            RESULT,
            (),
            json!({"success": true, "message_id": null}),
        ));
    }
    tracing::error!(
        "[Slack] Ephemeral slash reply failed on both response_url and chat.postEphemeral ({problem}); dropping \
         rather than posting publicly"
    );
    // A private chat gets the whole answer again. In a channel the person has seen the first part.
    let has_part = count > 0 && !str_of(chat).starts_with('D');
    let raw = has_part.then(|| json!({"partial_overflow": true}));
    Ok(new(
        RESULT,
        (),
        json!({"success": false, "error": problem, "raw_response": raw}),
    ))
}

/// How many parts went out, and the error that stopped the rest.
fn with_count(done: Step<String>, count: usize, log: &str) -> Step<Tuple<(usize, String)>> {
    let problem = except(done)?.unwrap_or_else(|error| {
        let text = error.text();
        if !log.is_empty() {
            tracing::warn!("{log}: {text}");
        }
        text
    });
    Ok(Tuple {
        items: (count, problem),
    })
}

/// Sends the parts to the address that Slack gave with the command. It takes only a few.
async fn to_address(
    me: &Live<'_>,
    context: &Live<'_>,
    parts: &[Value],
    count: &mut usize,
    turn: MutexGuard<'static, ()>,
) -> Step<String> {
    let mut turn = Some(turn);
    let most: usize = me.field("_SLASH_URL_POSTS").await?;
    let is_open: Value = me.function(&format!("{HERE}gateway_trust_env"), ()).await?;
    let net = me.other(&format!("{HERE}aiohttp.ClientSession"));
    let scope = net.open("", (), json!({"trust_env": is_open})).await?;
    let work = async {
        let session = scope.object()?;
        for part in parts {
            let own = match turn.take() {
                Some(own) => own,
                None => TURN.lock().await,
            };
            let used: usize = context.call("__getitem__", ["posts"]).await?;
            if used >= most {
                break;
            }
            context.put("", "posts", used + 1).await?;
            drop(own);
            let limit = me.other(&format!("{HERE}aiohttp.ClientTimeout"));
            let limit = limit.part_of_named("", (), json!({"total": 10})).await?;
            let body =
                json!({"response_type": "ephemeral", "replace_original": used == 0, "text": part});
            let address: Value = context.call("__getitem__", ["response_url"]).await?;
            let named = json!({"json": body, "timeout": limit});
            let post = session.open("post", [address], named).await?;
            let read = async {
                let answer = post.object()?;
                let code: Value = answer.field("status").await?;
                if code == 200 {
                    return Ok(None);
                }
                let text: String = me
                    .function(&format!("{HERE}_read_error_text_limited"), [answer])
                    .await?;
                let (code, text) = (str_of(&code), first_letters(&text, 200));
                tracing::warn!("[Slack] response_url POST returned {code}: {text}");
                Step::Ok(Some(format!("response_url POST returned {code}")))
            };
            let done = read.await;
            if let Some(problem) = post.leave(done).await? {
                return Ok(problem);
            }
            *count += 1;
        }
        Step::Ok(String::new())
    };
    let done = work.await;
    scope.leave(done).await
}

/// Sends the parts so that only one person sees them.
async fn to_person(
    me: &Live<'_>,
    chat: &Value,
    context: &Map<String, Value>,
    parts: &[Value],
    count: &mut usize,
) -> Step<String> {
    let Some(user) = context.get("user_id").filter(|user| is_true(user)) else {
        return Ok("no user_id in slash context for postEphemeral".to_owned());
    };
    // The bot of another workspace cannot write to this person.
    let team = context.get("team_id").filter(|team| is_true(team));
    if let Some(team) = team
        && !me
            .call::<bool>("_team_clients.__contains__", [team])
            .await?
    {
        let team = str_of(team);
        tracing::warn!("[Slack] no client for workspace {team}; slash reply not sent");
        return Ok(format!("no Slack client for workspace {team}"));
    }
    let client = me
        .part_of_named("_get_client", [chat], json!({"team_id": team}))
        .await?;
    for part in parts {
        let named = json!({"channel": chat, "user": user, "text": part});
        let answer = client.make_named("chat_postEphemeral", (), named).await?;
        let answer: Map<String, Value> = me
            .function(&format!("{HERE}_slack_response_payload"), [answer])
            .await?;
        if !answer.get("ok").is_some_and(is_true) {
            let problem = if answer.is_empty() {
                "unexpected_response"
            } else {
                "unknown_error"
            };
            let problem = answer
                .get("error")
                .map_or_else(|| problem.to_owned(), str_of);
            return Ok(format!("chat.postEphemeral failed: {problem}"));
        }
        *count += 1;
    }
    Ok(String::new())
}

async fn private_notice(me: &Live<'_>) -> Step<Value> {
    if let Some(refusal) = blocked(me, "outbound generic ephemeral notice to").await? {
        return Ok(refusal);
    }
    let chat: Value = me.given("chat_id").field("").await?;
    let user: Value = me.given("user_id").field("").await?;
    if !is_true(&chat) || !is_true(&user) {
        return Ok(not_sent("chat_id and user_id are required"));
    }
    let metadata = me.given("metadata");
    let post = async {
        let text: Value = me.call("format_message", [me.given("content")]).await?;
        let thread: Value = me
            .call("_resolve_thread_ts", (me.given("reply_to"), &metadata))
            .await?;
        let mut named = json!({"channel": chat, "user": user, "text": text, "mrkdwn": true});
        if is_true(&thread) {
            named["thread_ts"] = thread;
        }
        let client = me.part_of("_client_for", (&chat, &metadata)).await?;
        let answer = client
            .part_of_named("chat_postEphemeral", (), named)
            .await?;
        let mut time: Value = answer.call("get", ["message_ts"]).await?;
        if !is_true(&time) {
            time = answer.call("get", ["ts"]).await?;
        }
        Step::Ok(sent(&time, &answer))
    };
    Ok(except(post.await)?.unwrap_or_else(|error| {
        let text = error.text();
        tracing::error!("[Slack] Ephemeral send error: {text}");
        not_sent(&text)
    }))
}

/// Shows a status in one message, which changes with each new status.
async fn status(me: &Live<'_>, content: &Value) -> Step<Value> {
    let (chat, metadata) = (me.given("chat_id"), me.given("metadata"));
    let thread: Value = me
        .call("_resolve_thread_ts", (Value::Null, &metadata))
        .await?;
    let (place, name): (Value, Value) = (
        chat.field("").await?,
        me.given("status_key").field("").await?,
    );
    let key = json!({"$tuple": [to_text(&place), text_of(Some(&thread)), to_text(&name)]});
    let known: Value = me.call("_status_message_ids.get", [&key]).await?;
    if !known.is_null() {
        let named = json!({"finalize": false, "metadata": metadata});
        let result = me
            .part_of_named("edit_message", (&chat, &known, content), named)
            .await?;
        let Tuple {
            items: (is_done, id),
        } = read::<Tuple<(bool, Value)>>(&result, &["success", "message_id"]).await?;
        if is_done {
            // Somebody can have changed the entry in between.
            if is_true(&id) && me.call::<Value>("_status_message_ids.get", [&key]).await? == known {
                me.put("_status_message_ids", &key, to_text(&id)).await?;
            }
            return Ok(json!(result));
        }
        me.call::<IgnoredAny>("_status_message_ids.pop", (&key, Value::Null))
            .await?;
    }
    let result = me
        .part_of_named("send", (&chat, content), json!({"metadata": metadata}))
        .await?;
    let Tuple {
        items: (is_done, id),
    } = read::<Tuple<(bool, Value)>>(&result, &["success", "message_id"]).await?;
    if is_done && is_true(&id) {
        let known = me.part("_status_message_ids").await?;
        let most: usize = me.field("_STATUS_MESSAGE_IDS_MAX").await?;
        if known.length().await? >= most {
            let keys: Vec<Value> = me.function("builtins:list", [&known]).await?;
            for old in keys.iter().take(most / 2) {
                known.call::<IgnoredAny>("pop", (old, Value::Null)).await?;
            }
        }
        known.put("", &key, to_text(&id)).await?;
    }
    Ok(json!(result))
}

/// Changes a message that the bot sent. Only its last form gets a layout.
async fn edit(me: &Live<'_>, content: &Value, is_last: bool) -> Step<Value> {
    if let Some(refusal) = blocked(me, "message edit in").await? {
        return Ok(refusal);
    }
    let (chat, metadata) = (me.given("chat_id"), me.given("metadata"));
    let (place, time): (Value, Value) = (
        chat.field("").await?,
        me.given("message_id").field("").await?,
    );
    let clear = async || {
        me.call::<()>("_clear_thread_status_quietly", (&chat, &metadata))
            .await
    };
    let change = async {
        let text: Value = me.call("format_message", [content]).await?;
        // Slack takes one message here, so a long text loses its end.
        let parts: Vec<Value> = me
            .call(
                "truncate_message",
                (&text, me.given("self.MAX_MESSAGE_LENGTH")),
            )
            .await?;
        let mut named =
            json!({"channel": place, "ts": time, "text": parts.first().unwrap_or(&text)});
        if is_last {
            let blocks: Value = me.call("_maybe_blocks", [content]).await?;
            if is_true(&blocks) {
                named["blocks"] = blocks;
            }
        }
        let client = Client {
            owner: me.clone(),
            method: "_client_for",
            args: json!([chat, metadata]),
            named: json!({}),
        };
        client.ask("chat_update", named, "edit").await?;
        if is_last {
            clear().await?;
        }
        Step::Ok(())
    };
    let Err(error) = except(change.await)? else {
        return Ok(new(
            RESULT,
            (),
            json!({"success": true, "message_id": time}),
        ));
    };
    if is_last {
        clear().await?;
    }
    let text = error.text();
    let (message, place) = (str_of(&time), str_of(&place));
    if me
        .function(&format!("{HERE}_is_transient_transport_error"), [&error])
        .await?
    {
        tracing::error!(
            "[Slack] transient chat.update failure on message {message} in channel {place}: {text}"
        );
        let named =
            json!({"success": false, "error": text, "retryable": true, "error_kind": "transient"});
        return Ok(new(RESULT, (), named));
    }
    // The text of the error does not say why Slack refused the change.
    let reason = reason_of(me, &error).await?;
    tracing::error!(
        "[Slack] Failed to edit message {message} in channel {place}: api_error={}: {text}",
        reason.as_deref().unwrap_or("none")
    );
    Ok(not_sent(&text))
}

/// The reason that Slack gives for an error.
async fn reason_of(me: &Live<'_>, error: &HermesError) -> Step<Option<String>> {
    let answer = me
        .other("builtins:getattr")
        .make("", (error, "response", Value::Null))
        .await?;
    let answer: Map<String, Value> = me
        .function(&format!("{HERE}_slack_response_payload"), [answer])
        .await?;
    Ok(answer
        .get("error")
        .filter(|reason| is_true(reason))
        .map(str_of))
}

async fn delete(me: &Live<'_>, chat: &Value, time: &Value) -> Step<bool> {
    if !is_connected(me).await? {
        return Ok(false);
    }
    let (place, message) = (str_of(chat), str_of(time));
    let delete = async {
        let client = me.part_of("_get_client", [chat]).await?;
        let answer = client
            .make_named("chat_delete", (), json!({"channel": chat, "ts": time}))
            .await?;
        let Some(answer) = answer else {
            return Ok(true);
        };
        if !me.function("builtins:hasattr", (&answer, "get")).await?
            || answer.call::<Value>("get", ["ok"]).await? != false
        {
            return Ok(true);
        }
        let why: Value = answer.call("get", ("error", "unknown")).await?;
        tracing::debug!(
            "[Slack] chat.delete returned ok=false for message {message} in channel {place}: {}",
            str_of(&why)
        );
        Step::Ok(false)
    };
    Ok(except(delete.await)?.unwrap_or_else(|error| {
        tracing::debug!(
            "[Slack] Failed to delete message {message} in channel {place}: {}",
            error.text()
        );
        false
    }))
}

/// Whether Slack refused only the layout of a message.
async fn is_about_blocks(error: &Live<'_>) -> Step<bool> {
    const REASONS: [&str; 3] = ["invalid_blocks", "msg_too_long", "too_many_blocks"];
    if let Some(answer) = error.child("response").await?
        && let Some(get) = answer.child("get").await?
        && get.function("builtins:callable", [&get]).await?
        && let Ok(reason) = except(get.call::<Value>("", ["error"]).await)?
        && REASONS.iter().any(|known| reason == *known)
    {
        return Ok(true);
    }
    let text: String = error.function("builtins:str", [error]).await?;
    Ok(REASONS.iter().any(|known| text.contains(known)))
}

/// Whether the network broke for a short time. A wrong certificate does not get better by itself.
async fn is_short(error: &Live<'_>) -> Step<bool> {
    if error.is_one_of(&["builtins:TimeoutError"]).await? {
        return Ok(true);
    }
    let Some(net) = error
        .other(&format!("{HERE}__dict__"))
        .make("get", ["aiohttp"])
        .await?
    else {
        return Ok(false);
    };
    let is = async |name: &str| match net.child(name).await? {
        Some(class) if class.is_one_of(&["builtins:type"]).await? => {
            net.function("builtins:isinstance", (error, class)).await
        }
        _ => Step::Ok(false),
    };
    Ok(is("ClientConnectionError").await?
        && !is("ClientSSLError").await?
        && !is("ServerFingerprintMismatch").await?)
}

/// Slack takes 12,000 letters. The buttons below the answer need some of them.
const MOST_MARKDOWN: usize = 11_500;

/// The answer as it is, when Slack itself makes its layout.
fn markdown_block(content: &str) -> Option<Vec<Value>> {
    let is_good = !strip(content).is_empty() && length(content) <= MOST_MARKDOWN;
    is_good.then(|| vec![json!({"type": "markdown", "text": content})])
}

/// The buttons by which a person says whether an answer is good.
async fn feedback(me: &Live<'_>) -> Step<Value> {
    let mut buttons = Vec::new();
    for (name, value) in [("good", "positive"), ("bad", "negative")] {
        let label = say(me, &format!("platform.slack.feedback.{name}"), json!({})).await?;
        let spoken = say(
            me,
            &format!("platform.slack.feedback.{name}_a11y"),
            json!({}),
        )
        .await?;
        buttons.push(json!({
            "text": {"type": "plain_text", "text": first_letters(&label, 75)},
            "accessibility_label": first_letters(&spoken, 75), "value": value,
        }));
    }
    let [good, bad] = &buttons[..] else {
        return Ok(Value::Null);
    };
    Ok(json!({
        "type": "context_actions",
        "elements": [{
            "type": "feedback_buttons", "action_id": "hermes_feedback", "positive_button": good,
            "negative_button": bad,
        }],
    }))
}

async fn is_on(me: &Live<'_>, name: &str) -> Step<bool> {
    me.call("_extra_flag", [name]).await
}

async fn with_feedback(me: &Live<'_>, blocks: Option<Vec<Value>>) -> Step<Option<Vec<Value>>> {
    let Some(mut blocks) = blocks else {
        return Ok(None);
    };
    if !blocks.is_empty() && blocks.len() < 50 && is_on(me, "feedback_buttons").await? {
        blocks.push(feedback(me).await?);
    }
    Ok(Some(blocks))
}

/// The layout of an answer, when the owner wants one. A message always has its text too.
async fn blocks(me: &Live<'_>, content: &str) -> Step<Option<Vec<Value>>> {
    let mut blocks = if is_on(me, "markdown_blocks").await? {
        markdown_block(content)
    } else {
        None
    };
    if blocks.is_none() {
        if !is_on(me, "rich_blocks").await? {
            return Ok(None);
        }
        blocks = kit::render(content, &mut message::format);
    }
    Ok(with_feedback(me, blocks)
        .await?
        .and_then(kit::within_limits))
}
