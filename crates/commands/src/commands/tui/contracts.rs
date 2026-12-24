//! What a client can ask, and which fields a request, an answer and a message have. Pydantic checks the fields.

use serde_json::{Map, Value, json};

use crate::{
    commands::{
        loose::to_text,
        step::{Step, is_a, read},
    },
    python::{repr, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::inner,
        values::{Tuple, is_true, is_word},
    },
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "tui_gateway.contracts.registry:unknown_method_message",
        &[],
        |call| {
            let name = to_text(&call.get("method")?);
            Some(format!("unknown method: {name} — not available on this Hermes backend").into())
        },
    ),
    function!("tui_gateway.contracts.registry:_declare", |call| {
        let entry = Live::argument(&call, "entry");
        declare(&Live::argument(&call, "table"), &entry).await
    })
    .keeps(&["table", "entry"]),
    function!("tui_gateway.contracts.registry:method", |call| {
        new_entry(&call, "MethodContract", "METHODS").await
    })
    .keeps(CLASSES),
    function!("tui_gateway.contracts.registry:canonical_method", |call| {
        new_entry(&call, "MethodContract", "CANONICAL_METHODS").await
    })
    .keeps(CLASSES),
    function!("tui_gateway.contracts.registry:server_request", |call| {
        new_entry(&call, "ServerRequestContract", "SERVER_REQUESTS").await
    })
    .keeps(CLASSES),
    function!(
        "tui_gateway.contracts.registry:canonical_namespace",
        |call| {
            let params = Live::argument(&call, "params");
            let (name, prefix): (String, String) = (call.get("name")?, call.get("prefix")?);
            let more: (Value, Value) = (call.get("capability")?, call.get("doc")?);
            if name.starts_with(&prefix) {
                let entry = (&name, prefix, more.0, &params, more.1);
                add(&params, "NamespaceContract", entry, "CANONICAL_NAMESPACES").await
            } else {
                let (name, prefix) = (repr(&name.into()), repr(&prefix.into()));
                let why = format!("namespace {name} must start with its prefix {prefix}");
                Err(HermesError::new("builtins:RuntimeError", why))
            }
        }
    )
    .keeps(CLASSES),
    function!("tui_gateway.contracts.registry:event", |call| {
        let any = Live::name(&call, OWN);
        let entry: (String, _, Value) = (
            call.get("name")?,
            Live::optional(&call, "payload"),
            call.get("doc")?,
        );
        add(&any, "EventContract", entry, "EVENTS").await
    })
    .keeps(&["payload"]),
    inner!(
        "tui_gateway.contracts.connectors:ConnectorsConnectParams._one_connector_per_alias",
        |call| async {
            let request = Live::argument(call, "self");
            checked(one_account(&request).await?, request)
        }
    ),
    inner!(
        "tui_gateway.contracts.groups_bot_relay:BotRelayDeliverResult._admitted_or_refused",
        |call| async {
            let answer = Live::argument(call, "self");
            checked(one_receipt(&answer).await?, answer)
        }
    ),
    inner!(
        "tui_gateway.contracts.server_requests:ApprovalRequestParams._names_its_folder_or_site",
        |call| async {
            let question = Live::argument(call, "self");
            checked(has_place(&question).await?, question)
        }
    ),
    function!("tui_gateway.contracts.registry:_report", |call| {
        let error = Live::argument(&call, "exc");
        let (kind, name): (String, String) = (call.get("kind")?, to_text(&call.get("name")?));
        report(&error, &kind, &name).await
    }),
    function!("tui_gateway.contracts.registry:validate_params", |call| {
        let contract = Live::argument(&call, "contract");
        let params = Live::argument(&call, "params");
        let unknown = unknown_field(&contract, &params).await;
        unknown.map(|unknown| match unknown {
            Some(why) => json!(Tuple {
                items: (Value::Null, why)
            }),
            None => json!(Tuple {
                items: (&params, Value::Null)
            }),
        })
    })
    .keeps(FIELDS),
    function!(
        "tui_gateway.contracts.registry:canonical_param_problems",
        |call| {
            let contract = Live::argument(&call, "contract");
            wrong_fields(&contract, &Live::argument(&call, "params")).await
        }
    )
    .keeps(FIELDS),
    function!(
        "tui_gateway.contracts.registry:check_params_accepted",
        |call| {
            let contract = Live::argument(&call, "contract");
            let params = Live::argument(&call, "params");
            check(&contract, "params", &params, "params accepted by").await
        }
    )
    .keeps(FIELDS),
    function!("tui_gateway.contracts.registry:check_result", |call| {
        let contract = Live::argument(&call, "contract");
        let result = Live::argument(&call, "result");
        check(&contract, "result", &result, "result of").await
    })
    .keeps(FIELDS),
    function!("tui_gateway.contracts.registry:check_payload", |call| {
        let any = Live::name(&call, OWN);
        let payload = Live::optional(&call, "payload");
        check_message(&any, &call.get::<Value>("name")?, payload.as_ref()).await
    })
    .keeps(FIELDS),
    function!("tui_gateway.contracts.registry:_no_payload_error", |call| {
        refuse_fields(&Live::argument(&call, "payload")).await
    })
    .keeps(FIELDS),
];

/// The arguments that are classes or that can be large. They stay in Python.
const CLASSES: &[&str] = &["params", "result"];
const FIELDS: &[&str] = &["contract", "params", "result", "payload"];
const OWN: &str = "tui_gateway.contracts.registry:STRICT";
const REFUSED: &str = "pydantic:ValidationError";

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("tui_gateway.contracts.registry:{name}"))
}

/// What a validator of Pydantic gives: the object itself, or a `ValueError` with the reason.
fn checked<'a>(why: Option<&str>, own: Live<'a>) -> Step<Live<'a>> {
    match why {
        Some(why) => Err(HermesError::new("builtins:ValueError", why)),
        None => Ok(own),
    }
}

/// A name and a repair are for one account of one app.
async fn one_account(request: &Live<'_>) -> Step<Option<&'static str>> {
    let names = ["alias", "connection_id", "reconnect"];
    let Tuple {
        items: (name, account, is_repair),
    }: Tuple<(Value, Value, Value)> = read(request, &names).await?;
    if name.is_null() && account.is_null() {
        return Ok(None);
    }
    let is_one = request.part("connectors").await?.length().await? == 1;
    if !name.is_null() && !is_one {
        return Ok(Some(
            "alias names one account, so it takes exactly one connector",
        ));
    }
    if !account.is_null() && (!is_true(&is_repair) || !is_one || is_true(&name)) {
        return Ok(Some(
            "connection_id repairs one account: it needs reconnect, one connector and no alias",
        ));
    }
    Ok(None)
}

/// A message for another bot has the number of its place in the queue, or it is refused.
async fn one_receipt(answer: &Live<'_>) -> Step<Option<&'static str>> {
    let names = ["admission_id", "refused", "status"];
    let Tuple {
        items: (place, is_refused, state),
    }: Tuple<(Value, Value, Value)> = read(answer, &names).await?;
    let is_good = place.is_null() == (is_refused == true)
        && (!is_true(&is_refused) || is_word(&state, "failed"));
    Ok((!is_good).then_some(
        "a deliver result names its admission, or is a refused failed receipt without one",
    ))
}

async fn has_place(question: &Live<'_>) -> Step<Option<&'static str>> {
    let Tuple {
        items: (kind, path, host),
    }: Tuple<(Value, Option<String>, Option<String>)> =
        read(question, &["kind", "path", "host"]).await?;
    let is_empty = |text: Option<String>| text.is_none_or(|text| strip(&text).is_empty());
    Ok(if is_word(&kind, "access") && is_empty(path) {
        Some("an access request needs a path")
    } else if is_word(&kind, "network") && is_empty(host) {
        Some("a network request needs a host")
    } else {
        None
    })
}

async fn declare(table: &Live<'_>, entry: &Live<'_>) -> Step<Value> {
    let name: Value = entry.field("name").await?;
    if table.call("__contains__", [&name]).await? {
        let why = format!("contract declared twice: {}", to_text(&name));
        return Err(HermesError::new("builtins:RuntimeError", why));
    }
    table.put("", name, entry).await?;
    Ok(Value::Null)
}

async fn new_entry(call: &crate::rules::Call, class: &str, table: &str) -> Step<Value> {
    let params = Live::argument(call, "params");
    let get = |name: &str| call.get::<Value>(name).unwrap_or_default();
    let entry = (
        get("name"),
        &params,
        Live::argument(call, "result"),
        get("doc"),
    );
    add(&params, class, entry, table).await
}

async fn add(
    any: &Live<'_>,
    class: &str,
    fields: impl serde::Serialize,
    table: &str,
) -> Step<Value> {
    let entry = own(any, class).part_of("", fields).await?;
    declare(&own(any, table), &entry).await?;
    Ok(json!(entry))
}

/// A test stops when Hermes breaks its own contract, and a gateway only writes it down.
async fn report(error: &Live<'_>, kind: &str, name: &str) -> Step<Value> {
    let text: String = error.function("builtins:str", [error]).await?;
    let name = repr(&name.into());
    if is_true(&own(error, "STRICT").field("").await?) {
        let why = format!("{kind} {name} violates its contract: {text}");
        let class = "tui_gateway.contracts.registry:ContractViolation";
        return Err(HermesError::new(class, why).because(&HermesError::made(REFUSED, error)));
    }
    tracing::error!("{kind} {name} violates its wire contract: {text}");
    Ok(Value::Null)
}

/// The error of Pydantic if the fields do not fit.
async fn problem(
    contract: &Live<'_>,
    model: &str,
    fields: impl serde::Serialize,
) -> Step<Option<HermesError>> {
    let check = format!("{model}.model_validate");
    let check = check.trim_start_matches('.');
    match contract.make(check, [fields]).await {
        Ok(_) => Ok(None),
        Err(error) if is_a(contract, &error, &[REFUSED]).await? => Ok(Some(error)),
        Err(error) => Err(error),
    }
}

/// What is wrong, and where.
struct Wrong {
    kind: Value,
    place: String,
    why: Value,
}

async fn wrongs(any: &Live<'_>, error: &HermesError) -> Step<Vec<Wrong>> {
    let errors = any
        .other("operator:methodcaller")
        .part_of("", ["errors"])
        .await?;
    let errors: Vec<Map<String, Value>> = errors.call("", [error]).await?;
    let wrong = |error: Map<String, Value>| {
        let get = |name: &str| error.get(name).cloned().unwrap_or_default();
        let place = get("loc")["$tuple"].as_array().map(|place| {
            let place: Vec<_> = place.iter().map(to_text).collect();
            place.join(".")
        });
        Wrong {
            kind: get("type"),
            place: place
                .filter(|place| !place.is_empty())
                .unwrap_or_else(|| "params".to_owned()),
            why: get("msg"),
        }
    };
    Ok(errors.into_iter().map(wrong).collect())
}

/// Only a field that Hermes does not know is refused here. The function for the request checks the values.
async fn unknown_field(contract: &Live<'_>, params: &Live<'_>) -> Step<Option<String>> {
    let Some(error) = problem(contract, "params", params).await? else {
        return Ok(None);
    };
    let wrongs = wrongs(contract, &error).await?;
    let Some(wrong) = wrongs.iter().find(|wrong| wrong.kind == "extra_forbidden") else {
        return Ok(None);
    };
    let name = to_text(&contract.field("name").await?);
    let (place, why) = (&wrong.place, to_text(&wrong.why));
    Ok(Some(format!(
        "invalid params for {name}: {place}: {why} — the client and the Hermes backend are out of sync (different \
         versions); run `hermes update` and restart both"
    )))
}

async fn wrong_fields(contract: &Live<'_>, params: &Live<'_>) -> Step<Vec<String>> {
    let Some(error) = problem(contract, "params", params).await? else {
        return Ok(Vec::new());
    };
    let wrongs = wrongs(contract, &error).await?;
    let name: Value = contract.field("name").await?;
    let is_shared: bool = own(contract, "METHODS")
        .call("__contains__", [name])
        .await?;
    let counts = |wrong: &Wrong| {
        if is_shared {
            wrong.kind != "missing"
        } else {
            wrong.kind == "extra_forbidden" || wrong.kind == "missing"
        }
    };
    let wrongs = wrongs.into_iter().filter(counts);
    Ok(wrongs.map(|wrong| wrong.place).collect())
}

async fn check(contract: &Live<'_>, model: &str, fields: &Live<'_>, what: &str) -> Step<Value> {
    let Some(error) = problem(contract, model, fields).await? else {
        return Ok(Value::Null);
    };
    let name: Value = contract.field("name").await?;
    own(contract, "_report").call("", (what, name, error)).await
}

async fn check_message(any: &Live<'_>, name: &Value, payload: Option<&Live<'_>>) -> Step<Value> {
    let Some(contract) = own(any, "EVENTS").make("get", [name]).await? else {
        return Ok(Value::Null);
    };
    let is_there = match payload {
        Some(payload) => payload.is_true().await?,
        None => false,
    };
    let payload = payload.filter(|_| is_there);
    let error = if contract.child("payload").await?.is_none() {
        let Some(payload) = payload else {
            return Ok(Value::Null);
        };
        let refuse = own(any, "_no_payload_error");
        Some(refuse.call::<HermesError>("", [payload]).await?)
    } else {
        let fields = payload.map_or_else(|| json!({}), |payload| json!(payload));
        problem(&contract, "payload", fields).await?
    };
    let Some(error) = error else {
        return Ok(Value::Null);
    };
    own(any, "_report")
        .call("", ("payload of", name, error))
        .await
}

/// The error for a message that must have no fields.
async fn refuse_fields(payload: &Live<'_>) -> Step<Value> {
    let base = Tuple {
        items: [own(payload, "Payload")],
    };
    let class = payload.other("types:new_class");
    let class = class.part_of("", ("_Empty", base)).await?;
    match problem(&class, "", payload).await? {
        Some(error) => Ok(json!(error)),
        None => Err(HermesError::new("builtins:AssertionError", "unreachable")),
    }
}
