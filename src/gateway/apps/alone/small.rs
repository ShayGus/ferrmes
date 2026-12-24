//! `ntfy`, SMS, LINE, `SimpleX` and `BlueBubbles`.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{App, filled};
use crate::gateway::{
    commands::step::{Step, except, is_a, new},
    python::{first_letters, is_true, json_dumps, str_of, strip},
    rules::{Rule, macros::flow},
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.ntfy.adapter:_standalone_send",
        |call, chat_id: Value, message: String| {
            ntfy(
                App::of(call, "plugins.platforms.ntfy.adapter:"),
                chat_id,
                message,
            )
        }
    ),
    flow!(
        "plugins.platforms.sms.adapter:_standalone_send",
        |call, chat_id: Value, message: String| {
            sms(
                App::of(call, "plugins.platforms.sms.adapter:"),
                chat_id,
                message,
            )
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:_standalone_send",
        |call, chat_id: Value, message: Option<String>, media_files: Option<Vec<Value>>| {
            let app = App::of(call, "plugins.platforms.line.adapter:");
            let files = media_files.map_or(0, |files| files.len());
            line(app, chat_id, message.unwrap_or_default(), files)
        }
    ),
    flow!(
        "plugins.platforms.simplex.adapter:_standalone_send",
        |call, chat_id: Value, message: Value| {
            simplex(
                App::of(call, "plugins.platforms.simplex.adapter:"),
                chat_id,
                message,
            )
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:_standalone_send",
        |call, chat_id: Value, message: Value| {
            bluebubbles(
                App::of(call, "plugins.platforms.bluebubbles.adapter:"),
                chat_id,
                message,
            )
        }
    ),
];

async fn ntfy(app: App<'_>, chat: Value, message: String) -> Step<Value> {
    if !app.own("HTTPX_AVAILABLE").is_true().await? {
        let text = "ntfy standalone send: httpx not installed";
        return app.problem(text).await;
    }
    let extra = app.extra().await?;
    let server: String = app.own("_server_url").call("", [&extra.all]).await?;
    let mut topic = Some(chat).filter(is_true);
    for (setting, name) in [
        ("publish_topic", "NTFY_PUBLISH_TOPIC"),
        ("topic", "NTFY_TOPIC"),
    ] {
        if topic.is_none() {
            topic = extra.get(setting).await?;
        }
        if topic.is_none() {
            let word = app.word(name).await?;
            topic = Some(Value::from(strip(&word))).filter(is_true);
        }
    }
    let Some(topic) = topic else {
        let text = "ntfy standalone send: NTFY_TOPIC not configured";
        return app.problem(text).await;
    };
    let key = app
        .own("_extra_or_secret")
        .make("", (&extra.all, "token", "NTFY_TOKEN"))
        .await?;
    let wish = strip(&app.word("NTFY_MARKDOWN").await?).to_lowercase();
    let is_markdown = extra.get("markdown").await?.is_some() || {
        let words = app.own("_MARKDOWN_TRUTHY");
        words.call::<bool>("__contains__", [wish]).await?
    };
    let head = app
        .own("_publish_headers")
        .part_of_named("", (key, is_markdown), json!({"auth_first": false}))
        .await?;
    let named = json!({"context": "ntfy standalone"});
    let cut = app.own("_truncate_body");
    let body = cut.part_of_named("", [message], named).await?;
    let work = async {
        let make = app.own("httpx.AsyncClient");
        let client = make.open("", (), json!({"timeout": 15.0})).await?;
        let address = [format!("{server}/{}", str_of(&topic))];
        let named = json!({"content": body, "headers": head});
        let answer = match client.object() {
            Ok(it) => it.part_of_named("post", address, named).await,
            Err(error) => Err(error),
        };
        let answer = client.leave(answer).await?;
        let status: i64 = answer.field("status_code").await?;
        if status >= 300 {
            let text: String = answer.field("text").await?;
            let text = first_letters(&text, 200);
            return app.problem(&format!("ntfy HTTP {status}: {text}")).await;
        }
        let id: Value = app.own("_response_message_id").call("", [answer]).await?;
        Ok(json!({"success": true, "platform": "ntfy", "chat_id": topic, "message_id": id}))
    };
    match except(work.await)? {
        Ok(sent) => Ok(sent),
        Err(error) => {
            let proxy = app.proxy_for(&[&server], None).await?;
            let text = app.text_of(&error, proxy).await?;
            app.problem(&format!("ntfy standalone send failed: {text}"))
                .await
        }
    }
}

async fn sms(app: App<'_>, chat: Value, message: String) -> Step<Value> {
    // The key goes from Python to Python.
    let key = match app.field("api_key").await? {
        Some(key) => Some(key),
        None => app.secret("TWILIO_AUTH_TOKEN").await?,
    };
    let key = match key {
        Some(key) => {
            let key = app
                .settings
                .other("builtins:str")
                .part_of("", [key])
                .await?;
            filled(Some(key.part_of("strip", ()).await?)).await?
        }
        None => None,
    };
    if !app.own("AIOHTTP_AVAILABLE").is_true().await? {
        let text = "aiohttp not installed. Run: pip install aiohttp";
        return app.problem(text).await;
    }
    let account = app.secret("TWILIO_ACCOUNT_SID").await?;
    let from = app.secret("TWILIO_PHONE_NUMBER").await?;
    let (Some(account), Some(key), Some(from)) = (account, key, from) else {
        let text = "SMS not configured (TWILIO_ACCOUNT_SID, TWILIO_AUTH_TOKEN, TWILIO_PHONE_NUMBER required)";
        return app.problem(text).await;
    };
    let proxy = app.proxy().await?;
    let work = async {
        let (all, one) = app.with_proxy(&proxy).await?;
        let place = app.own("_messages_endpoint");
        let place = place.part_of("", (account, key)).await?;
        let session = app.own("_new_session").open("", (), all).await?;
        let post = async {
            let text: String = app
                .own("_strip_markdown_for_sms")
                .call("", [message])
                .await?;
            let form = app
                .own("_twilio_form")
                .part_of("", (from, &chat, text))
                .await?;
            let mut named = one;
            named["data"] = json!(form);
            named["headers"] = json!(place.item(1).await?);
            let address = [place.item(0).await?];
            let scope = session.object()?.open("post", address, named).await?;
            let read = async {
                let answer = scope.object()?;
                let body = answer.part_of("json", ()).await?;
                let status: i64 = answer.field("status").await?;
                if status >= 400 {
                    let all: String = body.function("builtins:str", [&body]).await?;
                    let text: Value = body.call("get", ("message", all)).await?;
                    let text = format!("Twilio API error ({status}): {}", str_of(&text));
                    return app.problem(&text).await;
                }
                let id: Value = body.call("get", ("sid", "")).await?;
                Ok(json!({"success": true, "platform": "sms", "chat_id": chat, "message_id": id}))
            };
            let done = read.await;
            scope.leave(done).await
        };
        let done = post.await;
        session.leave(done).await
    };
    match except(work.await)? {
        Ok(sent) => Ok(sent),
        Err(error) => {
            let text = app.text_of(&error, proxy).await?;
            app.problem(&format!("SMS send failed: {text}")).await
        }
    }
}

async fn line(app: App<'_>, chat: Value, message: String, files: usize) -> Step<Value> {
    let keys = app.own("_credentials").part_of("", [&app.settings]).await?;
    let (Some(key), true) = (filled(keys.item(0).await?).await?, is_true(&chat)) else {
        let text = "LINE standalone send: missing token or chat_id";
        return app.problem(text).await;
    };
    let one = |text: Value| app.own("_text_message").call::<Value>("", [text]);
    let mut messages: Vec<Value> = app.own("_text_messages").call("", [message]).await?;
    if messages.is_empty() {
        messages.push(one("".into()).await?);
    }
    if files > 0 {
        let key = "platform.line.standalone.attachments_not_deliverable";
        let named = json!({"count": files.to_string()});
        messages.push(one(app.own("t").call_named("", [key], named).await?).await?);
        let most: usize = app.own("LINE_MAX_MESSAGES_PER_CALL").field("").await?;
        messages.truncate(most);
    }
    let work = async {
        let client = app.own("_LineClient").part_of("", [key]).await?;
        client.call::<IgnoredAny>("push", (chat, messages)).await
    };
    match except(work.await)? {
        Ok(_) => Ok(json!({"success": true, "message_id": null})),
        Err(error) => {
            let address: String = app.own("LINE_PUSH_URL").field("").await?;
            let trusts = app.trusts().await?;
            let proxy = app.proxy_for(&[&address], Some(&trusts)).await?;
            app.problem(&app.text_of(&error, proxy).await?).await
        }
    }
}

async fn simplex(app: App<'_>, chat: Value, message: Value) -> Step<Value> {
    let load = app.settings.other("importlib:import_module");
    let library = match load.part_of("", ["websockets"]).await {
        Ok(library) => library,
        Err(error) if is_a(&load, &error, &["builtins:ImportError"]).await? => {
            let text = "websockets not installed. Run: pip install websockets";
            return app.problem(text).await;
        }
        Err(error) => return Err(error),
    };
    let extra = app.extra().await?;
    let address = match app.word("SIMPLEX_WS_URL").await? {
        word if word.is_empty() => str_of(&extra.or("ws_url", "ws://127.0.0.1:5225").await?),
        word => word,
    };
    if address.is_empty() {
        let text = "SimpleX standalone send: SIMPLEX_WS_URL is required";
        return app.problem(text).await;
    }
    let work = async {
        let content = json!([{"msgContent": {"type": "text", "text": message}}]);
        let command: String = app.own("_send_cmd").call("", (&chat, content)).await?;
        let number = format!("hermes-snd-{}", app.milliseconds().await?);
        let order = json!({"corrId": number, "cmd": command});
        let order = json_dumps(&order).unwrap_or_default();
        let limits = json!({"open_timeout": 10, "close_timeout": 5});
        let line = library.open("connect", [&address], limits).await?;
        let talk = async {
            line.object()?.call::<IgnoredAny>("send", [order]).await?;
            // The program needs a moment for the order before the line closes.
            app.own("asyncio.sleep").call::<IgnoredAny>("", [0.5]).await
        };
        let done = talk.await;
        line.leave(done).await
    };
    match except(work.await)? {
        Ok(_) => Ok(json!({"success": true, "platform": "simplex", "chat_id": chat})),
        Err(error) => {
            let proxy = app.proxy_for(&[&address], None).await?;
            let text = app.text_of(&error, proxy).await?;
            app.problem(&format!("SimpleX send failed: {text}")).await
        }
    }
}

/// Makes a bot for one message.
async fn bluebubbles(app: App<'_>, chat: Value, message: Value) -> Step<Value> {
    if !app
        .own("check_bluebubbles_requirements")
        .call("", ())
        .await?
    {
        let text = "BlueBubbles requirements not met (need aiohttp + httpx).";
        return app.problem(text).await;
    }
    let extra = app.extra().await?;
    let work = async {
        let settings = json!({"extra": new("builtins:dict", [&extra.all], json!({}))});
        let settings = new(&format!("{}PlatformConfig", app.here), (), settings);
        let bot = app
            .own("BlueBubblesAdapter")
            .part_of("", [settings])
            .await?;
        if !bot.call("connect", ()).await? {
            let text = "BlueBubbles: failed to connect to server";
            return app.problem(text).await;
        }
        let sent = bot.part_of("send", (&chat, message)).await;
        bot.call::<IgnoredAny>("disconnect", ()).await?;
        let sent = sent?;
        if !sent.part("success").await?.is_true().await? {
            let text = str_of(&sent.field("error").await?);
            let text = format!("BlueBubbles send failed: {text}");
            return app.problem(&text).await;
        }
        let id: Value = sent.field("message_id").await?;
        Ok(json!({"success": true, "platform": "bluebubbles", "chat_id": chat, "message_id": id}))
    };
    match except(work.await)? {
        Ok(sent) => Ok(sent),
        Err(error) => {
            let address = extra.get("server_url").await?;
            let find = app.base("env_proxy_for_redaction");
            let proxy: Value = find.call("", [address]).await?;
            let text = app.text_of(&error, proxy).await?;
            tracing::debug!("BlueBubbles standalone send failed: {text}");
            app.problem(&format!("BlueBubbles send failed: {text}"))
                .await
        }
    }
}
