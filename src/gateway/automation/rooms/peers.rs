//! The members of a room that live on another gateway: their grants, the turns that run there, and the grants that
//! this gateway still must take back.

use serde_json::{Map, Value, json};

use super::{
    KEPT,
    checks::{clock, compact},
    log::{CHECK, actor_id, hash, room_id},
    storage::Verb,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    busy::made,
    python::{number, str_of, whole_number},
    rules::{Call, HermesError, Rule, live::Live, macros::flow, values::Object},
};

/// The part of the storage.
const PART: &str = "hosted_room_peers";
const TYPED: &str = "gateway.hosted_rooms:_typed";
const LINK: &str = "gateway.hosted_rooms:RoomLinkRecord";
const RECEIPT: &str = "gateway.hosted_rooms:RemoteRunReceipt";
const RUN: &str = "gateway.hosted_rooms:RemoteRunIdentity";
const CLAIMS: &str = "gateway.hosted_rooms:RoomGrantClaims";
/// The words of a grant that say for whom it is.
const SCOPE: [&str; 7] = [
    "room_id",
    "home_install_id",
    "authority_gateway_id",
    "authority_epoch",
    "member_id",
    "target_install_id",
    "target_profile",
];

/// A function that gives its arguments to the storage as they are.
macro_rules! passes {
    ($name:literal, [$($field:ident),*]) => {
        flow!(concat!("gateway.hosted_rooms:", $name), |call $(, $field: Value)*| async {
            let verb = Verb::new(call, PART, $name);
            $(let verb = verb.with(stringify!($field), $field);)*
            verb.run().await
        })
        .keeps(KEPT)
    };
    ($name:literal, [$($field:ident),*], $now:ident) => {
        flow!(concat!("gateway.hosted_rooms:", $name), |call $(, $field: Value)*, $now: Value| async {
            let verb = Verb::new(call, PART, $name);
            $(let verb = verb.with(stringify!($field), $field);)*
            verb.with_time(&$now).await?.run().await
        })
        .keeps(KEPT)
    };
}

/// A function that gives a copy of each row.
macro_rules! copies {
    ($name:literal, |$verb:ident, $call:ident $(, $field:ident)*| $made:expr) => {
        flow!(concat!("gateway.hosted_rooms:", $name), |$call $(, $field: Value)*| async {
            let $verb = Verb::new($call, PART, $name);
            let verb: Verb<'_> = $made;
            copies(verb).await
        })
        .keeps(KEPT)
    };
}

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.hosted_rooms:room_has_peer_obligations",
        |call, room_id: Value, now: Value| async {
            let verb = Verb::new(call, PART, "room_has_peer_obligations");
            let verb = verb.with("room_id", self::room_id(&room_id)?);
            verb.with_time(&now).await?.run().await
        }
    )
    .keeps(KEPT),
    flow!(TYPED, |call| async {
        let record = Live::argument(call, "record");
        typed(&Live::argument(call, "record_type"), &record).await
    })
    .keeps(KEPT),
    copies!("list_room_link_records", |verb, call| verb),
    flow!(
        "gateway.hosted_rooms:upsert_room_link_record",
        |call, max_links: Value, hold_replaced: Value| async {
            let verb = Verb::new(call, PART, "upsert_room_link_record");
            let record = record(call, LINK);
            let verb = verb.with("record", record).with("max_links", max_links);
            verb.with("hold_replaced", hold_replaced).run().await
        }
    )
    .keeps(KEPT),
    passes!("update_room_link_status", [room_id, member_id, status], now),
    passes!("delete_room_link_records", [room_id]),
    flow!(
        "gateway.hosted_rooms:retire_room_link_records",
        |call, room_id: Value, owe_routes: Value, now: Value, revoked_digests: Value| async {
            let digests = if revoked_digests.is_null() {
                Value::Null
            } else {
                made("builtins:frozenset", &[Object::argument("revoked_digests")])
            };
            let verb = Verb::new(call, PART, "retire_room_link_records")
                .with("room_id", room_id)
                .with("owe_routes", owe_routes)
                .with("revoked_digests", digests);
            verb.with_time(&now).await?.run().await
        }
    )
    .keeps(KEPT),
    passes!(
        "owe_room_grant_revoke",
        [room_id, member_id, target_url, grant, expires_at],
        now
    ),
    passes!("owes_room_grant_revokes", []),
    passes!(
        "hold_room_grant_revoke",
        [room_id, member_id, target_url, grant, expires_at],
        now
    ),
    copies!("due_room_grant_revokes", |verb, call, limit, now| {
        let verb = verb.with("limit", made("builtins:int", &[limit]));
        verb.with_time(&now).await?
    }),
    copies!("held_room_grant_revokes", |verb, call, room_id, now| {
        verb.with("room_id", room_id).with_time(&now).await?
    }),
    flow!(
        "gateway.hosted_rooms:settle_room_grant_revoke",
        |call, room_id: Value, member_id: Value, grant_digest: Value, retry_at: Value| async {
            let time = if retry_at.is_null() {
                Value::Null
            } else {
                made("builtins:float", &[retry_at])
            };
            let verb = Verb::new(call, PART, "settle_room_grant_revoke")
                .with("room_id", room_id)
                .with("member_id", member_id)
                .with("grant_digest", grant_digest)
                .with("retry_at", time);
            verb.run().await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_rooms:_claim_values",
        |_call, claims: Dictionary, keys: crate::gateway::rules::values::Items<String>| async {
            let mut values = Dictionary::default();
            for key in &keys.0 {
                values.put(key, word(&claims, key));
            }
            Ok(values)
        }
    ),
    flow!(
        "gateway.hosted_rooms:_room_grant_scope_key",
        |call, claims: Dictionary| async { scope_key(&Live::name(call, TYPED), &claims).await }
    ),
    flow!(
        "gateway.hosted_rooms:_grant_claims",
        |call, claims: Dictionary| async {
            let near = Live::name(call, CLAIMS);
            near.part_of_named("", (), grant(&claims)?.into()).await
        }
    ),
    flow!(
        "gateway.hosted_rooms:revoke_room_grant_scope",
        |call, claims: Dictionary, expires_at: Value, now: Value| async {
            let verb = Verb::new(call, PART, "revoke_room_grant_scope");
            scope_key(&verb.store, &claims).await?;
            let now = clock(&verb.store, &now).await?;
            let end = time(&expires_at)?;
            if end <= now {
                return Ok(None);
            }
            let claims = made_of(&grant(&claims)?);
            let verb = verb.with("claims", claims).with("expires_at", end);
            verb.with("now", now).run().await
        }
    )
    .keeps(&["store"]),
    flow!(
        "gateway.hosted_rooms:_reservation_claims",
        |_call, claims: Dictionary| async {
            let Reservation {
                room,
                member,
                profile,
                gateway,
                epoch,
            } = Reservation::of(&claims)?;
            Ok(crate::gateway::rules::values::Tuple {
                items: (room, member, profile, gateway, epoch),
            })
        }
    ),
    flow!(
        "gateway.hosted_rooms:_reservation_grant",
        |call, claims: Dictionary| async {
            let near = Live::name(call, CLAIMS);
            let claims = Reservation::of(&claims)?.grant(&claims)?;
            near.part_of_named("", (), claims.into()).await
        }
    ),
    flow!(
        "gateway.hosted_rooms:reserve_peer_room",
        |call, claims: Dictionary, expires_at: Value, now: Value| async {
            let verb = Verb::new(call, PART, "reserve_peer_room");
            let now = clock(&verb.store, &now).await?;
            let end = time(&expires_at)?;
            if end <= now {
                return Err(CHECK.fail("peer room reservation must expire in the future"));
            }
            let claims = made_of(&Reservation::of(&claims)?.grant(&claims)?);
            let verb = verb.with("claims", claims).with("expires_at", end);
            verb.with("now", now).run().await
        }
    )
    .keeps(&["store"]),
    flow!(
        "gateway.hosted_rooms:peer_room_grant_is_current",
        |call, claims: Dictionary, now: Value| async {
            let verb = Verb::new(call, PART, "peer_room_grant_is_current");
            let verb = verb.with_time(&now).await?;
            let claims = Reservation::of(&claims)?.grant(&claims)?;
            verb.with("claims", made_of(&claims)).run().await
        }
    )
    .keeps(&["store"]),
    flow!(
        "gateway.hosted_rooms:room_grant_is_revoked",
        |call, claims: Dictionary, now: Value| async {
            let verb = Verb::new(call, PART, "room_grant_is_revoked");
            let verb = verb.with_time(&now).await?;
            scope_key(&verb.store, &claims).await?;
            verb.with("claims", made_of(&grant(&claims)?)).run().await
        }
    )
    .keeps(&["store"]),
    flow!(
        "gateway.hosted_rooms:upsert_remote_run_receipt",
        |call, now: Value| async {
            let verb = Verb::new(call, PART, "upsert_remote_run_receipt");
            let verb = verb.with_time(&now).await?;
            verb.with("receipt", record(call, RECEIPT)).run().await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_rooms:drop_remote_run_receipt",
        |call, run_id: Value| async {
            let verb = Verb::new(call, PART, "drop_remote_run_receipt");
            let verb = verb.with("identity", record(call, RUN));
            verb.with("run_id", run_id).run().await
        }
    )
    .keeps(KEPT),
    flow!("gateway.hosted_rooms:remote_run_receipt", |call| async {
        let verb = Verb::new(call, PART, "remote_run_receipt");
        verb.with("identity", record(call, RUN)).run().await
    })
    .keeps(KEPT),
    flow!(
        "gateway.hosted_rooms:probe_peer_room_reservation",
        |call, room_id: Value, target_profile: Value, now: Value| async {
            let verb = Verb::new(call, PART, "probe_peer_room_reservation");
            let profile = actor_id(&target_profile, "target_profile");
            let verb = verb.with("room_id", self::room_id(&room_id)?);
            let verb = verb.with("target_profile", profile?);
            verb.with_time(&now).await?.run().await
        }
    )
    .keeps(KEPT),
];

/// `[dict(row) for row in rows]`. The rows have grants, so they stay in Python.
async fn copies(verb: Verb<'_>) -> Done<Value> {
    let rows = verb.run().await?;
    let rows = made("builtins:map", &(Object::name("builtins:dict"), rows));
    Ok(made("builtins:list", &[rows]))
}

/// The record of an argument, in the class that the storage takes. Python makes it when it calls the storage.
fn record(call: &Call, class: &str) -> Value {
    let record = Live::argument(call, "record");
    made(TYPED, &(Object::name(class), record))
}

/// An object of a data class with the values that the record has for its fields.
async fn typed<'a>(class: &Live<'a>, record: &Live<'_>) -> Done<Live<'a>> {
    let all = made("dataclasses:fields", &[class]);
    let name = made("operator:attrgetter", &["name"]);
    let names = made("builtins:map", &(name, all));
    let names: Vec<String> = record.function("builtins:list", [names]).await?;
    let value = |name| {
        let value = made("operator:getitem", &(record, &name));
        (name, value)
    };
    let rows: Map<_, _> = names.into_iter().map(value).collect();
    class.part_of_named("", (), rows.into()).await
}

/// `str(claims.get(key) or "")`.
fn word(claims: &Dictionary, key: &str) -> String {
    claims.some(key).map_or_default(str_of)
}

/// A name for the place that a grant is for. It has no secret in it.
async fn scope_key(near: &Live<'_>, claims: &Dictionary) -> Done<String> {
    let mut fields = Dictionary::default();
    for key in SCOPE {
        let value = word(claims, key);
        if value.is_empty() {
            return Err(CHECK.fail("room grant scope is incomplete"));
        }
        fields.put(key, value);
    }
    let fields = fields.into();
    let text = compact(near, &fields, &fields, true).await?;
    Ok(hash(&text))
}

/// The time of a grant.
fn time(value: &Value) -> Done<f64> {
    let error = || HermesError::new("builtins:ValueError", "could not convert string to float");
    number(value).ok_or_else(error)
}

/// The words of a grant, for the class of the storage.
fn grant(claims: &Dictionary) -> Done<Dictionary> {
    let mut grant = Dictionary::default();
    for key in SCOPE.into_iter().filter(|key| *key != "authority_epoch") {
        grant.put(key, word(claims, key));
    }
    grant.put("authority_epoch", epoch_of(claims)?);
    let issued = claims.some("issued_at").map_or(Ok(0.0), time)?;
    grant.put("issued_at", issued);
    Ok(grant)
}

fn epoch_of(claims: &Dictionary) -> Done<i64> {
    let error = || HermesError::new("builtins:ValueError", "invalid literal for int()");
    let epoch = claims.some("authority_epoch");
    epoch.map_or(Some(0), whole_number).ok_or_else(error)
}

fn made_of(grant: &Dictionary) -> Value {
    json!({(NEW.as_str()): CLAIMS, "args": [], "named": grant})
}

/// The words of a grant that keep a room for one member.
struct Reservation {
    room: String,
    member: String,
    profile: String,
    gateway: String,
    epoch: i64,
}

impl Reservation {
    fn of(claims: &Dictionary) -> Done<Self> {
        let name = |key: &str| actor_id(&claims.value(key), key);
        let room = room_id(&claims.value("room_id"))?;
        let (member, profile) = (name("member_id")?, name("target_profile")?);
        let gateway = name("authority_gateway_id")?;
        let epoch = epoch_of(claims)?;
        if epoch < 1 {
            return Err(CHECK.fail("authority_epoch must be positive"));
        }
        Ok(Self {
            room,
            member,
            profile,
            gateway,
            epoch,
        })
    }

    fn grant(self, claims: &Dictionary) -> Done<Dictionary> {
        let mut grant = grant(claims)?;
        grant.put("room_id", self.room);
        grant.put("member_id", self.member);
        grant.put("target_profile", self.profile);
        grant.put("authority_gateway_id", self.gateway);
        grant.put("authority_epoch", self.epoch);
        Ok(grant)
    }
}
