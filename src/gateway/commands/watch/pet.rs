//! The pet on the screen, and the lists that other parts of Hermes sign themselves.

use serde_json::{Value, json};

use super::{files::or_nothing, home, server};
use crate::gateway::{
    commands::step::{Step, read},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Items, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.change_watcher:_active_pet", |call| {
        let any = Live::name(&call, "tui_gateway.server:_pet_active_selection");
        active(&any)
            .await
            .map(|found| found.map(|(pet, size)| json!(Tuple { items: (pet, size) })))
    }),
    function!("tui_gateway.change_watcher:_pet_sig", |call| {
        sign(&Live::name(&call, "tui_gateway.server:_load_cfg")).await
    }),
    function!("tui_gateway.change_watcher:_pet_changed_payload", |call| {
        let any = Live::name(&call, "tui_gateway.server:_active_pet");
        shown(&any).await
    }),
    function!("tui_gateway.change_watcher:_platforms_sig", |call| {
        let any = Live::name(&call, "tui_gateway.server:_watcher_home");
        let list = "hermes_cli.catalog_platform_listing:platform_list_signature";
        match home(&any).await {
            Ok(home) => any.made_by(list, [super::hermes(home)]).await,
            Err(error) => Err(error),
        }
        .map(|list| json!(list))
    }),
    function!("tui_gateway.change_watcher:_skills_sig", |call| {
        let list = "agent.skill_commands:published_scopes_signature";
        Live::name(&call, list).call::<Value>("", ()).await
    }),
    function!(
        "tui_gateway.change_watcher:_skills_changed_payload",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_new_scope_moved_since_publish");
            skills(&any, &call.get("before")?, &call.get("after")?).await
        }
    ),
    function!(
        "tui_gateway.change_watcher:_new_scope_moved_since_publish",
        |call| {
            let any = Live::name(
                &call,
                "agent.skill_commands:published_scope_baseline_differs",
            );
            let Tuple::<Vec<Value>> { items } = call.get("scope")?;
            has_moved(&any, &items, &call.get("sig")?).await
        }
    ),
];

/// The pet that shows now, with its size.
async fn active<'a>(any: &Live<'a>) -> Step<Option<(Live<'a>, Value)>> {
    let found = server(any, "_pet_active_selection").part_of("", ()).await?;
    if !is_true(&found.value(0).await?) {
        return Ok(None);
    }
    let Some(pet) = found.item(1).await? else {
        return Ok(None);
    };
    if !is_true(&pet.field("exists").await?) {
        return Ok(None);
    }
    Ok(Some((pet, found.value(2).await?)))
}

/// The fields of the pet that shows now, its size, and the state of its picture.
async fn picture(any: &Live<'_>, fields: &[&str]) -> Step<Option<(Vec<Value>, Value, Value)>> {
    let Some(found) = server(any, "_active_pet").make("", ()).await? else {
        return Ok(None);
    };
    let (pet, size) = (found.item(0).await?, found.value(1).await?);
    let Some(pet) = pet else { return Ok(None) };
    let sheet = pet.child("spritesheet").await?;
    let state = server(any, "_pet_sheet_revision").call("", [sheet]).await?;
    let Tuple { items } = read(&pet, fields).await?;
    Ok(Some((items, size, state)))
}

async fn sign(any: &Live<'_>) -> Step<Value> {
    let config = any.part_of("", ()).await?;
    let display: Value = config.call("get", ["display"]).await?;
    if is_true(&display) && !display.is_object() {
        let text = "the section `display` is no list of settings";
        return Err(HermesError::new("builtins:AttributeError", text));
    }
    let off = Ok(json!({"$tuple": ["off"]}));
    let is_on = &display["pet"]["enabled"];
    let named = json!({"default": false});
    let truth = server(any, "is_truthy_value");
    if !display["pet"].is_object() || !truth.call_named("", [is_on], named).await? {
        return off;
    }
    match or_nothing(picture(any, &["slug", "slug"])).await?.flatten() {
        Some((fields, size, state)) => Ok(json!({"$tuple": [fields.first(), state, size]})),
        None => off,
    }
}

async fn shown(any: &Live<'_>) -> Step<Value> {
    let found = or_nothing(picture(any, &["slug", "display_name"])).await?;
    let Some((fields, size, state)) = found.flatten() else {
        return Ok(json!({"enabled": false}));
    };
    Ok(json!({
        "enabled": true, "slug": fields.first(), "displayName": fields.get(1), "scale": size,
        "spritesheetRevision": state,
    }))
}

/// `{}` when a skill came, went or changed. A new place with skills alone is no change.
async fn skills(any: &Live<'_>, before: &Value, after: &Value) -> Step<Value> {
    let (Some(before), Some(after)) = (places(before), places(after)) else {
        return Ok(json!({}));
    };
    for (place, state) in &after {
        let old = before.iter().rev().find(|(old, _)| old == place);
        let has_changed = if let Some((_, old)) = old {
            old != state
        } else {
            let is_real = place.first().is_some_and(is_true);
            is_real && has_moved(any, place, state).await?
        };
        if has_changed {
            return Ok(json!({}));
        }
    }
    Ok(Value::Null)
}

/// The home and the project of each place, and its state.
fn places(list: &Value) -> Option<Vec<(Vec<Value>, Value)>> {
    let Tuple { items }: Tuple<Vec<Items<Value>>> = serde_json::from_value(list.clone()).ok()?;
    let row = |Items(row): Items<Value>| match <[Value; 3]>::try_from(row).ok()? {
        [home, project, state] => Some((vec![home, project], state)),
    };
    items.into_iter().map(row).collect()
}

/// A skill can come between the list that a client has and the first look of this thread.
async fn has_moved(any: &Live<'_>, place: &[Value], state: &Value) -> Step<bool> {
    let differs = any.other("agent.skill_commands:published_scope_baseline_differs");
    let found = differs.call("", (place.first(), place.get(1), state));
    Ok(or_nothing(found).await?.unwrap_or(false))
}
