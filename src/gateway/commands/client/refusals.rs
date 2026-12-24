//! What a client gets when the gateway refuses a request, and the line about it in the log.

use serde_json::{Value, json};

use super::super::{loose::to_text, step::Step};
use crate::gateway::{
    python::{first_letters, repr},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_controls:_refusal_data", |call| {
        let any = Live::argument(&call, "exc");
        data(&any, &call.get("exc")?).await
    }),
    function!("gateway.session_controls:_profile_label", |call| {
        let any = Live::argument(&call, "profile_id");
        label(&any, &call.get("profile_id")?).await
    }),
    function!("gateway.session_controls:_log_refusal", |call| {
        let any = Live::argument(&call, "exc");
        let (profile, method) = (call.get("profile")?, call.get("method")?);
        let logged = log(&any, &profile, &method, &call.get("exc")?).await;
        logged.map(|()| Value::Null)
    }),
];

/// The answer to a request that failed.
pub(super) fn failed(
    id: &Value,
    code: impl Into<Value>,
    message: impl Into<Value>,
    data: impl Into<Value>,
) -> Value {
    let (code, message, data) = (code.into(), message.into(), data.into());
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message, "data": data}})
}

/// The answer to a request that the gateway refused.
pub(super) async fn refused(
    any: &Live<'_>,
    id: &Value,
    method: &Value,
    profile: &Value,
    error: &HermesError,
) -> Step<Value> {
    log(any, profile, method, error).await?;
    // Some parts have the codes of an older version, because the clients know them.
    let or = |name: &str, other: Value| {
        if error.has(name) {
            error.field(name).clone()
        } else {
            other
        }
    };
    let code = or("wire_code", 4001.into());
    let message = or("wire_message", error.field("reason").clone());
    Ok(failed(id, code, message, data(any, error).await?))
}

/// The answer when the database failed. A client tries again.
pub(super) async fn no_storage(
    any: &Live<'_>,
    id: &Value,
    method: &Value,
    profile: &Value,
    chat: &Value,
    error: &HermesError,
) -> Step<Value> {
    log_storage(any, profile, method, chat, error).await?;
    let data = storage_data(any, json!(error)).await?;
    Ok(failed(id, 5001, "storage_unavailable", data))
}

/// `error` can be `None`. A client shows that the disk is full.
async fn storage_data(any: &Live<'_>, error: Value) -> Step<Value> {
    let is_full = "storage_errors:is_disk_full_error";
    let mut data = json!({"reason": "storage_unavailable"});
    if is_true(&any.function(is_full, [error]).await?) {
        data["cause"] = "disk_full".into();
    }
    Ok(data)
}

/// The reason, and what is wrong with which field.
async fn data(any: &Live<'_>, error: &HermesError) -> Step<Value> {
    let reason = error.field("reason");
    let mut data = if reason == "storage_unavailable" {
        let cause = (error, "__cause__", Value::Null);
        let cause = any.made_by("builtins:getattr", cause).await?;
        storage_data(any, json!(cause)).await?
    } else {
        json!({"reason": reason})
    };
    for name in ["field", "detail"] {
        let value = error.field(name);
        if is_true(value) {
            data[name] = value.clone();
        }
    }
    for name in ["revision", "execution_generation"] {
        let value = error.field(name);
        if value.is_i64() || value.is_boolean() {
            data[name] = value.clone();
        }
    }
    if *error.field("admitted") == false {
        data["admitted"] = false.into();
    }
    // A client keeps only plain values.
    for (name, value) in error.field("holder").as_object().into_iter().flatten() {
        data[format!("holder_{name}")] = value.clone();
    }
    Ok(data)
}

/// The name of a profile for the log, without its folder.
async fn label(any: &Live<'_>, profile: &Value) -> Step<Value> {
    if !is_true(profile) {
        return Ok("default".into());
    }
    let text = to_text(profile);
    if !text.contains(['/', '\\']) {
        return Ok(text.into());
    }
    let find = "hermes_constants:profile_name_for_home";
    let name: Value = any.function(find, [text]).await?;
    Ok(if is_true(&name) {
        name
    } else {
        "default".into()
    })
}

/// One line for each refusal. Most of them say only something about the client. A client that asks again and again
/// must not fill the log.
pub(super) async fn log(
    any: &Live<'_>,
    profile: &Value,
    method: &Value,
    error: &HermesError,
) -> Step<()> {
    let part = |name: &str| {
        let value = error.field(name);
        is_true(value).then(|| format!(" {name}={}", to_text(value)))
    };
    let (field, detail) = (part("field"), part("detail"));
    let reason = to_text(error.field("reason"));
    let of_profile = label(any, profile).await?;
    let is_named = field.is_some() || detail.is_some();
    let field = field.unwrap_or_default();
    let detail = detail.unwrap_or_default();
    let line = format!(
        "{} refused for profile={}: {reason}{field}{detail}",
        to_text(method),
        to_text(&of_profile)
    );
    let of = error.field("field").as_str();
    if reason == "session_busy" || !is_named {
        tracing::debug!("{line}");
    } else if of == Some("request_id") && reason == "admission_conflict" {
        tracing::info!("{line}");
    } else if (reason == "storage_unavailable" || of == Some("subscription"))
        && was_seen(any, (method, of_profile, reason, field, detail)).await?
    {
        tracing::debug!("{line}");
    } else {
        tracing::warn!("{line}");
    }
    Ok(())
}

/// Whether this refusal was in the log before.
async fn was_seen(any: &Live<'_>, key: impl serde::Serialize) -> Step<bool> {
    const MOST: usize = 512;
    let seen = any.other("gateway.session_controls:_STORAGE_REFUSALS");
    let key = json!(Tuple { items: key });
    if seen.call("__contains__", [&key]).await? {
        return Ok(true);
    }
    if seen.length().await? < MOST {
        seen.call::<Value>("add", [key]).await?;
    }
    Ok(false)
}

/// The line has what the database said, because the client gets only a plain reason.
async fn log_storage(
    any: &Live<'_>,
    profile: &Value,
    method: &Value,
    chat: &Value,
    error: &HermesError,
) -> Step<()> {
    let mut shown = repr(chat);
    let length = shown.chars().count();
    if length > 64 {
        let start = first_letters(&shown, 48);
        shown = format!("{start}… ({length} chars)");
    }
    // A client tries again and again, so the log has the lines of the Python code only one time.
    let traced = any.other("gateway.session_controls:_STORAGE_TRACEBACKS");
    let kind = json!(Tuple {
        items: (method, error.class_name())
    });
    let is_first = !traced.call::<bool>("__contains__", [&kind]).await?;
    traced.call::<Value>("add", [kind]).await?;
    let text = "%s storage failure for profile=%s session_id=%s: %s";
    let args = (
        text,
        method,
        label(any, profile).await?,
        shown,
        error.text(),
    );
    let trace = if is_first { json!(error) } else { false.into() };
    let log = any.other("gateway.session_controls:logger");
    log.call_named::<Value>("warning", args, json!({"exc_info": trace}))
        .await
        .map(drop)
}
