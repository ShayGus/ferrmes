//! The tickets with which a client connects to the gateway. It is `gateway/runtime_bootstrap.py` of Hermes.
//!
//! A client asks for a ticket on the control socket, which only the owner of the computer can use. The ticket works
//! once and for a short time. The gateway keeps only its hash.

use base16ct::lower;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::gateway::{
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Set, Tuple},
    },
};

const RIGHTS: &str = ":_PURPOSE_CAPABILITIES";
const CLOCK: &str = "gateway.runtime_bootstrap:time.monotonic";
const TOKEN: &str = "gateway.runtime_bootstrap:secrets.token_urlsafe";
/// The way of a chat that the website relays for a person who signed in there.
const WEBSITE: &str = "dashboard-login";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.runtime_bootstrap:TicketStore.__init__",
        |call, instance_id: Value, profile_ids: Value| async {
            let own = Live::argument(call, "self");
            let profiles = own
                .other("builtins:frozenset")
                .part_of("", [profile_ids])
                .await?;
            if !is_true(&instance_id) || !profiles.is_true().await? {
                let text = "bootstrap requires instance and served profiles";
                return Err(HermesError::new("builtins:ValueError", text));
            }
            own.set("instance_id", instance_id).await?;
            own.set("profile_ids", profiles).await?;
            own.set("_entries", json!({})).await?;
            let lock = own
                .made_by("gateway.runtime_bootstrap:threading.Lock", ())
                .await?;
            own.set("_lock", lock).await
        }
    ),
    flow!(
        "gateway.runtime_bootstrap:TicketStore.mint",
        &[
            RIGHTS,
            "profile_ids",
            "instance_id",
            "TTL_SECONDS",
            "MAX_ENTRIES"
        ],
        |call,
         profile_id: Value,
         subject: Value,
         purpose: Value,
         scope: Value,
         refuse_restart_wait: Value,
         via: Value| async {
            let own = Live::argument(call, "self");
            let rights: Map<String, Value> = call.need(RIGHTS).unwrap_or_default();
            let rights = purpose.as_str().and_then(|purpose| rights.get(purpose));
            let profiles = call
                .need("profile_ids")
                .map(|profiles: Set<Value>| profiles.items);
            let is_known = profiles.unwrap_or_default().contains(&profile_id);
            let is_chat = purpose == "interactive";
            let is_scope = scope == "profile" || (scope == "host" && is_chat);
            let is_way = via.is_null() || (via == WEBSITE && is_chat);
            let (Some(rights), true, true) =
                (rights, is_known && is_scope && is_way, is_true(&subject))
            else {
                return Err(refused("bootstrap binding rejected"));
            };
            let mut grant = json!({
                "instance_id": call.need::<Value>("instance_id"), "profile_id": profile_id, "subject": subject,
                "purpose": purpose, "capabilities": rights, "scope": scope,
                "refuse_restart_wait": is_true(&refuse_restart_wait),
            });
            if !via.is_null() {
                grant["via"] = via;
            }
            own.hold("_lock", async {
                let now: f64 = own.function(CLOCK, ()).await?;
                let mut entries: Map<String, Value> = own.field("_entries").await?;
                entries.retain(|_, entry| end_of(entry) > now);
                let most = call.need("MAX_ENTRIES").unwrap_or_default();
                if entries.len() >= most {
                    own.set("_entries", entries).await?;
                    return Err(refused("bootstrap capacity exhausted"));
                }
                let ticket: String = own.function(TOKEN, [32]).await?;
                let end = now + call.need::<f64>("TTL_SECONDS").unwrap_or_default();
                entries.insert(
                    mark(&ticket),
                    json!(Tuple {
                        items: (end, &grant)
                    }),
                );
                own.set("_entries", entries).await?;
                Ok(ticket)
            })
            .await
        }
    ),
    flow!(
        "gateway.runtime_bootstrap:TicketStore.redeem",
        &["profile_ids"],
        |call, ticket: Value, profile_id: Value, purpose: Value| async {
            const NOT_KNOWN: &str = "invalid bootstrap ticket";
            let own = Live::argument(call, "self");
            let ticket = ticket
                .as_str()
                .filter(|ticket| ticket.chars().count() <= 256);
            let Some(key) = ticket.map(mark) else {
                return Err(refused(NOT_KNOWN));
            };
            own.hold("_lock", async {
                let entry: Option<Value> = own.call("_entries.get", [&key]).await?;
                let entry = entry.ok_or_else(|| refused(NOT_KNOWN))?;
                if end_of(&entry) <= own.function::<f64>(CLOCK, ()).await? {
                    own.call::<Value>("_entries.__delitem__", [&key]).await?;
                    return Err(refused("expired bootstrap ticket"));
                }
                let grant = &entry["$tuple"][1];
                let is_served = if profile_id.is_null() {
                    let profiles = call.need("profile_ids").map(|ids: Set<Value>| ids.items);
                    profiles.unwrap_or_default().contains(&grant["profile_id"])
                } else {
                    grant["profile_id"] == profile_id
                };
                if !is_served || grant["purpose"] != purpose {
                    return Err(refused("bootstrap binding rejected"));
                }
                own.call::<Value>("_entries.__delitem__", [&key]).await?;
                Ok(grant.clone())
            })
            .await
        }
    ),
    flow!(
        "gateway.runtime_bootstrap:TicketStore.outstanding",
        |call| async {
            let own = Live::argument(call, "self");
            own.hold("_lock", async {
                let now: f64 = own.function(CLOCK, ()).await?;
                let entries: Map<String, Value> = own.field("_entries").await?;
                Ok(entries.values().any(|entry| end_of(entry) > now))
            })
            .await
        }
    ),
    flow!(
        "gateway.runtime_bootstrap:TicketStore.revoke",
        |call| async {
            let own = Live::argument(call, "self");
            own.hold("_lock", own.call::<Value>("_entries.clear", ()))
                .await
        }
    ),
];

fn refused(why: &str) -> HermesError {
    HermesError::new("builtins:PermissionError", why)
}

/// The time at which a ticket ends.
fn end_of(entry: &Value) -> f64 {
    entry["$tuple"][0].as_f64().unwrap_or_default()
}

fn mark(ticket: &str) -> String {
    lower::encode_string(&Sha256::digest(ticket))
}
