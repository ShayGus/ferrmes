//! Opens a conversation of a chat app again after a restart, so that a person can see it in the app of Hermes before
//! somebody writes in the chat. It is `gateway/session_route_recovery.py` of Hermes.
//!
//! The chat can have a newer conversation by now, for example after `/new`. Then the old one opens too, but its answers
//! never go to the chat.

use serde_json::{Value, json};

use super::ask::{Done, is_a, must};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Member, Tuple, is_true, members},
};

const MODULE: &str = "gateway.session_route_recovery:Platform";
/// These two have their own way to come back.
const NOT_CHATS: [&str; 2] = ["local", "api_server"];

/// A function of the module.
macro_rules! recovery {
    ($name:literal, |$near:ident, $call:ident| $work:expr) => {
        function!(
            concat!("gateway.session_route_recovery:", $name),
            &[],
            |$call| {
                let $near = Live::name(&$call, MODULE);
                $work.map(|done| json!(done))
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    recovery!("_messaging_platform", |near, call| {
        let label: Value = call.get("label")?;
        chat_app(&near, &label).await
    }),
    recovery!("_routed_entry", |near, call| {
        let (id, route) = (call.get("sid")?, call.get("route")?);
        Conversations::of(&near).entry_of(&id, &route).await
    }),
    recovery!("_row_source", |near, call| {
        let profile: Value = call.get("profile")?;
        source_of(&near.given("row"), &near.given("platform"), &profile).await
    }),
    recovery!("_names_another_conversation", |near, call| {
        let (id, route) = (call.get("sid")?, call.get("route")?);
        Conversations::of(&near).is_replaced(&id, &route).await
    }),
    recovery!("_row_entry", |near, call| {
        let (route, profile): (Value, Value) = (call.get("route")?, call.get("profile")?);
        entry_from(
            &near.given("row"),
            &near.given("platform"),
            &route,
            &profile,
        )
        .await
    }),
    recovery!("_mount_plan", |near, call| {
        let id = call.get("sid")?;
        async {
            let plan = Conversations::of(&near).plan(&id).await?;
            Ok(plan.map(|items| Tuple { items }))
        }
        .await
    }),
    recovery!("restore_routed_session", |near, call| {
        let id = call.get("sid")?;
        Conversations::of(&near).open(&id).await
    }),
    recovery!("mountable", |near, call| {
        let id = call.get("sid")?;
        Conversations::of(&near).can_open(&id).await
    }),
    recovery!("messaging_owner_ref", |near, _call| {
        Conversations::of(&near).owner_of(near.given("ref")).await
    }),
    recovery!("handed_off_ref", |near, call| {
        let id = call.get("session_id")?;
        Conversations::of(&near).moved_to_a_chat(&id).await
    }),
    recovery!("superseded_hand_off", |near, _call| async {
        let id: Value = near.given("ref").field("session_id").await?;
        let all = Conversations::of(&near);
        let live = all.live(&id).await?;
        let route = match all.row(&id).await? {
            Some(row) => row.field("session_key").await?,
            None => Value::Null,
        };
        // The chat gets its new conversation with `/new`, but the gateway opens that one only at the next message.
        if let Some(live) = live
            && live.part("detached").await?.is_true().await?
        {
            return Ok(true);
        }
        all.is_replaced(&id, &route).await
    }
    .await),
    recovery!("conversation_head", |near, call| {
        let id: Value = call.get("session_id")?;
        async {
            let runner = near.given("runner");
            let active = "gateway.session_authorities:active_authority";
            let authority = near.made_by(active, (&runner,)).await?;
            let Some(store) = store(&runner, authority.as_ref()).await? else {
                let items = vec![json!(authority), Value::Null, id];
                return Ok(Tuple { items });
            };
            let head: Value = store.call("aio.bindings.handoff_head", (id,)).await?;
            let mut items = vec![json!(authority)];
            items.extend(members(&head).into_iter().flatten().cloned());
            Ok(Tuple { items })
        }
        .await
    }),
    recovery!("settled_handoff_db", |near, call| {
        let id: Value = call.get("session_id")?;
        let authority = Live::optional(&call, "authority");
        async {
            let store = store(&near.given("runner"), authority.as_ref()).await?;
            let check = "gateway.session_handoff:check_settled";
            near.function::<Value>(check, (store, id)).await?;
            Ok(())
        }
        .await
    }),
    recovery!("follow_hand_off", |near, call| {
        let (owner, local): (Value, Value) = (call.get("owner")?, call.get("local_owner")?);
        let route: Value = call.get("route")?;
        async {
            let all = Conversations::of(&near);
            let source = near.given("source");
            let mut held = if is_true(&local) {
                all.live(&local).await?
            } else {
                None
            };
            if let Some(live) = held.take()
                && is_local(&live).await?
            {
                if local != owner {
                    live.set("source", &json!(source)).await?;
                    live.set("route", &route).await?;
                    let release = "gateway.session_route_recovery:release_if_not_local";
                    let args = (&all.authority, &local, &source);
                    near.function::<Value>(release, args).await?;
                }
                held = Some(live);
            }
            if held.is_some() || all.live(&owner).await?.is_some() {
                let publish = all
                    .authority
                    .later("_publish_route", (source, owner, route));
                publish.await?;
            }
            Ok(())
        }
        .await
    }),
];

/// The app with this name. `None` is a conversation of another kind, for example one of the terminal.
async fn chat_app(near: &Live<'_>, label: &Value) -> Done<Option<Member<String>>> {
    let app: Done<Member<String>> = near.function(MODULE, (label,)).await;
    match app {
        Ok(app) => Ok(Some(app).filter(|app| !NOT_CHATS.contains(&app.value.as_str()))),
        Err(error) if is_a(near, &error, &["builtins:ValueError"]).await? => Ok(None),
        Err(error) => Err(error),
    }
}

/// The saved place of a conversation, or the place that its columns give.
async fn source_of<'a>(row: &Live<'a>, app: &Live<'a>, profile: &Value) -> Done<Option<Live<'a>>> {
    let class = row.other("gateway.session:SessionSource");
    let saved = async {
        let origin = row.child("origin").await?;
        let origin = row.made_by("builtins:dict", (origin,)).await?;
        class.make("from_dict", (origin,)).await
    };
    match saved.await {
        Ok(saved) => return Ok(saved),
        Err(error) => {
            let expected = [
                "builtins:TypeError",
                "builtins:ValueError",
                "builtins:KeyError",
            ];
            if !is_a(row, &error, &expected).await? {
                return Err(error);
            }
        }
    }
    let chat: Value = row.field("chat_id").await?;
    if chat.is_null() {
        return Ok(None);
    }
    let kind: Value = row.field("chat_type").await?;
    let named = json!({
        "platform": app,
        "chat_id": row.function::<String>("builtins:str", (chat,)).await?,
        "user_id": row.field::<Value>("user_id").await?,
        "chat_type": if is_true(&kind) { kind } else { "dm".into() },
        "thread_id": row.field::<Value>("thread_id").await?,
        "chat_name": row.field::<Value>("display_name").await?,
    });
    let source = must(class.make_named("", (), named).await?)?;
    if !profile.is_null() {
        source.set("profile", profile).await?;
    }
    Ok(Some(source))
}

/// The entry of a conversation from its row alone.
async fn entry_from<'a>(
    row: &Live<'a>,
    app: &Live<'a>,
    route: &Value,
    profile: &Value,
) -> Done<Option<Live<'a>>> {
    let Some(source) = source_of(row, app, profile).await? else {
        return Ok(None);
    };
    let is_same = row.function("operator:eq", (source.part("platform").await?, app));
    if !is_same.await? {
        return Ok(None);
    }
    let started: Value = row.field("started_at").await?;
    let time = row.other("gateway.session_route_recovery:datetime");
    let started = if is_true(&started) {
        time.make("fromtimestamp", (started,)).await?
    } else {
        time.make("now", ()).await?
    };
    let named = json!({
        "session_key": route,
        "session_id": row.field::<Value>("session_id").await?,
        "created_at": &started,
        "updated_at": &started,
        "origin": &source,
        "platform": app,
        "chat_type": source.field::<Value>("chat_type").await?,
        "transport_profile": row.field::<Value>("transport_profile").await?,
    });
    let class = row.other("gateway.session:SessionEntry");
    class.make_named("", (), named).await
}

/// Whether the conversation is one of this computer, and not of a chat app.
async fn is_local(live: &Live<'_>) -> Done<bool> {
    let Some(source) = live.child("source").await? else {
        return Ok(false);
    };
    let local = live.other("gateway.config:Platform.LOCAL");
    let app = source.part("platform").await?;
    live.function("operator:eq", (app, local)).await
}

/// The saved conversations of the profile, or of the gateway when no profile has them.
async fn store<'a>(runner: &Live<'a>, authority: Option<&Live<'a>>) -> Done<Option<Live<'a>>> {
    match authority {
        Some(authority) => {
            let store = "gateway.session_route_recovery:authority_persistence";
            runner.made_by(store, (authority,)).await
        }
        None => runner.child("persistence").await,
    }
}

/// The conversations of a profile: those that are open, and the rows of the others.
struct Conversations<'a> {
    authority: Live<'a>,
}

impl<'a> Conversations<'a> {
    fn of(near: &Live<'a>) -> Self {
        let authority = near.given("authority");
        Self { authority }
    }

    async fn row(&self, id: &Value) -> Done<Option<Live<'a>>> {
        let store = "gateway.session_route_recovery:authority_persistence";
        let store = self.authority.made_by(store, (&self.authority,)).await?;
        must(store)?.make("sessions.get", (id,)).await
    }

    async fn live(&self, id: &Value) -> Done<Option<Live<'a>>> {
        self.authority.make("sessions.get", (id,)).await
    }

    /// The first conversation of a chain. A compression starts a new row for the same conversation.
    async fn first(&self, id: &Value) -> Done<Value> {
        self.authority.call("logical_owner", (id,)).await
    }

    /// The place in the list of the chats, whatever conversation it has now.
    async fn entry(&self, route: &Value) -> Done<Option<Live<'a>>> {
        let store = self.authority.part("runner.session_store").await?;
        store.call::<Value>("_ensure_loaded", ()).await?;
        let look = store.make("_entries.get", (route,));
        store.hold("_lock", look).await
    }

    /// The place of the chat, if it still has this conversation.
    async fn entry_of(&self, id: &Value, route: &Value) -> Done<Option<Live<'a>>> {
        let Some(entry) = self.entry(route).await? else {
            return Ok(None);
        };
        let has_origin = entry.child("origin").await?.is_some();
        if !has_origin || entry.field::<Value>("session_key").await? != *route {
            return Ok(None);
        }
        let current: Value = entry.field("session_id").await?;
        let is_same = self.first(&current).await? == *id;
        Ok(is_same.then_some(entry))
    }

    /// Whether the chat has another conversation now.
    async fn is_replaced(&self, id: &Value, route: &Value) -> Done<bool> {
        let Some(entry) = self.entry(route).await? else {
            return Ok(false);
        };
        let current: Value = entry.field("session_id").await?;
        Ok(self.first(&current).await? != *id)
    }

    /// The route, the entry, and the entry again if the chat still has this conversation. `None` is a conversation that
    /// cannot open this way.
    async fn plan(&self, id: &Value) -> Done<Option<(Value, Live<'a>, Option<Live<'a>>)>> {
        let Some(row) = self.row(id).await? else {
            return Ok(None);
        };
        let route: Value = row.field("session_key").await?;
        if !is_true(&route) {
            return Ok(None);
        }
        let label: Value = row.field("source").await?;
        let Some(app) = chat_app(&self.authority, &label).await? else {
            return Ok(None);
        };
        if self.first(id).await? != *id {
            return Ok(None);
        }
        let runner = self.authority.part("runner").await?;
        let own = match runner.child("session_authorities").await? {
            Some(all) => all.call("profile_name", (&self.authority,)).await?,
            None => Value::Null,
        };
        let named = runner.call("session_store._named_profile_for_key", (&route,));
        let profile: Value = named.await?;
        if profile != own {
            return Ok(None);
        }
        let current = self.entry_of(id, &route).await?;
        if let Some(entry) = &current {
            let entry = entry.part("").await?;
            return Ok(Some((route, entry, current)));
        }
        let app = must(row.made_by(MODULE, (app.value,)).await?)?;
        let entry = entry_from(&row, &app, &route, &profile).await?;
        Ok(entry.map(|entry| (route, entry, None)))
    }

    /// The plan as Python has it, because a test can replace it.
    async fn plan_in_python(&self, id: &Value) -> Done<Option<Live<'a>>> {
        let plan = "gateway.session_route_recovery:_mount_plan";
        self.authority.made_by(plan, (&self.authority, id)).await
    }

    async fn can_open(&self, id: &Value) -> Done<bool> {
        Ok(self.plan_in_python(id).await?.is_some())
    }

    /// Opens the conversation as the next message of its chat would do it.
    async fn open(&self, id: &Value) -> Done<Option<Live<'a>>> {
        let authority = &self.authority;
        let Some(plan) = self.plan_in_python(id).await? else {
            return Ok(None);
        };
        let route: Value = plan.value(0).await?;
        let entry = must(plan.item(1).await?)?;
        let is_current = plan.item(2).await?.is_some();
        authority
            .call::<Value>("_require_admission_open", ())
            .await?;
        // An answer goes through the bot that had the chat before, or nowhere.
        let source = authority.make("runner._restored_source", (entry,)).await?;
        if !authority
            .call::<bool>("sessions.__contains__", (id,))
            .await?
        {
            let class = "gateway.session_authority:LiveSession";
            let live = authority.made_by(class, (source, &route)).await?;
            let args = (id, &live);
            authority.call::<()>("sessions.__setitem__", args).await?;
            if !is_current && self.is_replaced(id, &route).await? {
                let detach = "gateway.session_detached:detach";
                let args = (authority, live, id);
                authority.function::<Value>(detach, args).await?;
            }
        }
        if let Some(waiting) = authority.child("detached_resume_slots").await?
            && waiting.call("__contains__", (id,)).await?
        {
            let start = authority.other("gateway.run_runtime:_start_detached_resumes");
            let args = (authority.part("runner").await?, authority);
            start.later("", args).await?;
        }
        self.name_of(id).await.map(Some)
    }

    async fn name_of(&self, id: &Value) -> Done<Live<'a>> {
        let profile: Value = self.authority.field("profile_id").await?;
        let class = "gateway.session_contract:SessionRef";
        must(self.authority.made_by(class, (profile, id)).await?)
    }

    /// The conversation that a row of a chat app opens on: the first one of its chain.
    async fn owner_of(&self, name: Live<'a>) -> Done<Live<'a>> {
        let id: Value = name.field("session_id").await?;
        let Some(row) = self.row(&id).await? else {
            return Ok(name);
        };
        let route: Value = row.field("session_key").await?;
        let label: Value = row.field("source").await?;
        if !is_true(&route) || chat_app(&name, &label).await?.is_none() {
            return Ok(name);
        }
        let first = self.first(&id).await?;
        if first == id {
            return Ok(name);
        }
        let profile: Value = name.field("profile_id").await?;
        let class = "gateway.session_contract:SessionRef";
        must(name.made_by(class, (profile, first)).await?)
    }

    /// The place of a conversation of this computer that a chat app took over, for example with `/handoff`.
    async fn moved_to_a_chat(&self, id: &Value) -> Done<Option<Live<'a>>> {
        let name = self.owner_of(self.name_of(id).await?).await?;
        let id: Value = name.field("session_id").await?;
        let made_by: Value = match self.row(&id).await? {
            Some(row) => row.field("created_source").await?,
            None => Value::Null,
        };
        let known = name.other("gateway.session_route_recovery:LEGACY_LOCAL_SOURCES");
        if !known.call::<bool>("__contains__", (&made_by,)).await? {
            // A chat from the app for a phone has the name of that app.
            let rule = "gateway.session_route_recovery:owner_rule";
            let rule = name.made_by(rule, ()).await?;
            let label = "session_rules.legacy_local:client_label";
            let label: Value = name.function(label, (made_by, rule)).await?;
            if !is_true(&label) {
                return Ok(None);
            }
        }
        let can_open = self.can_open(&id).await?;
        Ok(can_open.then_some(name))
    }
}
