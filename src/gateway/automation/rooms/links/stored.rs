//! The way to each member on another gateway, with its permit. It is in the storage of the rooms. No error, no log and
//! no status shows a permit.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    super::{KEPT, plan::hashed, storage::placement},
    PEER, address,
    catalog::Catalog,
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::tools::fallible,
    python::{number, parse, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Record, Tuple},
    },
    turn::tools::or_nothing,
};

const CLASS: &str = "gateway.hosted_room_links:StoredRoomLink";
const MOST: usize = 512;
const MOST_IN_NAME: usize = 256;
const MOST_IN_GRANT: usize = 16 * 1024;
/// The fields that a row of the storage has too.
const ROW: [&str; 10] = [
    "room_id",
    "member_id",
    "target_url",
    "target_profile",
    "grant",
    "cancellation_scope_id",
    "trace_id",
    "transport_security",
    "status",
    "updated_at",
];
const REQUIRED: [&str; 9] = [
    "room_id",
    "member_id",
    "target_url",
    "target_profile",
    "grant",
    "catalog",
    "cancellation_scope_id",
    "trace_id",
    "updated_at",
];
const OPTIONAL: [&str; 2] = ["transport_security", "status"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    fallible!(
        "gateway.hosted_room_links:StoredRoomLink.from_mapping",
        |_call, value: Value| link(&value).map(in_python)
    ),
    fallible!(
        "gateway.hosted_room_links:StoredRoomLink.from_record",
        |_call, value: Dictionary| of_row(&value).map(in_python)
    ),
    plain!(
        "gateway.hosted_room_links:StoredRoomLink.catalog_mapping",
        &[],
        |call| call
            .get::<Record<Stored>>("self")?
            .fields
            .catalog
            .fields
            .mapping()
    ),
    plain!(
        "gateway.hosted_room_links:StoredRoomLink.as_record",
        &[],
        |call| call.get::<Record<Stored>>("self")?.fields.row()
    ),
    flow!("gateway.hosted_room_links:_link_rows", |call| async {
        rows(&Live::argument(call, "store"), placement(call)).await
    })
    .keeps(KEPT),
    flow!("gateway.hosted_room_links:load_room_links", |call| async {
        let rows = rows(&Live::argument(call, "store"), placement(call)).await?;
        let links = rows.iter().map(|row| of_row(row).map(in_python));
        Ok(Tuple {
            items: links.collect::<Done<Vec<_>>>()?,
        })
    })
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_links:load_room_links_tolerant",
        |call| async {
            let rows = rows(&Live::argument(call, "store"), placement(call)).await?;
            let (mut links, mut errors) = (Vec::new(), Vec::new());
            for row in &rows {
                let name = |key: &str| row.some(key).map_or("unknown".to_owned(), str_of);
                match of_row(row) {
                    Ok(link) => links.push(in_python(link)),
                    Err(_) => {
                        errors.push(format!("{}:{}:invalid", name("room_id"), name("member_id")));
                    }
                }
            }
            Ok(Tuple {
                items: (Tuple { items: links }, Tuple { items: errors }),
            })
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_links:save_room_link",
        |call, link: Record<Stored>| async {
            let store = Live::argument(call, "store");
            let named = json!({
                "placement": placement(call), "record": link.fields.row(), "max_links": MOST,
                "hold_replaced": true,
            });
            let save = store.other("gateway.hosted_rooms:upsert_room_link_record");
            save.call_named::<Value>("", [&store], named)
                .await
                .map(drop)
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_links:mark_room_link_status",
        |call, room_id: Value, member_id: Value, status: Value| async {
            state(&status)?;
            let store = Live::argument(call, "store");
            let named = json!({
                "placement": placement(call), "room_id": name(&room_id, "room_id")?,
                "member_id": name(&member_id, "member_id")?, "status": status,
            });
            let update = store.other("gateway.hosted_rooms:update_room_link_status");
            update.call_named::<Value>("", [&store], named).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_links:make_stored_link",
        |call,
         room_id: Value,
         member_id: Value,
         target_url: Value,
         target_profile: Value,
         grant: Value,
         catalog: Record<Catalog>,
         cancellation_scope_id: Value,
         trace_id: Value| async {
            let (url, security) = address::checked(&target_url)?;
            let now: f64 = Live::name(call, "time:time").call("", ()).await?;
            let value = json!({
                "room_id": room_id, "member_id": member_id, "target_url": url,
                "target_profile": target_profile, "grant": grant,
                "catalog": catalog.fields.mapping(), "cancellation_scope_id": cancellation_scope_id,
                "trace_id": trace_id, "transport_security": security, "status": "ready",
                "updated_at": now,
            });
            link(&value).map(in_python)
        }
    ),
];

#[derive(Deserialize, Serialize)]
struct Stored {
    room_id: String,
    member_id: String,
    target_url: String,
    target_profile: String,
    grant: String,
    catalog: Record<Catalog>,
    cancellation_scope_id: String,
    trace_id: String,
    transport_security: String,
    status: String,
    updated_at: f64,
}

impl Stored {
    /// The row for the storage.
    fn row(&self) -> Dictionary {
        let fields = Dictionary::of(&json!(self)).unwrap_or_default();
        let mut row = Dictionary::default();
        for field in ROW {
            row.put(field, fields.value(field));
        }
        let catalog = self.catalog.fields.mapping();
        row.put("catalog_json", hashed(&json!(catalog), false));
        row
    }
}

fn in_python(link: Stored) -> Record<Stored> {
    Record {
        class: CLASS.to_owned(),
        fields: link,
    }
}

/// `gateway.hosted_room_links:_short_string` of Hermes.
fn name(value: &Value, field: &str) -> Done<String> {
    let invalid = format!("{field} is invalid");
    PEER.formed(
        &or_nothing(value).into(),
        field,
        MOST_IN_NAME,
        |_| true,
        &invalid,
    )
}

fn state(value: &Value) -> Done<&'static str> {
    let known = ["ready", "unavailable", "needs_reauthorization"];
    let state = known.into_iter().find(|known| value == known);
    state.ok_or_else(|| PEER.fail("stored room link status is invalid"))
}

/// A link from outside, after all checks.
fn link(value: &Value) -> Done<Stored> {
    let wrong = |text: &str| PEER.fail(text);
    let value = Dictionary::of(value).filter(|value| {
        let is_known = |key: &Value| REQUIRED.iter().chain(&OPTIONAL).any(|name| key == name);
        REQUIRED.iter().all(|name| value.has(name)) && value.0.iter().all(|(key, _)| is_known(key))
    });
    let value = value.ok_or_else(|| wrong("stored room link fields are invalid"))?;
    let of = |field: &str| name(&value.value(field), field);
    let (room_id, member_id) = (of("room_id")?, of("member_id")?);
    let target_profile = of("target_profile")?;
    let (target_url, security) = address::checked(&value.value("target_url"))?;
    let given = value.some("transport_security").map(str_of);
    if given.is_some_and(|given| given != security) {
        return Err(wrong("transport_security does not match target_url"));
    }
    let grant = or_nothing(&value.value("grant"));
    if grant.is_empty() || grant.chars().count() > MOST_IN_GRANT {
        return Err(wrong("room grant is missing or too large"));
    }
    let status = value.some("status").map_or(Ok("ready"), state)?;
    let time = value.value("updated_at");
    let time = number(&time).ok_or_else(|| {
        let text = "could not convert string to float";
        HermesError::new("builtins:ValueError", text)
    })?;
    if time <= 0.0 {
        return Err(wrong("updated_at must be positive"));
    }
    Ok(Stored {
        room_id,
        member_id,
        target_url,
        target_profile,
        grant,
        catalog: Catalog::of(&value.value("catalog"))?.in_python(),
        cancellation_scope_id: of("cancellation_scope_id")?,
        trace_id: of("trace_id")?,
        transport_security: security.to_owned(),
        status: status.to_owned(),
        updated_at: time,
    })
}

/// A link from a row of the storage.
fn of_row(row: &Dictionary) -> Done<Stored> {
    let catalog = row.named("catalog_json").map(str_of);
    let catalog = catalog.and_then(|text| parse(&text).ok());
    let catalog = catalog.ok_or_else(|| PEER.fail("stored room link catalog is unreadable"))?;
    let mut value = Dictionary::default();
    for field in ROW {
        let missing = || HermesError::new("builtins:KeyError", field);
        value.put(field, row.named(field).cloned().ok_or_else(missing)?);
    }
    value.put("catalog", catalog);
    link(&json!(value))
}

/// The rows of all links in the storage.
async fn rows(store: &Live<'_>, placement: Value) -> Done<Vec<Dictionary>> {
    let find = store.other("gateway.hosted_rooms:list_room_link_records");
    let named = json!({"placement": placement});
    let rows: Vec<Dictionary> = find.call_named("", [store], named).await?;
    if rows.len() > MOST {
        return Err(PEER.fail("stored room link list is invalid"));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value() -> Dictionary {
        let mut value = Dictionary::default();
        for field in REQUIRED {
            value.put(field, "a");
        }
        value.put("target_url", "https://peer.example.test/");
        value.put("catalog", json!(super::super::catalog::tests::catalog()));
        value.put("updated_at", 5.0);
        value
    }

    #[test]
    fn a_row_gives_the_same_link() {
        let first = link(&json!(value())).unwrap();
        assert_eq!(first.target_url, "https://peer.example.test");
        assert_eq!(
            (first.status.as_str(), first.transport_security.as_str()),
            ("ready", "tls")
        );
        let second = of_row(&first.row()).unwrap();
        assert_eq!(json!(second), json!(first));
        let mut row = first.row();
        row.put("catalog_json", "{");
        let error = of_row(&row).err().unwrap();
        assert_eq!(error.text(), "stored room link catalog is unreadable");
    }

    #[test]
    fn a_wrong_link_is_refused() {
        for (field, wrong) in [
            ("transport_security", json!("loopback")),
            ("status", json!("maybe")),
            ("grant", json!("")),
            ("grant", json!("a".repeat(MOST_IN_GRANT + 1))),
            ("updated_at", json!(0)),
            ("target_url", json!("http://peer.example.test")),
            ("room_id", json!(" ")),
            ("more", json!(1)),
        ] {
            let mut value = value();
            value.put(field, wrong);
            assert!(link(&json!(value)).is_err(), "{field}");
        }
    }
}
