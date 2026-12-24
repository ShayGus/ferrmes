//! The mails that the bot sends: answers, files, and pictures.

use std::path::Path;

use percent_encoding::percent_decode_str;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{app, hidden, own, said, text::attach};
use crate::gateway::{
    apps::kit::{failed, sent, text_of},
    commands::step::{Step, except, log_error},
    python::{is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Items, Truth, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!("_run_send", |bot,
                       args: Items<Value>,
                       log_fmt: String,
                       log_args: Items<Value>| async {
        send_in_thread(bot, &bot.given("fn"), args.0, &log_fmt, log_args.0).await
    }),
    app!("send", |bot,
                  chat_id: String,
                  content: Value,
                  reply_to: Value| async {
        let work = bot.part("_send_email").await?;
        let format = "[Email] Send failed to %s: %s";
        let args = vec![json!(chat_id), content, reply_to];
        send_in_thread(bot, &work, args, format, vec![json!(chat_id)]).await
    }),
    app!(
        "send_document",
        |bot,
         chat_id: Value,
         file_path: Value,
         caption: Value,
         file_name: Value,
         reply_to: Value| async {
            let work = bot.part("_send_email_with_attachment").await?;
            let caption = if is_true(&caption) {
                caption
            } else {
                json!("")
            };
            let args = vec![chat_id, caption, file_path, file_name, reply_to];
            send_in_thread(
                bot,
                &work,
                args,
                "[Email] Send document failed: %s",
                Vec::new(),
            )
            .await
        }
    ),
    app!("send_image", |bot,
                        chat_id: Value,
                        image_url: String,
                        caption: Option<String>,
                        reply_to: Value| async {
        let text = format!("{}\n\nImage: {image_url}", caption.unwrap_or_default());
        bot.call::<Value>("send", (chat_id, strip(&text), reply_to))
            .await
    }),
    app!(
        "send_multiple_images",
        |bot, chat_id: Value, images: Items<Items<Value>>, metadata: Value, human_delay: Value| async {
            send_pictures(bot, chat_id, images, metadata, human_delay).await
        }
    ),
    app!("get_chat_info", |bot, chat_id: Value| async {
        let last: Option<Value> = bot.call("_thread_context.get", [&chat_id]).await?;
        let subject = last.as_ref().and_then(|last| last.get("subject"));
        let subject = subject.cloned().unwrap_or_else(|| json!(""));
        Ok(json!({"name": chat_id, "type": "dm", "chat_id": chat_id, "subject": subject}))
    }),
    app!("_message_id_domain", |bot| own_domain(bot)),
    app!(
        "_new_reply",
        |bot, to_addr: String, body: String, reply_to_msg_id: Value, attach_empty_body: Truth| async {
            let mail =
                Mail::new(bot, &to_addr, &body, &reply_to_msg_id, attach_empty_body.0).await?;
            Ok(Tuple {
                items: (mail.object, mail.id, mail.subject),
            })
        }
    ),
    app!("_smtp_send", |bot| async {
        deliver(bot, &bot.given("msg")).await
    }),
    app!(
        "_send_email",
        |bot, to_addr: String, body: String, reply_to_msg_id: Value| async {
            let mail = Mail::new(bot, &to_addr, &body, &reply_to_msg_id, true).await?;
            bot.call::<Value>("_smtp_send", [&mail.object]).await?;
            tracing::info!(
                "[Email] Sent reply {} to {}",
                mail.id,
                hidden(bot, &to_addr).await?
            );
            tracing::debug!("[Email] Reply to {to_addr}, subject: {}", mail.subject);
            Ok(mail.id)
        }
    ),
    app!(
        "_send_with_files",
        |bot,
         to_addr: String,
         body: String,
         files: Items<Items<Value>>,
         lenient: Truth,
         reply_to_msg_id: Value| async {
            let files = files.0.into_iter().filter_map(|Items(file)| {
                let [path, name] = <[Value; 2]>::try_from(file).ok()?;
                Some((path, str_of(&name)))
            });
            send_files(
                bot,
                &to_addr,
                &body,
                files.collect(),
                lenient.0,
                &reply_to_msg_id,
            )
            .await
        }
    ),
    app!("_send_email_with_attachments", |bot,
                                          to_addr: String,
                                          body: String,
                                          file_paths: Items<
        String,
    >| async {
        let paths = file_paths.0;
        let count = paths.len();
        let files = paths
            .into_iter()
            .map(|path| (json!(path), name_of(&path)))
            .collect();
        let id = send_files(bot, &to_addr, &body, files, true, &Value::Null).await?;
        let sum = hidden(bot, &to_addr).await?;
        tracing::info!("[Email] Sent multi-attachment email to {sum} ({count} files)");
        Ok(id)
    }),
    app!(
        "_send_email_with_attachment",
        |bot,
         to_addr: String,
         body: String,
         file_path: String,
         file_name: Option<String>,
         reply_to_msg_id: Value| async {
            let name = file_name.filter(|name| !name.is_empty());
            let name = name.unwrap_or_else(|| name_of(&file_path));
            let files = vec![(json!(file_path), name)];
            send_files(bot, &to_addr, &body, files, false, &reply_to_msg_id).await
        }
    ),
];

/// `Path(path).name`.
fn name_of(path: &str) -> String {
    let name = Path::new(path).file_name();
    name.map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// Sends in a thread, because the libraries for mails block. The answer has the id of the mail.
async fn send_in_thread(
    bot: &Live<'_>,
    work: &Live<'_>,
    args: Vec<Value>,
    format: &str,
    mut places: Vec<Value>,
) -> Step<Value> {
    match except(in_thread(bot, work, args).await)? {
        Ok(id) => Ok(sent(&json!({"success": true, "message_id": id}))),
        Err(error) => {
            places.insert(0, json!(format));
            places.push(json!(error));
            own(bot, "logger").call::<Value>("error", places).await?;
            Ok(failed(said(bot, &error).await?))
        }
    }
}

async fn in_thread(bot: &Live<'_>, work: &Live<'_>, args: Vec<Value>) -> Step<Value> {
    let main = own(bot, "asyncio.get_running_loop").part_of("", ()).await?;
    let mut all = vec![Value::Null, json!(work)];
    all.extend(args);
    main.call("run_in_executor", all).await
}

/// The domain for the ids of the bot's mails.
async fn own_domain(bot: &Live<'_>) -> Step<String> {
    let address: String = bot.field("_address").await?;
    let domain = address.rsplit_once('@').map(|(_, domain)| domain);
    let domain = domain.filter(|domain| !domain.is_empty());
    Ok(domain.unwrap_or("localhost").to_owned())
}

/// A mail that is not sent yet.
struct Mail<'a> {
    object: Live<'a>,
    id: String,
    subject: String,
}

impl<'a> Mail<'a> {
    /// An answer to the last mail of this person, or to the one with the id `answers`.
    async fn new(
        bot: &Live<'a>,
        to: &str,
        text: &str,
        answers: &Value,
        has_always_text: bool,
    ) -> Step<Self> {
        let last: Option<Value> = bot.call("_thread_context.get", [to]).await?;
        let last = last.unwrap_or_default();
        let subject = last.get("subject").map_or("Hermes Agent".into(), str_of);
        let subject = if subject.starts_with("Re:") {
            subject
        } else {
            format!("Re: {subject}")
        };
        let id = Uuid::new_v4().simple().to_string();
        let domain: String = bot.call("_message_id_domain", ()).await?;
        let id = format!("<hermes-{}@{domain}>", &id[..12]);
        let date = own(bot, "formatdate");
        let date: Value = date.call_named("", (), json!({"localtime": true})).await?;
        let from: Value = bot.field("_address").await?;
        let mut headers = vec![
            ("From", from),
            ("To", json!(to)),
            ("Subject", json!(subject)),
        ];
        let answers = if is_true(answers) {
            Some(answers)
        } else {
            last.get("message_id")
        };
        if let Some(answers) = answers.filter(|id| is_true(id)) {
            headers.push(("In-Reply-To", answers.clone()));
            headers.push(("References", answers.clone()));
        }
        headers.push(("Date", date));
        headers.push(("Message-ID", json!(id)));
        let object = own(bot, "MIMEMultipart").part_of("", ()).await?;
        for header in headers {
            object.call::<Value>("__setitem__", header).await?;
        }
        if has_always_text || !text.is_empty() {
            let part = own(bot, "MIMEText")
                .part_of("", (text, "plain", "utf-8"))
                .await?;
            object.call::<Value>("attach", [part]).await?;
        }
        Ok(Self {
            object,
            id,
            subject,
        })
    }
}

/// Gives a mail to the server. The connection ends in each case.
async fn deliver(bot: &Live<'_>, mail: &Live<'_>) -> Step<()> {
    let smtp = bot.part_of("_connect_smtp", ()).await?;
    let work = async {
        let login: (Value, Value) = (bot.field("_address").await?, bot.field("_password").await?);
        smtp.call::<Value>("login", login).await?;
        smtp.call::<Value>("send_message", [mail]).await?;
        Ok::<_, HermesError>(())
    };
    let done = work.await;
    if except(smtp.call::<Value>("quit", ()).await)?.is_err() {
        smtp.call::<Value>("close", ()).await?;
    }
    done
}

/// Sends a mail with files. With `can_skip`, a file that the bot cannot read stays out.
async fn send_files(
    bot: &Live<'_>,
    to: &str,
    text: &str,
    files: Vec<(Value, String)>,
    can_skip: bool,
    answers: &Value,
) -> Step<String> {
    let mail = Mail::new(bot, to, text, answers, false).await?;
    for (path, name) in files {
        let add = async {
            let path = bot.other("pathlib:Path").part_of("", [&path]).await?;
            attach(&mail.object, &path, &name).await
        };
        match except(add.await)? {
            Err(error) if can_skip => {
                let (path, error) = (str_of(&path), said(bot, &error).await?);
                tracing::warn!("[Email] Failed to attach {path}: {error}");
            }
            done => done?,
        }
    }
    bot.call::<Value>("_smtp_send", [&mail.object]).await?;
    Ok(mail.id)
}

/// Sends all pictures in one mail. A picture of the web becomes a link.
async fn send_pictures(
    bot: &Live<'_>,
    chat: Value,
    pictures: Items<Items<Value>>,
    metadata: Value,
    delay: Value,
) -> Step<Value> {
    if pictures.0.is_empty() {
        return Ok(failed("no images to send"));
    }
    let (mut lines, mut paths) = (Vec::new(), Vec::new());
    for Items(picture) in &pictures.0 {
        let (url, text) = (picture.first().map(str_of), text_of(picture.get(1)));
        let url = url.unwrap_or_default();
        if !text.is_empty() {
            lines.push(text);
        }
        let Some(path) = url.strip_prefix("file://") else {
            let named = json!({"url": url});
            let write = own(bot, "t");
            let line = write.call_named("", ["platform.email.image_line"], named);
            lines.push(line.await?);
            continue;
        };
        let path = percent_decode_str(path).decode_utf8_lossy().into_owned();
        if Path::new(&path).exists() {
            paths.push(path);
        } else {
            tracing::warn!("[Email] Skipping missing image: {path}");
        }
    }
    if paths.is_empty() && lines.is_empty() {
        return Ok(failed("no valid images in batch"));
    }
    let work = bot.part("_send_email_with_attachments").await?;
    let args = vec![chat.clone(), json!(lines.join("\n\n")), json!(paths)];
    match except(in_thread(bot, &work, args).await)? {
        Ok(id) => Ok(sent(&json!({"success": true, "message_id": id}))),
        Err(error) => {
            let text = said(bot, &error).await?;
            let text = format!("[Email] Multi-image send failed, falling back: {text}");
            log_error(
                bot,
                "plugins.platforms.email.adapter",
                "error",
                &text,
                &error,
            )
            .await?;
            let base = bot.other("gateway.platforms.base:BasePlatformAdapter.send_multiple_images");
            let pictures: Vec<_> = pictures
                .0
                .into_iter()
                .map(|Items(items)| Tuple { items })
                .collect();
            base.call("", (bot, chat, pictures, metadata, delay)).await
        }
    }
}
