//! Making, opening, listing and leaving a chat.

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::super::{
    discard::storage,
    loose::{is_local, to_text},
    step::{Explain, Step, each, except, lock, read, reason, refusal, wrong},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Set, Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_controls:AuthorityConnection.create",
        |call| {
            let client = Live::argument(&call, "self");
            let made = create(&client, call.get("params")?).await;
            made.map(|made| json!(made))
        }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection._create",
        |call| {
            let make = New {
                client: Live::argument(&call, "self"),
                title: call.get("title")?,
            };
            let made = make.chat(call.get("params")?).await;
            made.map(|made| json!(made))
        }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection.ping",
        |call| {
            let client = Live::argument(&call, "self");
            ping(&client, &call.get("params")?).await
        }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection.describe",
        |call| {
            let client = Live::argument(&call, "self");
            describe(&client, &call.get("params")?).await
        }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection.info",
        |call| {
            let client = Live::argument(&call, "self");
            let info = info(&client, &call.get("params")?).await;
            info.map(|info| json!(info))
        }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection.list_sessions",
        |call| {
            let client = Live::argument(&call, "self");
            list(&client, &call.get("params")?).await
        }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection.resume",
        |call| {
            let client = Live::argument(&call, "self");
            resume(&client, client.given("ref"), &call.get("params")?).await
        }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection.detach",
        |call| {
            let client = Live::argument(&call, "self");
            detach(&client, &call.get("params")?).await
        }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection.events_since",
        |call| {
            let client = Live::argument(&call, "self");
            let chat = client.given("ref");
            let events = events(&client, &chat, &call.get("params")?).await;
            events.map(|events| json!(events))
        }
    )
    .in_step(),
];

type Params = Map<String, Value>;

/// The text in this parameter, if there is one and it is not empty.
fn word<'p>(params: &'p Params, name: &str) -> Option<&'p str> {
    let word = params.get(name)?.as_str()?;
    (!word.is_empty()).then_some(word)
}

/// Whether the parameters have only these names.
fn has_only(params: &Params, names: &[&str]) -> bool {
    params.keys().all(|name| names.contains(&name.as_str()))
}

pub(super) async fn may(client: &Live<'_>, chat: &Live<'_>, capability: &str) -> Step<()> {
    let actor = client.part("actor").await?;
    let check = client.call::<Value>("authority.authorize", (actor, chat, capability));
    check.await.map(|_| ())
}

/// Python's partial application of a function.
async fn partial<'a>(any: &Live<'a>, args: impl serde::Serialize) -> Step<Live<'a>> {
    any.other("functools:partial").part_of("", args).await
}

async fn in_thread<'a>(any: &Live<'a>, args: impl serde::Serialize) -> Step<Option<Live<'a>>> {
    any.made_by("asyncio:to_thread", args).await
}

// ---- A new chat ----

async fn create<'a>(client: &Live<'a>, mut params: Params) -> Step<Option<Live<'a>>> {
    let title: Value = match params.shift_remove("title") {
        Some(title) => {
            let check = "gateway.session_local_title:validate_title";
            client.function(check, [title]).await?
        }
        None => Value::Null,
    };
    // The width of the terminal says nothing about the chat.
    params.shift_remove("cols");
    if title.is_null() {
        return client.make("_create", (params, title)).await;
    }
    // Two clients that ask for the same title at the same time get the same chat.
    let authority = client.part("authority").await?;
    let one = lock(&authority, "_titled_create_lock").await?;
    let create = client.make("_create", (params, title));
    one.hold("", create).await
}

struct New<'a> {
    client: Live<'a>,
    /// The title that the client asks for, or none.
    title: Value,
}

impl<'a> New<'a> {
    async fn chat(self, mut params: Params) -> Step<Option<Live<'a>>> {
        let client = &self.client;
        let authority = client.part("authority").await?;
        let actor = client.part("actor").await?;
        let store = storage(&authority).await?;
        let hidden = params.shift_remove("hidden").unwrap_or(false.into());
        let Value::Bool(is_hidden) = hidden else {
            return Err(wrong("hidden").explain("must be a boolean"));
        };
        let (known, held) = self.of_title(&authority, &actor).await?;
        let chat = if let Some(chat) = known {
            chat
        } else {
            let request = params.get("request_id").unwrap_or(&Value::Null);
            if self.title == "Bot Chat"
                && !self.is_without_settings(&params).await?
                && is_true(
                    &client
                        .function(
                            "gateway.session_local:staged_creation_follows",
                            (&authority, &actor, request),
                        )
                        .await?,
                )
            {
                let name = "follow_profile_config";
                params.entry(name).or_insert(true.into());
            }
            let chat = self
                .stage(&authority, &actor, &store, &mut params, held)
                .await?;
            self.finish(&authority, &store, &chat, &params, is_hidden)
                .await?;
            chat
        };
        client.make("resume", (chat, json!({}))).await
    }

    /// The chat that has the title already. The second value is a chat that has the title but that nobody can open. It
    /// loses the title to the new one.
    async fn of_title(
        &self,
        authority: &Live<'a>,
        actor: &Live<'a>,
    ) -> Step<(Option<Live<'a>>, Value)> {
        if !is_true(&self.title) {
            return Ok((None, Value::Null));
        }
        let find = authority.other("gateway.session_local_title:resolve_titled_session");
        let named = json!({"missing_ok": true});
        let args = (authority, actor, &self.title);
        let error = match find.make_named("", args, named).await {
            Ok(chat) => return Ok((chat, Value::Null)),
            Err(error) => error,
        };
        if reason(&error) != Some("not_found") {
            return Err(error);
        }
        let find = "gateway.session_bot:unadoptable_bot_chat";
        let held: Value = authority.function(find, args).await?;
        if held.is_null() {
            return Err(error);
        }
        Ok((None, held))
    }

    /// Whether the client starts without the settings of the profile, for example in the safe mode.
    async fn is_without_settings(&self, params: &Params) -> Step<bool> {
        let names = self.client.other("gateway.session_policy:BYPASS_FIELDS");
        let names: Vec<String> = names.function("builtins:list", [&names]).await?;
        let is_on = |name: &String| params.get(name).is_some_and(|value| *value == true);
        Ok(names.iter().any(is_on))
    }

    /// Writes the new chat down. A client that asks again with the same request gets the same chat.
    async fn stage(
        &self,
        authority: &Live<'a>,
        actor: &Live<'a>,
        store: &Live<'a>,
        params: &mut Params,
        held: Value,
    ) -> Step<Live<'a>> {
        let client = &self.client;
        let mut skills = Value::Null;
        if params.contains_key("skills") {
            let request = Uuid::new_v4().simple().to_string();
            let request = params.entry("request_id").or_insert(request.into());
            let profile: Value = authority.field("profile_id").await?;
            let subject: Value = actor.field("subject").await?;
            let find = "persistence.authority.bindings:local_session_id";
            let id: Value = client.function(find, (profile, subject, request)).await?;
            if store.make("sessions.get", [&id]).await?.is_none() {
                let render = client.other("gateway.session_policy:render_launch_skills");
                let args = (render, &*params, id);
                skills = client.function("asyncio:to_thread", args).await?;
            }
        }
        let transport = client.part("transport").await?;
        let is_desktop: Option<Value> = transport.known_field("desktop_local").await?;
        let named = json!({
            "skills_prompt": skills, "client_local": client.field::<Value>("native_owner").await?,
            "desktop_local": is_desktop.unwrap_or(false.into()),
        });
        let stage = client.other("gateway.session_local:stage_local_session");
        let staged = stage.part_of_named("", (authority, actor, &*params), named);
        let staged = staged.await?;
        if !held.is_null() {
            self.move_aside(authority, store, &held).await?;
        }
        if !staged.is_one_of(&["builtins:dict"]).await? {
            return Ok(staged);
        }
        let commit = client.other("gateway.session_local:commit_local_session");
        let epoch: Value = authority.field("epoch").await?;
        let named = json!({"epoch": epoch, "receipt": staged});
        let bind = client.other("functools:partial");
        let commit = bind.part_of_named("", (commit, store), named).await?;
        write(authority, commit).await?;
        let id: Value = staged.call("__getitem__", ["session_id"]).await?;
        let restore = client.other("gateway.session_local_recovery:restore_local_session");
        restore.part_of("", (authority, id)).await
    }

    async fn move_aside(&self, authority: &Live<'a>, store: &Live<'a>, held: &Value) -> Step<()> {
        tracing::warn!(
            "Bot Chat title held by {}, history no open can adopt: moving it aside",
            to_text(held)
        );
        let displace = authority.other("gateway.session_bot:_displace_bot_chat");
        let displace = partial(authority, (displace, store, held)).await?;
        if is_true(&write(authority, displace).await?) {
            return Ok(());
        }
        let other = store.make("sessions.get_by_title", [&self.title]).await?;
        match other {
            Some(_) => Err(refusal("not_found")),
            None => Ok(()),
        }
    }

    async fn finish(
        &self,
        authority: &Live<'a>,
        store: &Live<'a>,
        chat: &Live<'a>,
        params: &Params,
        is_hidden: bool,
    ) -> Step<()> {
        let id: Value = chat.field("session_id").await?;
        if params
            .get("accept_hooks")
            .is_some_and(|value| *value == true)
        {
            let receipt = store.part_of("bindings.receipt", [&id]).await?;
            let policy = receipt.child("policy").await?;
            let restore = "gateway.session_policy:restore_policy";
            let policy = authority.made_by(restore, [policy]).await?;
            let accept = authority.other("gateway.session_policy:accept_launch_hooks");
            in_thread(authority, (accept, policy)).await?;
        }
        if is_true(&self.title) {
            let name = authority.other("gateway.session_local_title:title_new_session");
            let name = partial(authority, (name, authority, chat, &self.title));
            write(authority, name.await?).await?;
        }
        if is_hidden {
            let hide = store.part("sessions.set_hidden").await?;
            write(authority, partial(authority, (hide, id, true)).await?).await?;
        }
        Ok(())
    }
}

/// Writes to the database in another thread, and the gateway waits for it before it stops.
async fn write(authority: &Live<'_>, work: Live<'_>) -> Step<Value> {
    let write = "gateway.session_runtime_workers:tracked_write";
    authority.function(write, (authority, work)).await
}

// ---- What the gateway says about itself and about a chat ----

async fn ping(client: &Live<'_>, params: &Value) -> Step<Value> {
    if !client.part("actor.capabilities").await?.is_true().await? {
        return Err(refusal("permission_denied"));
    }
    if is_true(params) {
        return Err(refusal("invalid_params"));
    }
    Ok(json!({"pong": true}))
}

/// What this gateway can do. A client reads it before it uses a new request.
const ABILITIES: [&str; 13] = [
    "durable-admission-v1",
    "event-replay-v1",
    "local-cli-create-v1",
    "acp-editor-policy-v1",
    "acp-session-mcp-v1",
    "clarify-batch-v1",
    "plugin-rpc-v1",
    "session-client-v1",
    "session-transcript-v1",
    "session-list-picker-v1",
    "session-list-cursor-v1",
    "client-identity-v1",
    "client-activity-v1",
];

async fn describe(client: &Live<'_>, params: &Value) -> Step<Value> {
    ping(client, params).await?;
    client.set("_canonical_attachments", true).await?;
    let transport = client.part("transport").await?;
    if let Err(error) = transport.set("canonical_attachments", true).await
        && !error.is("builtins:AttributeError")
        && !error.is("builtins:TypeError")
    {
        return Err(error);
    }
    let sorted = async |name: &str, more: Option<&str>| -> Step<Vec<String>> {
        let names = client.other(&format!("gateway.session_policy:{name}"));
        let names = client.function("builtins:list", [names]);
        let mut names: Vec<String> = names.await?;
        names.extend(more.map(str::to_owned));
        names.sort();
        names.dedup();
        Ok(names)
    };
    let sources = sorted("SURFACES", None).await?;
    let parameters = sorted("CREATE_FIELDS", Some("title")).await?;
    let skin = client.other("gateway.session_skin:resolved_skin");
    let skin = in_thread(client, [skin]).await?;
    let mut abilities = ABILITIES.to_vec();
    abilities.push("slash-exec-attachments-v1");
    let authority = client.part("authority").await?;
    let Tuple {
        items: (instance, profile, epoch),
    }: Tuple<(Value, Value, Value)> =
        read(&authority, &["instance_id", "profile_id", "epoch"]).await?;
    Ok(json!({
        "instance_id": instance, "profile_id": profile, "authority_epoch": epoch,
        "capabilities": abilities, "session_create": {"sources": sources, "parameters": parameters},
        "skin": skin,
    }))
}

async fn info<'a>(client: &Live<'a>, params: &Params) -> Step<Option<Live<'a>>> {
    if params.len() != 1 || !params.contains_key("session_id") {
        return Err(refusal("invalid_params"));
    }
    let (authority, chat) = (client.part("authority").await?, client.given("ref"));
    let find = (client.part("actor").await?, &chat);
    authority.call::<Value>("resolve", find).await?;
    let info = "gateway.session_local_inventory:snapshot_info";
    client.made_by(info, (authority, chat)).await
}

// ---- The list of the chats ----

async fn list(client: &Live<'_>, params: &Params) -> Step<Value> {
    const NAMES: [&str; 8] = [
        "limit",
        "title",
        "include_hidden",
        "scope",
        "workspace",
        "picker",
        "query",
        "cursor",
    ];
    let actor = client.part("actor").await?;
    let may_read = ["session:read"];
    if !actor.call("capabilities.__contains__", may_read).await? {
        return Err(refusal("permission_denied"));
    }
    let limit = params.get("limit").map_or(Some(200), Value::as_i64);
    let limit = limit.filter(|limit| (1..=200).contains(limit));
    let workspace = params.get("workspace").filter(|value| !value.is_null());
    let picker = params.get("picker").map_or(Some(false), Value::as_bool);
    let scope = params.get("scope").map_or(Some("live"), Value::as_str);
    let title = params.get("title");
    let is_good = has_only(params, &NAMES)
        && (workspace.is_none() || word(params, "workspace").is_some())
        && scope.is_some_and(|scope| ["live", "stored"].contains(&scope))
        && (title.is_none()
            || !params.contains_key("scope") && workspace.is_none() && picker == Some(false));
    let (Some(limit), Some(picker), true) = (limit, picker, is_good) else {
        return Err(refusal("invalid_params"));
    };
    let check = "gateway.session_listing:check_page_params";
    client.function::<Value>(check, [params]).await?;
    let authority = client.part("authority").await?;
    let hidden = params.get("include_hidden").cloned();
    let hidden = hidden.unwrap_or(false.into());
    if scope == Some("stored") {
        let find = client.other("gateway.session_listing:stored_picker_sessions");
        let named = json!({
            "limit": limit, "include_hidden": hidden, "workspace": workspace, "picker": picker,
            "query": params.get("query"), "cursor": params.get("cursor"),
        });
        let in_thread = client.other("asyncio:to_thread");
        return in_thread
            .call_named("", (find, authority, actor), named)
            .await;
    }
    if let Some(title) = title {
        let chats = titled(&authority, &actor, title).await?;
        let chats: Vec<_> = chats.into_iter().collect();
        return Ok(json!({"sessions": chats, "scope": "stored"}));
    }
    let open = open(&authority, &actor, is_true(&hidden)).await?;
    let page = client.other("gateway.session_picker_fields:live_picker_page");
    let args = (page, authority, open, limit, workspace, picker);
    let page = in_thread(client, args).await?;
    Ok(json!({"sessions": page, "scope": "live"}))
}

/// The chats that are open now, the newest one first.
async fn open(authority: &Live<'_>, actor: &Live<'_>, with_hidden: bool) -> Step<Vec<Value>> {
    type Entry = Tuple<(Map<String, Value>, Value, Value, Value)>;
    let entries = "gateway.session_live_listing:live_entries";
    let entries = authority.made_by(entries, (authority, actor)).await?;
    let names = ["row", "closed", "session_id", "handle.execution_state"];
    let get = authority.other("operator:attrgetter");
    let entries = each(&get.part_of("", names).await?, entries).await?;
    let entries: Vec<Entry> = entries.field("").await?;
    let internal = "persistence.conversation.sessions:INTERNAL_LISTING_SOURCES";
    let internal = authority.function("builtins:list", [authority.other(internal)]);
    let internal: Vec<Value> = internal.await?;
    let mut chats = Vec::new();
    for Tuple {
        items: (row, is_closed, id, state),
    } in entries
    {
        let get = |name: &str| row.get(name).cloned().unwrap_or_default();
        let is_hidden = is_true(&get("hidden")) || is_true(&get("archived"));
        if internal.contains(&get("source")) || is_true(&is_closed) || is_hidden && !with_hidden {
            continue;
        }
        let title = Some(get("title")).filter(is_true);
        let started = get("started_at");
        let time = started.as_f64().unwrap_or_default();
        let count = row.get("message_count").cloned();
        chats.push((
            time,
            json!({
                "session_id": id, "id": id, "title": title.unwrap_or_else(|| "".into()),
                "source": get("source"), "started_at": started,
                "message_count": count.unwrap_or(0.into()), "model": get("model"),
                "running": state == "running",
            }),
        ));
    }
    chats.sort_by(|(one, _), (other, _)| other.total_cmp(one));
    Ok(chats.into_iter().map(|(_, chat)| chat).collect())
}

/// The chat with this title.
async fn titled(authority: &Live<'_>, actor: &Live<'_>, title: &Value) -> Step<Option<Value>> {
    let new = New {
        client: authority.clone(),
        title: title.clone(),
    };
    // A chat that nobody can open does not count, because the next new chat with this title moves it aside.
    let (Some(found), _) = new.of_title(authority, actor).await? else {
        return Ok(None);
    };
    let id: Value = found.field("session_id").await?;
    let store = storage(authority).await?;
    let sessions = store.part("sessions").await?;
    let row = sessions.make("get", [&id]).await?;
    let root: Value = sessions.call("resolve_by_title", [title]).await?;
    let root = Some(root).filter(is_true).unwrap_or_else(|| id.clone());
    let root = sessions.make("get", [root]).await?.or_else(|| row.clone());
    let (owner, tip) = if title == "Bot Chat" {
        let find = authority.other("bots.live_delivery:bot_chat_target");
        let head = find.part_of("", (&store, &id)).await?;
        let Tuple { items } = read(&head, &["owner", "tip"]).await?;
        let (owner, tip): (Value, Value) = items;
        (owner, (tip.clone(), tip))
    } else {
        let owner = match &root {
            Some(root) => root.field("session_id").await?,
            None => id.clone(),
        };
        // After a new start of the chat, the count is that of the new part.
        let now: Value = store.call("lineage.current_segments", [[&id]]).await?;
        let now = id.as_str().and_then(|id| now.get(id)).unwrap_or(&id);
        (owner, (id.clone(), now.clone()))
    };
    let (tip, served) = tip;
    let served = sessions
        .make("get", [served])
        .await?
        .or_else(|| row.clone());
    let of = async |row: &Option<Live<'_>>, name: &str| match row {
        Some(row) => row.field::<Value>(name).await,
        None => Ok(Value::Null),
    };
    let or_empty = |title: Value| if is_true(&title) { title } else { "".into() };
    let count = match &served {
        Some(served) => served.field("message_count").await?,
        None => json!(0),
    };
    Ok(Some(json!({
        "session_id": id, "id": owner, "resolved_id": tip,
        "title": or_empty(of(&row, "title").await?), "root_title": or_empty(of(&root, "title").await?),
        "source": of(&row, "source").await?, "started_at": of(&row, "started_at").await?,
        "message_count": count,
        "running": authority.call::<bool>("sessions.__contains__", [&id]).await?,
    })))
}

// ---- Opening a chat ----

/// `local-` with the first 16 signs of the id, as the terminal shows it at its end.
fn is_short(id: &str) -> bool {
    let is_hex = |letter: u8| letter.is_ascii_digit() || (b'a'..=b'f').contains(&letter);
    id.strip_prefix("local-")
        .is_some_and(|id| id.len() == 16 && id.bytes().all(is_hex))
}

/// The chat that the client means.
async fn target<'a>(client: &Live<'a>, chat: Live<'a>, params: &Params) -> Step<Live<'a>> {
    let authority = client.part("authority").await?;
    let actor = client.part("actor").await?;
    let titles = |name: &str| client.other(&format!("gateway.session_local_title:{name}"));
    if let Some(family) = params.get("latest") {
        let folder = params.get("workspace");
        let args = (authority, actor, family, folder);
        return titles("resolve_latest_session").part_of("", args).await;
    }
    if let Some(title) = params.get("title") {
        let args = (authority, actor, title);
        return titles("resolve_titled_session").part_of("", args).await;
    }
    let mut chat = chat;
    let mut id: String = chat.field("session_id").await?;
    if is_short(&id) {
        let find = storage(&authority).await?;
        let full: Option<String> = find.call("sessions.resolve_id", [&id]).await?;
        if let Some(full) = full {
            let profile: Value = chat.field("profile_id").await?;
            let make = client.other("gateway.session_contract:SessionRef");
            chat = make.part_of("", (profile, &full)).await?;
            id = full;
        }
    }
    // Another client can have a change of the settings on its way.
    let settled = "gateway.session_policy_refresh:refresh_settled";
    client.function::<Value>(settled, (&authority, &id)).await?;
    let store = storage(&authority).await?;
    let Some(row) = store.make("sessions.get", [&id]).await? else {
        return Ok(chat);
    };
    let source: Value = row.field("source").await?;
    let older = client.other("persistence.authority.vocabulary:LEGACY_LOCAL_SOURCES");
    let adopts = "gateway.session_local_migration:adopts_client_history";
    if source == "local"
        || older.call("__contains__", [source]).await?
        || is_true(&client.function(adopts, (&authority, &actor, row)).await?)
    {
        let tip: Value = store.call("lineage.tip", [id]).await?;
        let find = client.other("gateway.session_local_migration:resolve_local_target");
        return find.part_of("", (authority, actor, tip)).await;
    }
    // The agent answers a chat app in the first part of the chat.
    let find = client.other("gateway.session_route_recovery:messaging_owner_ref");
    find.part_of("", (authority, chat)).await
}

async fn resume(client: &Live<'_>, chat: Live<'_>, params: &Params) -> Step<Value> {
    let requested: Value = chat.field("session_id").await?;
    let cursor: Value = client.call("replay_cursors.get", [&requested]).await?;
    let is_back: bool = client.call("reconnects.__contains__", [&requested]).await?;
    let chat = target(client, chat, params).await?;
    let authority = client.part("authority").await?;
    if let Some(editor) = params.get("editor").filter(|editor| !editor.is_null()) {
        may(client, &chat, "session:control").await?;
        let give = "gateway.session_local_mcp:resume_editor_mcp";
        client
            .function::<Value>(give, (&authority, &chat, editor))
            .await?;
    }
    if let Some(key) = params.get("api_key") {
        may(client, &chat, "session:control").await?;
        let give = "gateway.session_policy:rebind_launch_key";
        client
            .function::<Value>(give, (&authority, &chat, key))
            .await?;
    }
    may(client, &chat, "session:read").await?;
    let id: Value = chat.field("session_id").await?;
    let is_same = id == requested;
    let is_live = is_back && is_same && !cursor.is_null();
    refresh(client, &chat, &id, is_live).await?;
    let mut opened = Opened {
        client,
        chat,
        id,
        requested,
        from: if is_same { cursor } else { Value::Null },
        is_back,
        is_live,
        with_messages: params.get("omit_messages").is_none_or(|omit| *omit != true),
        opening: None,
    };
    let is_return = is_back && is_same;
    if !is_return && !opened.is_held().await? {
        // The gateway writes down that a person opens the chat, before another client can send a message.
        let open = "gateway.session_open:open_local";
        opened.opening = client.made_by(open, (&authority, &opened.chat)).await?;
    }
    let attached = opened.attach().await;
    if let Some(opening) = &opened.opening {
        opening.call::<Value>("release", ()).await?;
    }
    let (snapshot, info) = attached?;
    let is_shown = params.get("display_projection").is_some_and(is_true);
    opened.reply(&snapshot, info, is_shown).await
}

/// A person who opens a chat gets the settings of today. A client that only looks again keeps those of before.
async fn refresh(client: &Live<'_>, chat: &Live<'_>, id: &Value, is_live: bool) -> Step<()> {
    let authority = client.part("authority").await?;
    let live = authority.part_of("sessions.__getitem__", [id]).await?;
    let source = live.child("source").await?;
    let may_control = client.call("actor.capabilities.__contains__", ["session:control"]);
    if !may_control.await? || !is_of_client(source.as_ref()).await? {
        return Ok(());
    }
    let is_held = is_live || client.call("subscriptions.__contains__", [id]).await?;
    let refresh = client.other("gateway.session_policy_refresh:refresh_resumed_policy");
    let named = json!({"attached": is_held});
    let done = refresh.call_named::<Value>("", (authority, chat), named);
    done.await.map(|_| ())
}

/// Whether the chat is one of the terminal or of the desktop, and not of a chat app.
pub(super) async fn is_of_client(source: Option<&Live<'_>>) -> Step<bool> {
    let Some(source) = source else {
        return Ok(false);
    };
    let app: Option<Value> = source.known_field("platform").await?;
    Ok(app.is_some_and(|app| is_local(&app)))
}

struct Opened<'c, 'a> {
    client: &'c Live<'a>,
    chat: Live<'a>,
    id: Value,
    /// The id that the client gave. The chat can go on under another one.
    requested: Value,
    /// The last event that the client saw.
    from: Value,
    /// The connection of the client broke, and now the client comes back.
    is_back: bool,
    /// The client comes back and missed nothing.
    is_live: bool,
    with_messages: bool,
    /// The note that a person opens the chat now.
    opening: Option<Live<'a>>,
}

impl<'a> Opened<'_, 'a> {
    async fn is_held(&self) -> Step<bool> {
        let held = "subscriptions.__contains__";
        self.client.call(held, [&self.id]).await
    }

    async fn attach(&self) -> Step<(Live<'a>, Value)> {
        let Self {
            client,
            chat,
            requested,
            ..
        } = self;
        let named = json!({"history": self.with_messages, "replay_from": self.from});
        let args = (client.part("actor").await?, chat);
        let authority = client.part("authority").await?;
        let snapshot = authority.part_of_named("attach", args, named).await?;
        let cursors = client.part("replay_cursors").await?;
        if cursors.call::<Value>("get", [requested]).await? == self.from {
            cursors
                .call::<Value>("pop", (requested, Value::Null))
                .await?;
        }
        if self.is_back {
            client
                .call::<Value>("reconnects.discard", [requested])
                .await?;
        }
        let subscription: Value = snapshot.field("subscription_id").await?;
        let subscribed = (&self.id, subscription);
        client
            .call::<Value>("subscriptions.__setitem__", subscribed)
            .await?;
        client
            .call::<Value>("handed_back.discard", [&self.id])
            .await?;
        self.ask_about_disk().await?;
        let owner = snapshot.part("handle.ref").await?;
        let id: Value = owner.field("session_id").await?;
        let live = authority.part_of("sessions.__getitem__", [id]).await?;
        let info = self.info(&authority, &owner, &live).await?;
        Ok((snapshot, info))
    }

    /// Asks this client whether to delete old chats when the disk is almost full. The answer to the client does not
    /// wait for it.
    async fn ask_about_disk(&self) -> Step<()> {
        let client = self.client;
        let ask = "gateway.run_housekeeping_disk:publish_local_auto_prune_notice";
        let args = (client.part("authority").await?, &self.chat);
        let ask = client.other(ask).later("", args).await?;
        let task = start(client, ask).await?;
        let none = Set::<Value> {
            items: Vec::new(),
            is_frozen: false,
        };
        let fields = client.part("__dict__").await?;
        let tasks = fields
            .part_of("setdefault", ("_notice_tasks", none))
            .await?;
        keep(&tasks, &task).await
    }

    /// What the client shows at the top: the model, the tools and so on.
    async fn info(&self, authority: &Live<'a>, chat: &Live<'a>, live: &Live<'a>) -> Step<Value> {
        let client = self.client;
        let protocol = client.other("gateway.session_contract:CANONICAL_GATEWAY_PROTOCOL");
        let plain = json!({"desktop_protocol": protocol});
        let Some(source) = live.child("source").await? else {
            return Ok(plain);
        };
        if !is_of_client(Some(&source)).await? {
            let info = client.other("gateway.session_local:local_session_info");
            let info = in_thread(client, (info, authority, chat)).await;
            return match except(info)? {
                Ok(info) => Ok(json!(info)),
                Err(error) => {
                    let error = error.text();
                    tracing::warn!("messaging session info unavailable on resume: {error}");
                    Ok(plain)
                }
            };
        }
        let find = "gateway.session_policy:policy_for_source";
        let runner = authority.child("runner").await?;
        let policy = client.made_by(find, (runner, source)).await?;
        if !self.is_live {
            let hooks = client.other("gateway.session_policy:refresh_profile_hooks");
            in_thread(client, (hooks, &policy)).await?;
        }
        if let Some(opening) = &self.opening {
            let route: Value = live.field("route").await?;
            opening.call::<Value>("fire", (&policy, route)).await?;
        }
        let info = client.other("gateway.session_local_inventory:snapshot_info");
        let named = json!({"live_reconnect": self.is_live, "resume": true});
        let info = info.make_named("", (authority, chat), named).await?;
        Ok(json!(info))
    }

    async fn reply(&self, snapshot: &Live<'a>, info: Value, is_shown: bool) -> Step<Value> {
        type Handle = Tuple<(Value, Value, Value, Value, Value)>;
        let client = self.client;
        let authority = client.part("authority").await?;
        let list = client.other("builtins:list");
        let history = list.part_of("", [snapshot.part("history").await?]).await?;
        let mut shown = None;
        if is_shown {
            let rows = without_merged(&history).await?;
            let profile: Value = authority.field("profile_id").await?;
            let show = "gateway.session_controls:display_projection";
            shown = client.made_by(show, (rows, profile)).await?;
        }
        let mut reply = json!({"session_id": self.id, "stored_session_id": self.id});
        let messages = self.messages(&authority, snapshot, &history).await?;
        let Tuple {
            items: (state, epoch, revision, generation, owner),
        }: Handle = read(
            &snapshot.part("handle").await?,
            &[
                "execution_state",
                "authority_epoch",
                "revision",
                "execution_generation",
                "ref.session_id",
            ],
        )
        .await?;
        let names = ["replay_epoch", "last_sequence", "subscription_id"];
        let Tuple {
            items: (events, newest, subscription),
        }: Tuple<(Value, Value, Value)> = read(snapshot, &names).await?;
        let live = authority.part_of("sessions.__getitem__", [&owner]).await?;
        let pending = snapshot.part("pending").await?;
        let pending = each(&client.other("dataclasses:asdict"), pending).await?;
        let held = "gateway.session_queue_hold:queue_held";
        let held: Value = client.function(held, (&live, &pending)).await?;
        let prompts = list.part_of("", [snapshot.part("prompts").await?]).await?;
        let connection = "gateway.session_connections:pending_connection";
        let connection = client.made_by(connection, (&authority, &self.id)).await?;
        let requests = "gateway.session_server_requests:open_requests";
        let stream = live.part("event_stream").await?;
        let requests = client.made_by(requests, (stream, owner)).await?;
        let mut add = |fields: Value| {
            if let (Value::Object(reply), Value::Object(fields)) = (&mut reply, fields) {
                reply.extend(fields);
            }
        };
        add(messages);
        if is_shown {
            add(json!({"display_messages": shown}));
        }
        add(json!({
            "running": state == "running", "authority_epoch": epoch, "replay_epoch": events,
            "last_sequence": newest, "subscription_id": subscription, "revision": revision,
            "execution_generation": generation, "pending": pending, "queue_held": held,
            "prompts": prompts, "info": info, "pending_connection": connection,
            "open_requests": requests,
        }));
        Ok(reply)
    }

    /// The messages and the list of the tasks of the agent. A client that reads the messages in another way gets only
    /// their number.
    async fn messages(
        &self,
        authority: &Live<'a>,
        snapshot: &Live<'a>,
        history: &Live<'a>,
    ) -> Step<Value> {
        let client = self.client;
        if self.with_messages {
            let tasks = "tui_gateway.tool_progress:_todo_state_from_history";
            let tasks = client.made_by(tasks, [history]).await?;
            return Ok(json!({
                "messages": history, "message_count": history.length().await?, "todo_state": tasks,
            }));
        }
        let find = client.other("gateway.session_local_recovery:omitted_history_state");
        let part: Value = snapshot.field("transcript_target").await?;
        let find = partial(client, (find, storage(authority).await?, part)).await?;
        let check = authority.part("unless_deleted").await?;
        let found = in_thread(client, (check, &self.chat, find)).await?;
        let found = found.ok_or_else(|| refusal("not_found"))?;
        let (tasks, count) = (found.item(0).await?, found.value::<Value>(1).await?);
        Ok(json!({
            "messages": [], "messages_omitted": true, "message_count": count, "todo_state": tasks,
        }))
    }
}

/// The lines without those that only the model reads. Nobody wrote such a line.
async fn without_merged<'a>(history: &Live<'a>) -> Step<Live<'a>> {
    let key = "session_rules.turns:MODEL_ONLY_DISPLAY_METADATA_KEY";
    let key: String = history.other(key).field("").await?;
    let get = history.other("operator:methodcaller");
    let get = get.part_of("", ("get", "display_metadata")).await?;
    let extras: Vec<Value> = each(&get, history).await?.field("").await?;
    let is_shown = |extra: &Value| !extra.get(&key).is_some_and(is_true);
    let is_shown: Vec<bool> = extras.iter().map(is_shown).collect();
    let rows = history.made_by("itertools:compress", (history, is_shown));
    history
        .other("builtins:list")
        .part_of("", [rows.await?])
        .await
}

/// Starts the work as a task of its own.
pub(in crate::gateway::commands) async fn start<'a>(
    any: &Live<'a>,
    work: Option<Live<'a>>,
) -> Step<Live<'a>> {
    let events = any
        .other("asyncio:get_running_loop")
        .part_of("", ())
        .await?;
    let task = events.later("create_task", [work]).await?;
    task.ok_or_else(|| refusal("runtime_draining"))
}

/// Python forgets a task that nobody holds, so this set holds it until its end.
pub(super) async fn keep(tasks: &Live<'_>, task: &Live<'_>) -> Step<()> {
    tasks.call::<Value>("add", [task]).await?;
    let forget = tasks.part("discard").await?;
    let kept = task.call::<Value>("add_done_callback", [forget]).await;
    kept.map(|_| ())
}

// ---- Leaving a chat, and what a client missed ----

/// A short word such as `cli_close`.
fn is_end(reason: &str) -> bool {
    let is_small = |letter: u8| letter.is_ascii_lowercase();
    reason.len() <= 32
        && reason.bytes().next().is_some_and(is_small)
        && reason
            .bytes()
            .all(|letter| is_small(letter) || letter == b'_')
}

async fn detach(client: &Live<'_>, params: &Params) -> Step<Value> {
    const NAMES: [&str; 4] = [
        "session_id",
        "subscription_id",
        "end_reason",
        "reset_to_session_id",
    ];
    let wrong = || refusal("invalid_params");
    let given = |name: &str| params.get(name).filter(|value| !value.is_null());
    let (Some(id), Some(subscription), true) = (
        word(params, "session_id"),
        word(params, "subscription_id"),
        has_only(params, &NAMES),
    ) else {
        return Err(wrong());
    };
    let end = given("end_reason");
    if end.is_some_and(|end| !end.as_str().is_some_and(is_end)) {
        return Err(wrong());
    }
    // The chat that the person opens in place of this one. This client must have it already.
    let next = given("reset_to_session_id");
    let subscriptions = client.part("subscriptions").await?;
    if next.is_some()
        && (end.is_none()
            || word(params, "reset_to_session_id").is_none_or(|next| next == id)
            || !subscriptions.call("__contains__", [next]).await?)
    {
        return Err(wrong());
    }
    let is_own = async || -> Step<bool> {
        let own: Value = subscriptions.call("get", [id]).await?;
        Ok(own == subscription)
    };
    let mut reply = json!({
        "session_id": id, "subscription_id": subscription, "detached": false,
    });
    if !is_own().await? {
        return Ok(reply);
    }
    let args = (client.part("actor").await?, subscription);
    let named = json!({"end_reason": end, "reset_to": next});
    client
        .call_named::<Value>("authority.detach", args, named)
        .await?;
    if is_own().await? {
        subscriptions.call::<Value>("__delitem__", [id]).await?;
    }
    client
        .call::<Value>("staged_images.pop", (id, Value::Null))
        .await?;
    let sent = client.part("_admitted_staged").await?;
    let keys: Vec<Tuple<(Value, Value)>> = client.function("builtins:list", [&sent]).await?;
    for key in keys.into_iter().filter(|key| key.items.0 == id) {
        sent.call::<Value>("pop", (key, Value::Null)).await?;
    }
    // Without a reason the client goes on in the background.
    let note = if end.is_some() { "discard" } else { "add" };
    client
        .call::<Value>(&format!("handed_back.{note}"), [id])
        .await?;
    client.call::<Value>("reconnects.discard", [id]).await?;
    reply["detached"] = true.into();
    Ok(reply)
}

/// What happened in the chat after the last event that the client saw.
async fn events<'a>(client: &Live<'a>, chat: &Live<'a>, params: &Params) -> Step<Live<'a>> {
    may(client, chat, "session:read").await?;
    let last = params.get("last_sequence").or(params.get("last_seen"));
    let last = last.map_or(Some(0), Value::as_i64);
    let last = last.filter(|last| *last >= 0);
    let epoch = params.get("replay_epoch").unwrap_or(&Value::Null);
    let (Some(last), true) = (last, epoch.is_null() || epoch.is_string()) else {
        return Err(refusal("invalid_params"));
    };
    let id: Value = chat.field("session_id").await?;
    let live = client.part("authority.sessions").await?;
    let live = live.part_of("__getitem__", [&id]).await?;
    let stream = live.part("event_stream").await?;
    let missed = stream.part_of("since", (epoch, last)).await?;
    let is_held = |name: &str| {
        let has = format!("{name}.__contains__");
        let id = &id;
        async move { client.call::<bool>(&has, [id]).await }
    };
    if !is_held("subscriptions").await? && !is_held("handed_back").await? {
        // A client that never had the chat looks the same as one that comes back.
        client.call::<Value>("reconnects.add", [&id]).await?;
    }
    let get = async |name: &str| missed.part_of("__getitem__", [name]).await;
    if !get("snapshot_required").await?.is_true().await? {
        let number = client.other("operator:itemgetter");
        let number = number.part_of("", ["seq"]).await?;
        let numbers = each(&number, get("events").await?).await?;
        let numbers: Vec<i64> = numbers.field("").await?;
        let last = numbers.into_iter().max().unwrap_or(last);
        let epoch: Value = missed.call("__getitem__", ["replay_epoch"]).await?;
        let items = (epoch, last);
        let seen = (&id, Tuple { items });
        client
            .call::<Value>("replay_cursors.__setitem__", seen)
            .await?;
    }
    let requests = "gateway.session_server_requests:open_requests";
    let requests = client.made_by(requests, (stream, id)).await?;
    let copy = client.other("builtins:dict");
    copy.part_of_named("", [missed], json!({"open_requests": requests}))
        .await
}
