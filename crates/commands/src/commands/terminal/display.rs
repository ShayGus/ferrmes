//! How a client shows one message of a person: hidden, with a short title, or as an answer to another message. The
//! gateway saves it with the message, so that a second try and another program show the same.

use serde_json::{Value, json};

use super::{
    super::{
        loose::is_text,
        step::{Step, bound, refusal},
    },
    Params,
};
use crate::{
    python::{first_letters, strip},
    rules::{
        Rule,
        live::Live,
        macros::inner,
        values::{Tuple, is_true, members},
    },
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.session_display:submit_display_fields",
        &[],
        |call| {
            let mut params: Params = call.get("params")?;
            params.retain(|name, _| FIELDS.contains(&name.as_str()));
            Some(Value::from(params).into())
        },
    ),
    function!("gateway.session_display:admit_display", |call| {
        let any = Live::name(&call, "agent.reply_quote:normalize_reply_to");
        let checked = admitted(&any, &call.get("params")?).await;
        checked.map(|shown| match shown {
            Some(shown) => json!({"display_v1": shown}),
            None => json!({}),
        })
    }),
    function!("gateway.session_display:restore_display", |call| {
        let any = Live::name(&call, "agent.reply_quote:normalize_reply_to");
        restored(&any, call.get("committed")?).await
    }),
    inner!(
        "gateway.session_display:display_turn_scope",
        |call, admission_id: Value, committed: Value| {
            let shown = is_true(&committed).then_some(Tuple {
                items: (admission_id, committed),
            });
            bound(call, "gateway.session_display:_display_turn", shown)
        }
    ),
    inner!(
        "gateway.session_display:submission_turn_scope",
        |call, admission_id: Value, submission_id: Value, submission_ids: Value| {
            // The line of the chat keeps the name that the client gave its message. A client that closed too early
            // finds out with it if the message came through.
            let first = members(&submission_ids).and_then(|ids| ids.first());
            let sent = match first {
                Some(first) => json!({"submission_id": first, "submission_ids": submission_ids}),
                None => json!({"submission_id": submission_id}),
            };
            let sent = is_true(&submission_id).then_some(Tuple {
                items: (admission_id, sent),
            });
            bound(call, "gateway.session_display:_submission_turn", sent)
        }
    ),
    function!("gateway.session_display:admission_submission", |call| {
        let bound = Live::name(&call, "gateway.session_display:_submission_turn");
        of_event(&bound, Live::optional(&call, "event")).await
    }),
    function!("gateway.session_display:admission_display", |call| {
        let bound = Live::name(&call, "gateway.session_display:_display_turn");
        of_event(&bound, Live::optional(&call, "event")).await
    }),
    function!("gateway.session_display:worker_display_kwargs", |call| {
        let bound = Live::name(&call, "gateway.session_display:_display_turn");
        for_worker(&bound).await
    }),
];

const FIELDS: [&str; 3] = ["display_kind", "title_preview", "reply_to"];
const HIDDEN: &str = "hidden";
/// How many letters of a long message its title can come from.
const TITLE: usize = 1000;

/// What the gateway saves for the message. A client can only hide a message, so that a wrong word never shows a text of
/// a program as the text of a person.
async fn admitted(normalize: &Live<'_>, params: &Params) -> Step<Option<Params>> {
    let get = |name| params.get(name).filter(|value| !value.is_null());
    let mut shown = Params::new();
    if let Some(kind) = get("display_kind") {
        if kind != HIDDEN {
            return Err(refusal("invalid_params"));
        }
        shown.insert("kind".to_owned(), HIDDEN.into());
    }
    if let Some(title) = get("title_preview") {
        if !is_text(title) {
            return Err(refusal("invalid_params"));
        }
        let title = title.as_str().filter(|title| !strip(title).is_empty());
        if let Some(title) = title {
            shown.insert(
                "title_preview".to_owned(),
                first_letters(title, TITLE).into(),
            );
        }
    }
    if let Some(quote) = get("reply_to") {
        let quote: Value = normalize.call("", [quote]).await?;
        if quote.is_null() {
            return Err(refusal("invalid_params"));
        }
        shown.insert("reply_to".to_owned(), quote);
    }
    Ok((!shown.is_empty()).then_some(shown))
}

/// Checks what came from another program. Only what the gateway itself can save is right.
async fn restored(normalize: &Live<'_>, saved: Value) -> Step<Value> {
    let Some(fields) = saved.as_object().filter(|fields| !fields.is_empty()) else {
        return Err(refusal("invalid_params"));
    };
    super::check_names(fields, &["kind", "title_preview", "reply_to"])?;
    let get = |name| fields.get(name).cloned().unwrap_or_default();
    let mut params = Params::new();
    params.insert("display_kind".to_owned(), get("kind"));
    params.insert("title_preview".to_owned(), get("title_preview"));
    if is_true(&get("reply_to")) {
        params.insert("reply_to".to_owned(), get("reply_to"));
    }
    if admitted(normalize, &params).await?.as_ref() != Some(fields) {
        return Err(refusal("invalid_params"));
    }
    Ok(saved)
}

/// What the running turn has for its own message. A later message in the same task gets nothing.
async fn of_event(bound: &Live<'_>, event: Option<Live<'_>>) -> Step<Value> {
    let none = json!({});
    let (Some(bound), Some(event)) = (bound.make("get", ()).await?, event) else {
        return Ok(none);
    };
    let id: Value = bound.value(0).await?;
    let message = event.child("message_id").await?;
    let message: Value = match message {
        Some(message) => message.field("").await?,
        None => Value::Null,
    };
    if message != id {
        return Ok(none);
    }
    bound.value(1).await
}

/// The arguments with which another program saves the message of its turn.
async fn for_worker(bound: &Live<'_>) -> Step<Value> {
    let shown: Params = match bound.make("get", ()).await? {
        Some(bound) => bound.value(1).await?,
        None => Params::new(),
    };
    let mut named = Params::new();
    if shown.get("kind").is_some_and(|kind| kind == HIDDEN) {
        named.insert("persist_user_display_kind".to_owned(), HIDDEN.into());
    }
    let mut rest = shown;
    rest.retain(|name, value| {
        ["title_preview", "reply_to"].contains(&name.as_str()) && is_true(value)
    });
    if !rest.is_empty() {
        named.insert("persist_user_display_metadata".to_owned(), rest.into());
    }
    Ok(named.into())
}
