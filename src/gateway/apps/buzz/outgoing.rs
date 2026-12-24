//! The messages of the bot: texts, changes, signs and files.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{
    answers::{json_or, problem, receipt_of},
    app,
    channels::{memory_of, note, note_seen, start_of},
    names::quiet,
    orders::{Printed, order, printed},
    settings::at_home,
};
use crate::gateway::{
    apps::kit::{failed, sent, text_of},
    commands::step::Step,
    python::{NoValue, first_letters, is_true, parse, str_of},
    rules::{
        Rule,
        live::Live,
        values::{AnyPath, HermesPath, Plain, Tuple},
    },
};

/// The methods that send a file of this computer: `plugins.platforms.buzz.adapter:BuzzAdapter.send_document` of Hermes,
/// `plugins.platforms.buzz.adapter:BuzzAdapter.send_video` of Hermes and
/// `plugins.platforms.buzz.adapter:BuzzAdapter.send_voice` of Hermes.
macro_rules! file {
    ($name:literal, $path:ident) => {
        app!($name, |bot, chat_id: Value, $path: AnyPath, caption: Value, reply_to: Value, metadata: Value| async {
            let named = json!({"caption": caption, "reply_to": reply_to, "metadata": metadata});
            send_file(bot, chat_id, $path.0, named).await
        })
    };
}

/// The ids of people, or none.
type People = Option<Vec<String>>;

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!(
        "_run_message_send",
        |bot, args: Vec<Value>, content: String, mention_pubkeys: People| async {
            let done = give(bot, &args, &content, mention_pubkeys.unwrap_or_default()).await?;
            Ok(Tuple {
                items: (done.code, done.text, done.errors),
            })
        }
    ),
    app!("send", |bot,
                  chat_id: Value,
                  content: String,
                  reply_to: Value,
                  metadata: Option<Plain>| async {
        if content.is_empty() {
            return Ok(failed("Empty message"));
        }
        let chat = str_of(&chat_id);
        let about = metadata.unwrap_or_default().0;
        let field = |name| about.get(name).filter(|id| is_true(id)).cloned();
        let answers = field("thread_id")
            .or_else(|| field("reply_to_message_id"))
            .unwrap_or(reply_to);
        let mut args = vec![
            json!("messages"),
            json!("send"),
            json!("--channel"),
            json!(chat),
        ];
        args.extend([json!("--content"), json!("-")]);
        args.extend(answer_to(bot, answers).await?);
        let people: Vec<String> = bot
            .call("_mention_pubkeys_for", (&chat_id, &content))
            .await?;
        let done: Value = bot
            .call("_run_message_send", (&args, &content, people))
            .await?;
        let done = printed(done)?;
        let result = result(bot, &chat, &done, None).await?;
        if let Some(id) = result["named"].get("message_id") {
            // An answer to this message finds it, even when it never comes back from the server.
            let me: Value = bot.field("_self_pubkey").await?;
            if let Some(state) = memory_of(bot, &chat).await? {
                note(&state, &json!({"id": id, "pubkey": me, "content": content})).await?;
            }
        }
        Ok(result)
    }),
    app!("_reply_args", |bot, anchor: Value| async {
        answer_to(bot, anchor).await
    }),
    app!(
        "_send_result",
        |bot,
         chat_id: Value,
         code: i64,
         out: String,
         err: Option<String>,
         redact_path: Option<AnyPath>| async {
            let done = Printed {
                code,
                text: out,
                errors: err.unwrap_or_default(),
            };
            let file = redact_path.map(|AnyPath(path)| path);
            result(bot, &str_of(&chat_id), &done, file.as_deref()).await
        }
    ),
    // Buzz cannot show that somebody writes.
    app!("send_typing", |_bot| async { Ok(()) }),
    app!("send_reaction", |bot,
                           chat_id: Value,
                           message_id: Value,
                           emoji: Value| async {
        if !is_true(&emoji) || !is_true(&message_id) || !bot.is_on("cli_path").await? {
            return Ok(false);
        }
        let id = str_of(&message_id);
        let done = order(
            bot,
            json!(["reactions", "add", "--event", id, "--emoji", emoji]),
        )
        .await?;
        if done.code != 0 {
            let problem = problem(bot, &done.errors, done.code, None).await?;
            let (id, chat) = (first_letters(&id, 12), str_of(&chat_id));
            tracing::debug!("Buzz: reaction add failed for message {id} in {chat} — {problem}");
        }
        Ok(done.code == 0)
    }),
    app!("edit_message", |bot,
                          chat_id: Value,
                          message_id: Value,
                          content: Value| async {
        change(bot, &str_of(&chat_id), &message_id, &content).await
    }),
    app!(
        "delete_message",
        |bot, chat_id: Value, message_id: Value| async {
            if !is_true(&message_id) {
                return Ok(false);
            }
            let done = order(
                bot,
                json!(["messages", "delete", "--event", str_of(&message_id)]),
            )
            .await?;
            if done.code != 0 {
                return Ok(false);
            }
            let answer = match parse(if done.text.is_empty() {
                "{}"
            } else {
                &done.text
            }) {
                Ok(answer) => answer,
                Err(NoValue::Broken) => return Ok(true),
                Err(NoValue::OnlyPython) => json_or(bot, &done.text, json!({})).await?,
            };
            is_taken(bot, &str_of(&chat_id), &answer).await
        }
    ),
    app!("send_image", |bot,
                        chat_id: Value,
                        image_url: String,
                        caption: Value,
                        reply_to: Value,
                        metadata: Value| async {
        if !["http://", "https://"]
            .iter()
            .any(|start| image_url.starts_with(start))
        {
            let path = at_home(bot, Path::new(&image_url)).await?;
            if path.is_file() {
                let named = json!({
                    "caption": caption, "reply_to": reply_to, "metadata": metadata, "probe": false,
                });
                return send_file(bot, chat_id, path, named).await;
            }
        }
        // Buzz makes a link of an address, and the person can open it.
        let text = if is_true(&caption) {
            format!("{}\n{image_url}", str_of(&caption))
        } else {
            image_url
        };
        bot.call_named(
            "send",
            (chat_id, text),
            json!({"reply_to": reply_to, "metadata": metadata}),
        )
        .await
    }),
    app!(
        "_send_file_attachment",
        |bot,
         chat_id: Value,
         file_path: AnyPath,
         caption: Value,
         reply_to: Value,
         metadata: Option<Plain>,
         probe: bool| async {
            let path = at_home(bot, &file_path.0).await?;
            if probe && !path.is_file() {
                // The chat must not see where a file of this computer is.
                return Ok(failed("Media file not found"));
            }
            let chat = str_of(&chat_id);
            let mut args = vec![
                json!("messages"),
                json!("send"),
                json!("--channel"),
                json!(chat),
            ];
            args.extend([json!("--file"), json!(path), json!("--content"), json!("-")]);
            let thread = metadata.as_ref().and_then(|about| about.0.get("thread_id"));
            let thread = thread.filter(|id| is_true(id)).cloned();
            args.extend(answer_to(bot, thread.unwrap_or(reply_to)).await?);
            let text = text_of(Some(&caption));
            let done = printed(bot.call("_run_message_send", (&args, text)).await?)?;
            result(bot, &chat, &done, Some(&path)).await
        }
    ),
    app!(
        "send_image_file",
        |bot,
         chat_id: Value,
         image_path: String,
         caption: Value,
         reply_to: Value,
         metadata: Value,
         kwargs: Map<String, Value>| async {
            let path = at_home(bot, Path::new(&image_path)).await?;
            if path.is_file() {
                let named = json!({"caption": caption, "reply_to": reply_to, "metadata": metadata, "probe": false});
                return send_file(bot, chat_id, path, named).await;
            }
            // The usual answer about a file that is not there does not say its path.
            let mut named = json!({
                "chat_id": chat_id, "image_path": image_path, "caption": caption, "reply_to": reply_to,
                "metadata": metadata,
            });
            if let Some(named) = named.as_object_mut() {
                named.extend(kwargs);
            }
            let send = bot.other("gateway.platforms.base:BasePlatformAdapter.send_image_file");
            send.call_named("", [bot], named).await
        }
    ),
    file!("send_document", file_path),
    file!("send_video", video_path),
    file!("send_voice", audio_path),
    app!("get_chat_info", |bot, chat_id: Value| async {
        let chat = str_of(&chat_id);
        let state = memory_of(bot, &chat).await?;
        let mut name: Value = bot.call("_channel_names.get", [&chat]).await?;
        if name.is_null() && bot.is_on("cli_path").await? {
            let args = json!(["channels", "get", "--channel", chat]);
            let Plain(about) = bot.call("_cli_json", (args, json!({}))).await?;
            if let Some(known) = about.get("name").filter(|name| is_true(name)) {
                name = json!(str_of(known));
                bot.put("_channel_names", &chat, &name).await?;
            }
        }
        let kind = match state {
            Some(state) if state.is_true().await? => {
                state.call("__getitem__", ["chat_type"]).await?
            }
            _ => json!("group"),
        };
        let name = if is_true(&name) { name } else { json!(chat) };
        Ok(json!({"name": name, "type": kind, "chat_id": chat}))
    }),
];

/// Gives a message to the program. When the program refuses the people whom the message calls, the message still goes out:
/// first without the marks for these people, then with a sign behind the `@` that nobody sees, and then with the mark for
/// the bot itself, which makes all other names only words.
async fn give(bot: &Live<'_>, args: &[Value], text: &str, people: Vec<String>) -> Step<Printed> {
    let send = async |more: Vec<Value>, text: &str| {
        let args: Vec<&Value> = args.iter().chain(&more).collect();
        printed(
            bot.call_named("_run_cli", [args], json!({"input_text": text}))
                .await?,
        )
    };
    let marks: Vec<_> = people
        .into_iter()
        .flat_map(|id| [json!("--mention"), json!(id)])
        .collect();
    let has_marks = !marks.is_empty();
    let mut done = send(marks, text).await?;
    if done.code != 0 && has_marks && done.errors.contains("not channel members") {
        done = send(vec![], text).await?;
    }
    if done.code == 0 {
        return Ok(done);
    }
    if let Some(quiet) = quiet(text, &done.errors) {
        tracing::info!("Buzz: retrying message after unresolved presentation-mention preflight");
        done = send(vec![], &quiet).await?;
    }
    if done.code != 0
        && done
            .errors
            .contains("does not match a current channel member")
    {
        let me: Option<Value> = bot.known_field("_self_pubkey").await?;
        if let Some(me) = me.filter(is_true) {
            done = send(vec![json!("--mention"), me], text).await?;
        }
    }
    Ok(done)
}

/// The arguments for an answer to an event. They are empty when the settings want no threads.
async fn answer_to(bot: &Live<'_>, event: Value) -> Step<Vec<Value>> {
    let event = start_of(bot, event).await?;
    if !is_true(&event) || bot.field::<Value>("_reply_to_mode").await? == "off" {
        return Ok(Vec::new());
    }
    Ok(vec![json!("--reply-to"), json!(str_of(&event))])
}

/// What happened to a message. The number 2 of the program means that the server could not be reached.
async fn result(bot: &Live<'_>, chat: &str, done: &Printed, file: Option<&Path>) -> Step<Value> {
    if done.code != 0 {
        let error = problem(bot, &done.errors, done.code, file).await?;
        return Ok(sent(
            &json!({"success": false, "error": error, "retryable": done.code == 2}),
        ));
    }
    match receipt_of(bot, &done.text).await? {
        Ok(id) => {
            note_seen(bot, chat, &id).await?;
            Ok(sent(&json!({"success": true, "message_id": id})))
        }
        Err(problem) => Ok(failed(problem)),
    }
}

/// Whether the server took a change. The change is an event too, and the bot must not read it as news.
async fn is_taken(bot: &Live<'_>, chat: &str, answer: &Value) -> Step<bool> {
    if let Some(id) = answer.get("event_id").filter(|id| is_true(id)) {
        note_seen(bot, chat, &str_of(id)).await?;
    }
    Ok(answer.get("accepted").is_none_or(is_true))
}

/// Gives a message a new text. The answer keeps the first id of the message, because everybody still uses that one.
async fn change(bot: &Live<'_>, chat: &str, message: &Value, text: &Value) -> Step<Value> {
    if !is_true(message) {
        return Ok(failed("Buzz edit needs a message id"));
    }
    if !is_true(text) {
        return Ok(failed("Empty message"));
    }
    let id = str_of(message);
    // Only here the program takes the text as an argument. With `=` it does not read a dash at its start as an option.
    let args = json!([
        "messages",
        "edit",
        "--event",
        id,
        format!("--content={}", str_of(text))
    ]);
    let done = order(bot, args).await?;
    if done.code != 0 {
        let error = problem(bot, &done.errors, done.code, None).await?;
        return Ok(sent(
            &json!({"success": false, "error": error, "retryable": done.code == 2}),
        ));
    }
    let answer = json_or(bot, &done.text, json!({})).await?;
    let is_taken = is_taken(bot, chat, &answer).await?;
    Ok(sent(
        &json!({"success": is_taken, "message_id": id, "raw_response": Plain(answer)}),
    ))
}

/// Sends a file. `named` has the text beside it, the event that it answers, and what the gateway knows about the thread.
async fn send_file(bot: &Live<'_>, chat: Value, path: PathBuf, named: Value) -> Step<Value> {
    bot.call_named("_send_file_attachment", (chat, HermesPath { path }), named)
        .await
}
