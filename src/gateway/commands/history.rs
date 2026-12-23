//! Old chats that a person can only read. Nothing can go on with them, for example a chat of an old timed job or of
//! another program.

use serde::Deserialize;
use serde_json::Value;

use super::{
    discard::storage,
    picker::HISTORY,
    step::{Step, is_a, refusal},
};
use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    values::{Set, is_true, members},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_history_mount:mount_history", |call| {
        let authority = Live::argument(&call, "authority");
        mount(
            &authority,
            &Live::argument(&call, "actor"),
            call.get("sid")?,
        )
        .await
    }),
    function!("gateway.session_history_mount:is_history_mount", |call| {
        is_history(&Live::argument(&call, "live")).await
    }),
    function!(
        "gateway.session_history_mount:require_history_leaf",
        |call| {
            let authority = Live::argument(&call, "authority");
            let checked = check_alone(&authority, call.get("sid")?).await;
            checked.map(|()| Value::Null)
        }
    ),
    function!(
        "gateway.session_history_mount:require_history_access",
        |call| {
            let authority = Live::argument(&call, "authority");
            let actor = Live::argument(&call, "actor");
            let (id, capability): (Value, String) = (call.get("sid")?, call.get("capability")?);
            let checked = async {
                if !may_read(&authority, &actor, &id).await? {
                    return Err(refusal("not_found"));
                }
                if capability != "session:read" {
                    return Err(read_only());
                }
                Ok(Value::Null)
            };
            checked.await
        }
    ),
    function!("gateway.session_history_mount:read_only", |call| {
        drop(call);
        Ok(serde_json::json!(read_only()))
    }),
];

/// The refusal of all that is more than reading.
pub(super) fn read_only() -> HermesError {
    let why = "this stored conversation can be read but not continued; start a new chat";
    refusal("session_read_only")
        .with("field", "session_id")
        .with("detail", why)
}

/// Whether the chat is only open for reading.
pub(super) async fn is_history(live: &Live<'_>) -> Step<bool> {
    let route: Value = live.field("route").await?;
    if !route
        .as_str()
        .is_some_and(|route| route.starts_with(HISTORY))
    {
        return Ok(false);
    }
    Ok(live.child("source").await?.is_none())
}

/// Whether the old chat belongs to this person. Someone who only knows its id may not read it.
async fn may_read(authority: &Live<'_>, actor: &Live<'_>, id: &Value) -> Step<bool> {
    let listed = "gateway.session_history_mount:LISTED_BINDINGS";
    // A list that reads many chats has read this already.
    let listed: Option<Value> = authority.other(listed).call("get", ()).await?;
    let listed = listed.as_ref().and_then(|listed| listed.get(id.as_str()?));
    let binding: Value = if let Some(binding) = listed {
        binding.clone()
    } else {
        let store = storage(authority).await?;
        store.call("bindings.history_binding", [id]).await?
    };
    if !binding.is_null() {
        let owner = "gateway.session_persistence:owner_rule";
        let owner = authority.made_by(owner, ()).await?;
        let subject: Value = actor.field("subject").await?;
        let is_owner = "session_rules.legacy_local:binding_names";
        let is_owner = authority.function::<Value>(is_owner, (binding, subject, owner));
        return Ok(is_true(&is_owner.await?));
    }
    let capabilities = actor.part("capabilities").await?;
    if capabilities
        .call("__contains__", ["session:operator"])
        .await?
    {
        return Ok(true);
    }
    let Some(native) = authority.child("_native_legacy_transports").await? else {
        return Ok(false);
    };
    let transport: Value = actor.field("transport_id").await?;
    let peer = native.make("get", [transport]).await?;
    authority.function("operator:eq", (peer, actor)).await
}

/// The part of a stored chat that decides who can open it.
#[derive(Deserialize)]
struct Stored {
    source: Option<String>,
    profile_name: Option<String>,
}

/// Opens an old chat for its owner, only for reading. `false` means that another part of the gateway opens it, or that
/// the person may not read it.
async fn mount(authority: &Live<'_>, actor: &Live<'_>, id: String) -> Step<bool> {
    let store = storage(authority).await?;
    let row = store.part_of("sessions.get", [&id]).await?;
    let row = Stored {
        source: row.field("source").await?,
        profile_name: row.field("profile_name").await?,
    };
    let local = "persistence.authority.vocabulary:LEGACY_LOCAL_SOURCES";
    let local: Set<String> = authority.other(local).field("").await?;
    let is_local = |source: &String| source == "local" || local.items.contains(source);
    if row.source.as_ref().is_some_and(is_local) {
        return Ok(false);
    }
    if let Some(profile) = row.profile_name.filter(|profile| !profile.is_empty()) {
        let folder: Value = store.field("scope.profile_dir").await?;
        let owner = "persistence_assembly:store_owner_name";
        let owner: Option<String> = authority.function(owner, [folder]).await?;
        let owner = owner.filter(|owner| !owner.is_empty());
        if profile != owner.as_deref().unwrap_or("default") {
            return Ok(false);
        }
    }
    let key = Value::from(id.as_str());
    if !may_read(authority, actor, &key).await? {
        return Ok(false);
    }
    // A chat of the HTTP interface has its own way back, also when its row is broken.
    match store.call::<Value>("bindings.api_binding", [&id]).await {
        Ok(Value::Null) => {}
        Ok(_) => return Ok(false),
        Err(error) if is_a(authority, &error, &["builtins:ValueError"]).await? => {
            return Ok(false);
        }
        Err(error) => return Err(error),
    }
    authority
        .call::<Value>("_require_admission_open", ())
        .await?;
    let live = authority.other("gateway.session_authority:LiveSession");
    let live = live.part_of("", (Value::Null, format!("{HISTORY}{id}")));
    let live = live.await?;
    let add = "sessions.setdefault";
    authority.make(add, (id, live)).await?;
    Ok(true)
}

/// A delete takes all chats that come from this one, and the owner sees only the chat itself. So a chat with others
/// stays.
async fn check_alone(authority: &Live<'_>, id: Value) -> Step<()> {
    let open = authority.part("sessions").await?;
    if !is_history(&open.part_of("__getitem__", [&id]).await?).await? {
        return Ok(());
    }
    let store = storage(authority).await?;
    let own: Value = store.call("lineage.lineage", [&id]).await?;
    let own = members(&own).cloned().unwrap_or_default();
    let owner = "gateway.session_persistence:owner_rule";
    let owner = authority.made_by(owner, ()).await?;
    let named = serde_json::json!({"owner": owner});
    let deleted = "runtime.delete_footprint";
    let deleted = store.part_of_named(deleted, [&id], named).await?;
    for others in ["targets", "children"] {
        let others: Value = deleted.field(others).await?;
        let others = members(&others).into_iter().flatten();
        if !others.into_iter().all(|other| own.contains(other)) {
            let why = "this stored conversation has child sessions a delete would take with it";
            return Err(refusal("session_has_children")
                .with("field", "session_id")
                .with("detail", why));
        }
    }
    Ok(())
}
