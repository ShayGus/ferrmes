//! Brings a chat back from its stored receipt, for example after a restart. Only the owner of the receipt gets it.

use serde_json::{Map, Value, json};

use super::super::{
    discard::storage,
    loose::{is_local, plain, text, to_text},
    step::{Step, each, is_a, new, read, reason, refusal},
};
use super::adoption;
use crate::gateway::{
    python::json_dumps,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Member, Set, Tuple, is_true, members},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(RESTORE, |call| {
        let authority = Live::argument(&call, "authority");
        restore(&authority, &call.get("sid")?).await
    }),
    function!("gateway.session_local_recovery:local_adapter_map", |call| {
        let apps = apps(&Live::argument(&call, "authority")).await;
        apps.map(|apps| json!(apps))
    }),
    function!("gateway.session_local_recovery:local_adapter", |call| {
        let app = app(&Live::argument(&call, "authority")).await;
        app.map(|app| json!(app))
    }),
    function!("gateway.session_local_recovery:local_source", |call| {
        let authority = Live::argument(&call, "authority");
        let source = source(&authority, &call.get("chat_id")?, &call.get("user_id")?).await;
        source.map(|source| json!(source))
    }),
    function!(WHY, |call| { why(&Live::argument(&call, "exc")).await }),
    function!("gateway.session_local_recovery:owned_receipt", |call| {
        let authority = Live::argument(&call, "authority");
        let owned = owned(&authority, &call.get("sid")?).await;
        owned.map(|owned| {
            json!(Tuple {
                items: (owned.receipt, owned.source, owned.route, owned.entry)
            })
        })
    }),
    function!(
        "gateway.session_local_recovery:restorable_receipt",
        |call| {
            let authority = Live::argument(&call, "authority");
            let found = restorable(&authority, &call.get("sid")?).await;
            found.map(|items| json!(Tuple { items }))
        }
    ),
    function!(
        "gateway.session_local_recovery:prepare_local_session",
        |call| {
            let authority = Live::argument(&call, "authority");
            let ready = prepare(&authority, &call.get("sid")?, call.get("catch_up")?).await;
            ready.map(|ready| ready.to_python())
        }
    ),
    function!(
        "gateway.session_local_recovery:publish_local_session",
        |call| {
            let authority = Live::argument(&call, "authority");
            let (id, proof): (_, Option<Proof>) = (call.get("sid")?, call.get("route_proof")?);
            let publish = async {
                let ready = Live::argument(&call, "prepared");
                let ready = Ready::of_python(&ready).await?;
                publish(&authority, &id, &ready, proof.as_ref()).await
            };
            publish.await
        }
    ),
    function!("gateway.session_local_recovery:_route_snapshot", |call| {
        let store = Live::argument(&call, "store");
        let seen = seen(&store, &call.get("route")?).await;
        seen.map(|seen| json!(seen))
    }),
    function!("gateway.session_local_recovery:prove_route", |call| {
        let (authority, store) = (
            Live::argument(&call, "authority"),
            Live::argument(&call, "store"),
        );
        let receipt = call.get("receipt")?;
        let proof = prove(&authority, &store, &call.get("route")?, &receipt).await;
        proof.map(|proof| json!(proof))
    }),
    function!(
        "gateway.session_local_recovery:reset_local_session",
        |call| {
            let given = Reset {
                store: Live::argument(&call, "store"),
                old: Live::argument(&call, "old_entry"),
                id: call.get("session_id")?,
                name: call.get("display_name")?,
                now: Live::argument(&call, "now"),
            };
            let entry = reset(given).await;
            entry.map(|entry| json!(entry))
        }
    ),
    function!(
        "gateway.session_local_recovery:restore_completion_route",
        |call| {
            let runner = Live::argument(&call, "runner");
            let restored = restore_route(&runner, &call.get("session_key")?).await;
            restored.map(|()| Value::Null)
        }
    ),
    function!(LANES, |call| {
        let any = Live::name(&call, "gateway.config:Platform");
        let lanes = lanes(&any).await;
        lanes.map(|items| {
            json!(Set {
                items,
                is_frozen: true
            })
        })
    }),
    function!(
        "gateway.session_local_recovery:release_handed_off_receipts",
        |call| {
            let store = Live::argument(&call, "store");
            let released = release(&store, &call.get("epoch")?).await;
            released.map(|()| Value::Null)
        }
    )
    .in_step(),
    function!("gateway.session_local_recovery:local_receipt_ids", |call| {
        let ids = ids(&Live::argument(&call, "authority")).await;
        ids.map(|ids| json!(ids))
    }),
    function!(
        "gateway.session_local_recovery:recover_local_sessions",
        |call| {
            let authority = Live::argument(&call, "authority");
            let recovered = restore_all(&authority, call.get("schedule")?).await;
            recovered.map(|()| Value::Null)
        }
    ),
];

pub(super) const RESTORE: &str = "gateway.session_local_recovery:restore_local_session";
const WHY: &str = "gateway.session_local_recovery:_refused_check";
const LANES: &str = "gateway.session_local_recovery:_messaging_lanes";
/// A refused receipt. The log has the reason already.
const REFUSED: &str = "gateway.session_local_recovery:_ReceiptRefused";
/// A thread still writes the steps of a compression into the receipt.
const UNFINISHED: &str = "gateway.session_local_recovery:_CatchUpPending";
/// The place of these chats among the chat apps.
const LOCAL: &str = "gateway.config:Platform.LOCAL";

// ---- The place among the chat apps ----

/// The name of the profile, when the gateway serves more than one.
pub(super) async fn profile_name(authority: &Live<'_>) -> Step<Value> {
    match authority.child("runner.session_authorities").await? {
        Some(all) => all.call("profile_name", [authority]).await,
        None => Ok(Value::Null),
    }
}

/// The chat apps of the profile.
async fn apps<'a>(authority: &Live<'a>) -> Step<Live<'a>> {
    let name = profile_name(authority).await?;
    let runner = authority.part("runner").await?;
    if name.is_null() {
        return runner.part("adapters").await;
    }
    if runner.child("_profile_adapters").await?.is_none() {
        runner.set("_profile_adapters", json!({})).await?;
    }
    let add = "_profile_adapters.setdefault";
    runner.part_of(add, (name, json!({}))).await
}

async fn app<'a>(authority: &Live<'a>) -> Step<Live<'a>> {
    let apps = apps(authority).await?;
    let local = authority.other(LOCAL);
    if let Some(app) = apps.make("get", [&local]).await? {
        // The one of an owner that ended is still there for a short time.
        let is_of_ended = match app.child("authority").await? {
            Some(owner) if !owner.same(authority).await? => match owner.child("retired").await? {
                Some(ended) => ended.is_true().await?,
                None => false,
            },
            _ => false,
        };
        if !is_of_ended {
            return Ok(app);
        }
    }
    let app = authority.other("gateway.session_local:LocalSessionAdapter");
    let app = app.part_of("", [authority]).await?;
    apps.call::<Value>("__setitem__", (local, &app)).await?;
    Ok(app)
}

/// Where a chat of this owner comes from. Another profile puts its name into it, and so into the route of the chat.
pub(super) async fn source<'a>(authority: &Live<'a>, chat: &Value, user: &Value) -> Step<Live<'a>> {
    let mut named = json!({
        "platform": authority.other(LOCAL), "chat_id": chat, "user_id": user, "chat_type": "dm",
    });
    let name = profile_name(authority).await?;
    if !name.is_null() {
        named["profile"] = name;
    }
    let make = authority.other("gateway.session:SessionSource");
    make.part_of_named("", (), named).await
}

// ---- The receipt ----

/// What the store has about the start of a chat: its owner, its route, its entry in the list and its settings.
pub(super) type Receipt = Map<String, Value>;

const FIELDS: [&str; 9] = [
    "profile_id",
    "principal_id",
    "request_id",
    "session_id",
    "route",
    "entry",
    "policy",
    "lineage",
    "legacy_session_id",
];

/// The same receipt as the store compares it.
pub(super) fn binding(receipt: &Receipt) -> Value {
    let get = |name: &str| receipt.get(name).cloned().unwrap_or_default();
    let own = || vec![get("session_id")];
    let line = receipt.get("lineage").and_then(members);
    let items = line.cloned().unwrap_or_else(own);
    let fields = FIELDS.into_iter().map(|name| (name.to_owned(), get(name)));
    let mut fields: Receipt = fields.collect();
    fields.insert("lineage".to_owned(), json!(Tuple { items }));
    let make = "persistence.authority.bindings:SessionBinding";
    new(make, (), json!(fields))
}

async fn stored(authority: &Live<'_>, id: &Value) -> Step<Receipt> {
    let store = storage(authority).await?;
    let binding = store.part_of("bindings.receipt", [id]).await?;
    let Tuple { items }: Tuple<Vec<Value>> = read(&binding, &FIELDS).await?;
    let mut receipt: Receipt = FIELDS.map(str::to_owned).into_iter().zip(items).collect();
    if let Some(line) = receipt.get_mut("lineage")
        && let Some(items) = members(line)
    {
        *line = json!(items);
    }
    if receipt["legacy_session_id"].is_null() {
        receipt.shift_remove("legacy_session_id");
    }
    Ok(receipt)
}

/// The refusal that another module knows by its class.
fn refusal_as(class: &str, reason: &str) -> HermesError {
    let usual = refusal(reason);
    let fields = ["reason", "field", "detail"].into_iter();
    let add = |error: HermesError, name| error.with(name, usual.field(name).clone());
    fields.fold(HermesError::new(class, reason), add)
}

fn unlike(what: &str) -> HermesError {
    HermesError::new("builtins:ValueError", format!("{what} mismatch"))
}

/// The receipt after the steps of a compression that an older version did not write into it. `None` means that there
/// are none. The write can wait for the database, so it never runs on the thread that serves all chats: there a
/// thread gets the work, and this read is refused.
async fn caught_up(authority: &Live<'_>, id: &Value, receipt: &Receipt) -> Step<Option<Receipt>> {
    let store = storage(authority).await?;
    let is_due = store.call::<Value>("bindings.compression_adoptable", [binding(receipt)]);
    if !is_true(&is_due.await?) {
        return Ok(None);
    }
    if adoption::is_on_loop(authority).await? {
        let later = "gateway.session_local_adoption:schedule_adoption";
        let later = authority.function::<Value>(later, (authority, id, receipt));
        later.await?;
        return Err(refusal_as(UNFINISHED, "storage_unavailable"));
    }
    let adopt = authority.function::<Value>(adoption::ADOPT, (authority, id, receipt));
    adopt.await?;
    stored(authority, id).await.map(Some)
}

/// Gives a receipt the route of its profile. A gateway that served only one profile wrote `agent:main:local:…` for
/// each profile. This changes a receipt only when all its parts belong together, so the receipt of another chat, route
/// or profile stays refused.
async fn is_moved(
    any: &Live<'_>,
    receipt: &mut Receipt,
    profile: &Value,
    route: &Value,
) -> Step<bool> {
    let Some(old) = receipt["route"].as_str().map(str::to_owned) else {
        return Ok(false);
    };
    if !is_true(profile) || profile == "default" || !old.starts_with("agent:main:local:") {
        return Ok(false);
    }
    let place = "gateway.session:_session_key_namespace";
    let place: String = any.function(place, [profile]).await?;
    let is_same = route.as_str() == Some(&format!("{place}{}", &old["agent:main".len()..]));
    let Some(entry) = receipt["entry"].as_object_mut() else {
        return Ok(false);
    };
    if !is_same || entry.get("session_key").and_then(Value::as_str) != Some(&old) {
        return Ok(false);
    }
    if let Some(Value::Object(origin)) = entry.get_mut("origin") {
        let of = origin.get("profile").unwrap_or(&Value::Null);
        if !(of.is_null() || of == "" || of == "default" || of == profile) {
            return Ok(false);
        }
        origin.insert("profile".to_owned(), profile.clone());
    }
    entry.insert("session_key".to_owned(), route.clone());
    receipt.insert("route".to_owned(), route.clone());
    Ok(true)
}

/// The entry of the receipt, when its route, its origin and its row in the store all belong to this owner.
async fn checked<'a>(
    authority: &Live<'a>,
    receipt: &mut Receipt,
    source: &Live<'a>,
    route: &Value,
) -> Step<Live<'a>> {
    let names = ["chat_id", "user_id", "profile"];
    let Tuple {
        items: (chat, user, profile),
    }: Tuple<(Value, Value, Value)> = read(source, &names).await?;
    if receipt["route"] != *route && !is_moved(authority, receipt, &profile, route).await? {
        return Err(unlike("route"));
    }
    let entry = authority.other("gateway.session:SessionEntry.from_dict");
    let entry = entry.part_of("", [&receipt["entry"]]).await?;
    let Some(origin) = entry.child("origin").await? else {
        return Err(unlike("entry"));
    };
    // Older receipts do not say which profile it is. Their route shows it.
    if receipt["entry"]["origin"].get("profile").is_none() {
        origin.set("profile", profile).await?;
    }
    let Tuple { items: (key, id) }: Tuple<(Value, Value)> =
        read(&entry, &["session_key", "session_id"]).await?;
    let is_same = key == *route
        && origin.call::<Value>("to_dict", ()).await?
            == source.call::<Value>("to_dict", ()).await?;
    if !is_same {
        return Err(unlike("entry"));
    }
    let store = storage(authority).await?;
    let names = ["session_key", "chat_id", "user_id"];
    let of_row: Option<Tuple<(Value, Value, Value)>> =
        match store.make("sessions.get", [id]).await? {
            Some(row) => Some(read(&row, &names).await?),
            None => None,
        };
    let items = (route.clone(), chat, user);
    if of_row != Some(Tuple { items }) {
        return Err(unlike("stored identity"));
    }
    Ok(entry)
}

struct Owned<'a> {
    receipt: Receipt,
    source: Live<'a>,
    route: Value,
    entry: Live<'a>,
}

/// The receipt of a chat, when all of it belongs to this owner. The folder of the profile in it can be an old one,
/// because the profile can move to another place. The id of the chat comes from that old folder.
async fn owned<'a>(authority: &Live<'a>, id: &Value) -> Step<Owned<'a>> {
    let mut receipt = stored(authority, id).await?;
    let chat = if let Some(old) = receipt.get("legacy_session_id") {
        old.clone()
    } else {
        let make = "persistence.authority.bindings:local_session_id";
        let of = ["profile_id", "principal_id", "request_id"].map(|name| &receipt[name]);
        authority.function(make, of).await?
    };
    if receipt["session_id"] != *id || *id != chat {
        return Err(unlike("identity"));
    }
    let source = source(authority, &chat, &receipt["principal_id"]).await?;
    let key = "runner.session_store._generate_session_key";
    let route = authority.call(key, [&source]).await?;
    let entry = checked(authority, &mut receipt, &source, &route).await?;
    Ok(Owned {
        receipt,
        source,
        route,
        entry,
    })
}

async fn policy<'a>(authority: &Live<'a>, receipt: &Receipt) -> Step<Live<'a>> {
    let make = authority.other("gateway.session_policy:restore_policy");
    make.part_of("", [&receipt["policy"]]).await
}

/// The receipt and the entry that a restore would give. It writes nothing.
async fn restorable<'a>(authority: &Live<'a>, id: &Value) -> Step<(Receipt, Live<'a>)> {
    let Owned {
        mut receipt,
        source,
        route,
        entry,
    } = owned(authority, id).await?;
    policy(authority, &receipt).await?;
    let store = storage(authority).await?;
    let judged = store.part_of("bindings.restorable", [binding(&receipt)]);
    let names = ["current_target", "entry", "lineage"];
    let Tuple {
        items: (target, new, line),
    }: Tuple<(Value, Value, Value)> = read(&judged.await?, &names).await?;
    if target == receipt["entry"]["session_id"] {
        return Ok((receipt, entry));
    }
    receipt.insert("entry".to_owned(), new);
    receipt.insert("lineage".to_owned(), json!(members(&line)));
    let entry = checked(authority, &mut receipt, &source, &route).await?;
    Ok((receipt, entry))
}

/// Which check refused a receipt, for the log: the reason, the place in the code, and what caused it.
async fn why(error: &Live<'_>) -> Step<String> {
    type Refusal = Tuple<(Value, Value, Value)>;
    let is_refusal = error
        .is_one_of(&["persistence.core.errors:AuthorityRefusal"])
        .await?;
    let mut line = if is_refusal {
        let names = ["reason", "field", "detail"];
        let Tuple {
            items: (reason, field, detail),
        }: Refusal = read(error, &names).await?;
        let (reason, field, detail) = (to_text(&reason), text(&field), text(&detail));
        match (field.as_str(), detail.as_str()) {
            ("", _) => reason,
            (field, "") => format!("{reason}[{field}]"),
            (field, detail) => format!("{reason}[{field}]: {detail}"),
        }
    } else {
        let class: String = error.field("__class__.__name__").await?;
        let text: String = error.function("builtins:str", [error]).await?;
        format!("{class}: {text}")
    };
    let places = error.other("traceback:extract_tb");
    let trace = error.child("__traceback__").await?;
    let places = places.part_of("", [trace]).await?;
    let count = places.length().await?;
    if count > 0 {
        let place = places.part_of("__getitem__", [count - 1]).await?;
        let Tuple {
            items: (name, number),
        }: Tuple<(Value, Value)> = read(&place, &["name", "lineno"]).await?;
        line = format!("{line} at {}:{}", to_text(&name), to_text(&number));
    }
    if let Some(cause) = error.child("__cause__").await? {
        let cause = Box::pin(why(&cause)).await?;
        line = format!("{line}, caused by {cause}");
    }
    Ok(line)
}

// ---- The restore ----

/// A checked chat that no client sees yet.
pub(super) struct Ready<'a> {
    receipt: Receipt,
    source: Live<'a>,
    route: Value,
    entry: Live<'a>,
    policy: Live<'a>,
}

impl<'a> Ready<'a> {
    pub(super) fn to_python(&self) -> Value {
        json!(Tuple {
            items: (
                &self.receipt,
                &self.source,
                &self.route,
                &self.entry,
                &self.policy
            )
        })
    }

    pub(super) async fn of_python(ready: &Live<'a>) -> Step<Self> {
        Ok(Self {
            receipt: ready.value(0).await?,
            source: ready.part_of("__getitem__", [1]).await?,
            route: ready.value(2).await?,
            entry: ready.part_of("__getitem__", [3]).await?,
            policy: ready.part_of("__getitem__", [4]).await?,
        })
    }

    pub(super) fn route(&self) -> &Value {
        &self.route
    }

    pub(super) async fn prove(&self, authority: &Live<'a>, store: &Live<'a>) -> Step<Proof> {
        prove(authority, store, &self.route, &self.receipt).await
    }
}

/// Checks a chat. At the start of the gateway `catches_up` is false: there another step writes the missing steps of a
/// compression first.
pub(super) async fn prepare<'a>(
    authority: &Live<'a>,
    id: &Value,
    catches_up: bool,
) -> Step<Ready<'a>> {
    let error = match check(authority, id, catches_up).await {
        Err(error) if !error.is(UNFINISHED) => error,
        ready => return ready,
    };
    if !is_wrong(authority, &error).await? {
        return Err(error);
    }
    // A client gets only the short reason.
    let why: String = authority.function(WHY, [&error]).await?;
    tracing::warn!("Local session {} receipt refused: {why}", to_text(id));
    let refused = match reason(&error) {
        Some(reason) => {
            let refused = refusal_as(REFUSED, reason);
            let refused = refused.with("field", error.field("field").clone());
            refused.with("detail", error.field("detail").clone())
        }
        None => refusal_as(REFUSED, "storage_unavailable"),
    };
    Err(refused.because(&error))
}

/// Whether the error means that something in the receipt is wrong.
pub(super) async fn is_wrong(any: &Live<'_>, error: &HermesError) -> Step<bool> {
    let classes = [
        "builtins:KeyError",
        "builtins:TypeError",
        "builtins:ValueError",
        "builtins:AttributeError",
    ];
    // Each refusal is a `ValueError`.
    Ok(reason(error).is_some() || is_a(any, error, &classes).await?)
}

async fn check<'a>(authority: &Live<'a>, id: &Value, catches_up: bool) -> Step<Ready<'a>> {
    let Owned {
        mut receipt,
        source,
        route,
        mut entry,
    } = owned(authority, id).await?;
    let newer = if catches_up {
        caught_up(authority, id, &receipt).await?
    } else {
        None
    };
    let policy = policy(authority, newer.as_ref().unwrap_or(&receipt)).await?;
    if let Some(newer) = newer {
        receipt = newer;
        entry = checked(authority, &mut receipt, &source, &route).await?;
    }
    let bindings = storage(authority).await?.part("bindings").await?;
    let binding = binding(&receipt);
    if !catches_up {
        let is_due = bindings.call::<Value>("compression_adoptable", [&binding]);
        if is_true(&is_due.await?) {
            return Err(refusal_as(UNFINISHED, "storage_unavailable"));
        }
    }
    let check = bindings.call::<Value>("validate_lineage", [binding]);
    check.await?;
    Ok(Ready {
        receipt,
        source,
        route,
        entry,
        policy,
    })
}

async fn restore(authority: &Live<'_>, id: &Value) -> Step<Value> {
    let ready = prepare(authority, id, true).await?;
    publish(authority, id, &ready, None).await
}

/// What the list of the store has for a route: the id of the chat, and where it comes from.
pub(super) type Seen = Option<Tuple<(Value, Value)>>;
/// The same, and whether that chat is an empty one that took the place of the real one.
pub(super) type Proof = Tuple<(Seen, bool)>;

pub(super) async fn seen(store: &Live<'_>, route: &Value) -> Step<Seen> {
    let Some(entry) = store.make("_entries.get", [route]).await? else {
        return Ok(None);
    };
    let origin = match entry.child("origin").await? {
        Some(origin) => origin.call("to_dict", ()).await?,
        None => Value::Null,
    };
    let items = (entry.field("session_id").await?, origin);
    Ok(Some(Tuple { items }))
}

/// Reads the list, and the database, without the lock of the store. The holder of the lock looks again.
async fn prove(
    authority: &Live<'_>,
    store: &Live<'_>,
    route: &Value,
    receipt: &Receipt,
) -> Step<Proof> {
    store.call::<Value>("_ensure_loaded", ()).await?;
    let seen = store.hold("_lock", seen(store, route)).await?;
    let is_stray = match &seen {
        Some(seen) => is_stray(authority, receipt, &seen.items.0).await?,
        None => false,
    };
    let items = (seen, is_stray);
    Ok(Tuple { items })
}

/// Whether the ids of the chat have this one.
fn has(receipt: &Receipt, id: &Value) -> bool {
    match receipt.get("lineage").and_then(members) {
        Some(line) => line.contains(id),
        None => receipt["session_id"] == *id,
    }
}

/// An older version put an empty chat in the place of the real one. A restore drops it. A chat with a history is not
/// such a chat, so it stays.
async fn is_stray(authority: &Live<'_>, receipt: &Receipt, id: &Value) -> Step<bool> {
    if !is_true(id) || has(receipt, id) {
        return Ok(false);
    }
    let store = storage(authority).await?;
    if is_true(&store.call("bindings.target_has_history", [id]).await?) {
        return Ok(false);
    }
    tracing::warn!(
        "Local route for {} named an empty replacement {} outside its lineage; restoring the receipt target",
        to_text(&receipt["session_id"]),
        to_text(id)
    );
    Ok(true)
}

/// A new entry for a route in the list of the store.
struct Change<'b, 'a> {
    authority: &'b Live<'a>,
    store: Live<'a>,
    ready: &'b Ready<'a>,
    /// Where the chat comes from, for a new entry.
    source: Live<'a>,
    /// The id of the stored chat that the receipt names.
    target: Value,
    /// Whether clients have the chat open.
    is_open: bool,
}

impl Change<'_, '_> {
    /// Changes the list while nobody else can. At the start of the gateway the caller has the lock and the proof.
    async fn write(&self, proof: Option<&Proof>) -> Step<()> {
        if let Some(proof) = proof {
            return self.write_locked(proof.items.1).await;
        }
        let (store, route) = (&self.store, &self.ready.route);
        loop {
            let Tuple {
                items: (before, is_stray),
            } = self.ready.prove(self.authority, store).await?;
            let done = async {
                if seen(store, route).await? != before {
                    return Ok(false);
                }
                self.write_locked(is_stray).await.map(|()| true)
            };
            if store.hold("_lock", done).await? {
                return Ok(());
            }
        }
    }

    async fn write_locked(&self, is_stray: bool) -> Step<()> {
        let (store, entry) = (&self.store, &self.ready.entry);
        let route = &self.ready.route;
        if let Some(current) = store.make("_entries.get", [route]).await? {
            let id: Value = current.field("session_id").await?;
            let is_known = if self.is_open {
                has(&self.ready.receipt, &id)
            } else {
                id == self.target
            };
            if !is_known && !is_stray {
                return Err(refusal("admission_conflict"));
            }
            if self.is_open {
                current.set("session_id", &self.target).await?;
                return write(store, &current).await;
            }
            if is_known {
                // The receipt is a copy from the start. A person can have used `/yolo` since then.
                let asks_nothing: Value = current.field("yolo").await?;
                entry.set("yolo", asks_nothing).await?;
            }
        }
        // An older version can have written an open chat in another way, or somebody deleted it. The receipt has all of
        // it.
        entry.set("origin", &self.source).await?;
        write(store, entry).await
    }
}

/// Writes the entry into the list of the store. The caller has the lock.
async fn write(store: &Live<'_>, entry: &Live<'_>) -> Step<()> {
    let fields: Value = entry.call("to_dict", ()).await?;
    let text = json_dumps(&fields)
        .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
    let write = store.call::<Value>("_publish_route_locked", (entry, text));
    write.await.map(|_| ())
}

/// Shows a checked chat to the clients.
pub(super) async fn publish(
    authority: &Live<'_>,
    id: &Value,
    ready: &Ready<'_>,
    proof: Option<&Proof>,
) -> Step<Value> {
    let app = app(authority).await?;
    let is_own = app
        .is_one_of(&["gateway.session_local:LocalSessionAdapter"])
        .await?
        && app.part("authority").await?.same(authority).await?;
    if !is_own {
        return Err(refusal("runtime_draining"));
    }
    let live = authority.make("sessions.get", [id]).await?;
    let is_only_view = match &live {
        Some(live) => {
            let is_view = "gateway.session_history_mount:is_history_mount";
            is_true(&authority.function(is_view, [live]).await?)
        }
        None => true,
    };
    if is_only_view {
        start(authority, &app, id, ready, proof, live).await?;
    } else if let Some(live) = live {
        renew(authority, &app, ready, proof, &live).await?;
    }
    let chat = authority.other("gateway.session_contract:SessionRef");
    let profile: Value = authority.field("profile_id").await?;
    let chat = chat.make("", (profile, id)).await;
    chat.map(|chat| json!(chat))
}

/// The chat was not open, or a client only looked at its messages.
async fn start<'a>(
    authority: &Live<'a>,
    app: &Live<'a>,
    id: &Value,
    ready: &Ready<'a>,
    proof: Option<&Proof>,
    view: Option<Live<'a>>,
) -> Step<()> {
    let route = &ready.route;
    let source = &app.part_of("kept_source", [&ready.source]).await?;
    let change = Change {
        authority,
        store: authority.part("runner.session_store").await?,
        ready,
        source: source.clone(),
        target: ready.entry.field("session_id").await?,
        is_open: false,
    };
    change.write(proof).await?;
    let chat: Value = source.field("chat_id").await?;
    let keep = app.call::<Value>("policies.__setitem__", (chat, &ready.policy));
    keep.await?;
    if let Some(view) = view {
        // Its clients stay.
        view.set("source", source).await?;
        view.set("route", route).await?;
    } else {
        let live = authority.other("gateway.session_authority:LiveSession");
        let live = live.part_of("", (source, route)).await?;
        let add = authority.call::<Value>("sessions.__setitem__", (id, live));
        add.await?;
        let back = authority.call::<Value>("retired_local.discard", [id]);
        back.await?;
    }
    let note = app.call::<Value>("register_source", [source]);
    note.await.map(|_| ())
}

/// The chat is open. Each message comes here, so this waits for the lock only when the list is not right.
async fn renew<'a>(
    authority: &Live<'a>,
    app: &Live<'a>,
    ready: &Ready<'a>,
    proof: Option<&Proof>,
    live: &Live<'a>,
) -> Step<()> {
    let source = live.part("source").await?;
    let chat: Value = ready.source.field("chat_id").await?;
    let is_same = is_true(&app.call("authorize_source", [&source]).await?)
        && source.call::<Value>("to_dict", ()).await?
            == ready.source.call::<Value>("to_dict", ()).await?;
    let is_same = is_same && {
        let known = app.make("policies.get", [chat]).await?;
        let same = "operator:eq";
        authority.function(same, (known, &ready.policy)).await?
    };
    if !is_same {
        return Err(refusal("storage_unavailable"));
    }
    let store = authority.part("runner.session_store").await?;
    let target: Value = ready.entry.field("session_id").await?;
    if has(&ready.receipt, &target)
        && let Some(current) = store.make("_entries.get", [&ready.route]).await?
        && current.field::<Value>("session_id").await? == target
    {
        return Ok(());
    }
    let change = Change {
        authority,
        store,
        ready,
        source: ready.source.clone(),
        target,
        is_open: true,
    };
    change.write(proof).await
}

struct Reset<'a> {
    store: Live<'a>,
    old: Live<'a>,
    id: Value,
    name: Value,
    now: Live<'a>,
}

/// `/new` in a chat of this computer. `None` means that another change of the route came first.
async fn reset(given: Reset<'_>) -> Step<Option<Live<'_>>> {
    let Reset {
        store,
        old,
        id,
        name,
        now,
    } = given;
    let route: Value = old.field("session_key").await?;
    let name = if name.is_null() {
        old.field("display_name").await?
    } else {
        name
    };
    let entry = store.other("gateway.session:SessionEntry");
    let named = json!({
        "origin": old.child("origin").await?, "platform": old.child("platform").await?,
        "chat_type": old.field::<Value>("chat_type").await?, "display_name": name, "is_fresh_reset": true,
    });
    let args = (&route, id, &now, &now);
    let entry = entry.part_of_named("", args, named).await?;
    let handle = store.part_of("_persistence_for_key", [&route]).await?;
    let mut epoch: Value = store.field("_local_authority_epoch").await?;
    if let Some(epochs) = store.child("_local_authority_epochs").await? {
        let home: Value = handle.field("scope.hermes_home_key").await?;
        epoch = epochs.call("get", (home, epoch)).await?;
    }
    let before: Value = old.field("session_id").await?;
    let named = json!({
        "epoch": epoch, "parent_session_id": before, "entry": entry.call::<Value>("to_dict", ()).await?,
    });
    let write_reset = handle.call_named::<Value>("bindings.reset_target", (), named);
    write_reset.await?;
    let publish = async {
        let current = store.make("_entries.get", [&route]).await?;
        let is_same = match current {
            Some(current) => current.field::<Value>("session_id").await? == before,
            None => false,
        };
        if is_same {
            write(&store, &entry).await?;
        }
        Ok(is_same)
    };
    let is_new = store.hold("_lock", publish).await?;
    Ok(is_new.then_some(entry))
}

/// Work in the background can end after its chat ended. Then the chat comes back, and the result goes into it.
async fn restore_route(runner: &Live<'_>, key: &Value) -> Step<()> {
    let find = runner.other("gateway.session_authorities:active_authority");
    let owner = find.make("", [runner]).await?;
    let parts = "gateway.session:parse_session_key";
    let parts: Value = runner.function(parts, [key]).await?;
    let Some(authority) = owner.filter(|_| parts.get("platform").is_some_and(|app| app == "local"))
    else {
        return Ok(());
    };
    let id = &parts["chat_id"];
    if authority.call("sessions.__contains__", [id]).await? {
        return Ok(());
    }
    match authority.function::<Value>(RESTORE, (&authority, id)).await {
        Err(error) if reason(&error).is_none() => Err(error),
        _ => Ok(()),
    }
}

// ---- The start of the gateway ----

/// All names that a chat app can have in the store.
async fn lanes(all: &Live<'_>) -> Step<Vec<Value>> {
    let apps: Vec<Member<Value>> = all.function("builtins:list", [all]).await?;
    let mut names: Vec<_> = apps.into_iter().map(|app| app.value).collect();
    let found = all.part_of("_scan_bundled_plugin_platforms", ()).await?;
    let more = all.other("gateway.platform_registry:platform_registry.registered_names");
    let more = more.part_of("", ()).await?;
    for more in [found.item(0).await?, found.item(1).await?, Some(more)] {
        let more: Vec<Value> = all.function("builtins:list", [more]).await?;
        names.extend(
            more.into_iter()
                .filter(|name| !names.contains(name))
                .collect::<Vec<_>>(),
        );
    }
    let app = all.other("gateway.session_route_recovery:_messaging_platform");
    let apps: Vec<Value> = each(&app, &names).await?.field("").await?;
    let known = names.into_iter().zip(apps);
    Ok(known
        .filter(|(_, app)| !app.is_null())
        .map(|(name, _)| name)
        .collect())
}

/// Removes the receipts of chats that went to a chat app. An older version left them, and then nobody could open or
/// rename such a chat.
async fn release(store: &Live<'_>, epoch: &Value) -> Step<()> {
    let in_thread = store.other("asyncio:to_thread");
    let lanes: Value = in_thread.call("", [store.other(LANES)]).await?;
    let gone = store.call_named::<Map<String, Value>>(
        "aio.bindings.release_handed_off_receipts",
        (),
        json!({"epoch": epoch, "lanes": lanes}),
    );
    for (owner, to) in gone.await? {
        let Some([target, source]) = members(&to).map(Vec::as_slice) else {
            continue;
        };
        tracing::info!(
            "Local session {owner} was handed off to {} (row {}); released its local receipt",
            to_text(source),
            to_text(target)
        );
    }
    Ok(())
}

/// The chats that come back at the start: the open ones, those with a message that waits, and those that a client
/// closed. All others come back when somebody opens them.
pub(super) async fn ids(authority: &Live<'_>) -> Step<Vec<Value>> {
    let store = storage(authority).await?;
    let ids = store.part_of("bindings.boot_session_ids", ()).await?;
    store.function("builtins:list", [ids]).await
}

/// The messages of a chat that no turn finished.
pub(super) async fn waiting<'a>(authority: &Live<'a>, id: &Value) -> Step<Live<'a>> {
    let store = storage(authority).await?;
    let named = json!({"session_id": id});
    store.part_of_named("admissions.list", (), named).await
}

/// Whether nobody knows how one of the messages ended.
pub(super) async fn has_unknown(rows: &Live<'_>) -> Step<bool> {
    let status = new("operator:attrgetter", ["status"], json!({}));
    let map = new("builtins:map", (status, rows), json!({}));
    let found: Vec<Value> = rows.function("builtins:list", [map]).await?;
    Ok(found.iter().any(|status| plain(status) == "unknown"))
}

async fn restore_all(authority: &Live<'_>, starts: bool) -> Step<()> {
    let of_closed = |name: &str| authority.other(&format!("gateway.session_viewer_close:{name}"));
    let forget = of_closed("forget_finished_closes");
    forget.call::<Value>("", [authority]).await?;
    let mut alone = Vec::new();
    for id in ids(authority).await? {
        let work = async {
            let restore = authority.other(RESTORE);
            let chat = restore.part_of("", (authority, &id)).await?;
            let rows = waiting(authority, &id).await?;
            let is_unknown = has_unknown(&rows).await?;
            if starts && !is_unknown && rows.length().await? > 0 {
                authority.call::<Value>("_schedule", [chat]).await?;
            }
            // With an unknown one the chat waits until its person uses `/discard`.
            Ok(!is_unknown)
        };
        let done: Step<bool> = work.await;
        match done {
            Ok(true) => alone.push(id),
            Ok(false) => {}
            // The log has it already.
            Err(error) if error.is(REFUSED) || error.is(UNFINISHED) => {}
            Err(error) if reason(&error).is_some() => {
                let why: String = authority.function(WHY, [&error]).await?;
                tracing::warn!("Local session {} paused: {why}", to_text(&id));
            }
            Err(error) => return Err(error),
        }
    }
    if starts {
        // The gateway ended before it finished these closes.
        let again = of_closed("rearm_persisted_closes");
        let again = again.part_of("", [authority]).await?;
        let again: Vec<Value> = authority.function("builtins:list", [again]).await?;
        for id in again {
            let rows = waiting(authority, &id).await?;
            let resume = of_closed("resume_stored_close");
            resume.call::<Value>("", (authority, id, rows)).await?;
        }
        let watch = of_closed("arm_startup_orphan_closes");
        watch.call::<Value>("", (authority, alone)).await?;
    }
    Ok(())
}

/// Whether the chat belongs to a client of this computer.
pub(super) async fn is_of_client(live: &Live<'_>) -> Step<bool> {
    match live.child("source").await? {
        Some(source) => Ok(is_local(&source.field("platform").await?)),
        None => Ok(false),
    }
}

/// Whether the receipt was refused, or waits for a thread.
pub(super) fn is_unfinished(error: &HermesError) -> bool {
    error.is(UNFINISHED)
}

pub(super) fn is_refused(error: &HermesError) -> bool {
    error.is(REFUSED)
}
