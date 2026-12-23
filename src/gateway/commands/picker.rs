//! The list of the stored chats, from which a person picks the one to open. Nothing in here changes a chat.

use base64::{
    Engine,
    alphabet::URL_SAFE,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    loose::Items,
    step::{Step, is_a, reason, refusal, wrong},
};
use crate::gateway::{
    python::{json_dumps, strip},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        values::{Member, Record, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.session_listing:check_page_params", &[], |call| {
        let params: Map<String, Value> = call.get("params")?;
        Some(Answer::result(check_page(&params).map(|()| Value::Null)))
    }),
    Rule::plain("gateway.session_listing:_encode_cursor", &[], |call| {
        let binding: Tuple<Vec<Value>> = call.get("binding")?;
        Some(Answer::from(cursor(call.get("offset")?, &binding.items)))
    }),
    Rule::plain("gateway.session_listing:_decode_cursor", &[], |call| {
        let binding: Tuple<Vec<Value>> = call.get("binding")?;
        let cursor: String = call.get("cursor")?;
        Some(Answer::result(offset(&cursor, &binding.items)))
    }),
    function!("gateway.session_listing:_native_reader", |call| {
        let authority = Live::argument(&call, "authority");
        let actor = Live::argument(&call, "actor");
        is_native_reader(&authority, &actor).await
    }),
    function!("gateway.session_listing:legacy_readable", |call| {
        let list = StoredList {
            authority: Live::argument(&call, "authority"),
            actor: Live::argument(&call, "actor"),
        };
        list.can_read_old(&call.get::<String>("sid")?).await
    }),
    function!("gateway.session_listing:stored_picker_sessions", |call| {
        let page = Page {
            limit: call.get("limit")?,
            include_hidden: call.get("include_hidden")?,
            workspace: call.get("workspace")?,
            has_picker_fields: call.get("picker")?,
            query: call.get("query")?,
            cursor: call.get("cursor")?,
        };
        let list = StoredList {
            authority: Live::argument(&call, "authority"),
            actor: Live::argument(&call, "actor"),
        };
        list.page(&page).await
    }),
    function!("gateway.session_picker_fields:live_picker_page", |call| {
        let authority = Live::argument(&call, "authority");
        let page = LivePage {
            chats: call.get("sessions")?,
            limit: call.get("limit")?,
            workspace: call.get("workspace")?,
            has_picker_fields: call.get("picker")?,
        };
        page.finish(&authority).await
    }),
    Rule::plain(
        "gateway.session_local_close:closed_idle_unviewed",
        &[
            ".live.subscribers",
            ".live.detached",
            ".live.source",
            ".live.route",
        ],
        |call| {
            if call.get::<Option<Value>>("live")?.is_none() {
                return Some(false.into());
            }
            let is_history = call.need::<Value>(".live.source")?.is_null()
                && call.need::<String>(".live.route")?.starts_with(HISTORY);
            let state: String = call.get("execution_state")?;
            let is_free = !is_true(&call.need(".live.subscribers")?) && state == "idle";
            let has_ended = !call.get::<Value>("target_ended_at")?.is_null();
            let is_closed = is_true(&call.need(".live.detached")?) || is_history || has_ended;
            Some((is_free && is_closed).into())
        },
    ),
    function!("gateway.session_local_close:closed_and_unviewed", |call| {
        let authority = Live::argument(&call, "authority");
        let handle = Live::argument(&call, "handle");
        let id: Value = call.get("session_id")?;
        is_closed(&authority, &id, &handle).await
    }),
];

/// The labels of the chats on this computer. A timed job is one of them.
const LOCAL: [&str; 6] = ["cli", "tui", "gui", "desktop", "local", "cron"];
/// The start of the route of a chat that is only open for reading.
pub(super) const HISTORY: &str = "history:";
/// The first part of a cursor, which is the place where the next page begins.
const CURSOR: &str = "l1";
pub(super) const MAX_CURSOR: usize = 1024;
const MAX_QUERY: usize = 200;
/// How many chats one step reads from the database.
const BATCH: usize = 200;

/// A text to search for and a cursor work only in the list of the stored chats.
fn check_page(params: &Map<String, Value>) -> Result<(), HermesError> {
    let get = |name| params.get(name).filter(|value| !value.is_null());
    let (query, cursor) = (get("query"), get("cursor"));
    if query.is_none() && cursor.is_none() {
        return Ok(());
    }
    if get("scope") != Some(&"stored".into()) || params.contains_key("title") {
        return Err(wrong(if query.is_none() { "cursor" } else { "query" }));
    }
    let is_query = |text: &str| {
        !strip(text).is_empty() && text.chars().take(MAX_QUERY + 1).count() <= MAX_QUERY
    };
    if query.is_some_and(|query| !query.as_str().is_some_and(is_query)) {
        return Err(wrong("query"));
    }
    if cursor.is_some_and(|cursor| !cursor.is_string()) {
        return Err(wrong("cursor"));
    }
    Ok(())
}

/// The filters of the pages, in a short form. It is `gateway.session_listing:_binding_digest` of Hermes.
fn digest(binding: &[Value]) -> String {
    let text = json_dumps(&binding).unwrap_or_default();
    base16ct::lower::encode_string(&Sha256::digest(text)[..16])
}

/// How a client gets a cursor.
pub(super) const BASE64: GeneralPurpose = GeneralPurpose::new(
    &URL_SAFE,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

/// `offset` is the number of the first chat that no page looked at.
fn cursor(offset: u64, binding: &[Value]) -> String {
    let text = json_dumps(&(CURSOR, offset, digest(binding))).unwrap_or_default();
    BASE64.encode(text)
}

fn offset(cursor: &str, binding: &[Value]) -> Result<u64, HermesError> {
    let read = || {
        if cursor.chars().count() > MAX_CURSOR {
            return None;
        }
        let text = BASE64.decode(cursor).ok()?;
        let (tag, offset, held): (String, u64, String) = serde_json::from_slice(&text).ok()?;
        let is_good = tag == CURSOR && i64::try_from(offset).is_ok() && held == digest(binding);
        is_good.then_some(offset)
    };
    read().ok_or_else(|| wrong("cursor"))
}

/// The part of a stored chat that a list needs.
#[derive(Deserialize)]
struct Stored {
    session_id: String,
    source: Option<String>,
    user_id: Value,
    session_key: Value,
    chat_id: Option<String>,
    origin: Value,
    profile_name: Option<String>,
    title: Option<String>,
    model: Value,
    started_at: Value,
    ended_at: Value,
    message_count: Value,
    git_branch: Option<String>,
    pinned: Value,
}

impl Stored {
    /// The columns that say if it is an old chat of this computer.
    fn old_row(&self) -> Result<Value, HermesError> {
        let origin = match &self.origin {
            Value::Null => None,
            origin => Some(
                json_dumps(origin)
                    .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?,
            ),
        };
        Ok(json!({
            "source": self.source, "user_id": self.user_id, "session_key": self.session_key,
            "chat_id": self.chat_id, "origin_json": origin, "profile_name": self.profile_name,
        }))
    }

    fn is_label_of_this_computer(&self) -> bool {
        let source = self.source.as_deref();
        source.is_some_and(|source| LOCAL.contains(&source))
    }
}

/// A line of the list in the database.
#[derive(Deserialize)]
struct Entry {
    session: Record<Stored>,
    preview: Value,
    last_active: Value,
    lineage_root_id: Option<String>,
}

/// What the check of a stored chat found.
struct Found {
    fields: Map<String, Value>,
    root: String,
    segment: String,
    /// More than one stored chat can lead to it, and the list shows it once.
    is_shared: bool,
}

/// A line of the answer, and where its picker fields come from.
struct Line {
    fields: Map<String, Value>,
    /// The first part of the chat.
    root: Value,
    /// The part of the chat that it uses now.
    segment: Value,
    entry: Option<Entry>,
}

/// `first` is the first part of the chat, and `last` is the one that it uses now.
///
/// It is `gateway.session_listing:_picker_row` of Hermes.
fn line(id: &str, first: &Stored, last: &Stored, target: &str) -> Map<String, Value> {
    Map::from_iter(
        [
            ("id", id.into()),
            ("session_id", target.into()),
            ("resolved_id", target.into()),
            ("title", first.title.clone().unwrap_or_default().into()),
            ("source", last.source.clone().into()),
            ("started_at", first.started_at.clone()),
            ("message_count", first.message_count.clone()),
            ("model", last.model.clone()),
            ("running", false.into()),
        ]
        .map(|(name, value)| (name.to_owned(), value)),
    )
}

struct Page {
    limit: usize,
    include_hidden: bool,
    /// Only the chats of this folder.
    workspace: Option<String>,
    has_picker_fields: bool,
    query: Option<String>,
    cursor: Option<String>,
}

/// The stored chats of a profile, for the client `actor`.
struct StoredList<'a> {
    authority: Live<'a>,
    actor: Live<'a>,
}

impl<'a> StoredList<'a> {
    async fn is_of_profile(&self) -> Step<bool> {
        let profile: Value = self.actor.field("profile_id").await?;
        Ok(profile == self.authority.field::<Value>("profile_id").await?)
    }

    async fn owner_rule(&self) -> Step<Option<Live<'a>>> {
        let rule = "gateway.session_persistence:owner_rule";
        self.authority.made_by(rule, ()).await
    }

    /// It is `gateway.session_listing:_own_profile` of Hermes.
    async fn own_profile(&self, store: &Live<'a>) -> Step<String> {
        let folder = store.child("scope.profile_dir").await?;
        let name: Option<String> = store
            .function("persistence_assembly:store_owner_name", [folder])
            .await?;
        Ok(name
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "default".to_owned()))
    }

    /// Whether the list shows the client an old chat that no gateway took over yet, so that a read of it may show it
    /// too.
    async fn can_read_old(&self, id: &str) -> Step<bool> {
        let store = self.authority.part("persistence").await?;
        let chat: Option<Record<Stored>> = store.call("sessions.get", [id]).await?;
        if !self.is_of_profile().await? {
            return Ok(false);
        }
        let Some(chat) = chat else {
            return Ok(false);
        };
        if !is_native_reader(&self.authority, &self.actor).await? {
            return Ok(false);
        }
        let rule = self.owner_rule().await?;
        let subject: Value = self.actor.field("subject").await?;
        let own_profile = self.own_profile(&store).await?;
        let check = async {
            let row = chat.fields.old_row()?;
            store
                .other("session_rules.legacy_local:validate_legacy_row")
                .call_named::<Value>(
                    "",
                    (own_profile, row),
                    json!({"subject": subject, "rule": rule}),
                )
                .await?;
            let may_create = has(&self.actor, "session:create").await?;
            let names = json!({
                "session_id": id, "profile_id": self.actor.field::<Value>("profile_id").await?,
                "subject": subject, "may_create": may_create, "owner": rule,
            });
            store
                .call_named("bindings.authorize_history", (), names)
                .await
        };
        match check.await {
            Err(error) if matches!(reason(&error), Some("not_found" | "permission_denied")) => {
                Ok(false)
            }
            answer => answer.map(|answer: Value| is_true(&answer)),
        }
    }

    /// A page of the list. Old chats are only for the client that may also open them, and the list does not change
    /// them.
    async fn page(&self, page: &Page) -> Step<Value> {
        if !self.is_of_profile().await? {
            return Err(refusal("profile_mismatch"));
        }
        let binding = [
            json!(page.workspace),
            json!(page.query),
            json!(page.include_hidden),
        ];
        let mut position = match &page.cursor {
            Some(cursor) => offset(cursor, &binding)?,
            None => 0,
        };
        let answer = |lines: Vec<Value>, next: Option<String>| {
            Ok(json!({"sessions": lines, "scope": "stored", "next_cursor": next}))
        };
        if !is_native_reader(&self.authority, &self.actor).await? {
            return answer(Vec::new(), None);
        }
        let store = self.authority.part("persistence").await?;
        let query = self.query(page).await?;
        let looks = Look {
            list: self,
            own_profile: self.own_profile(&store).await?,
            rule: self.owner_rule().await?,
            store: &store,
        };
        let mut found: Vec<(Entry, Found)> = Vec::new();
        let mut is_end = false;
        while found.len() < page.limit {
            let window = store
                .other("persistence.conversation.sessions:SessionWindow")
                .make_named("", (), json!({"limit": BATCH, "offset": position}))
                .await?;
            let entries: Items<Record<Entry>> = store
                .call_named(
                    "sessions.list_sessions",
                    (&query, window),
                    json!({"compact_rows": true}),
                )
                .await?;
            let entries = entries.into_vec();
            let count = entries.len();
            let mut entries = entries.into_iter();
            while found.len() < page.limit
                && let Some(Record { fields: entry, .. }) = entries.next()
            {
                position += 1;
                if let Some(chat) = looks.at(&entry).await? {
                    let is_same = |old: &Found| old.is_shared && old.root == chat.root;
                    if !chat.is_shared || !found.iter().any(|(_, old)| is_same(old)) {
                        found.push((entry, chat));
                    }
                }
            }
            if count < BATCH {
                is_end = entries.len() == 0;
                break;
            }
        }
        let found = found.into_iter();
        let mut lines: Vec<_> = found
            .map(|(entry, found)| Line {
                fields: found.fields,
                root: found.root.into(),
                segment: found.segment.into(),
                entry: Some(entry),
            })
            .collect();
        if page.has_picker_fields && !lines.is_empty() {
            fill(&store, &mut lines).await?;
        }
        let lines = lines.into_iter().map(|line| line.fields.into()).collect();
        answer(lines, (!is_end).then(|| cursor(position, &binding)))
    }

    /// What the database must list: all sources but the inner ones. The HTTP interface shows its own chats.
    ///
    /// It has `gateway.session_listing:_excluded_sources` of Hermes in it.
    async fn query(&self, page: &Page) -> Step<Option<Live<'a>>> {
        let inner: Tuple<Vec<String>> = self
            .authority
            .other("persistence.conversation.sessions:INTERNAL_LISTING_SOURCES")
            .field("")
            .await?;
        let mut items = inner.items;
        items.push("api_server".to_owned());
        let order = Member {
            class: "persistence.conversation.sessions:SessionOrder".to_owned(),
            value: "last_active",
        };
        self.authority
            .other("persistence.conversation.sessions:SessionQuery")
            .make_named(
                "",
                (),
                json!({
                    "exclude_sources": Tuple { items }, "order": order, "search_text": page.query,
                    "include_hidden": page.include_hidden, "workspace_key": page.workspace,
                }),
            )
            .await
    }
}

/// What the check of each stored chat needs.
struct Look<'a> {
    list: &'a StoredList<'a>,
    store: &'a Live<'a>,
    own_profile: String,
    rule: Option<Live<'a>>,
}

impl Look<'_> {
    /// The line of a stored chat. `None` means that the client cannot
    /// open the chat.
    async fn at(&self, entry: &Entry) -> Step<Option<Found>> {
        let Self { list, store, .. } = self;
        let chat = &entry.session.fields;
        let is_local = chat.is_label_of_this_computer()
            || store
                .function(
                    "session_rules.legacy_local:client_history_row",
                    (chat.old_row()?, &self.rule),
                )
                .await?;
        if !is_local {
            let app = "gateway.session_route_recovery:_messaging_platform";
            if store
                .function::<Value>(app, [&chat.source])
                .await?
                .is_null()
            {
                return Ok(None);
            }
        }
        let segment: String = store.call("lineage.tip", [&chat.session_id]).await?;
        let last: Option<Record<Stored>> = store.call("sessions.get", [&segment]).await?;
        let Some(Record { fields: last, .. }) = last else {
            return Ok(None);
        };
        if !is_local {
            // The chat of an app goes under its first part.
            let root = entry.lineage_root_id.as_ref();
            let root = root.unwrap_or(&chat.session_id);
            let profile = chat.profile_name.as_deref().unwrap_or_default();
            let can_open = "gateway.session_route_recovery:mountable";
            let is_shown = (profile.is_empty() || profile == self.own_profile)
                && store.function(can_open, (&list.authority, root)).await?;
            return Ok(is_shown.then(|| Found {
                fields: line(root, chat, &last, root),
                root: root.clone(),
                segment,
                is_shared: true,
            }));
        }
        if let Some(owner) = self.closed(&last).await? {
            let mut fields = line(owner, chat, &last, owner);
            if let Some(title) = last.title.as_ref().filter(|title| !title.is_empty()) {
                fields["title"] = title.as_str().into();
            }
            return Ok(Some(Found {
                fields,
                root: owner.to_owned(),
                segment,
                is_shared: true,
            }));
        }
        let can_read = list.can_read_old(&segment).await?;
        let root = entry.lineage_root_id.as_ref();
        Ok(can_read.then(|| Found {
            fields: line(&chat.session_id, chat, &last, &segment),
            root: root.unwrap_or(&chat.session_id).clone(),
            segment,
            is_shared: false,
        }))
    }

    /// The name of a chat of this computer that its last client closed. It is `None` for another chat, and for one
    /// that belongs to someone else.
    ///
    /// It is `gateway.session_listing:_closed_local_session` of Hermes.
    async fn closed<'c>(&self, last: &'c Stored) -> Step<Option<&'c str>> {
        let StoredList { authority, actor } = self.list;
        let Some(owner) = last.chat_id.as_deref().filter(|owner| !owner.is_empty()) else {
            return Ok(None);
        };
        if authority.make("sessions.get", [owner]).await?.is_none() {
            return Ok(self.is_stored_closed(owner).await?.then_some(owner));
        }
        let profile: Value = authority.field("profile_id").await?;
        let open = async {
            let chat = authority
                .made_by("gateway.session_contract:SessionRef", (profile, owner))
                .await?;
            let handle = authority.make("_handle", [chat]).await?;
            let handle = handle.ok_or_else(|| refusal("not_found"))?;
            let chat = handle.child("ref").await?;
            authority
                .call::<Value>("authorize", (actor, chat, "session:read"))
                .await?;
            Ok(handle)
        };
        let handle = match open.await {
            Ok(handle) => handle,
            Err(error) if reason(&error).is_some() => return Ok(None),
            Err(error) => return Err(error),
        };
        let is_closed = is_closed(authority, &owner.into(), &handle).await?;
        Ok(is_closed.then_some(owner))
    }

    /// The same for a chat that ended before the gateway started, so that it is only in the database.
    ///
    /// It is `gateway.session_listing:_stored_closed` of Hermes.
    async fn is_stored_closed(&self, owner: &str) -> Step<bool> {
        let StoredList { authority, actor } = self.list;
        let store = self.store;
        if !self.list.is_of_profile().await? || !has(actor, "session:read").await? {
            return Ok(false);
        }
        let read = async {
            let found = "gateway.session_local_recovery:restorable_receipt";
            let found = authority.made_by(found, (authority, owner)).await?;
            let found = found.ok_or_else(|| refusal("not_found"))?;
            let entry = found.item(1).await?.ok_or_else(|| refusal("not_found"))?;
            let id: Value = entry.field("session_id").await?;
            let chat: Option<Record<Stored>> = store.call("sessions.get", [id]).await?;
            let receipt: Map<String, Value> = found.value(0).await?;
            Ok((receipt, chat))
        };
        let (receipt, chat) = match read.await {
            Ok(found) => found,
            Err(error) => {
                let broken = [
                    "builtins:KeyError",
                    "builtins:TypeError",
                    "builtins:ValueError",
                    "builtins:AttributeError",
                ];
                if reason(&error).is_some() || is_a(store, &error, &broken).await? {
                    return Ok(false);
                }
                return Err(error);
            }
        };
        let owner_of = receipt
            .get("principal_id")
            .ok_or_else(|| HermesError::new("builtins:KeyError", "principal_id"))?;
        let subject: Value = actor.field("subject").await?;
        let is_owner: bool = store
            .function("gateway.owner_identity:same_owner", (owner_of, subject))
            .await?;
        if !is_owner && !has(actor, "session:operator").await? {
            return Ok(false);
        }
        if chat.is_none_or(|chat| chat.fields.ended_at.is_null()) {
            return Ok(false);
        }
        let waiting = json!({"session_id": owner});
        let waiting: Value = store.call_named("admissions.list", (), waiting).await?;
        Ok(!is_true(&waiting))
    }
}

/// Whether the client has this right.
pub(super) async fn has(actor: &Live<'_>, right: &str) -> Step<bool> {
    actor.call("capabilities.__contains__", [right]).await
}

/// Whether the client is the program on this computer that may open old chats, and so take them over.
async fn is_native_reader(authority: &Live<'_>, actor: &Live<'_>) -> Step<bool> {
    Ok(is_native(authority, actor).await?
        && has(actor, "session:read").await?
        && has(actor, "session:create").await?)
}

/// Whether the client is a program on this computer with a connection of the owner.
pub(super) async fn is_native(authority: &Live<'_>, actor: &Live<'_>) -> Step<bool> {
    let Some(natives) = authority.child("_native_legacy_transports").await? else {
        return Ok(false);
    };
    let connection: Value = actor.field("transport_id").await?;
    let native = natives.make("get", [connection]).await?;
    authority.function("operator:eq", (native, actor)).await
}

/// Whether a chat is only open for reading, because no gateway can continue it.
pub(super) async fn is_history(live: &Live<'_>) -> Step<bool> {
    let is_free = live.child("source").await?.is_none();
    Ok(is_free && live.field::<String>("route").await?.starts_with(HISTORY))
}

/// Whether a chat that runs is closed: its last client left it, it has no work, and nobody looks at it.
async fn is_closed(authority: &Live<'_>, id: &Value, handle: &Live<'_>) -> Step<bool> {
    let Some(live) = authority.make("sessions.get", [id]).await? else {
        return Ok(false);
    };
    if is_true(&live.field("subscribers").await?)
        || handle.field::<Value>("execution_state").await? != "idle"
    {
        return Ok(false);
    }
    if is_true(&live.field("detached").await?) {
        return Ok(true);
    }
    if is_history(&live).await? {
        return Ok(true);
    }
    let store = authority.part("persistence").await?;
    // It is `gateway.session_local_close:_local_target` of Hermes.
    let target = async {
        let receipt = store.make("bindings.receipt", [id]).await?;
        let receipt = receipt.ok_or_else(|| refusal("not_found"))?;
        receipt.field::<Value>("current_target").await
    };
    let target = match target.await {
        Ok(target) => target,
        Err(error) => {
            let broken = ["builtins:KeyError", "builtins:TypeError"];
            if reason(&error).is_some() || is_a(authority, &error, &broken).await? {
                return Ok(false);
            }
            return Err(error);
        }
    };
    if !is_true(&target) {
        return Ok(false);
    }
    let Some(row) = store.make("sessions.list_row", [target]).await? else {
        return Ok(false);
    };
    Ok(!row.field::<Value>("ended_at").await?.is_null())
}

/// A page of the chats that run now. `chats` begins with the newest one.
struct LivePage {
    chats: Vec<Map<String, Value>>,
    limit: usize,
    workspace: Option<String>,
    has_picker_fields: bool,
}

impl LivePage {
    async fn finish(self, authority: &Live<'_>) -> Step<Value> {
        let store = authority.part("persistence").await?;
        let ids = |chats: &[Map<String, Value>]| -> Vec<Value> {
            chats
                .iter()
                .map(|chat| chat["session_id"].clone())
                .collect()
        };
        let mut chats = self.chats;
        if let Some(folder) = &self.workspace {
            // It is `gateway.session_picker_fields:workspace_members` of Hermes.
            let members: Items<Value> = store
                .call("sessions.sessions_in_workspace", (ids(&chats), folder))
                .await?;
            let members = members.into_vec();
            chats.retain(|chat| members.contains(&chat["session_id"]));
        }
        chats.truncate(self.limit);
        if self.has_picker_fields && !chats.is_empty() {
            // It is `gateway.session_picker_fields:current_segments` of Hermes.
            let segments: Map<String, Value> = store
                .call("lineage.current_segments", [ids(&chats)])
                .await?;
            let mut lines: Vec<_> = chats
                .into_iter()
                .map(|fields| {
                    let root = fields["session_id"].clone();
                    let segment = root.as_str().and_then(|id| segments.get(id));
                    let segment = segment.unwrap_or(&root).clone();
                    let entry = None;
                    Line {
                        fields,
                        root,
                        segment,
                        entry,
                    }
                })
                .collect();
            fill(&store, &mut lines).await?;
            chats = lines.into_iter().map(|line| line.fields).collect();
        }
        Ok(json!(chats))
    }
}

/// Adds the fields that a picker shows. The folder is that of the first part of a chat, because the list filters by
/// it. The other fields are those of the part that the chat uses now.
///
/// It is `gateway.session_picker_fields:fill_picker_fields` of Hermes.
async fn fill(store: &Live<'_>, lines: &mut [Line]) -> Step<()> {
    #[derive(Deserialize)]
    struct Folder {
        cwd: Option<String>,
        git_repo_root: Option<String>,
    }
    let roots: Vec<_> = lines.iter().map(|line| &line.root).collect();
    let segments: Vec<_> = lines.iter().map(|line| &line.segment).collect();
    let unread = lines.iter().filter(|line| line.entry.is_none());
    let unread: Vec<_> = unread.map(|line| &line.segment).collect();
    let facts = store
        .make("sessions.picker_session_facts", (roots, unread, segments))
        .await?
        .ok_or_else(|| HermesError::new("builtins:TypeError", "the database gave no facts"))?;
    for line in lines {
        let now = if let Some(entry) = &line.entry {
            let chat = &entry.session.fields;
            [
                entry.preview.clone(),
                json!(chat.git_branch),
                entry.last_active.clone(),
                chat.pinned.clone(),
            ]
        } else {
            let Some(row) = facts.make("segments.get", [&line.segment]).await? else {
                continue; // deleted after the list was read
            };
            [
                row.field("preview").await?,
                row.field("git_branch").await?,
                row.field("last_active").await?,
                row.field("pinned").await?,
            ]
        };
        let [preview, branch, last_active, pinned] = now;
        let first = facts.make("roots.get", [&line.root]).await?;
        let folder = match first {
            Some(first) => Folder {
                cwd: first.field("cwd").await?,
                git_repo_root: first.field("git_repo_root").await?,
            },
            None => Folder {
                cwd: None,
                git_repo_root: None,
            },
        };
        let reply: Value = facts.call("last_replies.get", [&line.segment]).await?;
        let filled = |text: &Option<String>| {
            let text = text.as_deref().map(strip);
            text.filter(|text| !text.is_empty()).map(str::to_owned)
        };
        let workspace = filled(&folder.git_repo_root).or_else(|| filled(&folder.cwd));
        let or_none = |value: Value| if is_true(&value) { value } else { Value::Null };
        let fields = [
            ("preview", or_none(preview)),
            ("cwd", folder.cwd.filter(|cwd| !cwd.is_empty()).into()),
            ("workspace", workspace.into()),
            ("git_branch", or_none(branch)),
            ("last_active_at", last_active),
            ("pinned", is_true(&pinned).into()),
            ("last_reply", reply),
        ];
        let fields = fields.map(|(name, value)| (name.to_owned(), value));
        line.fields.extend(fields);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_works_only_with_its_own_filters() {
        let binding = [json!("/é"), Value::Null, json!(false)];
        // `json.dumps(["/é", None, False])` of Python gives the same check sum.
        assert_eq!(digest(&binding), "40f0583d8d6597ea52918b841b3da326");
        let text = cursor(200, &binding);
        assert_eq!(
            text,
            "WyJsMSIsIDIwMCwgIjQwZjA1ODNkOGQ2NTk3ZWE1MjkxOGI4NDFiM2RhMzI2Il0"
        );
        assert_eq!(offset(&text, &binding).ok(), Some(200));
        assert!(offset(&text, &binding[1..]).is_err());
        assert!(offset("AAAA", &binding).is_err());
    }
}
