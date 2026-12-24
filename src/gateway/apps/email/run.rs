//! The start and the stop of the bot, and its question for new mails.

use serde_json::{Value, json};

use super::{
    app,
    incoming::hint_for_server,
    mailbox::{found, remember, trim},
    own, said,
    sender::NO_SERVER,
};
use crate::gateway::{
    apps::kit::say as print,
    commands::step::{Step, except, is_a},
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::Truth,
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!("_fail", |bot,
                   log_fmt: String,
                   err: Value,
                   code: String,
                   detail: String,
                   retryable: Value| async {
        let error: String = bot.function("builtins:str", [err]).await?;
        let line = log_fmt.replacen("%s", &error, 1);
        fail(bot, &line, &code, &detail, &retryable).await
    }),
    app!("_probe_imap", |bot, is_reconnect: Truth| try_mailbox(
        bot,
        is_reconnect.0
    )),
    app!("_probe_smtp", |bot| try_sending(bot)),
    app!("connect", |bot, is_reconnect: Value| start(
        bot,
        is_reconnect
    )),
    app!("disconnect", |bot| async {
        bot.set("_running", false).await?;
        let task = bot.child("_poll_task").await?;
        own(bot, "cancel_task").call::<Value>("", [task]).await?;
        bot.set("_poll_task", Value::Null).await?;
        tracing::info!("[Email] Disconnected.");
        Ok(())
    }),
    app!("_poll_loop", |bot| async {
        while bot.field::<Truth>("_running").await?.0 {
            match bot.call::<Value>("_check_inbox", ()).await {
                Err(error) if error.class_name() == "CancelledError" => break,
                Err(error) if error.is_cancel() => return Err(error),
                Err(error) => {
                    let error = said(bot, &error).await?;
                    tracing::error!("[Email] Poll error: {error}");
                }
                Ok(_) => {}
            }
            let wait: Value = bot.field("_poll_interval").await?;
            own(bot, "asyncio.sleep").call::<Value>("", [wait]).await?;
        }
        Ok(())
    }),
    app!("_check_inbox", |bot| look(bot)),
    inner!(
        "plugins.platforms.email.adapter:EmailAdapter._check_inbox.<locals>.gate",
        |call, candidate: Value| async {
            let bot = Live::argument(call, "self");
            let check = bot
                .callback(CHECK, json!({"self": bot}), &["msg_data"])
                .await?;
            let work = match check {
                Some(check) => check.later("", [candidate]).await?,
                None => None,
            };
            let place = (work, Live::argument(call, "loop"));
            let named = json!({
                "logger": own(&bot, "logger"),
                "log_message": "[Email] Could not schedule sender authorization",
            });
            let schedule = own(&bot, "safe_schedule_threadsafe");
            Ok(match schedule.make_named("", place, named).await? {
                Some(answer) => answer.call::<Truth>("result", ()).await?.0,
                // The gateway stops now.
                None => false,
            })
        }
    ),
    flow!(
        "plugins.platforms.email.adapter:EmailAdapter._check_inbox.<locals>.authorize_on_loop",
        |call, msg_data: Value| async {
            let bot = Live::argument(call, "self");
            let address = &msg_data["sender_addr"];
            bot.call::<Value>("_sender_accepted", (address, &msg_data))
                .await
        }
    ),
];

const GATE: &str = "plugins.platforms.email.adapter:EmailAdapter._check_inbox.<locals>.gate";
const CHECK: &str =
    "plugins.platforms.email.adapter:EmailAdapter._check_inbox.<locals>.authorize_on_loop";

/// The wrong logins at the server for sending since the last right one, for each address.
const WRONG_LOGINS: &str = "EmailAdapter._smtp_auth_streak";
/// So many wrong logins mean that the password is wrong. A server also says no when there were too many connections, so
/// the first ones do not mean that.
const MOST_WRONG_LOGINS: i64 = 5;

/// Tells the gateway why the bot cannot start.
async fn fail(
    bot: &Live<'_>,
    line: &str,
    code: &str,
    detail: &str,
    can_try_again: &Value,
) -> Step<bool> {
    tracing::error!("{line}");
    let again = json!({"retryable": can_try_again});
    bot.call_named::<Value>("_set_fatal_error", (code, detail), again)
        .await?;
    Ok(false)
}

/// Tries the login at the mailbox. The mails that are there at the first start are old, and the bot does not answer
/// them.
async fn try_mailbox(bot: &Live<'_>, is_again: bool) -> Step<bool> {
    let address: Value = bot.field("_address").await?;
    let work = async {
        let scope = bot.open("_inbox", (), json!({})).await?;
        let imap = scope.object()?;
        let done = async {
            let known = bot.part("_seen_uids_snapshot").await?;
            let known = known.make("get", [&address]).await?.filter(|_| is_again);
            let line: fn(usize) -> String = if let Some(known) = known {
                // Mails that came during the break still get an answer.
                let copy = bot.other("builtins:set").part_of("", [known]).await?;
                bot.set("_seen_uids", copy).await?;
                |count| {
                    format!(
                        "[Email] IMAP reconnect test passed. Restored {count} seen UIDs; messages received during \
                         the outage will be processed."
                    )
                }
            } else {
                let answer = imap.call("uid", ("search", Value::Null, "ALL")).await?;
                bot.call::<Value>("_seen_uids.update", [found(answer)])
                    .await?;
                |count| {
                    format!(
                        "[Email] IMAP connection test passed. {count} existing messages skipped."
                    )
                }
            };
            trim(bot).await?;
            let count: usize = bot.part("_seen_uids").await?.length().await?;
            tracing::info!("{}", line(count));
            Ok(())
        };
        scope.leave(done.await).await?;
        remember(bot).await
    };
    let Err(error) = except(work.await)? else {
        return Ok(true);
    };
    // The server gives the same error for a wrong password and for too many connections. So the gateway tries again.
    let error = said(bot, &error).await?;
    let host: String = bot.field("_imap_host").await?;
    let port: Value = bot.field("_imap_port").await?;
    let port = str_of(&port);
    let line = format!("[Email] IMAP connection failed: {error}");
    let detail = format!("IMAP connection to {host}:{port} failed: {error}");
    fail(
        bot,
        &line,
        "email_imap_connect_error",
        &detail,
        &json!(true),
    )
    .await
}

/// Tries the login at the server for sending.
async fn try_sending(bot: &Live<'_>) -> Step<bool> {
    let address: Value = bot.field("_address").await?;
    let wrong = own(bot, WRONG_LOGINS);
    let work = async {
        let smtp = bot.part_of("_connect_smtp", ()).await?;
        let password: Value = bot.field("_password").await?;
        let login = async {
            smtp.call::<Value>("login", (&address, password)).await?;
            wrong.call::<Value>("pop", (&address, Value::Null)).await
        };
        let done = login.await;
        if except(smtp.call::<Value>("quit", ()).await)?.is_err() {
            tracing::debug!("[Email] SMTP QUIT after probe failed");
        }
        done
    };
    let Err(error) = except(work.await)? else {
        tracing::info!("[Email] SMTP connection test passed.");
        return Ok(true);
    };
    let text = said(bot, &error).await?;
    if is_a(bot, &error, &["smtplib:SMTPAuthenticationError"]).await? {
        return wrong_login(bot, &wrong, &error, &text).await;
    }
    let host: String = bot.field("_smtp_host").await?;
    let line = format!("[Email] SMTP connection failed: {text}");
    let detail = format!("SMTP connection to {host} failed: {text}");
    fail(
        bot,
        &line,
        "email_smtp_connect_error",
        &detail,
        &json!(true),
    )
    .await
}

/// The server said no to the login. Only a number of 500 or more can mean a wrong password.
async fn wrong_login(
    bot: &Live<'_>,
    wrong: &Live<'_>,
    error: &HermesError,
    text: &str,
) -> Step<bool> {
    let address: Value = bot.field("_address").await?;
    let is_final = (500..600).contains(&error.field("smtp_code").as_i64().unwrap_or_default());
    let count: i64 = wrong.call("get", (&address, 0)).await?;
    let count = count + i64::from(is_final);
    let can_try_again = !is_final || count < MOST_WRONG_LOGINS;
    if can_try_again {
        wrong
            .call::<Value>("__setitem__", (&address, count))
            .await?;
    } else {
        // After a new password, the bot has all tries again.
        wrong.call::<Value>("pop", (&address, Value::Null)).await?;
    }
    let note = if is_final {
        format!("(consecutive failure {count}/{MOST_WRONG_LOGINS})")
    } else {
        "(temporary 4xx rejection; will retry)".to_owned()
    };
    let address = str_of(&address);
    let detail = format!(
        "SMTP authentication failed for {address}: {text} {note}. Check EMAIL_PASSWORD (for Gmail/Outlook this must be \
         an app password, not the account password)."
    );
    let line = format!("[Email] SMTP authentication failed: {text}");
    fail(
        bot,
        &line,
        "email_auth_error",
        &detail,
        &json!(can_try_again),
    )
    .await
}

async fn start(bot: &Live<'_>, is_again: Value) -> Step<bool> {
    let mut missing = Vec::new();
    for (name, field) in [
        ("EMAIL_ADDRESS", "_address"),
        ("EMAIL_PASSWORD", "_password"),
        ("EMAIL_IMAP_HOST", "_imap_host"),
        ("EMAIL_SMTP_HOST", "_smtp_host"),
    ] {
        if !is_true(&bot.field(field).await?) {
            missing.push(name);
        }
    }
    if !missing.is_empty() {
        let missing = missing.join(", ");
        let text = format!(
            "Not configured — missing {missing}. Set it via `hermes gateway setup` (env) or platforms.email in \
             config.yaml."
        );
        let line = format!("[Email] {text}");
        return fail(
            bot,
            &line,
            "email_missing_configuration",
            &text,
            &json!(false),
        )
        .await;
    }
    let is_ready = bot.call::<Truth>("_probe_imap", [is_again]).await?.0
        && bot.call::<Truth>("_probe_smtp", ()).await?.0;
    if !is_ready {
        return Ok(false);
    }
    let address: String = bot.field("_address").await?;
    let needs_proof: Truth = bot.field("_require_authenticated_sender").await?;
    if needs_proof.0 && !bot.field::<Truth>("_authserv_id").await?.0 {
        let warned = own(bot, "EmailAdapter._missing_pin_warned");
        if !warned.call::<bool>("__contains__", [&address]).await? {
            warned.call::<Value>("add", [&address]).await?;
            let hint = hint_for_server();
            tracing::warn!("[Email] {address}: {NO_SERVER}.{hint}");
        }
    }
    bot.set("_running", true).await?;
    let work = bot.later("_poll_loop", ()).await?;
    let task = own(bot, "asyncio.create_task").later("", [work]).await?;
    bot.set("_poll_task", task).await?;
    print(bot, &format!("[Email] Connected as {address}")).await?;
    bot.call::<Value>("_wire_plugin_handlers", [Value::Null])
        .await?;
    Ok(true)
}

/// Asks for new mails one time, and gives them to the agent. The work with the server blocks, so a thread does it.
async fn look(bot: &Live<'_>) -> Step<()> {
    let events = own(bot, "asyncio.get_running_loop").part_of("", ()).await?;
    let gate = bot
        .callback(GATE, json!({"self": bot, "loop": events}), &["candidate"])
        .await?;
    let read = bot.part("_fetch_new_messages").await?;
    let mails = own(bot, "asyncio.to_thread")
        .part_of("", (read, gate))
        .await?;
    // Mails that the bot has are marked as read, so the agent gets them also when the rest failed.
    for index in 0..mails.length().await? {
        let mail = mails.item(index).await?;
        bot.call::<Value>("_dispatch_message", [mail]).await?;
    }
    if bot.field::<Truth>("_last_fetch_failed").await?.0 {
        bot.set("_last_fetch_failed", false).await?;
        let error: Value = bot.field("_last_fetch_error").await?;
        let error = if is_true(&error) {
            error
        } else {
            json!("IMAP fetch failed")
        };
        let args = ("email_imap_fetch_failed", error);
        bot.call_named::<Value>("_set_fatal_error", args, json!({"retryable": true}))
            .await?;
        bot.call::<Value>("_notify_fatal_error", ()).await?;
    }
    Ok(())
}
