//! Matrix, Teams and Google Chat.

use serde::de::IgnoredAny;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{App, NO_AIOHTTP, aiohttp, filled};
use crate::gateway::{
    apps::kit::quote,
    commands::step::{Step, except, is_a, new},
    pattern::Pattern,
    python::{first_letters, quoted, str_of},
    rules::{Rule, live::Live, macros::flow},
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.matrix.adapter:_standalone_send",
        |call, chat_id: String, message: String| {
            matrix(
                App::of(call, "plugins.platforms.matrix.adapter:"),
                chat_id,
                message,
            )
        }
    ),
    flow!(
        "plugins.platforms.teams.adapter:_standalone_send",
        |call, chat_id: Option<String>, message: Value| {
            let app = App::of(call, "plugins.platforms.teams.adapter:");
            teams(app, chat_id.unwrap_or_default(), message)
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:_standalone_send",
        |call, chat_id: Option<String>, message: Value, thread_id: Option<String>| {
            let app = App::of(call, GOOGLE);
            google(app, chat_id.unwrap_or_default(), message, thread_id)
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:_standalone_error",
        |call, detail: String| async move {
            let send_error = Live::name(call, &format!("{GOOGLE}send_error"));
            send_error.call::<Value>("", [of_google(&detail)]).await
        }
    ),
];

const GOOGLE: &str = "plugins.platforms.google_chat.adapter:";

async fn matrix(app: App<'_>, chat: String, message: String) -> Step<Value> {
    let extra = app.extra().await?;
    let Some(library) = aiohttp(&app).await? else {
        return app.problem(NO_AIOHTTP).await;
    };
    let work = async {
        let secret = app.own("get_secret");
        let server = if let Some(server) = extra.get("homeserver").await? {
            str_of(&server)
        } else {
            let server: Option<String> = secret.call("", ("MATRIX_HOMESERVER", "")).await?;
            server.unwrap_or_default()
        };
        let server = server.trim_end_matches('/');
        let key = match app.field("token").await? {
            Some(key) => Some(key),
            None => filled(secret.make("", ("MATRIX_ACCESS_TOKEN", "")).await?).await?,
        };
        let Some(key) = key.filter(|_| !server.is_empty()) else {
            let text = "Matrix not configured (MATRIX_HOMESERVER, MATRIX_ACCESS_TOKEN required)";
            return app.problem(text).await;
        };
        let head = app.head(&key).await?;
        let payloads: Vec<Value> = app.own("_standalone_payloads").call("", [message]).await?;
        let session = library.open("ClientSession", (), json!({})).await?;
        let talk = async {
            let mut id = Value::Null;
            for payload in payloads {
                let number = Uuid::new_v4().simple().to_string();
                let number = format!("hermes_{}_{}", app.milliseconds().await?, &number[..8]);
                let address = format!(
                    "{server}/_matrix/client/v3/rooms/{}/send/m.room.message/{number}",
                    quote(&chat)
                );
                let named = json!({"headers": head, "json": payload});
                // Hermes has a limit for each message, because a timed job runs this in another thread.
                let limit = app.settings.other("asyncio:timeout");
                let one = async {
                    let scope = session.object()?.open("put", [address], named).await?;
                    let read = async {
                        let answer = scope.object()?;
                        let status: i64 = answer.field("status").await?;
                        if !matches!(status, 200 | 201) {
                            let text: String = answer.call("text", ()).await?;
                            return Ok(Err(format!("Matrix API error ({status}): {text}")));
                        }
                        let body = answer.part_of("json", ()).await?;
                        body.call::<Value>("get", ["event_id"]).await.map(Ok)
                    };
                    let done = read.await;
                    scope.leave(done).await
                };
                match limit.within("", [30], one).await {
                    Ok(Ok(sent)) => id = sent,
                    Ok(Err(text)) => return app.problem(&text).await,
                    Err(error) if is_a(&limit, &error, &["builtins:TimeoutError"]).await? => {
                        return app.problem("Matrix API timeout (30s)").await;
                    }
                    Err(error) => return Err(error),
                }
            }
            Ok(json!({"success": true, "platform": "matrix", "chat_id": chat, "message_id": id}))
        };
        let done = talk.await;
        session.leave(done).await
    };
    match except(work.await)? {
        Ok(sent) => Ok(sent),
        Err(error) => {
            let text = format!("Matrix send failed: {}", error.text());
            app.problem(&text).await
        }
    }
}

fn of_teams(problem: &str) -> String {
    format!("Teams standalone send: {problem}")
}

/// How a message comes to a chat of Teams.
struct Way<'a> {
    /// The address that gives a key, and what the bot sends there.
    for_key: String,
    form: Option<Live<'a>>,
    for_text: String,
}

/// The way to a chat of Teams, or what is wrong with the settings.
async fn way_to<'a>(app: &App<'a>, chat: &str) -> Step<Result<Way<'a>, String>> {
    let extra = app.extra().await?;
    let keys = app.own("_credentials").part_of("", [&app.settings]).await?;
    let client = filled(keys.item(0).await?).await?;
    let secret = filled(keys.item(1).await?).await?;
    let tenant: Option<String> = keys.value(2).await?;
    let tenant = tenant.unwrap_or_default();
    let (Some(client), Some(secret), false) = (client, secret, tenant.is_empty()) else {
        let text = "TEAMS_CLIENT_ID, TEAMS_CLIENT_SECRET, and TEAMS_TENANT_ID are all required";
        return Ok(Err(text.to_owned()));
    };
    let address = match extra.get("service_url").await? {
        Some(address) => address,
        None => match app.word("TEAMS_SERVICE_URL").await? {
            word if word.is_empty() => app.own("_DEFAULT_TEAMS_SERVICE_URL").field("").await?,
            word => word.into(),
        },
    };
    let check = app.own("_validate_teams_service_url");
    let server: Option<String> = check.call("", [address]).await?;
    let Some(server) = server else {
        let hosts = app.own("_ALLOWED_TEAMS_SERVICE_HOSTS");
        let hosts: Value = hosts.function("builtins:sorted", [&hosts]).await?;
        return Ok(Err(format!(
            "TEAMS_SERVICE_URL host is not on the Bot Framework allowlist; expected one of {}",
            str_of(&hosts)
        )));
    };
    let problem = if chat.is_empty() {
        "chat_id (conversation ID) is required"
    } else if !TEAMS_ID.is_in(chat) {
        "chat_id contains characters outside the Bot Framework conversation ID set"
    } else if !TEAMS_ID.is_in(&tenant) {
        "TEAMS_TENANT_ID contains characters outside the expected set"
    } else if !app.own("AIOHTTP_AVAILABLE").is_true().await? {
        "aiohttp not installed"
    } else {
        ""
    };
    if !problem.is_empty() {
        return Ok(Err(problem.to_owned()));
    }
    let request = app.own("_bf_token_request");
    let request = request.part_of("", (tenant, client, secret)).await?;
    Ok(Ok(Way {
        for_key: request.value(0).await?,
        form: request.item(1).await?,
        for_text: format!("{server}v3/conversations/{chat}/activities"),
    }))
}

async fn teams(app: App<'_>, chat: String, message: Value) -> Step<Value> {
    let way = match way_to(&app, &chat).await? {
        Ok(way) => way,
        Err(problem) => return app.not_sent(&of_teams(&problem)).await,
    };
    let work = async {
        let near = &app.settings;
        let limit = near.other("aiohttp:ClientTimeout");
        let limit = limit.make_named("", (), json!({"total": 15.0})).await?;
        let named = json!({"trust_env": app.trusts().await?});
        let session = near
            .other("aiohttp:ClientSession")
            .open("", (), named)
            .await?;
        let talk = async {
            let session = session.object()?;
            let head = json!({"Content-Type": "application/x-www-form-urlencoded"});
            let named = json!({"data": way.form, "headers": head, "timeout": limit});
            let answer = match post(&session, &way.for_key, named).await? {
                Ok(answer) => answer,
                Err((status, text)) => {
                    let text = format!("token request failed ({status}): {text}");
                    return app.not_sent(&of_teams(&text)).await;
                }
            };
            let Some(key) = filled(answer.make("get", ["access_token"]).await?).await? else {
                let text = "token response missing access_token";
                return app.not_sent(&of_teams(text)).await;
            };
            let words = json!({"type": "message", "text": message, "textFormat": "markdown"});
            let named = json!({"json": words, "headers": app.head(&key).await?, "timeout": limit});
            match post(&session, &way.for_text, named).await? {
                Ok(answer) => {
                    let id: Value = answer.call("get", ["id"]).await?;
                    Ok(json!({"success": true, "message_id": id}))
                }
                Err((status, text)) => {
                    let text = format!("activity post failed ({status}): {text}");
                    app.problem(&of_teams(&text)).await
                }
            }
        };
        let done = talk.await;
        session.leave(done).await
    };
    match except(work.await)? {
        Ok(sent) => Ok(sent),
        Err(error) => {
            let trusts = app.trusts().await?;
            let proxy = app
                .proxy_for(&[&way.for_key, &way.for_text], Some(&trusts))
                .await?;
            let text = app.text_of(&error, proxy).await?;
            tracing::debug!("Teams standalone send raised: {text}");
            let left = app
                .settings
                .other("gateway.platforms._shared:request_never_left");
            let named = json!({"nothing_sent": left.call::<bool>("", [&error]).await?});
            let text = format!("Teams standalone send failed: {text}");
            app.own("send_error").call_named("", [text], named).await
        }
    }
}

/// The names of chats and companies of Teams.
static TEAMS_ID: Pattern = Pattern::new(r"^[A-Za-z0-9:@\-_.]+$", "");

/// Sends something and reads the answer. A refusal has its number and the start of its text.
async fn post<'a>(
    session: &Live<'a>,
    address: &str,
    named: Value,
) -> Step<Result<Live<'a>, (i64, String)>> {
    let scope = session.open("post", [address], named).await?;
    let read = async {
        let answer = scope.object()?;
        let status: i64 = answer.field("status").await?;
        if status >= 400 {
            let text: String = answer.call("text", ()).await?;
            return Ok(Err((status, first_letters(&text, 300).to_owned())));
        }
        answer.part_of("json", ()).await.map(Ok)
    };
    let done = read.await;
    scope.leave(done).await
}

fn of_google(problem: &str) -> String {
    format!("Google Chat standalone send: {problem}")
}

/// What is wrong with the names of a chat and a thread of Google Chat.
fn wrong_names(chat: &str, thread: Option<&str>) -> Option<String> {
    if chat.is_empty() {
        return Some("chat_id (space resource) is required".to_owned());
    }
    if !GOOGLE_CHAT.is_in(chat) {
        let rule = "must match 'spaces/<id>' or 'users/<id>' with only [A-Za-z0-9_-] in the id";
        return Some(format!("chat_id {} {rule}", quoted(chat)));
    }
    let thread = thread.filter(|thread| !GOOGLE_THREAD.is_in(thread))?;
    let rule = "must match 'spaces/<id>/threads/<id>'";
    Some(format!("thread_id {} {rule}", quoted(thread)))
}

/// A new key for the account of the bot, or the problem.
async fn google_key<'a>(app: &App<'a>) -> Step<Result<Live<'a>, String>> {
    if app.is_none("service_account").await? {
        return Ok(Err("google-auth not installed".to_owned()));
    }
    // It can be the key itself, so it stays in Python.
    let mut account = app.extra().await?.part("service_account_json").await?;
    for name in [
        "GOOGLE_CHAT_SERVICE_ACCOUNT_JSON",
        "GOOGLE_APPLICATION_CREDENTIALS",
    ] {
        if account.is_none() {
            account = filled(app.own("_get_scoped_secret").make("", [name]).await?).await?;
        }
    }
    let load = app.settings.other("importlib:import_module");
    let requests = load.part_of("", ["google.auth.transport.requests"]).await;
    let requests = match except(requests)? {
        Ok(requests) => requests,
        Err(error) => return Ok(Err(format!("google-auth import failed: {}", error.text()))),
    };
    let keys = app
        .own("_load_sa_credentials_from")
        .part_of("", [&account])
        .await;
    let keys = match except(keys)? {
        Ok(keys) => keys,
        Err(error) if is_a(&load, &error, &[&format!("{GOOGLE}_SACredentialError")]).await? => {
            let field = |name: &str| new("builtins:getattr", (&error, name), json!({}));
            let texts = app.own("_STANDALONE_SA_ERRORS");
            let text = texts.part_of("__getitem__", [field("kind")]).await?;
            let named = json!({"exc": field("detail"), "path": account});
            return text.call_named("format", (), named).await.map(Err);
        }
        Err(error) => return Ok(Err(format!("credential load failed: {}", error.text()))),
    };
    let work = async {
        let args = (
            keys.part("refresh").await?,
            requests.part_of("Request", ()).await?,
        );
        let work = app.own("asyncio.to_thread").later("", args).await?;
        let wait = app.own("asyncio.wait_for");
        wait.call_named::<IgnoredAny>("", [work], json!({"timeout": 10.0}))
            .await
    };
    match except(work.await)? {
        Ok(_) => {}
        Err(error) if is_a(&load, &error, &["builtins:TimeoutError"]).await? => {
            return Ok(Err("token refresh timed out".to_owned()));
        }
        Err(error) => {
            let text: String = app.own("_exc_text").call("", [&error]).await?;
            return Ok(Err(format!("token refresh failed: {text}")));
        }
    }
    let read = load.other("builtins:getattr");
    let key = filled(read.make("", (&keys, "token", Value::Null)).await?).await?;
    Ok(key.ok_or_else(|| "refreshed credentials have no token".to_owned()))
}

async fn google(app: App<'_>, chat: String, message: Value, thread: Option<String>) -> Step<Value> {
    if let Some(problem) = wrong_names(&chat, thread.as_deref()) {
        return app.problem(&of_google(&problem)).await;
    }
    let key = match google_key(&app).await? {
        Ok(key) => key,
        Err(problem) => return app.problem(&of_google(&problem)).await,
    };
    let Some(library) = aiohttp(&app).await? else {
        return app.problem(&of_google("aiohttp not installed")).await;
    };
    let work = async {
        let named = json!({"trust_env": app.trusts().await?});
        let session = super::session(&library, 30.0, named).await?;
        let talk = async {
            let body: Value = app.own("_thread_body").call("", (message, thread)).await?;
            let named = json!({"json": body, "headers": app.head(&key).await?});
            let address = format!("https://chat.googleapis.com/v1/{chat}/messages");
            match post(&session.object()?, &address, named).await? {
                Ok(answer) => {
                    let id: Value = answer.call("get", ["name"]).await?;
                    Ok(json!({"success": true, "message_id": id}))
                }
                Err((status, text)) => {
                    let text = format!("API returned {status}: {text}");
                    app.problem(&of_google(&text)).await
                }
            }
        };
        let done = talk.await;
        session.leave(done).await
    };
    match except(work.await)? {
        Ok(sent) => Ok(sent),
        Err(error) => {
            let trusts = app.trusts().await?;
            let proxy = app
                .proxy_for(&["https://chat.googleapis.com"], Some(&trusts))
                .await?;
            let text = app.text_of(&error, proxy).await?;
            tracing::debug!("Google Chat standalone send raised: {text}");
            app.problem(&format!("Google Chat standalone send failed: {text}"))
                .await
        }
    }
}

static GOOGLE_CHAT: Pattern = Pattern::new(r"^(?:spaces|users)/[A-Za-z0-9_-]+$", "");
static GOOGLE_THREAD: Pattern = Pattern::new(r"^spaces/[A-Za-z0-9_-]+/threads/[A-Za-z0-9_-]+$", "");
