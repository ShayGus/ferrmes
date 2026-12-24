//! The rooms and their logs in the database. Each function checks its values and then calls the function of the
//! storage.

use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::{
    KEPT, ROOM_ERROR,
    checks::{Check, Given, argument, strange_fields},
    storage::{Verb, placement},
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    python::strip,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Tuple, is_true},
    },
};

pub(super) const CHECK: Check<'_> = Check(ROOM_ERROR);
/// The part of the storage.
const PART: &str = "hosted_rooms";
const MOST_IN_NAME: usize = 200;
const MOST_IN_ID: usize = 128;
const MOST_IN_KIND: usize = 64;
const MOST_MEMBERS: usize = 128;
const MEMBER_BYTES: usize = 128 * 1024;
const EVENT_BYTES: usize = 256 * 1024;
const ACTOR_BYTES: usize = 4 * 1024;
const MOST_EVENTS: i64 = 500;
const MOST_ROOMS: i64 = 500;

/// Which part writes which kind of event.
const KINDS: [(&str, &[&str]); 4] = [
    ("user", &["message.user"]),
    ("member", &["message.member"]),
    (
        "gateway",
        &[
            "member.unavailable",
            "room.activity",
            "room.assignment",
            "room.continued",
            "room.routed",
            "room.stop_requested",
            "turn.deferred",
            "turn.reassigned",
            "turn.cancelled",
            "turn.failed",
            "turn.settled",
            "turn.started",
            "turn.tools",
        ],
    ),
    (
        "system",
        &[
            "authority.claimed",
            "authority.lost",
            "room.context_set",
            "room.created",
            "room.disbanded",
            "room.members_changed",
            "room.renamed",
        ],
    ),
];
const ACTOR_FIELDS: [(&str, usize); 3] = [
    ("display_name", MOST_IN_NAME),
    ("profile", MOST_IN_ID),
    ("connection_id", MOST_IN_ID),
];

pub(in crate::gateway::automation) const RULES: &[Rule] =
    &[
        flow!(
            "gateway.hosted_rooms:_actor_id",
            |_call, value: Value, label: String| async { actor_id(&value, &label) }
        ),
        flow!(
            "gateway.hosted_rooms:_require_positive_int",
            |_call, value: Value, label: String| async { positive(&value, &label) }
        ),
        flow!(
            "gateway.hosted_rooms:_bounded_limit",
            |_call, value: Value, maximum: i64| async { limit_of(&value, maximum) }
        ),
        flow!(
            "gateway.hosted_rooms:_non_negative",
            |_call, value: Value, label: String| async { not_negative(&value, &label) }
        ),
        flow!(
            "gateway.hosted_rooms:user_event_id",
            |_call, client_event_id: Value| async {
                let id = event_id(&client_event_id)?;
                Ok(format!("user:{}", hash(&id)))
            }
        ),
        flow!(
            "gateway.hosted_rooms:_validate_members",
            |call, value: Value| async {
                let near = Live::name(call, "json:dumps");
                let given = Given {
                    value: &value,
                    object: argument("value"),
                };
                let items = members(&near, given).await?;
                Ok(Tuple { items })
            }
        ),
        flow!(
            "gateway.hosted_rooms:_validate_actor",
            |call, value: Value, kind: Value| async {
                let near = Live::name(call, "json:dumps");
                let actor = actor(&value, kind.as_str().unwrap_or_default())?;
                let text = json!(actor);
                let given = Given {
                    value: &text,
                    object: argument("value"),
                };
                let text = CHECK
                    .json(&near, given, "actor", ACTOR_BYTES, false)
                    .await?;
                Ok(Tuple {
                    items: (actor, text),
                })
            }
        ),
        flow!(
            "gateway.hosted_rooms:default_db_path",
            |call, home: Value| async {
                let near = Live::name(call, "gateway.hosted_rooms:get_hermes_home");
                let home = if home.is_null() {
                    near.call::<Value>("", ()).await?
                } else {
                    home
                };
                let home = crate::gateway::automation::bots::door::text_of(&home);
                let home = HermesPath { path: home.into() };
                let root = "gateway.hosted_rooms:profile_layout_root";
                let root: HermesPath = near.function(root, [home]).await?;
                Ok(HermesPath {
                    path: root.path.join("shared-state.db"),
                })
            }
        ),
        flow!(
            "gateway.hosted_rooms:local_authority_gateway_id",
            |call| async {
                let near = Live::name(call, "hermes_cli.install_identity:get_install_id");
                let id: Value = near.call("", ()).await?;
                let Some(id) = Some(&id).filter(|id| is_true(id)) else {
                    return Err(CHECK.fail("stable gateway install identity is unavailable"));
                };
                let id = format!("install:{}", crate::gateway::python::str_of(id));
                actor_id(&id.into(), "authority_gateway_id")
            }
        ),
        flow!(
            "gateway.hosted_rooms:prune_disbanded_rooms",
            |call, now: Value| async {
                let verb = Verb::new(call, PART, "prune_disbanded_rooms");
                verb.with_time(&now).await?.run().await
            }
        )
        .keeps(KEPT),
        flow!(
            "gateway.hosted_rooms:create_room",
            |call,
             room_id: Value,
             name: Value,
             members: Value,
             authority_gateway_id: Value,
             now: Value| async {
                let verb = Verb::new(call, PART, "create_room");
                let verb = verb.with("room_id", self::room_id(&room_id)?);
                let verb = verb.with("name", room_name(&name)?);
                let given = Given {
                    value: &members,
                    object: argument("members"),
                };
                let (members, _) = self::members(&verb.store, given).await?;
                let gateway = actor_id(&authority_gateway_id, "authority_gateway_id")?;
                let verb = verb
                    .with("members", members)
                    .with("authority_gateway_id", gateway)
                    .with("owner", argument("owner"));
                verb.with_time(&now).await?.run().await
            }
        )
        .keeps(KEPT),
        flow!(
            "gateway.hosted_rooms:list_rooms",
            |call, include_disbanded: Value, limit: Value, offset: Value| async {
                let verb = Verb::new(call, PART, "list_rooms");
                let verb = verb
                    .with("include_disbanded", include_disbanded)
                    .with("limit", limit_of(&limit, MOST_ROOMS)?)
                    .with("offset", not_negative(&offset, "offset")?);
                verb.run().await
            }
        )
        .keeps(KEPT),
        flow!(
            "gateway.hosted_rooms:rename_room",
            |call, room_id: Value, event_id: Value, name: Value, now: Value| async {
                let verb = Verb::new(call, PART, "rename_room");
                let verb = verb
                    .with("room_id", self::room_id(&room_id)?)
                    .with("event_id", self::event_id(&event_id)?)
                    .with("name", room_name(&name)?);
                verb.with_time(&now).await?.run().await
            }
        )
        .keeps(KEPT),
        flow!(
            "gateway.hosted_rooms:append_event",
            |call,
             room_id: Value,
             event_id: Value,
             kind: Value,
             actor: Value,
             payload: Value,
             authority_gateway_id: Value,
             authority_epoch: Value,
             now: Value,
             expected_latest_seq: Value,
             control_reserve: Value| async {
                let event = Event {
                    room: room_id,
                    id: event_id,
                    kind,
                    actor,
                    payload,
                    gateway: authority_gateway_id,
                    epoch: authority_epoch,
                    after: expected_latest_seq,
                    may_use_reserve: is_true(&control_reserve),
                };
                event
                    .append(Verb::new(call, PART, "append_event"), &now)
                    .await
            }
        )
        .keeps(KEPT),
        flow!(
            "gateway.hosted_rooms:probe_hosted_room",
            |call, room_id: Value| async {
                let verb = Verb::new(call, PART, "probe_hosted_room");
                verb.with("room_id", self::room_id(&room_id)?).run().await
            }
        )
        .keeps(KEPT),
        flow!(
            "gateway.hosted_rooms:room_state",
            |call, room_id: Value, include_disbanded: Value| async {
                let verb = Verb::new(call, PART, "room_state");
                let verb = verb
                    .with("room_id", self::room_id(&room_id)?)
                    .with("include_disbanded", include_disbanded);
                verb.run().await
            }
        )
        .keeps(KEPT),
        flow!(
            "gateway.hosted_rooms:request_room_stop",
            |call,
             room_id: Value,
             cancel_id: Value,
             expected_gateway_id: Value,
             expected_epoch: Value| async {
                let cancel = CHECK.name(&cancel_id, "cancel_id", MOST_IN_ID)?;
                let id: String = hash(&cancel).chars().take(32).collect();
                let named = json!({
                    "placement": placement(call),
                    "room_id": room_id,
                    "event_id": format!("room-stop:{id}"),
                    "kind": "room.stop_requested",
                    "actor": {"kind": "gateway", "id": expected_gateway_id},
                    "payload": {"cancel_id": cancel},
                    "authority_gateway_id": expected_gateway_id,
                    "authority_epoch": expected_epoch,
                });
                let store = Live::argument(call, "store");
                let append = store.other("gateway.hosted_rooms:append_event");
                append.make_named("", [store], named).await
            }
        )
        .keeps(KEPT),
        flow!(
            "gateway.hosted_rooms:claim_authority",
            |call,
             room_id: Value,
             expected_gateway_id: Value,
             expected_epoch: Value,
             new_gateway_id: Value,
             event_id: Value,
             now: Value| async {
                let verb = Verb::new(call, PART, "claim_authority");
                let old = actor_id(&expected_gateway_id, "expected_gateway_id");
                let verb = verb.with("room_id", self::room_id(&room_id)?);
                let verb = verb.with("expected_gateway_id", old?);
                let new = actor_id(&new_gateway_id, "new_gateway_id")?;
                let verb = verb
                    .with("new_gateway_id", new)
                    .with("event_id", self::event_id(&event_id)?);
                let epoch = positive(&expected_epoch, "expected_epoch")?;
                let verb = verb.with("expected_epoch", epoch);
                verb.with_time(&now).await?.run().await
            }
        )
        .keeps(KEPT),
        flow!(
            "gateway.hosted_rooms:disband_room",
            |call,
             room_id: Value,
             expected_gateway_id: Value,
             expected_epoch: Value,
             now: Value| async {
                let verb = Verb::new(call, PART, "disband_room");
                let verb = verb.with("room_id", self::room_id(&room_id)?);
                let old = actor_id(&expected_gateway_id, "expected_gateway_id")?;
                let epoch = positive(&expected_epoch, "expected_epoch")?;
                let verb = verb
                    .with("expected_gateway_id", old)
                    .with("expected_epoch", epoch);
                verb.with_time(&now).await?.run().await
            }
        )
        .keeps(KEPT),
        flow!(
            "gateway.hosted_rooms:read_events",
            |call, room_id: Value, since_seq: Value, limit: Value, include_disbanded: Value| async {
                let verb = Verb::new(call, PART, "read_events");
                let verb = verb
                    .with("room_id", self::room_id(&room_id)?)
                    .with("since_seq", not_negative(&since_seq, "since_seq")?)
                    .with("limit", limit_of(&limit, MOST_EVENTS)?)
                    .with("include_disbanded", include_disbanded);
                verb.run().await
            }
        )
        .keeps(KEPT),
    ];

/// The hash of a text, as the name of an event.
pub(super) fn hash(text: impl AsRef<[u8]>) -> String {
    base16ct::lower::encode_string(&Sha256::digest(text))
}

pub(super) fn room_id(value: &Value) -> Done<String> {
    CHECK.name(value, "room_id", MOST_IN_ID)
}

pub(super) fn event_id(value: &Value) -> Done<String> {
    CHECK.name(value, "event_id", MOST_IN_ID)
}

pub(super) fn actor_id(value: &Value, label: &str) -> Done<String> {
    CHECK.name(value, label, MOST_IN_ID)
}

pub(super) fn room_name(value: &Value) -> Done<String> {
    CHECK.formed(value, "name", MOST_IN_NAME, |_| true, "invalid room name")
}

fn event_kind(value: &Value) -> Done<String> {
    let is_kind = |text: &str| {
        text.starts_with(|first: char| first.is_ascii_lowercase())
            && text.bytes().all(|sign| {
                sign.is_ascii_lowercase() || sign.is_ascii_digit() || b"_.-".contains(&sign)
            })
    };
    CHECK.formed(value, "kind", MOST_IN_KIND, is_kind, "invalid event kind")
}

fn positive(value: &Value, label: &str) -> Done<i64> {
    let message = format!("{label} must be a positive integer");
    CHECK.number(value, &message, 1, None)
}

pub(super) fn not_negative(value: &Value, label: &str) -> Done<i64> {
    let message = format!("{label} must be a non-negative integer");
    CHECK.number(value, &message, 0, None)
}

fn limit_of(value: &Value, most: i64) -> Done<i64> {
    let message = format!("limit must be between 1 and {most}");
    CHECK.number(value, &message, 1, Some(most))
}

/// The members of a room, and their JSON.
pub(super) async fn members(near: &Live<'_>, given: Given<'_>) -> Done<(Value, String)> {
    let Some(list) = given.value.as_array() else {
        return Err(CHECK.fail("members must be a list"));
    };
    if list.len() > MOST_MEMBERS {
        return Err(CHECK.fail("too many room members"));
    }
    if !list.iter().all(|member| Dictionary::of(member).is_some()) {
        return Err(CHECK.fail("each room member must be an object"));
    }
    let members = given.value.clone();
    let text = CHECK
        .json(near, given, "members", MEMBER_BYTES, false)
        .await?;
    Ok((members, text))
}

/// Who wrote an event. Each kind of writer has its own kinds of events.
fn actor(value: &Value, kind: &str) -> Done<Dictionary> {
    let Some(given) = Dictionary::of(value) else {
        return Err(CHECK.fail("actor must be an object"));
    };
    let known = [&["kind", "id"], &ACTOR_FIELDS.map(|(field, _)| field)[..]].concat();
    let unknown = strange_fields(&given, &known);
    if !unknown.is_empty() {
        let unknown = unknown.join(", ");
        return Err(CHECK.fail(format!("unknown actor fields: {unknown}")));
    }
    let own = given.value("kind");
    let Some((own, kinds)) = KINDS.iter().find(|(name, _)| own == *name) else {
        return Err(CHECK.fail("invalid actor.kind"));
    };
    if !kinds.contains(&kind) {
        return Err(CHECK.fail(format!("actor kind '{own}' cannot append '{kind}'")));
    }
    let mut actor = Dictionary::default();
    actor.put("kind", *own);
    actor.put("id", actor_id(&given.value("id"), "actor.id")?);
    for (field, most) in ACTOR_FIELDS {
        let value = given.value(field);
        if value.is_null() {
            continue;
        }
        let Some(text) = value.as_str() else {
            return Err(CHECK.fail(format!("actor.{field} must be a string")));
        };
        let text = strip(text);
        if text.chars().count() > most {
            return Err(CHECK.fail(format!("actor.{field} is too long")));
        }
        if !text.is_empty() {
            actor.put(field, text);
        }
    }
    Ok(actor)
}

/// A new line of the log.
struct Event {
    room: Value,
    id: Value,
    kind: Value,
    actor: Value,
    payload: Value,
    gateway: Value,
    epoch: Value,
    after: Value,
    may_use_reserve: bool,
}

impl Event {
    async fn append<'a>(&self, verb: Verb<'a>, now: &Value) -> Done<Option<Live<'a>>> {
        let verb = verb.with("room_id", room_id(&self.room)?);
        let verb = verb.with("event_id", event_id(&self.id)?);
        if !self.after.is_null() {
            let message = "expected_latest_seq must be a nonnegative integer";
            CHECK.number(&self.after, message, 0, None)?;
        }
        let kind = event_kind(&self.kind)?;
        let actor = actor(&self.actor, &kind)?;
        let near = &verb.store;
        let text = json!(actor);
        let given = Given {
            value: &text,
            object: argument("actor"),
        };
        CHECK.json(near, given, "actor", ACTOR_BYTES, false).await?;
        let gateway = actor_id(&self.gateway, "authority_gateway_id")?;
        if actor.value("kind") == "gateway" && actor.value("id") != gateway {
            return Err(CHECK.fail("gateway actor.id must match authority_gateway_id"));
        }
        let epoch = positive(&self.epoch, "authority_epoch")?;
        if Dictionary::of(&self.payload).is_none() {
            return Err(CHECK.fail("payload must be an object"));
        }
        let payload = argument("payload");
        let given = Given {
            value: &self.payload,
            object: payload.clone(),
        };
        CHECK
            .json(near, given, "payload", EVENT_BYTES, false)
            .await?;
        let mut verb = verb
            .with("kind", kind)
            .with("actor", actor)
            .with("payload", payload)
            .with("authority_gateway_id", gateway)
            .with("authority_epoch", epoch)
            .with("expected_latest_seq", self.after.clone());
        if self.may_use_reserve {
            verb = verb.with("control_reserve", true);
        }
        verb.with_time(now).await?.run().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_writer_has_its_own_events() {
        let person = json!({"kind": "user", "id": "a", "display_name": " Ann ", "profile": ""});
        let right = actor(&person, "message.user").unwrap();
        assert_eq!(
            json!(right),
            json!({"kind": "user", "id": "a", "display_name": "Ann"})
        );
        let error = actor(&person, "turn.started").unwrap_err();
        assert_eq!(
            error.text(),
            "actor kind 'user' cannot append 'turn.started'"
        );
        let error = actor(&json!({"kind": "user", "id": "a", "x": 1}), "message.user");
        assert_eq!(error.unwrap_err().text(), "unknown actor fields: x");
    }

    #[test]
    fn a_kind_has_small_letters() {
        assert_eq!(event_kind(&json!("turn.started")).unwrap(), "turn.started");
        event_kind(&json!("Turn")).unwrap_err();
        event_kind(&json!("1turn")).unwrap_err();
    }
}
