//! Reads the messages of a stored chat for a client, one page after the other. The chat itself stays closed: no agent
//! starts for it and nothing is written.
//!
//! A page begins where the last one ended. The client keeps that place in a cursor, and [`cursor`] reads and writes it.
//! [`page`] makes one page, and [`child`] reads the chat of a helper agent.

mod child;
mod cursor;
mod handoffs;
mod page;

use serde_json::{Map, Value, json};

use self::cursor::{Cursor, Key, Order, Reader};
use super::step::{Explain, Step, is_a, reason, refusal, wrong};
use crate::{
    commands::step::storage,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Tuple, is_true, members},
    },
};

pub(super) const OF_HELPERS: &[Rule] = child::RULES;
pub(super) const OF_PAGES: &[Rule] = page::RULES;

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_stored_reads:handlers", |call| {
        let any = Live::name(&call, "gateway.session_stored_reads:transcript");
        let handler = (&any, Live::argument(&call, "connection"));
        let handler = any.made_by("functools:partial", handler).await;
        handler.map(|handler| json!({"session.transcript": handler}))
    }),
    function!("gateway.session_stored_reads:_readable_target", |call| {
        let client = Live::argument(&call, "connection");
        let (chat, params) = (client.given("ref"), client.given("params"));
        readable(&client, &chat, &params).await
    }),
    function!("gateway.session_stored_reads:_whole_lineage", |call| {
        let store = Live::argument(&call, "store");
        whole(&store, call.get("target")?, call.get("lineage")?).await
    }),
    function!("gateway.session_stored_reads:read_transcript", |call| {
        let reader: Reader = call.get("binding")?;
        let read = Read {
            store: Live::argument(&call, "store"),
            target: call.get("target")?,
            parts: call.get("lineage")?,
            order: reader.items.2,
            limit: call.get("limit")?,
            named: json!({
                "profile_home": call.get::<Value>("profile_home")?,
                "inline_images": call.get::<Value>("inline_images")?,
            }),
        };
        read.reply(&reader, call.get("held")?).await
    }),
    function!("gateway.session_stored_reads:transcript", |call| {
        let client = Live::argument(&call, "connection");
        let params = Live::argument(&call, "params");
        transcript(&client, &params, call.get("params")?).await
    })
    .in_step(),
    function!(READ, |call| {
        read_own(&Live::argument(&call, "connection")).await
    }),
];

/// It reads the database, so it runs in another thread.
const READ: &str = "gateway.session_stored_reads:transcript.<locals>.read";

/// What a client asks for.
struct Request {
    limit: usize,
    reader: Reader,
    has_images: bool,
    cursor: Option<String>,
}

impl Request {
    fn read(params: &Map<String, Value>) -> Option<Self> {
        const KNOWN: [&str; 7] = [
            "session_id",
            "profile",
            "subagent_id",
            "cursor",
            "limit",
            "order",
            "inline_images",
        ];
        const MOST: u64 = 500;
        if !params.keys().all(|name| KNOWN.contains(&name.as_str())) {
            return None;
        }
        let limit = match params.get("limit") {
            Some(limit) => limit.as_u64().filter(|limit| (1..=MOST).contains(limit))?,
            None => 100,
        };
        let text = |name: &str| match params.get(name) {
            None | Some(Value::Null) => Some(None),
            Some(value) => Some(Some(value.as_str()?.to_owned())),
        };
        let chat = text("session_id")?.filter(|id| !id.is_empty())?;
        let helper = text("subagent_id")?;
        if helper.as_ref().is_some_and(String::is_empty) {
            return None;
        }
        let order = match params.get("order") {
            None => Order::Oldest,
            Some(order) => serde_json::from_value(order.clone()).ok()?,
        };
        let has_images = match params.get("inline_images") {
            None => false,
            Some(has_images) => has_images.as_bool()?,
        };
        Some(Self {
            limit: usize::try_from(limit).ok()?,
            reader: Tuple {
                items: (chat, helper, order),
            },
            has_images,
            cursor: text("cursor")?,
        })
    }
}

async fn transcript(
    client: &Live<'_>,
    params: &Live<'_>,
    values: Map<String, Value>,
) -> Step<Value> {
    let chat = client.given("ref");
    let mut request = Request::read(&values).ok_or_else(|| refusal("invalid_params"))?;
    // The place of the chat can have another id than the client wrote.
    request.reader.items.0 = chat.field("session_id").await?;
    let binding = &request.reader;
    let held = request.cursor.map(|cursor| Cursor::read(&cursor, binding));
    let held = held
        .map(|held| held.ok_or_else(|| wrong("cursor")))
        .transpose()?;
    if binding.items.1.is_some() {
        let read = "gateway.session_transcript_subagent:subagent_transcript";
        let args = (
            client,
            chat,
            params,
            binding,
            held,
            request.limit,
            request.has_images,
        );
        return client.function(read, args).await;
    }
    let find = "gateway.session_stored_reads:_readable_target";
    let target: Value = client.function(find, (client, &chat, params)).await?;
    let known = json!({
        "connection": client, "ref": chat, "target": target, "binding": binding, "held": held,
        "limit": request.limit, "inline_images": request.has_images,
    });
    let read = client.callback(READ, known, &[]).await?;
    let page = client.made_by("asyncio:to_thread", [read]).await?;
    Ok(json!(page))
}

/// The answer for a chat of its own, in the other thread.
async fn read_own(client: &Live<'_>) -> Step<Value> {
    let authority = client.part("authority").await?;
    let store = storage(&authority).await?;
    let target = client.given("target");
    let parts = store.make("lineage.resume_lineage_ids", [&target]).await?;
    let args = (
        store,
        target,
        parts,
        client.given("binding"),
        client.given("held"),
        client.given("limit"),
    );
    let named = json!({
        "profile_home": authority.field::<Value>("profile_id").await?,
        "inline_images": client.given("inline_images"),
    });
    let read = client.other("gateway.session_stored_reads:read_transcript");
    let page = read.part_of_named("", args, named).await?;
    let id: Value = client.given("ref").field("session_id").await?;
    answer(json!({"session_id": id}), &page).await
}

/// Adds the parts of a page to the answer. The messages stay in Python.
async fn answer(mut answer: Value, page: &Live<'_>) -> Step<Value> {
    answer["rows"] = json!(page.make("get", ["rows"]).await?);
    for name in ["next_cursor", "reset"] {
        answer[name] = page.call("get", [name]).await?;
    }
    Ok(answer)
}

/// The newest part of the chat, when the client may read it.
async fn readable(client: &Live<'_>, chat: &Live<'_>, params: &Live<'_>) -> Step<Value> {
    let authority = client.part("authority").await?;
    let check = "gateway.session_busy_controls:authorize";
    let checked = client.function::<Value>(check, (client, chat, params, "session:read"));
    let Err(error) = checked.await else {
        let find = "gateway.session_local_recovery:transcript_target";
        return client.function(find, (authority, chat)).await;
    };
    let class = "persistence.core.errors:AuthorityRefusal";
    if reason(&error) != Some("not_found") || !is_a(client, &error, &[class]).await? {
        return Err(error);
    }
    // An old chat of this computer has no owner yet. The list of the chats shows it, so the client may read it.
    let id: Value = chat.field("session_id").await?;
    let newest: Value = storage(&authority).await?.call("lineage.tip", [id]).await?;
    let can_read = "gateway.session_listing:legacy_readable";
    let actor = client.child("actor").await?;
    let can_read = client.function(can_read, (authority, actor, &newest));
    if is_true(&can_read.await?) {
        Ok(newest)
    } else {
        Err(error)
    }
}

/// Whether the read shows all parts of the chat (`true`) or only the newest one (`false`). `None` means that the
/// newest part has no complete index for the display yet.
async fn scope(store: &Live<'_>, target: &Value, parts: &Value) -> Step<Option<bool>> {
    if members(parts).is_some_and(|parts| parts.len() > 1) {
        let most = "storage_limits:resolved_max_resume_messages";
        let most: Value = store.function(most, ()).await?;
        let check = "messages.assert_resume_safe";
        let named = json!({"max_messages": most});
        let checked = store.call_named::<Value>(check, [target], named).await;
        let too_large = "persistence.conversation.messages:ResumeTooLarge";
        match checked {
            Ok(_) => return Ok(Some(true)),
            Err(error) if is_a(store, &error, &[too_large]).await? => {}
            Err(error) => return Err(error),
        }
    }
    let is_complete = "messages.display_index_complete";
    let is_complete: Value = store.call(is_complete, [target]).await?;
    Ok(is_true(&is_complete).then_some(false))
}

/// The same, and it completes the index first.
async fn whole(store: &Live<'_>, target: Value, parts: Value) -> Step<bool> {
    if let Some(is_whole) = scope(store, &target, &parts).await? {
        return Ok(is_whole);
    }
    let complete = "messages.ensure_display_index";
    let is_complete: Value = store.call(complete, [target]).await?;
    if is_true(&is_complete) {
        return Ok(false);
    }
    let why = "the transcript has no display index";
    Err(refusal("storage_unavailable").explain(why))
}

/// One read for a client.
struct Read<'a> {
    store: Live<'a>,
    target: Value,
    /// The parts of the chat, from the oldest to the newest.
    parts: Value,
    order: Order,
    limit: usize,
    /// The arguments with a name for each page.
    named: Value,
}

/// The page that a read found.
struct Found<'a> {
    /// The messages. They stay in Python.
    rows: Live<'a>,
    /// Where the next page begins, and what the next read compares.
    cursor: Cursor,
    /// Whether the client must forget what it has.
    starts_again: bool,
}

/// A state that no chat has. So the next read starts again.
const UNPROVEN: [i64; 3] = [i64::MAX - 1; 3];

impl<'a> Read<'a> {
    async fn reply(&self, reader: &Reader, held: Option<Cursor>) -> Step<Value> {
        let found = self.poll(held).await?;
        let has_next = found.cursor.key.is_some() || self.order == Order::Oldest;
        let broken =
            |error: serde_json::Error| HermesError::new("builtins:TypeError", error.to_string());
        let cursor = has_next.then(|| found.cursor.write(reader).map_err(broken));
        Ok(json!({
            "rows": found.rows, "next_cursor": cursor.transpose()?, "reset": found.starts_again,
        }))
    }

    /// Reads the page and the state of the chat as of one moment. A change after that moment is for the next read.
    async fn poll(&self, held: Option<Cursor>) -> Step<Found<'a>> {
        const TRIES: usize = 4;
        let complete = "gateway.session_stored_reads:_whole_lineage";
        let complete = self.store.other(complete);
        let args = (&self.store, &self.target, &self.parts);
        let mut is_whole: bool = complete.call("", args).await?;
        let mut last = None;
        for attempt in 0..TRIES {
            let snapshot = self.store.open("messages.read_snapshot", (), json!({}));
            let snapshot = snapshot.await?;
            let check = snapshot.object()?;
            let read = async {
                let Some(whole) = scope(&self.store, &self.target, &self.parts).await? else {
                    return Ok(Tried::HasNoIndex);
                };
                let found = self.read(held.clone(), whole).await?;
                if is_true(&check.call("", ()).await?) {
                    return Ok(Tried::Found(Box::new(found)));
                }
                if attempt > 0 && !is_true(&check.field("pinned").await?) {
                    let found = self.unproven(Some(found), whole).await?;
                    return Ok(Tried::Found(Box::new(found)));
                }
                Ok(Tried::Changed)
            };
            match snapshot.leave(read.await).await? {
                Tried::Found(found) => return Ok(*found),
                Tried::Changed => last = None,
                Tried::HasNoIndex => {
                    is_whole = complete.call("", args).await?;
                    last = Some(is_whole);
                }
            }
        }
        if last.is_some() {
            let found = match self.order {
                Order::Latest => Some(self.read(held, is_whole).await?),
                Order::Oldest => None,
            };
            return self.unproven(found, is_whole).await;
        }
        let why = "the transcript read kept ending early";
        Err(refusal("storage_unavailable").explain(why))
    }

    /// One page. A cursor of another part of the chat, or of a chat that changed, does not count.
    async fn read(&self, held: Option<Cursor>, whole: bool) -> Step<Found<'a>> {
        let held = held.filter(|held| held.whole == Some(whole));
        let is_same = |held: &Cursor| held.segment.as_ref() == Some(&self.target);
        if self.order == Order::Latest {
            let held = held.filter(|held| whole || is_same(held));
            let starts_again = held.is_none();
            let key = held.and_then(|held| held.key);
            let (rows, key, _) = self.page(key, whole).await?;
            let segment = (!whole).then(|| self.target.clone());
            let cursor = Cursor {
                key,
                segment,
                through: None,
                state: None,
                whole: Some(whole),
            };
            return Ok(Found {
                rows,
                cursor,
                starts_again,
            });
        }
        let mut valid = None;
        if let Some(held) = held.filter(is_same)
            && Some(self.state(held.through).await?) == held.state
        {
            valid = Some(held);
        }
        let starts_again = valid.is_none();
        let (after, seen) = valid.map_or((None, None), |held| (held.key, held.through));
        let (rows, key, through) = self.page(after, whole).await?;
        let through = through.max(seen.unwrap_or_default());
        let state = self.state(Some(through)).await?;
        Ok(Found {
            rows,
            cursor: Cursor {
                key: key.or(after),
                segment: Some(self.target.clone()),
                through: Some(through),
                state: Some(state),
                whole: Some(whole),
            },
            starts_again,
        })
    }

    /// The database cannot read as of one moment, and the chat changed in each try. The client gets the first page and
    /// a cursor that starts again. From the newest message back, there is no state to compare, so the last page counts.
    async fn unproven(&self, found: Option<Found<'a>>, whole: bool) -> Step<Found<'a>> {
        if let Some(found) = found
            && self.order == Order::Latest
        {
            return Ok(found);
        }
        let (rows, key, through) = self.page(None, whole).await?;
        let cursor = Cursor {
            key,
            segment: Some(self.target.clone()),
            through: Some(through),
            state: Some(Tuple { items: UNPROVEN }),
            whole: Some(whole),
        };
        Ok(Found {
            rows,
            cursor,
            starts_again: true,
        })
    }

    async fn state(&self, through: Option<i64>) -> Step<cursor::State> {
        let read = "messages.transcript_cursor_state";
        let args = (&self.target, through, &self.parts);
        self.store.call(read, args).await
    }

    /// `(messages, the place of the next page, the newest row)`.
    async fn page(&self, after: Option<Key>, whole: bool) -> Step<(Live<'a>, Option<Key>, i64)> {
        let args = (&self.store, &self.target, self.order, after, self.limit);
        let mut named = self.named.clone();
        named["lineage"] = json!(self.parts);
        named["whole"] = whole.into();
        let read = self.store.other("gateway.session_stored_reads:read_page");
        let page = read.part_of_named("", args, named).await?;
        let rows = page.part_of("__getitem__", [0]).await?;
        Ok((rows, page.value(1).await?, page.value(2).await?))
    }
}

/// How a try to read a page ended.
enum Tried<'a> {
    Found(Box<Found<'a>>),
    /// The chat changed in the meantime.
    Changed,
    /// Some messages have no place in the index for the display.
    HasNoIndex,
}
