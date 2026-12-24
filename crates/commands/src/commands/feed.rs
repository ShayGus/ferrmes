//! The open chats of a gateway, with what each one does now. A client shows them in its list, and asks which of them
//! still work. There can be thousands, so one step reads many of them, and a thread waits for the database.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    history::is_history,
    loose::{plain, text, whole},
    picker::{HISTORY, has},
    step::{Step, each, new, read, read_each, reason, refusal},
};
use crate::{
    commands::step::storage,
    rules::{
        Rule,
        live::Live,
        values::{Set, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(FACTS, |call| {
        let ids = call.get("session_ids")?;
        facts(&Live::argument(&call, "store"), ids).await
    }),
    function!("gateway.session_live_listing:shown_before_read", |call| {
        match Live::optional(&call, "live") {
            Some(live) => Marks::read(&live).await.map(Marks::into_shown),
            None => Ok(set(Vec::new())),
        }
    }),
    function!("gateway.session_live_listing:masked_pending", |call| {
        let live = Live::argument(&call, "live");
        let rows: Vec<Map<String, Value>> = call.get("rows")?;
        let shown: Set<Value> = call.get("shown_before")?;
        let rows = mask(&live, rows, &shown.items).await;
        rows.map(|rows| json!(rows))
    }),
    Rule::plain(
        "gateway.session_live_listing:_execution_state",
        &[],
        |call| {
            let rows: Vec<Value> = call.get("pending")?;
            Some(state(&rows).into())
        },
    ),
    function!("gateway.session_live_listing:_readable", |call| {
        let actor = Live::argument(&call, "actor");
        let authority = Live::argument(&call, "authority");
        let ids = [call.get("session_id")?];
        let ids = readable(&authority, &actor, &ids).await;
        ids.map(|ids| !ids.is_empty())
    }),
    function!(MASKS, |call| {
        let lives = Live::argument(&call, "lives");
        masks(&lives, &call.get("pending")?, &call.get("shown")?).await
    }),
    function!(BATCH, |call| {
        let lives = Live::argument(&call, "lives");
        read_batch(&Live::argument(&call, "store"), &lives).await
    }),
    function!("gateway.session_live_listing:_mounts", |call| {
        let authority = Live::argument(&call, "authority");
        let chunk: Vec<Value> = call.get("chunk")?;
        history_chats(&authority, &chunk, &call.get("read")?).await
    }),
    function!(ENTRIES, |call| {
        let authority = Live::argument(&call, "authority");
        entries(&authority, &Live::argument(&call, "actor")).await
    })
    .in_step(),
    function!("gateway.session_active_list:_status", |call| {
        let handle = Live::argument(&call, "handle");
        let pending: Vec<Value> = call.get("pending")?;
        let state = async {
            let state: Value = handle.field("execution_state").await?;
            let id: Value = handle.field("ref.session_id").await?;
            status(&Live::argument(&call, "live"), &state, &id, &pending).await
        };
        state.await
    }),
    function!(STATUSES, |call| {
        statuses(&Live::argument(&call, "entries")).await
    }),
    function!("gateway.session_active_list:active_list", |call| {
        let client = Live::argument(&call, "connection");
        active(&client, &call.get("params")?).await
    })
    .in_step(),
];

const FACTS: &str = "gateway.session_live_listing:_store_facts";
const MASKS: &str = "gateway.session_live_listing:_masks";
const BATCH: &str = "gateway.session_live_listing:_read_batch";
const ENTRIES: &str = "gateway.session_live_listing:live_entries";
const STATUSES: &str = "gateway.session_active_list:_statuses";
/// How many chats one step of a thread reads.
const SIZE: usize = 256;
/// A chat that the client may not read is not in the list.
const NOT_LISTED: [&str; 3] = ["permission_denied", "profile_mismatch", "not_found"];
/// The labels of the chats that the program uses for itself.
const INTERNAL: [&str; 3] = ["kanban", "tool", "oneshot"];

fn set(items: Vec<Value>) -> Value {
    json!(Set {
        items,
        is_frozen: true
    })
}

fn dict(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(pairs) => pairs,
        _ => Map::new(),
    }
}

// ---- What a thread reads ----

/// What the database knows about these chats: a row for each one, and the messages that did not end.
async fn facts(store: &Live<'_>, ids: Value) -> Step<Value> {
    let found = store.part_of("sessions.live_listing_facts", [ids]).await?;
    let as_dict = store.other("dataclasses:asdict");
    let (rows, pending) = (found.part("rows").await?, found.part("pending").await?);
    let names: Vec<String> = store.function("builtins:list", [&rows]).await?;
    let all = each(&as_dict, rows.part_of("values", ()).await?).await?;
    let all: Vec<Value> = all.field("").await?;
    let rows: Map<_, _> = names.into_iter().zip(all).collect();

    let names: Vec<String> = store.function("builtins:list", [&pending]).await?;
    let groups = pending.part_of("values", ()).await?;
    let length = store.other("builtins:len");
    let lengths: Vec<usize> = each(&length, &groups).await?.field("").await?;
    let chain = store.other("itertools:chain.from_iterable");
    let all = each(&as_dict, chain.part_of("", [groups]).await?).await?;
    let mut all = all.field::<Vec<Map<String, Value>>>("").await?.into_iter();
    let mut waiting = Map::new();
    for (id, length) in names.into_iter().zip(lengths) {
        let rows = all.by_ref().take(length).map(|fields| {
            let mut row = Map::new();
            row.insert("target_session_id".to_owned(), id.as_str().into());
            row.extend(fields);
            Value::from(row)
        });
        let rows = rows.collect::<Vec<_>>();
        waiting.insert(id, rows.into());
    }
    let items = (rows, waiting);
    Ok(json!(Tuple { items }))
}

/// What a running turn keeps in memory about the messages of its chat.
struct Marks {
    /// The messages whose end is saved, but no client knows it yet.
    ending: Map<String, Value>,
    /// The messages that a client saw the end of, but a full disk did not save it.
    shown: Vec<Value>,
}

impl Marks {
    /// The turn holds the lock while it tells the clients.
    async fn read(live: &Live<'_>) -> Step<Self> {
        let of = |name: &str| new("builtins:getattr", (live, name), json!({}));
        let ending = new("builtins:dict", [of("settling")], json!({}));
        let shown = new("builtins:set", [of("shown")], json!({}));
        let look = async {
            let marks = live.function("builtins:list", [[ending, shown]]);
            let (ending, shown): (_, Set<Value>) = marks.await?;
            Ok(Self {
                ending,
                shown: shown.items,
            })
        };
        live.hold("event_stream.lock", look).await
    }

    fn into_shown(self) -> Value {
        set(self.shown)
    }
}

/// The messages that did not end, as the clients know them. A message counts as running until they know its end.
/// `shown` comes from before the read of the database.
async fn mask(
    live: &Live<'_>,
    rows: Vec<Map<String, Value>>,
    shown: &[Value],
) -> Step<Vec<Map<String, Value>>> {
    let marks = Marks::read(live).await?;
    if marks.ending.is_empty() && marks.shown.is_empty() && shown.is_empty() {
        return Ok(rows);
    }
    let mut all = Map::new();
    for row in rows {
        all.insert(text(&row["admission_id"]), row.into());
    }
    all.extend(marks.ending);
    let mut rows: Vec<_> = all.into_iter().map(|(_, row)| dict(row)).collect();
    rows.retain(|row| {
        let id = &row["admission_id"];
        !shown.contains(id) && !marks.shown.contains(id)
    });
    rows.sort_by_key(|row| whole(&row["seq"]));
    Ok(rows)
}

async fn masks(
    lives: &Live<'_>,
    pending: &Map<String, Value>,
    shown: &Map<String, Value>,
) -> Step<Value> {
    let ids: Vec<String> = lives.function("builtins:list", [lives]).await?;
    let mut all = Map::new();
    for id in ids {
        let live = lives.part_of("__getitem__", [&id]).await?;
        let rows = pending.get(&id).and_then(Value::as_array);
        let rows = rows.into_iter().flatten().cloned().map(dict).collect();
        let shown =
            Set::<Value>::deserialize(&shown[&id]).map_or_else(|_| Vec::new(), |it| it.items);
        let rows = mask(&live, rows, &shown).await?;
        all.insert(id, json!(rows));
    }
    Ok(all.into())
}

async fn read_batch(store: &Live<'_>, lives: &Live<'_>) -> Step<Value> {
    let ids: Vec<String> = lives.function("builtins:list", [lives]).await?;
    let mut shown = Map::new();
    for id in &ids {
        // The end of a message is saved first, and the mark goes away after that. So the marks come before the read.
        let live = lives.part_of("__getitem__", [id]).await?;
        shown.insert(id.clone(), Marks::read(&live).await?.into_shown());
    }
    let found: Tuple<(Value, Map<String, Value>)> = store.function(FACTS, (store, ids)).await?;
    let (rows, pending) = found.items;
    let masks = masks(lives, &pending, &shown).await?;
    let items = (rows, pending, shown, masks);
    Ok(json!(Tuple { items }))
}

// ---- The list ----

fn state(rows: &[Value]) -> &'static str {
    let has = |state: &str| rows.iter().any(|row| *plain(&row["status"]) == state);
    if has("unknown") {
        "unknown"
    } else if has("started") {
        "running"
    } else {
        "idle"
    }
}

/// The open chats among these that the client may read. A list never opens a chat again.
async fn readable(authority: &Live<'_>, actor: &Live<'_>, ids: &[Value]) -> Step<Vec<Value>> {
    let sessions = authority.part("sessions").await?;
    let known = sessions.part("__contains__").await?;
    let known: Vec<bool> = each(&known, ids).await?.field("").await?;
    let is_list = authority.other("gateway.session_retirement:LISTING_READ");
    let token = is_list.part_of("set", [true]).await?;
    let profile: Value = actor.field("profile_id").await?;
    let look = async {
        let mut found = Vec::new();
        for (id, _) in ids.iter().zip(known).filter(|(_, is_open)| *is_open) {
            let chat = new(
                "gateway.session_contract:SessionRef",
                (&profile, id),
                json!({}),
            );
            let args = (actor, chat, "session:read");
            match authority.make("authorize", args).await {
                Ok(_) => found.push(id.clone()),
                Err(error) if reason(&error).is_some_and(|why| NOT_LISTED.contains(&why)) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(found)
    };
    let found = look.await;
    is_list.call::<Value>("reset", [token]).await?;
    found
}

/// The chats that a client only reads, and whose owner is not in `known` yet.
async fn history_chats(
    authority: &Live<'_>,
    ids: &[Value],
    known: &Map<String, Value>,
) -> Step<Vec<Value>> {
    let ids: Vec<_> = ids
        .iter()
        .filter(|id| !known.contains_key(&text(id)))
        .collect();
    let lives = each(&authority.part("sessions.get").await?, &ids).await?;
    let mut found = Vec::new();
    for (index, route) in fields(&lives, "route").await?.iter().enumerate() {
        if route
            .as_str()
            .is_some_and(|route| route.starts_with(HISTORY))
            && let Some(live) = lives.item(index).await?
            && is_history(&live).await?
        {
            found.push(ids[index].clone());
        }
    }
    Ok(found)
}

/// This field of each object. `null` where there is no object.
async fn fields(objects: &Live<'_>, name: &str) -> Step<Vec<Value>> {
    let again = |value: Value| new("itertools:repeat", [value], json!({}));
    let get = objects.other("builtins:getattr");
    let args = (get, objects, again(name.into()), again(Value::Null));
    let all = new("builtins:map", args, json!({}));
    objects.function("builtins:list", [all]).await
}

async fn is_ending(authority: &Live<'_>) -> Step<bool> {
    let ends: Tuple<Vec<Value>> = read(authority, &["retiring", "retired"]).await?;
    Ok(ends.items.iter().any(is_true))
}

/// For each chat, whether it is still the same object as in `lives`.
async fn are_same(sessions: &Live<'_>, ids: &[Value], lives: &Live<'_>) -> Step<Vec<bool>> {
    let now = new(
        "builtins:map",
        (sessions.part("get").await?, ids),
        json!({}),
    );
    let same = (sessions.other("operator:is_"), now, lives);
    let same = new("builtins:map", same, json!({}));
    sessions.function("builtins:list", [same]).await
}

/// A dictionary with the live objects of these chats.
async fn by_id<'a>(ids: &[Value], lives: &Live<'a>) -> Step<Live<'a>> {
    let pairs = new("builtins:zip", (ids, lives), json!({}));
    lives.other("builtins:dict").part_of("", [pairs]).await
}

/// Each open chat that the client may read. `[]` when the gateway of the profile ends in the meantime.
async fn entries(authority: &Live<'_>, actor: &Live<'_>) -> Step<Value> {
    let store = storage(authority).await?;
    let sessions = authority.part("sessions").await?;
    let ids: Vec<Value> = authority.function("builtins:list", [&sessions]).await?;
    let in_thread = authority.other("asyncio:to_thread");
    let mut all = Vec::new();
    for chunk in ids.chunks(SIZE) {
        let mut owners = Map::new();
        // A chat can open while the thread reads, so look again.
        while !is_true(&authority.field("retired").await?) {
            let chats = history_chats(authority, chunk, &owners).await?;
            if chats.is_empty() {
                break;
            }
            let get = store.part("bindings.history_bindings").await?;
            let found: Map<String, Value> = in_thread.call("", (get, chats)).await?;
            owners.extend(found);
            if is_ending(authority).await? {
                return Ok(json!([]));
            }
        }
        let listed = "gateway.session_history_mount:LISTED_BINDINGS";
        let listed = authority.other(listed);
        let token = listed.part_of("set", [owners]).await?;
        let chats = readable(authority, actor, chunk).await;
        listed.call::<Value>("reset", [token]).await?;
        let chats = chats?;
        if chats.is_empty() {
            continue;
        }
        let batch = Batch {
            authority,
            store: &store,
            sessions: &sessions,
            in_thread: &in_thread,
            chats,
        };
        let Some(found) = batch.entries().await? else {
            return Ok(json!([]));
        };
        all.extend(found);
    }
    Ok(all.into())
}

struct Batch<'b, 'a> {
    authority: &'b Live<'a>,
    store: &'b Live<'a>,
    sessions: &'b Live<'a>,
    in_thread: &'b Live<'a>,
    chats: Vec<Value>,
}

/// The rows of the chats, the messages that wait, the marks, and the messages as the clients know them.
type Read = (Map<String, Value>, Value, Value, Map<String, Value>);

impl Batch<'_, '_> {
    async fn entries(&self) -> Step<Option<Vec<Value>>> {
        let (authority, chats) = (self.authority, &self.chats);
        let lives = each(&self.sessions.part("__getitem__").await?, chats).await?;
        let args = (
            authority.other(BATCH),
            self.store,
            by_id(chats, &lives).await?,
        );
        let read: Tuple<Read> = self.in_thread.call("", args).await?;
        let (rows, pending, shown, mut masks) = read.items;
        if is_ending(authority).await? {
            return Ok(None);
        }
        let mut again = Vec::new();
        let same = are_same(self.sessions, chats, &lives).await?;
        for (index, _) in same.iter().enumerate().filter(|(_, is_same)| !**is_same) {
            // The chat closed and opened again in the meantime.
            if let Some(live) = self.sessions.make("get", [&chats[index]]).await? {
                again.push((index, live));
            }
        }
        if !again.is_empty() {
            let (ids, new): (Vec<_>, Vec<_>) = again
                .iter()
                .map(|(index, live)| (chats[*index].clone(), live))
                .unzip();
            let new = authority.other("builtins:list").part_of("", [new]).await?;
            let new = by_id(&ids, &new).await?;
            let args = (authority.other(MASKS), new, pending, shown);
            let found: Map<String, Value> = self.in_thread.call("", args).await?;
            masks.extend(found);
            if is_ending(authority).await? {
                return Ok(None);
            }
            for (index, live) in &again {
                lives.call::<Value>("__setitem__", (index, live)).await?;
            }
        }
        self.lines(&lives, &rows, &masks).await.map(Some)
    }

    /// The entries of the chats that did not close in the meantime.
    async fn lines(
        &self,
        lives: &Live<'_>,
        rows: &Map<String, Value>,
        masks: &Map<String, Value>,
    ) -> Step<Vec<Value>> {
        let authority = self.authority;
        let owner = ["profile_id", "instance_id", "epoch"];
        let owner: Tuple<(Value, Value, Value)> = read(authority, &owner).await?;
        let (profile, instance, epoch) = owner.items;
        let is_open = are_same(self.sessions, &self.chats, lives).await?;
        let names = ["subscribers", "detached", "route"];
        let views: Vec<Tuple<(Value, Value, Value)>> = read_each(lives, &names).await?;
        let mut found = Vec::new();
        for (index, (id, view)) in self.chats.iter().zip(views).enumerate() {
            let row = rows.get(&text(id)).filter(|_| is_open[index]);
            let Some(row) = row else {
                continue;
            };
            let live = lives.part_of("__getitem__", [index]).await?;
            let waiting = &masks[&text(id)];
            let state = state(waiting.as_array().map_or(&[], Vec::as_slice));
            let (viewers, is_detached, route) = view.items;
            let is_free = !is_true(&viewers) && state == "idle";
            let is_view = || {
                let route = route.as_str();
                route.is_some_and(|route| route.starts_with(HISTORY))
            };
            let is_closed = is_free
                && (is_true(&is_detached)
                    || !row["target_ended_at"].is_null()
                    || (is_view() && is_history(&live).await?));
            let chat = new(
                "gateway.session_contract:SessionRef",
                (&profile, id),
                json!({}),
            );
            let handle = (
                chat,
                &instance,
                &epoch,
                &row["runtime_revision"],
                &row["runtime_generation"],
                state,
            );
            let handle = new("gateway.session_contract:SessionHandle", handle, json!({}));
            let entry = (id, live, handle, row, waiting, is_closed);
            let class = "gateway.session_live_listing:LiveEntry";
            found.push(new(class, entry, json!({})));
        }
        Ok(found)
    }
}

// ---- Which chats still work ----

async fn status(
    live: &Live<'_>,
    state: &Value,
    id: &Value,
    pending: &[Value],
) -> Step<&'static str> {
    if state == "running" {
        // A question to a person holds the turn. This only looks, because the question belongs to another client.
        let asks: Value = live.call("controls.waiting_kinds", ()).await?;
        if is_true(&asks) {
            return Ok("waiting");
        }
        let open = "gateway.session_server_requests:open_requests";
        let events = live.part("event_stream").await?;
        let asks: Value = live.function(open, (events, id)).await?;
        return Ok(if is_true(&asks) { "waiting" } else { "working" });
    }
    let has_message = pending.iter().any(|row| *plain(&row["status"]) == "queued");
    Ok(if has_message { "starting" } else { "idle" })
}

async fn statuses(entries: &Live<'_>) -> Step<Vec<&'static str>> {
    let names = ["session_id", "handle.execution_state", "pending"];
    let lines: Vec<Tuple<(Value, Value, Vec<Value>)>> = read_each(entries, &names).await?;
    let mut all = Vec::with_capacity(lines.len());
    for (index, line) in lines.into_iter().enumerate() {
        let (id, state, pending) = line.items;
        let live = entries.part_of("__getitem__", [index]).await?;
        let live = live.part("live").await?;
        all.push(status(&live, &state, &id, &pending).await?);
    }
    Ok(all)
}

/// What `value or 0` is as a number with a fraction.
fn seconds(value: &Value) -> f64 {
    value.as_f64().unwrap_or_default()
}

/// The id, the row and whether it is closed, of an entry of the list.
type Entry = Tuple<(Value, Map<String, Value>, bool)>;

/// The chats that did not close, each one with what it does.
async fn active(client: &Live<'_>, params: &Map<String, Value>) -> Step<Value> {
    let names = ["profile", "current_session_id"];
    if params.keys().any(|name| !names.contains(&name.as_str())) {
        return Err(refusal("invalid_params"));
    }
    let actor = client.part("actor").await?;
    if !has(&actor, "session:read").await? {
        return Err(refusal("permission_denied"));
    }
    let authority = client.part("authority").await?;
    let current = params
        .get("current_session_id")
        .map_or_else(String::new, text);
    let all = authority
        .other(ENTRIES)
        .part_of("", (&authority, actor))
        .await?;
    let names = ["session_id", "row", "closed"];
    let lines: Vec<Entry> = read_each(&all, &names).await?;
    let lines: Vec<_> = lines
        .into_iter()
        .map(|line| line.items)
        .enumerate()
        .filter(|(_, (_, row, is_closed))| {
            let source = row.get("source").and_then(Value::as_str);
            !is_closed && !source.is_some_and(|source| INTERNAL.contains(&source))
        })
        .collect();
    let none = json!({"sessions": []});
    if lines.is_empty() {
        return Ok(none);
    }
    let places: Vec<_> = lines.iter().map(|(index, _)| index).collect();
    let shown = each(&all.part("__getitem__").await?, places).await?;
    // A running turn holds a lock while it asks, so a thread reads its state.
    let in_thread = authority.other("asyncio:to_thread");
    let states: Vec<Value> = in_thread
        .call("", (authority.other(STATUSES), &shown))
        .await?;
    if is_ending(&authority).await? {
        return Ok(none);
    }
    let ids: Vec<Value> = lines.iter().map(|(_, (id, ..))| id.clone()).collect();
    let get_live = authority.other("operator:attrgetter");
    let objects = each(&get_live.part_of("", ["live"]).await?, shown).await?;
    let is_open = are_same(&authority.part("sessions").await?, &ids, &objects).await?;
    let mut rows = Vec::new();
    for (((_, (id, row, _)), state), is_open) in lines.iter().zip(states).zip(is_open) {
        if !is_open {
            continue;
        }
        let get = |name| row.get(name).unwrap_or(&Value::Null);
        let started = seconds(get("started_at"));
        let ended = Some(seconds(get("ended_at"))).filter(|ended| *ended != 0.0);
        rows.push(json!({
            "current": *id == current, "id": id, "session_key": id,
            "last_active": ended.unwrap_or(started), "started_at": started,
            "message_count": whole(get("message_count")), "model": text(get("model")),
            "preview": "", "title": text(get("title")), "source": get("source"), "status": state,
        }));
    }
    Ok(json!({"sessions": rows}))
}
