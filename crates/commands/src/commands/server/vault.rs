//! The saved logins and cards of a person, and the programs that keep passwords. A list never has a secret in it.

use serde_json::{Map, Value, json};

use super::{
    super::step::{Step, except, is_a, read},
    Request,
};
use crate::{
    python::{parse, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::inner,
        values::{Plain, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_vault:_.vault.list", |call| {
        let request = Request::of(&call)?;
        let answer = all(&request).await;
        said(&request, answer)
    }),
    function!("tui_gateway.methods_vault:_.vault.sources", |call| {
        sources(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_vault:_.vault.source.set", |call| {
        switch(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_vault:_.vault.unlock", |call| {
        unlock(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_vault:_.vault.lock", |call| {
        let request = Request::of(&call)?;
        let name = Some(raw(&request, "name")).filter(|name| !name.is_empty());
        let locked = request.any.function::<Value>(LOCK, [name]).await;
        locked.map(|_| request.ok(json!({"locked": true})))
    }),
    function!("tui_gateway.methods_vault:_.vault.add", |call| {
        add(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_vault:_.vault.update", |call| {
        update(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_vault:_.vault.remove", |call| {
        let request = Request::of(&call)?;
        let answer = remove(&request).await;
        said(&request, answer)
    }),
    function!("tui_gateway.methods_vault:_.vault.preview.fill", |call| {
        fill(&Request::of(&call)?).await
    }),
    inner!(ASK, |call, payload: Plain| async {
        let any = Live::argument(call, "caller");
        let named = json!({"timeout": 30, "transport": any});
        let send = any.other("tui_gateway.server_requests:send");
        let answer: Option<Plain> = send
            .call_named("", ("preview.act", "", payload), named)
            .await?;
        let answer = answer.map(|Plain(answer)| answer).filter(is_true);
        Ok(Plain(answer.map_or(json!(""), |mut answer| {
            answer.get_mut("value").map_or(json!(""), Value::take)
        })))
    }),
    inner!(FILL, |call, handle: String| async {
        let named = json!({"task_id": "desktop-browser-bar", "with_identifier": true});
        let fill = Live::name(call, "tools.browser_vault_tool:browser_vault_fill");
        fill.call_named::<Value>("", [handle], named).await
    }),
];

const ASK: &str = "tui_gateway.methods_vault:_.<locals>.ask";
const FILL: &str = "tui_gateway.methods_vault:_.<locals>.<lambda>";

const PLACES: &str = "agent.vault_backends:enabled_backends";
const PROGRAMS: &str = "agent.vault_backends.base:external_backend_classes";
const LOCKED: &str = "agent.vault_backends:UnlockRequired";
const LOCK: &str = "agent.vault_backends.unlock:lock";
const STORE: &str = "agent.vault_store:get_vault_store";

const ERROR: i64 = 5095;
/// Another window changed the login first.
const CHANGED: i64 = 5195;

/// The answer to a request where each error is a refusal.
fn said(request: &Request<'_>, answer: Step<Value>) -> Step<Value> {
    Ok(except(answer)?.unwrap_or_else(|error| request.no(ERROR, error.text())))
}

/// The text of a field with the space around it, and an empty one where there is none.
fn raw(request: &Request<'_>, name: &str) -> String {
    let value = request.get(name);
    if is_true(value) {
        str_of(value)
    } else {
        String::new()
    }
}

/// The places that keep logins: Hermes itself, and the programs for passwords that are here.
async fn places<'a>(request: &Request<'a>) -> Step<Vec<Live<'a>>> {
    list(&request.any.other(PLACES).part_of("", ()).await?).await
}

async fn list<'a>(all: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let mut list = Vec::new();
    for at in 0..all.length().await? {
        list.extend(all.item(at).await?);
    }
    Ok(list)
}

async fn all(request: &Request<'_>) -> Step<Value> {
    let mut items = Vec::new();
    for place in places(request).await? {
        if place.field("needs_unlock").await? && !place.call("is_unlocked", ()).await? {
            continue;
        }
        let found = match place.part_of("list_items", ()).await {
            // The program can end the login while it reads. The other places still show.
            Err(error) if is_a(&request.any, &error, &[LOCKED]).await? => continue,
            found => found?,
        };
        let name: Value = place.field("name").await?;
        for item in list(&found).await? {
            let Plain(mut item) = item.call("to_dict", ()).await?;
            item["backend"] = name.clone();
            items.push(Plain(item));
        }
    }
    Ok(request.ok(json!({"items": items})))
}

async fn sources(request: &Request<'_>) -> Step<Value> {
    let mut here = Vec::new();
    for place in places(request).await? {
        here.push((place.field::<String>("name").await?, place));
    }
    let own = json!({
        "name": "local", "display_name": "Hermes vault", "enabled": true, "needs_unlock": false, "unlocked": true,
        "installed": true,
    });
    let mut rows = vec![own];
    for program in list(&request.any.other(PROGRAMS).part_of("", ()).await?).await? {
        let (name, title): (String, Value) = read::<Tuple<_>>(&program, &["name", "display_name"])
            .await?
            .items;
        let place = here.iter().rfind(|(other, _)| *other == name);
        let is_open = match place {
            Some((_, place)) => is_true(&place.call("is_unlocked", ()).await?),
            None => false,
        };
        let is_here: Value = request
            .any
            .function("agent.vault_backends.base:is_installed", [&name])
            .await?;
        rows.push(json!({
            "name": name, "display_name": title, "enabled": place.is_some(), "needs_unlock": true,
            "unlocked": is_open, "installed": is_here,
        }));
    }
    Ok(request.ok(json!({"sources": rows})))
}

/// Uses a program for passwords, or no longer.
async fn switch(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let name = raw(request, "name");
    let mut is_known = false;
    for program in list(&any.other(PROGRAMS).part_of("", ()).await?).await? {
        is_known |= program.field::<String>("name").await? == name;
    }
    if !is_known {
        return Ok(request.no(ERROR, format!("unknown vault source: {name}")));
    }
    let is_on = request.is_set("enabled");
    let settings = any
        .other("hermes_cli.config:load_config")
        .part_of("", ())
        .await?;
    let section = any.other("hermes_cli.config:_ensure_dict");
    let vault = section.part_of("", (&settings, "vault")).await?;
    let section = section.part_of("", (vault, &name)).await?;
    if is_on {
        // A program that is here is on by itself.
        section
            .call::<Value>("pop", ("enabled", Value::Null))
            .await?;
    } else {
        section.put("", "enabled", false).await?;
        // Before the lock, because a refused change cannot take that back.
        any.function::<Value>("hermes_cli.config_backend:refuse_ignored_write", ())
            .await?;
        any.function::<Value>(LOCK, [&name]).await?;
    }
    any.function::<Value>("hermes_cli.config:save_config", [settings])
        .await?;
    Ok(request.ok(json!({"name": name, "enabled": is_on})))
}

async fn unlock(request: &Request<'_>) -> Step<Value> {
    let (name, password) = (raw(request, "name"), raw(request, "password"));
    let mut found = None;
    for place in places(request).await? {
        if place.field::<String>("name").await? == name && place.field("needs_unlock").await? {
            found = Some(place);
            break;
        }
    }
    let Some(place) = found else {
        return Ok(request.no(ERROR, format!("{name} is not an enabled password manager")));
    };
    if password.is_empty() {
        return Ok(request.no(ERROR, "master password is required"));
    }
    Ok(
        match except(
            place
                .call::<Value>("unlock", [Plain(json!(password))])
                .await,
        )? {
            Ok(_) => request.ok(json!({"name": name, "unlocked": true})),
            Err(error) => request.no(ERROR, error.text().replace(&password, "[REDACTED]")),
        },
    )
}

/// The refusal for an error of the store, without the secrets that were in the request.
async fn refused(request: &Request<'_>, error: &HermesError, secret: Value) -> Step<Value> {
    let clean = "agent.vault_store:scrub_secret_from_text";
    let text: Value = request
        .any
        .function(clean, (error.text(), Plain(secret)))
        .await?;
    Ok(request.no(ERROR, text))
}

async fn add(request: &Request<'_>) -> Step<Value> {
    let secret = request.get("secret");
    if secret.as_object().is_none_or(Map::is_empty) {
        return Ok(request.no(ERROR, "secret payload is required"));
    }
    let origin = Some(raw(request, "origin")).filter(|origin| !origin.is_empty());
    let named = json!({
        "kind": raw(request, "kind"), "label": raw(request, "label"), "origin": origin,
        "secret": request.given("secret"),
    });
    let work = async {
        let store = request.any.other(STORE).part_of("", ()).await?;
        store
            .part_of_named("add_item", (), named)
            .await?
            .field::<Value>("id")
            .await
    };
    match except(work.await)? {
        Ok(id) => Ok(request.ok(json!({"id": id}))),
        Err(error) => refused(request, &error, secret.clone()).await,
    }
}

/// Changes a login. A secret field that is not in the request stays.
async fn update(request: &Request<'_>) -> Step<Value> {
    let id = raw(request, "id");
    if id.is_empty() {
        return Ok(request.no(ERROR, "id is required"));
    }
    let secret = match request.get("secret") {
        Value::Null => json!({}),
        Value::Object(secret) => json!(secret),
        _ => return Ok(request.no(ERROR, "secret must be an object")),
    };
    let text = |name: &str| {
        Some(request.get(name))
            .filter(|value| !value.is_null())
            .map(str_of)
    };
    let named = json!({
        "expected_revision": request.given("expected_revision"), "label": text("label"),
        "origin": text("origin"), "secret": Plain(secret.clone()),
    });
    let work = async {
        let store = request.any.other(STORE).part_of("", ()).await?;
        store
            .part_of_named("update_item", [id], named)
            .await?
            .field::<Value>("id")
            .await
    };
    match except(work.await)? {
        Ok(id) => Ok(request.ok(json!({"id": id}))),
        Err(error)
            if is_a(
                &request.any,
                &error,
                &["agent.vault_store:VaultRevisionConflict"],
            )
            .await? =>
        {
            Ok(request.no(CHANGED, error.text()))
        }
        Err(error) => refused(request, &error, secret).await,
    }
}

async fn remove(request: &Request<'_>) -> Step<Value> {
    let id = raw(request, "id");
    if id.is_empty() {
        return Ok(request.no(ERROR, "id is required"));
    }
    let store = request.any.other(STORE).part_of("", ()).await?;
    let removed: Value = store.call("remove_item", [id]).await?;
    Ok(request.ok(json!({"removed": removed})))
}

/// Writes a login into the page that the app shows. The person sends the form.
async fn fill(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let (handle, target) = (raw(request, "handle"), raw(request, "target"));
    if handle.is_empty() || target.is_empty() {
        return Ok(request.no(ERROR, "handle and target are required"));
    }
    let place = any
        .made_by("agent.vault_backends:backend_for_handle", [&handle])
        .await?;
    let mut kind = Value::Null;
    if let Some(place) = place {
        match place.make("get_meta", [&handle]).await {
            Ok(Some(login)) => kind = login.field("kind").await?,
            Ok(None) => {}
            Err(error) if is_a(any, &error, &[LOCKED]).await? => {
                let name = str_of(&place.field("display_name").await?);
                return Ok(request.ok(json!({
                    "success": false, "error_type": "unlock_required", "error": format!("Unlock {name} first."),
                })));
            }
            Err(error) => return Err(error),
        }
    }
    if kind != "login" {
        return Ok(request.no(ERROR, "no saved login with this handle"));
    }
    // Only the window that asked knows this page, so only it gets the scripts.
    let caller = any
        .made_by("tui_gateway.transport:current_transport", ())
        .await?;
    let ask = any
        .callback(ASK, json!({"caller": caller}), &["payload"])
        .await?;
    let write = any
        .callback(FILL, json!({"handle": Plain(json!(handle))}), &[])
        .await?;
    let run = any.other("tools.browser_vault_preview:run_preview_vault");
    let answer: String = run
        .call_named("", (ask, write), json!({"target": target}))
        .await?;
    let Ok(Value::Object(mut answer)) = parse(&answer) else {
        return Err(HermesError::new(
            "builtins:ValueError",
            "the page gave no answer",
        ));
    };
    let order = ["success", "filled_fields", "origin", "error", "error_type"];
    let shown: Map<String, Value> = order
        .into_iter()
        .filter_map(|name| Some((name.to_owned(), answer.remove(name)?)))
        .collect();
    Ok(request.ok(Plain(shown.into())))
}
