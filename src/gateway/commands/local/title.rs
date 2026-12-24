//! `hermes --resume <title>` and `hermes -c`: which chat of this computer a person means.

use serde_json::{Value, json};

use super::super::{
    discard::storage,
    step::{Step, is_a, new, reason, refusal},
};
use crate::gateway::{
    python::strip,
    rules::{Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_local_title:resolve_titled_session",
        |call| {
            let authority = Live::argument(&call, "authority");
            let actor = Live::argument(&call, "actor");
            let name: Value = call.get("name")?;
            let is_optional = call.get("missing_ok").unwrap_or_default();
            let chat = with_title(&authority, &actor, &name, is_optional).await;
            chat.map(|chat| json!(chat))
        }
    ),
    function!(
        "gateway.session_local_title:resolve_latest_session",
        |call| {
            let authority = Live::argument(&call, "authority");
            let actor = Live::argument(&call, "actor");
            let folder = call.get("workspace").unwrap_or_default();
            let chat = latest(&authority, &actor, &call.get("family")?, folder).await;
            chat.map(|chat| json!(chat))
        }
    ),
    function!("gateway.session_local_title:validate_title", |call| {
        let any = Live::name(&call, "persistence.conversation.sessions:sanitize_title");
        cleaned(&any, &call.get("title")?).await
    }),
    function!("gateway.session_local_title:title_new_session", |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        let title: Value = call.get("title")?;
        let set = async {
            let store = storage(&authority).await?;
            let id: Value = chat.field("session_id").await?;
            match store.call::<Value>("sessions.set_title", (id, title)).await {
                // Another chat got the title a moment before.
                Err(error) if is_a(&store, &error, &["builtins:ValueError"]).await? => {
                    Err(refusal("admission_conflict"))
                }
                set => set.map(|_| Value::Null),
            }
        };
        set.await
    }),
];

const TARGET: &str = "gateway.session_local_migration:resolve_local_target";

/// The chat with this id, or else the newest one with this title. A person never learns that another person has a chat
/// with this title.
async fn with_title<'a>(
    authority: &Live<'a>,
    actor: &Live<'a>,
    name: &Value,
    is_optional: bool,
) -> Step<Option<Live<'a>>> {
    if name.as_str().is_none_or(|name| strip(name).is_empty()) {
        return Err(refusal("invalid_params"));
    }
    let store = storage(authority).await?;
    let id: Value = match store.make("sessions.get", [name]).await? {
        Some(row) => row.field("session_id").await?,
        None => store.call("sessions.resolve_by_title", [name]).await?,
    };
    let row = if is_true(&id) {
        let id: Value = store.call("lineage.tip", [id]).await?;
        store.make("sessions.get", [id]).await?
    } else {
        None
    };
    let Some(row) = row else {
        return if is_optional {
            Ok(None)
        } else {
            Err(refusal("not_found"))
        };
    };
    let id: Value = row.field("session_id").await?;
    // The person can have moved the chat to a chat app.
    let moved = "gateway.session_route_recovery:handed_off_ref";
    let moved = authority.made_by(moved, (authority, &id)).await?;
    let find = async {
        if let Some(moved) = moved {
            let args = (actor, &moved, "session:read");
            authority.call::<Value>("authorize", args).await?;
            return Ok(Some(moved));
        }
        authority.made_by(TARGET, (authority, actor, id)).await
    };
    match find.await {
        Err(error) if reason(&error) == Some("permission_denied") => Err(refusal("not_found")),
        chat => chat,
    }
}

/// The chat in which the person wrote last, first in this folder and then in all.
async fn latest<'a>(
    authority: &Live<'a>,
    actor: &Live<'a>,
    family: &Value,
    folder: Value,
) -> Step<Option<Live<'a>>> {
    let mut sources: Vec<String> = match family.as_str() {
        Some("cli") => {
            let all = authority.other("agent.session_source:CLI_FAMILY_SOURCES");
            let mut all: Vec<_> = authority.function("builtins:list", [all]).await?;
            all.sort();
            all
        }
        Some("tui") => vec!["tui".to_owned()],
        _ => return Err(refusal("invalid_params")),
    };
    if !folder.is_null() && folder.as_str().is_none_or(str::is_empty) {
        return Err(refusal("invalid_params"));
    }
    let store = storage(authority).await?;
    sources.push("local".to_owned());
    let mut folders = vec![Value::Null];
    if !folder.is_null() {
        folders.insert(0, folder);
    }
    for folder in folders {
        let most = "persistence.conversation.sessions:SessionWindow";
        let named = json!({
            "sources": sources, "local_created_sources": [family], "window": new(most, (), json!({"limit": 50})),
            "workspace_key": folder, "skip_launch_stubs": true,
        });
        let rows = store.part_of_named("sessions.search_sessions", (), named);
        let rows = rows.await?;
        let id = rows
            .other("operator:attrgetter")
            .part_of("", ["session.session_id"])
            .await?;
        let ids = new("builtins:map", (id, rows), json!({}));
        let ids: Vec<Value> = store.function("builtins:list", [ids]).await?;
        for id in ids {
            let id: Value = store.call("lineage.tip", [id]).await?;
            let chat = authority.made_by(TARGET, (authority, actor, id)).await;
            let of_others = ["permission_denied", "not_found", "profile_mismatch"];
            match chat {
                Err(error) if reason(&error).is_some_and(|why| of_others.contains(&why)) => {}
                chat => return chat,
            }
        }
    }
    Err(refusal("not_found"))
}

async fn cleaned(any: &Live<'_>, title: &Value) -> Step<Value> {
    let clean = async {
        if title.is_string() {
            any.call("", [title]).await
        } else {
            Ok(Value::Null)
        }
    };
    let title: Value = match clean.await {
        Err(error) if is_a(any, &error, &["builtins:ValueError"]).await? => Value::Null,
        title => title?,
    };
    if title.is_null() {
        return Err(refusal("invalid_params"));
    }
    Ok(title)
}
