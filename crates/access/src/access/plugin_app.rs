//! Connects the chat app of a plugin with the gateway. The plugin only moves messages, and the gateway decides
//! everything else. It is `gateway/platforms/plugin.py` of Hermes.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    adapters::text,
    ask::{Done, must},
    dictionary::field,
};
use crate::rules::{
    HermesError, Rule,
    live::Live,
    values::{Record, Truth, Tuple, is_true},
};

const MODULE: &str = "gateway.platforms.plugin:Outbound";
const DISPATCH: &str = "gateway.platforms.plugin:PluginAdapter.connect.<locals>.dispatch";
const REPORT: &str = "gateway.platforms.plugin:PluginAdapter.connect.<locals>.report_failure";

/// A function of the module.
macro_rules! app {
    ($name:literal, |$near:ident, $call:ident| $work:expr) => {
        function!(concat!("gateway.platforms.plugin:", $name), &[], |$call| {
            let $near = Live::name(&$call, MODULE);
            $work.map(|done| json!(done))
        })
    };
}

/// A method that sends a file. The name of the argument with the file is not the same in each one.
macro_rules! send_file {
    ($name:literal, $file:literal, $kind:literal) => {
        function!(concat!("gateway.platforms.plugin:", $name), &[], |call| {
            let near = Live::name(&call, MODULE);
            let (file, name): (Value, Value) =
                (call.get($file)?, call.get("file_name").unwrap_or_default());
            let message = Message {
                chat: call.get("chat_id")?,
                text: call.get("caption")?,
                answers: call.get("reply_to")?,
                data: call.get("metadata")?,
            };
            async {
                let class = "gateway.platforms.plugin:Media";
                let file = near.made_by(class, ($kind, file, name)).await?;
                message.send(&near, file).await
            }
            .await
            .map(|done| json!(done))
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.platform_adapter:AdapterFactory.__call__",
        &[],
        |call| async {
            let factory = Live::argument(&call, "self");
            let settings = factory.given("config");
            let Truth(has_cards) = factory.field("cards").await?;
            let class = if has_cards {
                "gateway.platforms.plugin:CardAdapter"
            } else {
                "gateway.platforms.plugin:PluginAdapter"
            };
            let name: Value = factory.field("name").await?;
            let app = factory.made_by("gateway.config:Platform", [name]).await?;
            let transport = factory.make("create", [&settings]).await?;
            let adapter = factory.other(class);
            let adapter = adapter.make("", (&settings, app, transport)).await?;
            Ok::<_, HermesError>(json!(adapter))
        }
        .await
    ),
    app!("PluginAdapter.__init__", |near, _call| async {
        let this = near.given("self");
        let class = near.other("gateway.platforms.plugin:PluginAdapter");
        let above = near.other("builtins:super").part_of("", (class, &this));
        let args = (near.given("config"), near.given("platform"));
        above.await?.run("__init__", args).await?;
        this.set("transport", near.given("transport")).await?;
        this.set("_connection", Value::Null).await
    }
    .await),
    app!("PluginAdapter.connect", |near, call| {
        let is_again: Value = call.get("is_reconnect")?;
        connect(&near.given("self"), &is_again).await
    }),
    function!(DISPATCH, &[], |call| async {
        let this = Live::argument(&call, "self");
        if !is_open(&this, &Live::argument(&call, "connection")).await? {
            let text = "This platform connection has closed";
            return Err(HermesError::new("builtins:RuntimeError", text));
        }
        let message = Live::argument(&call, "message");
        this.call::<Value>("receive", (message,)).await
    }
    .await),
    function!(REPORT, &[], |call| {
        let (reason, may_retry): (Value, Value) = (call.get("reason")?, call.get("retryable")?);
        async {
            let this = Live::argument(&call, "self");
            if !is_open(&this, &Live::argument(&call, "connection")).await? {
                return Ok(());
            }
            this.set("_connection", &Value::Null).await?;
            let named = json!({"retryable": may_retry});
            let args = ("listener_failed", reason);
            this.call_named::<Value>("_set_fatal_error", args, named)
                .await?;
            this.call::<Value>("_notify_fatal_error", ()).await?;
            Ok(())
        }
        .await
    }),
    app!("PluginAdapter.disconnect", |near, _call| async {
        let this = near.given("self");
        this.set("_connection", &Value::Null).await?;
        let end = this.call::<Value>("transport.disconnect", ()).await;
        this.call::<Value>("_mark_disconnected", ()).await?;
        end.map(drop)
    }
    .await),
    app!("PluginAdapter.receive", |near, call| {
        let message: Record<Inbound> = call.get("message")?;
        receive(&near.given("self"), message.fields).await
    }),
    app!("PluginAdapter.get_chat_info", |near, call| {
        let chat: Value = call.get("chat_id")?;
        async {
            let app = near.given("self").part("transport").await?;
            let info = must(app.make("get_chat_info", (chat,)).await?)?;
            let name: Value = info.field("name").await?;
            let kind: Value = info.field("kind").await?;
            Ok(json!({"name": name, "type": kind}))
        }
        .await
    }),
    app!("PluginAdapter._deliver", |near, call| {
        let message = Message {
            chat: call.get("chat_id")?,
            text: call.get("text")?,
            answers: call.get("reply_to")?,
            data: call.get("metadata")?,
        };
        message.send(&near, Live::optional(&call, "payload")).await
    }),
    app!("PluginAdapter.send", |near, call| {
        let message = Message {
            chat: call.get("chat_id")?,
            text: call.get("content")?,
            answers: call.get("reply_to")?,
            data: call.get("metadata")?,
        };
        message.send(&near, None).await
    }),
    send_file!("PluginAdapter.send_image", "image_url", "image_url"),
    send_file!(
        "PluginAdapter.send_animation",
        "animation_url",
        "animation_url"
    ),
    send_file!("PluginAdapter.send_document", "file_path", "document"),
    send_file!("PluginAdapter.send_image_file", "image_path", "image"),
    send_file!("PluginAdapter.send_video", "video_path", "video"),
    send_file!("PluginAdapter.send_voice", "audio_path", "voice"),
    app!("CardAdapter._send_exec_approval_prompt", |near, _call| {
        async {
            let question = near.given("prompt");
            let session: Value = question.field("session_key").await?;
            let id: Value = question.field("request_id").await?;
            let actions = near.made_by("builtins:tuple", (question.part("actions").await?,));
            let card = "gateway.platforms.plugin:ApprovalCard";
            let card = near.made_by(card, (session, id, actions.await?)).await?;
            let message = Message {
                chat: question.field("chat_id").await?,
                text: question.field("text").await?,
                answers: Value::Null,
                data: question.field("metadata").await?,
            };
            message.send(&near, card).await
        }
        .await
    }),
    app!("CardAdapter.send_clarify", |near, call| {
        let message = Message {
            chat: call.get("chat_id")?,
            text: call.get("question")?,
            answers: Value::Null,
            data: call.get("metadata")?,
        };
        let choices: Value = call.get("choices")?;
        let (id, session): (Value, Value) = (call.get("clarify_id")?, call.get("session_key")?);
        ask(&near, message, &choices, &id, &session).await
    }),
];

/// A message from the app of a plugin.
#[derive(Deserialize)]
struct Inbound {
    chat_id: Value,
    user_id: Value,
    text: Value,
    message_id: Value,
    thread_id: Value,
    chat_type: Value,
    chat_name: Value,
    user_name: Value,
    is_bot: Value,
    reply_to: Value,
    media: Tuple<Vec<Record<Attachment>>>,
    kind: Value,
}

#[derive(Deserialize)]
struct Attachment {
    path: Value,
    mime_type: Value,
    text_inlined: Value,
}

/// Whether the connection is still the one that the app has now.
async fn is_open(this: &Live<'_>, connection: &Live<'_>) -> Done<bool> {
    match this.child("_connection").await? {
        Some(now) => now.same(connection).await,
        None => Ok(false),
    }
}

/// Starts the app. An old connection cannot bring messages any more after a new start.
async fn connect(this: &Live<'_>, is_again: &Value) -> Done<bool> {
    let connection = must(this.made_by("builtins:object", ()).await?)?;
    this.set("_connection", json!(connection)).await?;
    let known = json!({"self": this, "connection": connection});
    let dispatch = this.callback(DISPATCH, known.clone(), &["message"]).await?;
    let report = this.callback(REPORT, known, &["reason"]).await?;
    let start = async {
        let named = json!({"report_failure": report, "is_reconnect": is_again});
        let start = this.call_named("transport.connect", (dispatch,), named);
        let Truth(has_started) = start.await?;
        Ok(has_started)
    };
    let started = start.await;
    let has_started = matches!(started, Ok(true));
    let done = match started {
        Ok(true) if is_open(this, &connection).await? => {
            this.call::<Value>("_mark_connected", ()).await?;
            Ok(true)
        }
        Ok(_) => Ok(false),
        Err(error) => Err(error),
    };
    if !has_started && is_open(this, &connection).await? {
        this.set("_connection", &Value::Null).await?;
        this.call::<Value>("_mark_disconnected", ()).await?;
    }
    done
}

/// Gives a message of the app to the gateway, which decides who may write.
async fn receive(this: &Live<'_>, message: Inbound) -> Done<()> {
    let named = json!({
        "chat_id": message.chat_id, "chat_name": message.chat_name, "chat_type": message.chat_type,
        "user_id": &message.user_id, "user_name": &message.user_name, "is_bot": message.is_bot,
        "thread_id": message.thread_id, "message_id": &message.message_id,
    });
    let source = this.make_named("build_source", (), named).await?;
    let kind = "gateway.platforms.plugin:MessageType";
    let kind = this.made_by(kind, (message.kind,)).await?;
    let files = message.media.items.into_iter().map(|file| file.fields);
    let mut lists = (Vec::new(), Vec::new(), Vec::new());
    for file in files {
        lists.0.push(file.path);
        lists.1.push(file.mime_type);
        lists.2.push(file.text_inlined);
    }
    let named = json!({
        "text": message.text, "source": source, "message_type": kind,
        "message_id": message.message_id, "reply_to_message_id": message.reply_to,
        "user_id": message.user_id, "user_name": message.user_name,
        "media_urls": lists.0, "media_types": lists.1, "media_text_inlined": lists.2,
    });
    let event = this.other("gateway.platforms.plugin:MessageEvent");
    let event = event.make_named("", (), named).await?;
    this.call::<Value>("handle_message", (event,)).await?;
    Ok(())
}

/// A message for the app.
struct Message {
    chat: Value,
    text: Value,
    /// The message that it answers.
    answers: Value,
    data: Value,
}

impl Message {
    async fn send<'a>(self, near: &Live<'a>, extra: Option<Live<'a>>) -> Done<Option<Live<'a>>> {
        let thread = match field(&self.data, "thread_id") {
            Some(thread) => Some(text(near, thread).await?),
            None => None,
        };
        let words = Some(self.text).filter(is_true);
        let words = words.unwrap_or_else(|| "".into());
        let args = (self.chat, words, self.answers, thread, extra);
        let message = near.made_by(MODULE, args).await?;
        let app = near.given("self").part("transport").await?;
        let receipt = must(app.make("send", (message,)).await?)?;
        let wait: Value = receipt.field("retry_after").await?;
        let named = json!({
            "success": receipt.field::<Value>("success").await?,
            "message_id": receipt.field::<Value>("message_id").await?,
            "error": receipt.field::<Value>("error").await?,
            "retryable": !wait.is_null(),
            "retry_after": wait,
        });
        let result = near.other("gateway.platforms.plugin:SendResult");
        result.make_named("", (), named).await
    }
}

/// Asks the person with buttons. The question can have its answer already, and then no button must appear.
async fn ask<'a>(
    near: &Live<'a>,
    message: Message,
    choices: &Value,
    id: &Value,
    session: &Value,
) -> Done<Option<Live<'a>>> {
    if !is_true(choices) {
        let normal = near.other("gateway.platforms.base:BasePlatformAdapter.send_clarify");
        let args = json!([
            near.given("self"),
            message.chat,
            message.text,
            choices,
            id,
            session,
            message.data,
        ]);
        return normal.make("", args).await;
    }
    let open = near.made_by("gateway.platforms.plugin:get_pending", (id,));
    let open = match open.await? {
        Some(open) if open.field::<Value>("session_key").await? == *session => open,
        _ => {
            let result = near.other("gateway.platforms.plugin:SendResult");
            let error = "Clarification is no longer pending";
            return result
                .make_named("", (), json!({"success": false, "error": error}))
                .await;
        }
    };
    let choices = near.made_by("builtins:tuple", (choices,)).await?;
    let has_many: Value = open.field("multi_select").await?;
    let card = "gateway.platforms.plugin:ClarifyCard";
    let card = near.made_by(card, (session, id, choices, has_many)).await?;
    message.send(near, card).await
}
