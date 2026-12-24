//! The copy of the log of a room on a gateway that does not own the room. When the owner is gone, this gateway can go
//! on with the copy. The caller decides when that is safe.

use serde_json::{Value, json};

use super::{
    KEPT,
    checks::{Check, Given, argument},
    log::{actor_id, members, room_id, room_name},
    storage::Verb,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    busy::made,
    rules::{HermesError, Rule, live::Live, macros::flow},
};

const PART: &str = "hosted_room_replicas";
const COPY: Check<'_> = Check("persistence.gateway.hosted_rooms:ReplicaError");
const GAP: &str = "persistence.gateway.hosted_rooms:ReplicaGapError";
const PAGE: &str = "persistence.gateway.hosted_rooms:ReplicaPage";
const OWN_ID: &str = "gateway.hosted_room_replicas:local_authority_gateway_id";
const MOST_IN_REASON: usize = 200;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.hosted_room_replicas:_validate_page",
        |_call, page: Value| async {
            let (gateway, epoch) = owner_of(&page)?;
            let owner = json!({"gateway_id": gateway, "epoch": epoch});
            Ok(crate::gateway::rules::values::Tuple {
                items: (events(), owner),
            })
        }
    ),
    flow!(
        "gateway.hosted_room_replicas:ingest_page",
        |call, room_id: Value, room_name: Value, members: Value, page: Value, now: Value| async {
            let verb = Verb::new(call, PART, "ingest_page");
            let verb = verb.with("room_id", self::room_id(&room_id)?);
            let verb = verb.with("room_name", self::room_name(&room_name)?);
            let given = Given {
                value: &members,
                object: argument("members"),
            };
            let (_, text) = self::members(&verb.store, given).await?;
            let (gateway, epoch) = owner_of(&page)?;
            let last = page["latest_seq"].as_i64();
            let page = json!({(NEW.as_str()): PAGE, "args": [], "named": {
                "authority_gateway_id": gateway, "authority_epoch": epoch,
                "events": made("builtins:tuple", &[events()]), "latest_seq": last,
            }});
            let verb = verb.with("members_json", text).with("page", page);
            copy(verb.with_time(&now).await?).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_replicas:replica_state",
        |call, room_id: Value| async {
            let verb = Verb::new(call, PART, "replica_state");
            copy(verb.with("room_id", self::room_id(&room_id)?)).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_replicas:promote_replica",
        |call, room_id: Value, reason: Value, now: Value| async {
            let verb = Verb::new(call, PART, "promote_replica");
            let verb = verb.with("room_id", self::room_id(&room_id)?);
            let text = reason.as_str().filter(|text| !text.is_empty());
            if text.is_none_or(|text| text.chars().count() > MOST_IN_REASON) {
                let text = "reason must be a non-empty string of at most 200 chars";
                return Err(COPY.fail(text));
            }
            let verb = verb.with("reason", reason).with_time(&now).await?;
            let own: Value = verb.store.function(OWN_ID, ()).await?;
            copy(verb.with("local_gateway_id", own)).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_replicas:demote_room",
        |call, room_id: Value, observed_gateway_id: Value, observed_epoch: Value, now: Value| async {
            let verb = Verb::new(call, PART, "demote_room");
            let verb = verb.with("room_id", self::room_id(&room_id)?);
            let gateway = actor_id(&observed_gateway_id, "observed_gateway_id")?;
            let epoch = positive(&observed_epoch, "observed_epoch")?;
            let verb = verb.with("observed_gateway_id", gateway);
            let verb = verb.with("observed_epoch", epoch).with_time(&now).await?;
            let own: Value = verb.store.function(OWN_ID, ()).await?;
            copy(verb.with("local_gateway_id", own)).await
        }
    )
    .keeps(KEPT),
];

/// `dict(row)`.
async fn copy(verb: Verb<'_>) -> Done<Value> {
    let row: Option<Live<'_>> = verb.run().await?;
    Ok(made("builtins:dict", &[row]))
}

/// The lines of the page, the same objects.
fn events() -> Value {
    made("operator:getitem", &(argument("page"), "events"))
}

fn positive(value: &Value, name: &str) -> Done<i64> {
    let message = format!("{name} must be a positive integer");
    COPY.number(value, &message, 1, None)
}

/// The owner of the room in a page, after a check of all lines.
fn owner_of(page: &Value) -> Done<(String, i64)> {
    let page = Dictionary::of(page).ok_or_else(|| COPY.fail("page must be an object"))?;
    let events = page.value("events");
    let Some(events) = events.as_array() else {
        return Err(COPY.fail("page.events must be a list"));
    };
    let Some(owner) = Dictionary::of(&page.value("authority")) else {
        return Err(COPY.fail("page.authority is required for replication"));
    };
    let gateway = actor_id(&owner.value("gateway_id"), "page.authority.gateway_id")?;
    let epoch = positive(&owner.value("epoch"), "page.authority.epoch")?;
    let mut last = None;
    for event in events {
        let Some(event) = Dictionary::of(event) else {
            return Err(COPY.fail("page events must be objects"));
        };
        let number = positive(&event.value("seq"), "event.seq")?;
        if last.is_some_and(|last| number != last + 1) {
            return Err(HermesError::new(GAP, "page events must be contiguous"));
        }
        last = Some(number);
        for field in ["event_id", "kind"] {
            if event.value(field).as_str().is_none_or(str::is_empty) {
                return Err(COPY.fail(format!("event.{field} must be a non-empty string")));
            }
        }
        if Dictionary::of(&event.value("actor")).is_none() {
            return Err(COPY.fail("event.actor must be an object"));
        }
        if !event.has("payload") {
            return Err(COPY.fail("event.payload is required"));
        }
    }
    Ok((gateway, epoch))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(numbers: &[i64]) -> Value {
        let line = |seq: &i64| json!({"seq": seq, "event_id": "e", "kind": "k", "actor": {}, "payload": null});
        let events: Vec<_> = numbers.iter().map(line).collect();
        json!({"events": events, "authority": {"gateway_id": "gate", "epoch": 2}})
    }

    #[test]
    fn a_page_has_no_hole() {
        assert_eq!(owner_of(&page(&[4, 5])).unwrap(), ("gate".to_owned(), 2));
        let error = owner_of(&page(&[4, 6])).unwrap_err();
        assert_eq!(error.text(), "page events must be contiguous");
        let mut wrong = page(&[1]);
        wrong["authority"]["epoch"] = json!(true);
        let error = owner_of(&wrong).unwrap_err();
        assert_eq!(
            error.text(),
            "page.authority.epoch must be a positive integer"
        );
    }
}
