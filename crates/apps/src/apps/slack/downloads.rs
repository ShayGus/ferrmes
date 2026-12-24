//! What comes from the network with a token of the bot, or from an address that a person gave, and the tokens themselves.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::HERE;
use crate::{
    commands::step::{Step, except, is_a, log_error},
    pattern::{Pattern, group},
    python::{first_letters, is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{AnyPath, Bytes, HermesPath},
    },
};

const MODULE: &str = "plugins.platforms.slack.adapter";
const GUARD: &str =
    "plugins.platforms.slack.adapter:SlackAdapter.send_image.<locals>._ssrf_redirect_guard";

/// The team in the address of a file.
static TEAM: Pattern = Pattern::new(r"/files-pri/(T[A-Z0-9]+)-", "");

/// Bytes of one read.
const PIECE: usize = 4096;
const TRIES: u32 = 3;
const MOST_REDIRECTS: usize = 3;
const REDIRECTS: [i64; 5] = [301, 302, 303, 307, 308];
/// From this status on, the server can be better a moment later.
const TOO_MANY_REQUESTS: i64 = 429;

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.slack.adapter:_read_error_text_limited",
        |call, limit: usize| async { start_of(&Live::argument(call, "response"), limit).await }
    ),
    inner!(
        "plugins.platforms.slack.adapter:SlackAdapter._resolve_download_token",
        |call, url: Option<String>, team_id: Value| async {
            let me = Live::argument(call, "self");
            let clients = me.part("_team_clients").await?;
            let address = url.unwrap_or_default();
            let of_address = TEAM.first_from(&address, 0);
            let of_address = of_address.as_ref().and_then(|found| group(found, 1));
            for team in [Some(team_id).filter(is_true), of_address.map(Value::from)]
                .into_iter()
                .flatten()
            {
                if let Some(client) = clients.make("get", [team]).await? {
                    return client.field("token").await;
                }
            }
            let own: Value = me.field("config.token").await?;
            Step::Ok(if is_true(&own) { own } else { "".into() })
        }
    ),
    flow!(
        "plugins.platforms.slack.adapter:SlackAdapter._download_slack_file_bytes",
        |call, url: String, html_label: String| async {
            download(&Live::argument(call, "self"), &url, &html_label).await
        }
    ),
    flow!(
        "plugins.platforms.slack.adapter:SlackAdapter.send_image",
        |call, image_url: String| async {
            send_image(&Live::argument(call, "self"), &image_url).await
        }
    ),
    flow!(GUARD, |call| async {
        // A public server can send the bot on to a private one.
        let answer = Live::argument(call, "response");
        let target = target_of(&answer).await?;
        if let Some(target) = target.filter(|target| !target.is_empty())
            && !is_safe(&answer, &target).await?
        {
            return Err(refused("Blocked redirect to private/internal address"));
        }
        Ok(())
    }),
    inner!(
        "plugins.platforms.slack.adapter:_load_slack_bot_tokens",
        |call, raw_token: String, quiet: bool| async {
            tokens(&Live::argument(call, "raw_token"), &raw_token, quiet).await
        }
    ),
    inner!(
        "plugins.platforms.slack.adapter:_standalone_proxy_kwargs",
        |call| async {
            let find = Live::name(call, "plugins.platforms.slack.adapter:resolve_proxy_url");
            let proxy: Value = find.call("", ()).await?;
            find.made_by("gateway.platforms.base:proxy_kwargs_for_aiohttp", [proxy])
                .await
        }
    ),
];

fn refused(text: impl Into<String>) -> HermesError {
    HermesError::new("builtins:ValueError", text.into())
}

/// The start of the text of an answer. Only so much of it comes over the network.
async fn start_of(answer: &Live<'_>, limit: usize) -> Step<String> {
    let content = answer.child("content").await?;
    let read = match &content {
        Some(content) => content.method("read").await?,
        None => None,
    };
    let Some(read) = read else {
        let text: Value = answer.call("text", ()).await?;
        return Ok(first_letters(&str_of(&text), limit).to_owned());
    };
    let mut body = Vec::new();
    while body.len() <= limit {
        let most = PIECE.min(limit + 1 - body.len());
        let Bytes(piece) = read.call("", [most]).await?;
        if piece.is_empty() {
            break;
        }
        body.extend(piece);
    }
    if body.len() > limit {
        if let Some(release) = answer.method("release").await? {
            release.run("", ()).await?;
        }
        body.truncate(limit);
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

/// The address without what can be a secret.
async fn shown(any: &Live<'_>, address: &str) -> Step<String> {
    any.function(&format!("{HERE}safe_url_for_log"), [address])
        .await
}

async fn is_safe(any: &Live<'_>, address: &str) -> Step<bool> {
    any.other("utils.url_safety:is_safe_url")
        .says("", [address])
        .await
}

async fn target_of(answer: &Live<'_>) -> Step<Option<String>> {
    answer
        .function("utils.url_safety:redirect_target_from_response", [answer])
        .await
}

/// Whether the token of the bot may go to this address.
async fn is_file(any: &Live<'_>, address: &str) -> Step<bool> {
    any.other(&format!("{HERE}is_slack_file_url"))
        .says("", [address])
        .await
}

/// Loads a file that a person sent. The token of the bot goes only to servers of Slack, also after a redirect.
async fn download<'a>(me: &Live<'a>, address: &str, label: &str) -> Step<Live<'a>> {
    if !is_safe(me, address).await? {
        let address = shown(me, address).await?;
        return Err(refused(format!(
            "Blocked unsafe Slack file URL (SSRF protection): {address}"
        )));
    }
    if !is_file(me, address).await? {
        let address = shown(me, address).await?;
        return Err(refused(format!(
            "Blocked non-Slack-CDN file URL (token-exfiltration protection): {address}"
        )));
    }
    let token: Value = me
        .call("_resolve_download_token", (address, me.given("team_id")))
        .await?;
    let headers = json!({"Authorization": format!("Bearer {}", str_of(&token))});
    let guard = me.other(&format!("{HERE}ssrf_redirect_guard"));
    let about =
        json!({"timeout": 30.0, "follow_redirects": false, "event_hooks": {"response": [guard]}});
    let client = me.other("utils.url_safety:create_ssrf_safe_async_client");
    let scope = client.open("", (), about).await?;
    let work = async {
        let client = scope.object()?;
        let mut attempt = 1;
        loop {
            let error = match load(&client, address, &headers, label).await {
                Err(error) if attempt < TRIES && may_end(me, &error).await? => error,
                done => return done,
            };
            tracing::debug!(
                "Slack file download retry {attempt}/{} for {}: {}",
                TRIES - 1,
                first_letters(address, 80),
                error.text()
            );
            let sleep = me.other(&format!("{HERE}asyncio.sleep"));
            sleep.run("", [1.5 * f64::from(attempt)]).await?;
            attempt += 1;
        }
    };
    let done = work.await;
    scope.leave(done).await
}

/// Whether the problem can be over a moment later.
async fn may_end(any: &Live<'_>, error: &HermesError) -> Step<bool> {
    if is_a(any, error, &["httpx:HTTPStatusError"]).await? {
        let args = (error, "response");
        let answer = any.other("builtins:getattr").part_of("", args).await?;
        return Ok(answer.field::<i64>("status_code").await? >= TOO_MANY_REQUESTS);
    }
    is_a(any, error, &["httpx:TimeoutException"]).await
}

/// One try. It looks at each redirect itself, because the library takes the token away when the server changes, and one
/// of Slack's own servers needs it.
async fn load<'a>(
    client: &Live<'a>,
    address: &str,
    headers: &Value,
    label: &str,
) -> Step<Live<'a>> {
    let mut address = address.to_owned();
    let mut redirects = 0;
    let answer = loop {
        let named = json!({"headers": headers});
        let answer = client.part_of_named("get", [&address], named).await?;
        let status: Value = answer.field("status_code").await?;
        if !REDIRECTS.iter().any(|redirect| status == *redirect) {
            break answer;
        }
        // The check of the status below reports a redirect without an address.
        let Some(target) = target_of(&answer)
            .await?
            .filter(|target| !target.is_empty())
        else {
            break answer;
        };
        if !is_safe(client, &target).await? {
            let target = shown(client, &target).await?;
            return Err(refused(format!(
                "Blocked unsafe Slack file redirect (SSRF protection): {target}"
            )));
        }
        if !is_file(client, &target).await? {
            let is_login = client.other(&format!("{HERE}is_slack_signin_redirect"));
            if is_login.says("", [&target]).await? {
                return Err(refused(format!(
                    "Slack returned HTML instead of {label} (sign-in redirect); check bot token scopes and file \
                     permissions"
                )));
            }
            let target = shown(client, &target).await?;
            return Err(refused(format!(
                "Blocked non-Slack-CDN file redirect (token-exfiltration protection): {target}"
            )));
        }
        if redirects == MOST_REDIRECTS {
            return Err(refused("Too many Slack file redirects (maximum 3)"));
        }
        address = target;
        redirects += 1;
    };
    answer.run("raise_for_status", ()).await?;
    let kind: String = answer.call("headers.get", ("content-type", "")).await?;
    if kind.contains("text/html") {
        return Err(refused(format!(
            "Slack returned HTML instead of {label} (content-type: {kind}); check bot token scopes and file permissions, \
             or a cross-origin redirect dropped the token (Enterprise Grid files-origin)"
        )));
    }
    answer.part("content").await
}

/// Sends a picture from an address as a file. When that does not work, the person gets the address.
async fn send_image(me: &Live<'_>, address: &str) -> Step<Value> {
    let has_app = match me.child("_app").await? {
        Some(app) => app.is_true().await?,
        None => false,
    };
    if !has_app {
        return Ok(super::not_sent("Not connected"));
    }
    let as_text = async || -> Step<Value> {
        let args = (me, address, me.given("caption"), me.given("reply_to"));
        let args = (args.0, me.given("chat_id"), args.1, args.2, args.3);
        let named = json!({"metadata": me.given("metadata")});
        let send = me.other("gateway.platforms.base:BasePlatformAdapter.send_image");
        send.part_of_named("", args, named)
            .await
            .map(|result| json!(result))
    };
    if !is_safe(me, address).await? {
        tracing::warn!("[Slack] Blocked unsafe image URL (SSRF protection)");
        return as_text().await;
    }
    match except(load_and_send(me, address).await)? {
        Ok(result) => Ok(json!(result)),
        Err(error) => {
            let text = format!(
                "[Slack] Failed to upload image from URL {}, falling back to text: {}",
                shown(me, address).await?,
                error.text()
            );
            log_error(me, MODULE, "warning", &text, &error).await?;
            as_text().await
        }
    }
}

async fn load_and_send<'a>(me: &Live<'a>, address: &str) -> Step<Live<'a>> {
    let guard = me.callback(GUARD, json!({}), &["response"]).await?;
    let about =
        json!({"timeout": 30.0, "follow_redirects": true, "event_hooks": {"response": [guard]}});
    let client = me.other("utils.url_safety:create_ssrf_safe_async_client");
    let scope = client.open("", (), about).await?;
    let work = async {
        let server = scope.object()?;
        let answer = server.open("stream", ("GET", address), json!({})).await?;
        let work = async {
            let answer = answer.object()?;
            answer.run("raise_for_status", ()).await?;
            let read = me.other("gateway.platforms.base:read_httpx_body_with_limit");
            read.part_of_named("", [answer], json!({"media_type": "image"}))
                .await
        };
        let content = work.await;
        answer.leave(content).await
    };
    let content = work.await;
    let content = scope.leave(content).await?;
    let metadata = me.given("metadata");
    let thread: Value = me
        .call("_resolve_thread_ts", (me.given("reply_to"), &metadata))
        .await?;
    let chat: Value = me
        .call("_dm_target", (me.given("chat_id"), &metadata))
        .await?;
    let args = (
        chat,
        Value::Null,
        "image.png",
        me.given("caption"),
        thread,
        metadata,
    );
    me.part_of_named(
        "_upload_with_retry",
        args,
        json!({"content": content, "attempts": 1}),
    )
    .await
}

/// The tokens of the bot: those of the settings, and those that a login in the browser saved.
async fn tokens(any: &Live<'_>, given: &str, is_quiet: bool) -> Step<Vec<String>> {
    let given = given
        .split(',')
        .map(strip)
        .filter(|token| !token.is_empty());
    let mut tokens: Vec<_> = given.map(str::to_owned).collect();
    let home = any.function("hermes_constants:get_hermes_home", ()).await;
    let AnyPath(home) = match except(home)? {
        Ok(home) => home,
        Err(_) if is_quiet => return Ok(tokens),
        Err(error) => return Err(error),
    };
    let file = home.join("slack_tokens.json");
    if !file.exists() {
        return Ok(tokens);
    }
    if !is_quiet {
        // Everybody who can read the file can use the bot.
        let warn = any.other("utils:warn_if_credential_file_broadly_readable");
        let named = json!({"label": "[Slack]", "log": any.other(&format!("{HERE}logger"))});
        warn.run_named("", [HermesPath { path: file.clone() }], named)
            .await?;
    }
    match saved(&file) {
        Ok(saved) => {
            for (team, entry) in saved {
                let token = entry
                    .get("token")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if token.is_empty() || tokens.iter().any(|known| known == token) {
                    continue;
                }
                tokens.push(token.to_owned());
                if !is_quiet {
                    let name = entry.get("team_name").map_or(team, str_of);
                    tracing::info!("[Slack] Loaded saved token for workspace {name}");
                }
            }
        }
        Err(error) if !is_quiet => {
            tracing::warn!("[Slack] Failed to read {}: {error}", file.display());
        }
        Err(_) => {}
    }
    Ok(tokens)
}

fn saved(file: &Path) -> std::io::Result<Map<String, Value>> {
    let text = std::fs::read_to_string(file)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    Ok(serde_json::from_str(text)?)
}
