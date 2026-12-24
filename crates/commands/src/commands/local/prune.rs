//! `hermes sessions prune`, and the buttons of the dashboard that delete many chats. The command only shows what it
//! would delete. The gateway deletes, because only one program at a time writes the chats.

use serde_json::{Map, Value, json};

use super::super::{
    loose::Items,
    picker::has,
    step::{Step, except, new, read, refusal},
};
use crate::{
    commands::step::storage,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Set, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_prune:_filters", |call| {
        let any = Live::name(&call, NAMES);
        filters(&any, &call.get("raw")?).await
    }),
    function!("gateway.session_prune:prune", |call| {
        let client = Live::argument(&call, "connection");
        prune(&client, &call.get("params")?).await
    })
    .in_step(),
    function!("gateway.session_prune:_apply", |call| {
        let authority = Live::argument(&call, "authority");
        let is_empty: Value = call.get("empty").unwrap_or_default();
        let what = if let Some(ids) = call.get::<Option<Value>>("ids")? {
            What::Named(ids)
        } else if is_true(&is_empty) {
            What::Empty
        } else if let Some(filters) = call.get("filters")? {
            What::Filtered(filters)
        } else {
            What::NeverUsed(call.get("never_active")?)
        };
        apply(&authority, what).await
    })
    .in_step(),
    function!(NEVER_USED, |call| {
        let place = Place::given(&call)?;
        let ended = place.never_used(call.get("never_active")?).await;
        ended.map(|ended| json!(ended))
    }),
    function!(FILTERED, |call| {
        let place = Place::given(&call)?;
        let ended = place.filtered(call.get("filters")?).await;
        ended.map(|ended| json!(ended))
    }),
    function!(NAMED, |call| {
        let place = Place::given(&call)?;
        let ended = place.named(call.get("named_ids")?).await;
        ended.map(|ended| json!(ended))
    }),
    function!(EMPTY, |call| {
        let ended = Place::given(&call)?.empty().await;
        ended.map(|ended| json!(ended))
    }),
];

type Params = Map<String, Value>;

const NAMES: &str = "persistence.housekeeping.maintenance:PRUNE_FILTER_NAMES";
const NEVER_USED: &str = "gateway.session_prune:_apply.<locals>.prune_never_active";
const FILTERED: &str = "gateway.session_prune:_apply.<locals>.prune_sessions";
const NAMED: &str = "gateway.session_prune:_apply.<locals>.delete_named";
const EMPTY: &str = "gateway.session_prune:_apply.<locals>.delete_empty";
/// The most chats in one request.
const MOST: usize = 500;

/// Which chats go away.
enum What {
    /// The chats of the dashboard that a person marked.
    Named(Value),
    /// All without a message.
    Empty,
    /// The chats that fit the options of the command.
    Filtered(Params),
    /// Places of chat apps in which nobody wrote for this number of days.
    NeverUsed(f64),
}

/// The options of the command, with their plain values.
async fn filters(any: &Live<'_>, raw: &Value) -> Step<Params> {
    let names: Set<String> = any.other(NAMES).field("").await?;
    let is_good = |(name, value): (&String, &Value)| {
        let is_known = name == "older_than_days" || names.items.contains(name);
        is_known && !value.is_array() && !value.is_object()
    };
    match raw.as_object() {
        Some(raw) if raw.iter().all(is_good) => Ok(raw.clone()),
        _ => Err(refusal("invalid_params")),
    }
}

/// A number of days that is not negative.
fn days(value: &Value) -> Step<f64> {
    let days = value.as_f64().filter(|days| *days >= 0.0);
    days.ok_or_else(|| refusal("invalid_params"))
}

fn is_list_of_ids(ids: &Value) -> bool {
    let is_id = |id: &Value| id.as_str().is_some_and(|id| !id.is_empty());
    let ids = ids.as_array();
    ids.is_some_and(|ids| ids.len() <= MOST && ids.iter().all(is_id))
}

/// Only the owner of this computer can delete the chats of all persons.
async fn prune(client: &Live<'_>, params: &Params) -> Step<Value> {
    let authority = client.part("authority").await?;
    let actor = client.part("actor").await?;
    let is_owner = is_true(&client.field("native_owner").await?);
    if !is_owner || !has(&actor, "session:operator").await? {
        return Err(refusal("permission_denied"));
    }
    let of_actor: Value = actor.field("profile_id").await?;
    if of_actor != authority.field::<Value>("profile_id").await? {
        return Err(refusal("profile_mismatch"));
    }
    let given = |name: &str| params.get(name).filter(|value| !value.is_null());
    let (never_used, ids) = (given("never_active_days"), given("ids"));
    let is_empty = params.get("empty") == Some(&Value::Bool(true));
    let has_filters = params.contains_key("filters");
    let ways = [has_filters, never_used.is_some(), ids.is_some(), is_empty];
    if ways.into_iter().filter(|is_set| *is_set).count() != 1 {
        return Err(refusal("invalid_params"));
    }
    if let Some(never_used) = never_used {
        days(never_used)?;
    }
    if ids.is_some_and(|ids| !is_list_of_ids(ids)) {
        return Err(refusal("invalid_params"));
    }
    let filters = match params.get("filters") {
        Some(raw) => Some(filters(client, raw).await?),
        None => None,
    };
    authority
        .call::<Value>("_require_admission_open", ())
        .await?;
    let work = authority.other("gateway.session_prune:_apply");
    let work = work.later("", (&authority, filters, never_used, ids, is_empty));
    let track = authority.other("gateway.session_runtime_workers:track_mutation");
    let task = track.later("", (&authority, work.await?)).await?;
    // It goes on when the client goes away.
    authority.function("asyncio:shield", [task]).await
}

async fn apply(authority: &Live<'_>, what: What) -> Step<Value> {
    let store = storage(authority).await?;
    let home = authority.other("hermes_constants:get_hermes_home");
    let folder = home.part_of("", ()).await?;
    let folder = folder.part_of("joinpath", ["sessions"]).await?;
    let media = "gateway.session_ingress_media:native_inputs_root";
    let media = new("builtins:str", [new(media, (), json!({}))], json!({}));
    let mut known = json!({"store": store, "sessions_dir": folder, "media_root": media});
    let work = match &what {
        What::Named(ids) => {
            known["named_ids"] = ids.clone();
            NAMED
        }
        What::Empty => EMPTY,
        What::Filtered(filters) => {
            known["filters"] = filters.clone().into();
            FILTERED
        }
        What::NeverUsed(days) => {
            known["never_active"] = json!(days);
            NEVER_USED
        }
    };
    let work = authority.callback(work, known, &[]).await?;
    let thread = authority.other("asyncio:to_thread");
    let ended = match thread.part_of("", [work]).await {
        Err(error) if matches!(what, What::Filtered(_)) && !error.is_cancel() => {
            // The database lost these before the error.
            let gone = error.field("committed_ids").clone();
            if is_true(&gone) {
                end_live(authority, &gone).await?;
            }
            return Err(error);
        }
        ended => ended?,
    };
    let (result, gone) = match what {
        What::Named(_) => {
            let not_gone: Items<Value> = ended.field("skipped_guarded").await?;
            let count: Value = ended.field("deleted").await?;
            let result = json!({"deleted": count, "skipped_ids": not_gone.into_vec()});
            (result, ended.field("removed_ids").await?)
        }
        What::Empty => {
            let gone: Value = ended.field("").await?;
            (json!({"deleted": ended.length().await?}), gone)
        }
        What::Filtered(_) => {
            let count: Value = ended.field("count").await?;
            let gone = ended.field("deleted_ids").await?;
            (json!({"deleted": count}), gone)
        }
        What::NeverUsed(_) => {
            let names = [
                "sessions_deleted",
                "routing_entries_deleted",
                "sessions_skipped",
            ];
            let counts: Tuple<[Value; 3]> = read(&ended, &names).await?;
            let [deleted, places, skipped] = counts.items;
            let result = json!({"deleted": deleted, "routing_deleted": places, "skipped": skipped});
            (result, ended.field("deleted_ids").await?)
        }
    };
    end_live(authority, &gone).await?;
    Ok(result)
}

/// Ends the chats that are open.
async fn end_live(authority: &Live<'_>, gone: &Value) -> Step<()> {
    let end = "gateway.session_mutations:retire_live_sessions";
    let gone = new("builtins:list", [gone], json!({}));
    authority.function::<Value>(end, (authority, gone)).await?;
    Ok(())
}

/// Where the chats and their files are.
struct Place<'a> {
    store: Live<'a>,
    /// The folder with the saved messages of the chats.
    folder: Live<'a>,
    /// The folder with the pictures and files that persons sent.
    media: Live<'a>,
}

impl<'a> Place<'a> {
    fn given(call: &'a Call) -> Option<Self> {
        call.get::<Value>("media_root")?;
        Some(Self {
            store: Live::argument(call, "store"),
            folder: Live::argument(call, "sessions_dir"),
            media: Live::argument(call, "media_root"),
        })
    }

    /// Deletes the files of the chats, and tells the other parts of Hermes that they went away.
    async fn after(&self, gone: &Value, mut named: Value) -> Step<()> {
        let store = &self.store;
        if named["sessions_dir"].is_null() {
            named["sessions_dir"] = json!(self.folder);
        }
        let folder = store.part("scope.profile_dir").await?;
        let after = store.other("session_retention:after_sessions_removed");
        let after = after.make_named("", (store, folder, gone), named);
        after.await.map(drop)
    }

    async fn never_used(&self, days: f64) -> Step<Live<'a>> {
        let named = json!({"older_than_days": days, "media_root": self.media});
        let routing = self.store.part("routing").await?;
        let ended = routing.part_of_named("prune_never_active", (), named);
        let ended = ended.await?;
        let ids: Items<Value> = ended.field("deleted_ids").await?;
        let ids = ids.into_vec();
        let skipped: Value = ended.field("sessions_skipped").await?;
        if !ids.is_empty() || is_true(&skipped) {
            let only = match ids.as_slice() {
                [id] if !is_true(&skipped) => id.clone(),
                _ => Value::Null,
            };
            let named = json!({"reason": "delete", "primary": only});
            let gone = ended.field("removed_ids").await?;
            self.after(&gone, named).await?;
            let sweep = "sweep_routing_entries_for_sessions";
            routing.make(sweep, [ids]).await?;
        }
        Ok(ended)
    }

    async fn filtered(&self, filters: Params) -> Step<Live<'a>> {
        let is_bound = |name: &str| name == "older_than_days" || name == "source";
        let (mut named, other): (Params, Params) =
            filters.into_iter().partition(|(name, _)| is_bound(name));
        let class = "persistence.housekeeping.maintenance:PruneCriteria";
        named.insert("criteria".to_owned(), new(class, (), other));
        named.insert("exclude_active_write_guards".to_owned(), true.into());
        named.insert("media_root".to_owned(), json!(self.media));
        let clean = async |gone: &Value| {
            let ended = self.after(gone, json!({"reason": "prune"})).await;
            // The chats are out of the database, and the caller ends them in memory too.
            except(ended)?.map_err(|error: HermesError| error.with("committed_ids", gone.clone()))
        };
        let delete = "maintenance.prune_sessions";
        let ended = self.store.part_of_named(delete, (), named.into());
        let ended = match except(ended.await)? {
            Ok(ended) => ended,
            Err(error) => {
                let gone = error.field("committed_ids").clone();
                if is_true(&gone) {
                    clean(&gone).await?;
                }
                return Err(error);
            }
        };
        clean(&ended.field("deleted_ids").await?).await?;
        Ok(ended)
    }

    async fn named(&self, ids: Vec<Value>) -> Step<Live<'a>> {
        let named = json!({
            "skip_guarded": true, "include_compression_chain": true, "media_root": self.media,
        });
        let delete = "sessions.delete_many";
        let ended = self.store.part_of_named(delete, [&ids], named).await?;
        let gone: Value = ended.field("removed_ids").await?;
        let is_one = ids.iter().all(|id| *id == ids[0]);
        let only = ids.first().filter(|_| is_one);
        let store = &self.store;
        let folder = store.part("scope.profile_dir").await?;
        let after = store.other("session_retention:after_sessions_removed");
        let named = json!({"reason": "delete", "primary": only});
        after.make_named("", (store, folder, gone), named).await?;
        Ok(ended)
    }

    async fn empty(&self) -> Step<Live<'a>> {
        let named = json!({"media_root": self.media});
        let delete = "sessions.delete_empty";
        let ended = self.store.part_of_named(delete, (), named).await?;
        let gone = ended.field("").await?;
        let named = json!({"reason": "empty_sweep"});
        self.after(&gone, named).await?;
        Ok(ended)
    }
}
