//! What a tool can ask the person during a turn: a login, a password, a code. The program that shows the chat answers,
//! or a card in a chat app. The functions are there only for one turn, because the next turn can have another person.

use serde_json::{Value, json};

use crate::{
    access::{
        ask::{Done, things},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::{is_true, str_of},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Truth},
    },
};

use super::tools::{attributes, error_of, give, given, inside, new, or_nothing, tell, with_all};

macro_rules! secret {
    ($name:literal) => {
        concat!("gateway.session_secret_prompt:secret_prompt_scope", $name)
    };
}

macro_rules! sudo {
    ($name:literal) => {
        concat!("gateway.session_sudo_prompt:sudo_prompt_scope", $name)
    };
}

macro_rules! vault {
    ($name:literal) => {
        concat!("gateway.session_vault_prompt:vault_prompt_scope", $name)
    };
}

macro_rules! card {
    ($name:literal) => {
        concat!("gateway.session_vault_code_card:", $name)
    };
}

macro_rules! unlock {
    ($name:literal) => {
        concat!("agent.vault_backends.unlock:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(secret!(""), |call| async {
        let Some(known) = viewer(call).await? else {
            return give(call).await;
        };
        let turn = Live::argument(call, "turn");
        let names = ["var_name", "prompt", "metadata"];
        let ask = turn
            .callback(secret!(".<locals>.callback"), known, &names)
            .await?;
        let bind = turn.other("tools.skills_tool:bind_turn_secret_capture");
        bind.within("", [ask], give(call)).await
    }),
    inner!(secret!(".<locals>.callback"), |call| ask_secret(call)),
    flow!(sudo!(""), |call| async {
        let Some(known) = viewer(call).await? else {
            return give(call).await;
        };
        let turn = Live::argument(call, "turn");
        let ask = turn
            .callback(sudo!(".<locals>.callback"), known, &[])
            .await?;
        let before = turn
            .made_by("tools.terminal_tool:_get_sudo_password_callback", ())
            .await?;
        let set = "tools.terminal_tool:set_sudo_password_callback";
        turn.function::<()>(set, [ask]).await?;
        let done = give(call).await;
        turn.function::<()>(set, [before]).await?;
        done
    }),
    inner!(sudo!(".<locals>.callback"), |call| async {
        let agent = Live::argument(call, "agent");
        let Some(chat) = chat(&agent).await? else {
            let id = str_of(&agent.given("session_id").field("").await?);
            tracing::warn!(
                "sudo prompt for session {id} not sent: the session is no longer in memory"
            );
            return Ok("".into());
        };
        let command = made("terminal_backends.sudo:get_sudo_prompt_command", &NONE);
        let command = made("gateway.run:_redact_approval_command", &[command]);
        let ask = agent.other("gateway.session_sudo_prompt:ask_sudo");
        let args = (inside(&chat, "event_stream"), given("session_id"), command);
        ask.call_named::<Value>("", args, json!({"cancelled": stops(&agent).await?}))
            .await
    }),
    flow!(card!("code_card_scope"), |call| code_card(call)),
    inner!(card!("code_card_scope.<locals>.code_prompt"), |call| {
        ask_card(call)
    }),
    flow!(vault!(""), |call| vault(call)),
    inner!(vault!(".<locals>.unlock_prompt"), |call| async {
        let what = json!({"backend": given("backend"), "display_name": given("display_name")});
        ask_vault(call, "vault.unlock_prompt", what, "UNLOCK_TIMEOUT_S").await
    }),
    inner!(vault!(".<locals>.save_login"), |call| async {
        // The name and the password come as one text. They go to the safe, and not to the agent.
        let what = json!({"origin": given("origin"), "site": given("site")});
        let text = ask_vault(call, "vault.save_login", what, "SAVE_LOGIN_TIMEOUT_S").await?;
        let login = text
            .as_str()
            .and_then(|text| serde_json::from_str::<Dictionary>(text).ok());
        Ok::<_, HermesError>(login.filter(|login| is_true(&login.value("password"))))
    }),
    inner!(vault!(".<locals>.code_prompt"), |call| async {
        let what = json!({"site": given("site"), "hint": given("hint")});
        ask_vault(call, "vault.code", what, "CODE_TIMEOUT_S").await
    }),
    inner!(vault!(".<locals>.ask.<locals>.<lambda>"), |call| async {
        let agent = Live::argument(call, "agent");
        let [is_stopped] = attributes(&agent, ["_interrupt_requested"]).await?;
        Ok::<_, HermesError>(is_true(&is_stopped))
    }),
];

const STOPS: &str = vault!(".<locals>.ask.<locals>.<lambda>");

/// The function that tells whether the person stopped the turn.
async fn stops<'a>(agent: &Live<'a>) -> Done<Option<Live<'a>>> {
    agent.callback(STOPS, json!({"agent": agent}), &[]).await
}

/// What a question needs to know: the chat, when a program of the person shows it.
async fn viewer(call: &Call) -> Done<Option<Value>> {
    let turn = Live::argument(call, "turn");
    let is_local = "gateway.run_turn_progress:local_viewer_turn";
    if !turn.function::<Truth>(is_local, [&turn]).await?.0 {
        return Ok(None);
    }
    let part = |place| {
        made(
            "operator:getitem",
            &(inside(&turn, "_approval_owner"), place),
        )
    };
    Ok(Some(
        json!({"authority": part(0), "session_id": part(1), "agent": given("agent")}),
    ))
}

/// The chat of the question, when it is still open.
async fn chat<'a>(near: &Live<'a>) -> Done<Option<Live<'a>>> {
    near.given("authority")
        .make("sessions.get", [given("session_id")])
        .await
}

/// Asks for a login that a skill needs. The agent only learns that it is there, and never sees it.
async fn ask_secret(call: &Call) -> Done<Value> {
    let agent = Live::argument(call, "agent");
    let skipped = || {
        let args = (given("var_name"), "cancelled", "Secret setup was skipped.");
        made("gateway.session_secret_prompt:_skipped", &args)
    };
    let Some(chat) = chat(&agent).await? else {
        return Ok(skipped());
    };
    let mut params = json!({"env_var": given("var_name"), "prompt": given("prompt")});
    // Python can leave this argument out.
    let more: Option<Value> = call.get("metadata");
    if more.as_ref().is_some_and(is_true) {
        params["metadata"] = given("metadata");
    }
    let args = (
        inside(&chat, "event_stream"),
        given("session_id"),
        "secret",
        params,
    );
    let named = json!({
        "timeout": Object::name("gateway.session_secret_prompt:SECRET_TIMEOUT_S"), "cancelled": stops(&agent).await?,
    });
    let ask = agent.other("gateway.session_server_requests:ask_viewer");
    let Some(value) = ask.make_named("", args, named).await? else {
        return Ok(skipped());
    };
    if !value.is_true().await? {
        return Ok(skipped());
    }
    let saved = agent.other("hermes_cli.config:save_env_value_secure");
    let saved: Value = saved.call("", (given("var_name"), value)).await?;
    let done = json!({
        "skipped": false,
        "message": "Secret stored securely. The secret value was not exposed to the model.",
    });
    Ok(with_all(saved, done))
}

const CALLBACKS: [(&str, &str); 3] = [
    (
        unlock!("get_unlock_prompt_callback"),
        unlock!("set_unlock_prompt_callback"),
    ),
    (
        unlock!("get_save_login_prompt_callback"),
        unlock!("set_save_login_prompt_callback"),
    ),
    (
        unlock!("get_code_prompt_callback"),
        unlock!("set_code_prompt_callback"),
    ),
];

/// The questions of the safe for passwords. A chat app gets only the question for a code.
async fn vault(call: &Call) -> Done<()> {
    const SESSION: &str = unlock!("get_current_session_id");
    const SET_SESSION: &str = unlock!("set_current_session_id");
    let turn = Live::argument(call, "turn");
    let Some(known) = viewer(call).await? else {
        let scope = turn.other(card!("code_card_scope"));
        return scope.within("", (&turn, given("agent")), give(call)).await;
    };
    let mut before = Vec::new();
    for (get, _) in CALLBACKS {
        before.push(turn.made_by(get, ()).await?);
    }
    let session = turn.made_by(SESSION, ()).await?;
    let asks: [(&str, &[&str]); 3] = [
        (
            vault!(".<locals>.unlock_prompt"),
            &["backend", "display_name"],
        ),
        (vault!(".<locals>.save_login"), &["origin", "site"]),
        (vault!(".<locals>.code_prompt"), &["site", "hint"]),
    ];
    for ((_, set), (name, parameters)) in CALLBACKS.into_iter().zip(asks) {
        let ask = turn.callback(name, known.clone(), parameters).await?;
        turn.function::<()>(set, [ask]).await?;
    }
    // A safe that this turn opens is closed at the end of the chat.
    turn.function::<()>(SET_SESSION, [&known["session_id"]])
        .await?;
    let done = give(call).await;
    for ((_, set), before) in CALLBACKS.into_iter().zip(before) {
        turn.function::<()>(set, [before]).await?;
    }
    turn.function::<()>(SET_SESSION, [session]).await?;
    done
}

/// Asks the program that shows the chat. No answer is an error and not a "no", because the person maybe never saw it.
async fn ask_vault(call: &Call, method: &str, what: Value, limit: &str) -> Done<Value> {
    let agent = Live::argument(call, "agent");
    let mut answer = None;
    if let Some(chat) = chat(&agent).await? {
        let limit = Object::name(&format!("gateway.session_vault_prompt:{limit}"));
        let args = (
            inside(&chat, "event_stream"),
            given("session_id"),
            method,
            what,
        );
        let named = json!({"timeout": limit, "cancelled": stops(&agent).await?});
        let ask = agent.other("gateway.session_server_requests:ask_viewer_result");
        answer = ask
            .call_named::<Option<Dictionary>>("", args, named)
            .await?;
    }
    let Some(answer) = answer else {
        return Err(error_of(&agent, unlock!("VaultPromptUnavailable"), ()).await?);
    };
    let value = answer.value("value");
    Ok(if value.is_string() { value } else { "".into() })
}

/// The question for a code in a chat app. It is only for the person who wrote the message.
async fn code_card(call: &Call) -> Done<()> {
    let turn = Live::argument(call, "turn");
    let adapter = turn.made_by(card!("_code_card_adapter"), [&turn]).await?;
    let user = turn.known_field::<Value>("_ctx.source.user_id").await?;
    let user = or_nothing(&user.unwrap_or_default());
    if adapter.is_none() || user.is_empty() {
        // Without a person, everybody in the chat could answer.
        return give(call).await;
    }
    let requests = turn.other("builtins:list").part_of("", ()).await?;
    let is_open = turn.other("builtins:list").part_of("", [[true]]).await?;
    let lock = new(&turn, "threading:Lock").await?;
    let known = json!({
        "turn": &turn, "agent": given("agent"), "user_id": user, "open_requests": &requests, "scope_open": &is_open,
        "scope_lock": &lock,
    });
    let name = card!("code_card_scope.<locals>.code_prompt");
    let ask = turn.callback(name, known, &["site", "hint"]).await?;
    let [_, _, (get, set)] = CALLBACKS;
    let before = turn.made_by(get, ()).await?;
    turn.function::<()>(set, [ask]).await?;
    let done = give(call).await;
    turn.function::<()>(set, [before]).await?;
    // A tool that took too long can still wait for a card. It stops now.
    let close = async {
        is_open.put("", 0, false).await?;
        things(&turn, made("builtins:list", &[&requests])).await
    };
    for request in lock.hold("", close).await? {
        tell(&request, "cancel", ()).await?;
    }
    done
}

/// Sends the card and waits for the code.
async fn ask_card(call: &Call) -> Done<Value> {
    let turn = Live::argument(call, "turn");
    // The bot can be a new one since the start of the turn.
    let bot = turn.made_by(card!("_code_card_adapter"), [&turn]).await?;
    let request = new(&turn, card!("_CodeRequest")).await?;
    let is_open = async {
        let is_open: bool = turn.given("scope_open").value(0).await?;
        if is_open && bot.is_some() {
            tell(&turn.given("open_requests"), "append", [&request]).await?;
        }
        Ok(is_open)
    };
    let is_open = turn.given("scope_lock").hold("", is_open).await?;
    let refused = || error_of(&turn, unlock!("VaultPromptUnavailable"), ());
    let Some(bot) = bot.filter(|_| is_open) else {
        return Err(refused().await?); // a tool that lives longer than its turn asks nothing more
    };
    let limit = Object::name("gateway.session_vault_prompt:CODE_TIMEOUT_S");
    let named = json!({
        "user_id": given("user_id"), "submit": inside(&request, "submit"), "timeout_s": limit,
        "metadata": inside(&turn, "_ctx._status_thread_metadata"),
    });
    let args = (
        inside(&turn, "_ctx._status_chat_id"),
        given("site"),
        given("hint"),
    );
    let sent = bot
        .later_named("send_vault_code_prompt", args, named)
        .await?;
    let sent = turn
        .make("_schedule", (sent, "Vault code card failed to schedule"))
        .await?;
    let wait = json!({"timeout": Object::name("gateway.run_turn_runner_clarify_delivery:SEND_ACK_WINDOW")});
    let outcome = turn.other("gateway.run:_approval_send_outcome");
    let outcome: Value = outcome.call_named("", [sent], wait).await?;
    // With "ambiguous", the card is maybe there and only the answer of the chat app is late.
    if outcome != "sent" && outcome != "ambiguous" {
        tell(&request, "close", ()).await?;
        return Err(refused().await?);
    }
    let agent = turn.given("agent");
    let beat = made(
        "approval.human_wait:activity_heartbeat",
        &["waiting for a one-time code"],
    );
    let key: Value = turn.field("_ctx.session_key").await?;
    let key = if is_true(&key) { key } else { Value::Null };
    let stops = stops(&agent).await?;
    let wait = async { request.call::<Value>("wait", (limit, stops, beat)).await };
    let code = turn
        .other("approval.human_wait:human_wait_window")
        .within("", [key], wait)
        .await?;
    if is_true(&code) {
        Ok(code)
    } else {
        Err(refused().await?)
    }
}
