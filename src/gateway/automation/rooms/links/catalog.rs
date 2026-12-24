//! What a gateway can do for a member of a room: the versions, the kinds of connections, and the policy.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    super::{log::hash, plan::hashed},
    PEER, address, digest, fields, name,
    policy::{MAPPING, Policy},
    positive,
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::tools::fallible,
    profiles::secrets::is_same,
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Record, Tuple, is_true, members},
    },
};

pub(super) const CLASS: &str = "gateway.hosted_room_peer:GatewayRoomCatalog";
const FIELDS: [&str; 8] = [
    "installation_id",
    "protocol_versions",
    "link_modes",
    "persistent_process",
    "text",
    "attachments",
    "execution_policy",
    "catalog_digest",
];
const MODES: [&str; 5] = ["direct", "overlay", "relay", "pull", "desktop"];
const ENDPOINT: &str = "endpoint capability";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    fallible!(
        "gateway.hosted_room_peer:GatewayRoomCatalog.from_mapping",
        |_call, value: Value| Catalog::of(&value).map(Catalog::in_python)
    ),
    plain!(
        "gateway.hosted_room_peer:GatewayRoomCatalog.as_mapping",
        &[],
        |call| call.get::<Record<Catalog>>("self")?.fields.mapping()
    ),
    plain!(
        "gateway.hosted_room_peer:GatewayRoomCatalog.endpoint_mapping",
        &[],
        |call| call.get::<Record<Catalog>>("self")?.fields.endpoint()
    ),
    flow!(
        "gateway.hosted_room_peer:catalog_mapping",
        |call,
         installation_id: Value,
         protocol_versions: Value,
         link_modes: Value,
         persistent_process: Value,
         text: Value,
         attachments: Value,
         endpoint: Value,
         target_profile: Value,
         execution_policy: Value| async {
            let near = Live::name(call, "os:getenv");
            let is_with_desktop: Value = near.call("", ["HERMES_DESKTOP"]).await?;
            let profile = name(&target_profile, "target_profile")?;
            let policy = if is_true(&execution_policy) {
                execution_policy
            } else {
                policy_of(&near, &profile).await?
            };
            let policy = Policy::of(&policy)?;
            if policy.target_profile != profile {
                let text =
                    "execution_policy target_profile does not match the catalog target_profile";
                return Err(PEER.fail(text));
            }
            // The other gateway starts these turns, and with this mode nobody would allow their steps.
            if policy.approval_mode == "off" {
                let text = "remote room execution requires manual or smart approvals";
                return Err(PEER.fail(text));
            }
            let mut mapping = Dictionary::default();
            mapping.put(
                "installation_id",
                name(&installation_id, "installation_id")?,
            );
            mapping.put("protocol_versions", versions(items(&protocol_versions))?);
            // No other kind of connection works yet.
            let is_direct = items(&link_modes).iter().any(|mode| mode == "direct");
            let modes: &[&str] = if is_direct { &["direct"] } else { &[] };
            mapping.put("link_modes", modes);
            // A gateway of the desktop app ends together with the app.
            let is_lasting = is_true(&persistent_process) && is_with_desktop != "1";
            mapping.put("persistent_process", is_lasting);
            mapping.put("text", is_true(&text));
            mapping.put("attachments", is_true(&attachments));
            mapping.put("execution_policy", json!(policy.mapping()));
            let endpoint = if endpoint.is_null() {
                let find = "gateway.hosted_room_peer:served_room_link_endpoint";
                near.function(find, [profile]).await?
            } else {
                endpoint
            };
            mapping.put("endpoint", endpoint);
            mapping.put("catalog_digest", hash_of(&mapping));
            Catalog::of(&json!(mapping))?;
            Ok(mapping)
        }
    ),
];

/// The policy of a profile of this gateway. Python has a scope for the settings of the profile.
pub(super) async fn policy_of(near: &Live<'_>, profile: &str) -> Done<Value> {
    let name = MAPPING.rsplit_once(':').map_or("", |(_, name)| name);
    let find = near.other(&format!("gateway.hosted_room_peer:{name}"));
    let named = json!({"target_profile": profile});
    find.call_named("", (), named).await
}

fn items(value: &Value) -> &[Value] {
    members(value).map_or(&[], Vec::as_slice)
}

/// `gateway.hosted_room_peer:_protocol_versions` of Hermes.
fn versions(given: &[Value]) -> Done<Vec<i64>> {
    let versions = given.iter().map(|one| positive(one, "protocol_version"));
    let mut versions = versions.collect::<Done<Vec<_>>>()?;
    versions.sort_unstable();
    versions.dedup();
    Ok(versions)
}

/// `gateway.hosted_room_peer:_non_empty_list` of Hermes.
fn list<'v>(value: &'v Value, field: &str) -> Done<&'v Vec<Value>> {
    let list = value.as_array().filter(|list| !list.is_empty());
    list.ok_or_else(|| PEER.fail(format!("{field} must be a non-empty list")))
}

/// `gateway.hosted_room_peer:_parse_link_modes` of Hermes.
fn modes(value: &Value) -> Done<Vec<String>> {
    let mut modes = Vec::new();
    for mode in list(value, "link_modes")? {
        let known = MODES.into_iter().find(|known| mode == known);
        let known = known.ok_or_else(|| PEER.fail("link_modes contains an unsupported mode"))?;
        if !modes.iter().any(|mode| mode == known) {
            modes.push(known.to_owned());
        }
    }
    Ok(modes)
}

/// The hash of a catalog, without the hash that it has. `gateway.hosted_room_peer:_catalog_digest` of Hermes.
fn hash_of(mapping: &Dictionary) -> String {
    let mut mapping = mapping.clone();
    mapping.remove(&"catalog_digest".into());
    hash(hashed(&json!(mapping), true))
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[expect(clippy::struct_field_names, reason = "the names of Hermes")]
pub(in crate::gateway::automation::rooms) struct Catalog {
    pub(in crate::gateway::automation::rooms) installation_id: String,
    protocol_versions: Tuple<Vec<i64>>,
    link_modes: Tuple<Vec<String>>,
    persistent_process: bool,
    text: bool,
    attachments: bool,
    execution_policy: Record<Policy>,
    pub(in crate::gateway::automation::rooms) catalog_digest: String,
    endpoint_url: Option<String>,
    endpoint_reason: Option<String>,
    transport_security: Option<String>,
}

impl Catalog {
    /// A catalog from outside, after all checks.
    pub(in crate::gateway::automation::rooms) fn of(value: &Value) -> Done<Self> {
        let value = fields(value, "capability catalog", &FIELDS, &["endpoint"])?;
        let installation_id = name(&value.value("installation_id"), "installation_id")?;
        let known = value.value("protocol_versions");
        let known = versions(list(&known, "protocol_versions")?)?;
        let link_modes = modes(&value.value("link_modes"))?;
        let flag = |field: &str| {
            let flag = value.value(field).as_bool();
            flag.ok_or_else(|| PEER.fail(format!("{field} must be a boolean")))
        };
        let persistent_process = flag("persistent_process")?;
        let (text, attachments) = (flag("text")?, flag("attachments")?);
        let policy = Policy::of(&value.value("execution_policy"))?;
        let endpoint = value.named("endpoint").map(Endpoint::of).transpose()?;
        let endpoint = endpoint.unwrap_or_default();
        let catalog = Self {
            installation_id,
            protocol_versions: Tuple { items: known },
            link_modes: Tuple { items: link_modes },
            persistent_process,
            text,
            attachments,
            execution_policy: policy.in_python(),
            catalog_digest: digest(&value.value("catalog_digest"), "catalog_digest")?,
            endpoint_url: endpoint.url,
            endpoint_reason: endpoint.reason,
            transport_security: endpoint.security,
        };
        let expected = hash_of(&catalog.mapping());
        if !is_same(expected.as_bytes(), catalog.catalog_digest.as_bytes()) {
            return Err(PEER.fail("catalog_digest does not match the catalog"));
        }
        Ok(catalog)
    }

    pub(in crate::gateway::automation::rooms) fn policy_digest(&self) -> &str {
        &self.execution_policy.fields.policy_digest
    }

    /// Whether both gateways know this version of the turns.
    pub(in crate::gateway::automation::rooms) fn knows(&self, version: i64) -> bool {
        self.protocol_versions.items.contains(&version)
    }

    /// Whether the other gateway still is the one that the person allowed, with the same rules.
    pub(in crate::gateway::automation::rooms) fn is_still(
        &self,
        gateway: &str,
        profile: &str,
        policy: &str,
    ) -> bool {
        self.installation_id == gateway
            && self.execution_policy.fields.target_profile == profile
            && self.policy_digest() == policy
            && self.link_modes.items.iter().any(|mode| mode == "direct")
            && self.text
    }

    pub(in crate::gateway::automation::rooms) fn in_python(self) -> Record<Self> {
        Record {
            class: CLASS.to_owned(),
            fields: self,
        }
    }

    pub(super) fn mapping(&self) -> Dictionary {
        let mut mapping = Dictionary::default();
        mapping.put("installation_id", self.installation_id.clone());
        mapping.put("protocol_versions", self.protocol_versions.items.clone());
        mapping.put("link_modes", self.link_modes.items.clone());
        mapping.put("persistent_process", self.persistent_process);
        mapping.put("text", self.text);
        mapping.put("attachments", self.attachments);
        let policy = self.execution_policy.fields.mapping();
        mapping.put("execution_policy", json!(policy));
        mapping.put("catalog_digest", self.catalog_digest.clone());
        if self.endpoint_url.is_some() || self.endpoint_reason.is_some() {
            mapping.put("endpoint", self.endpoint());
        }
        mapping
    }

    fn endpoint(&self) -> Value {
        if let Some(url) = &self.endpoint_url {
            return json!({
                "available": true, "url": url, "transport_security": self.transport_security,
            });
        }
        let reason = self.endpoint_reason.as_deref();
        let reason = reason.filter(|reason| !reason.is_empty());
        json!({"available": false, "reason": reason.unwrap_or("not_configured")})
    }
}

/// Where the other gateways find a gateway, or why they cannot.
#[derive(Default)]
struct Endpoint {
    url: Option<String>,
    reason: Option<String>,
    security: Option<String>,
}

impl Endpoint {
    /// `gateway.hosted_room_peer:_parse_endpoint` of Hermes.
    fn of(value: &Value) -> Done<Self> {
        let is_there = Dictionary::of(value).and_then(|value| value.value("available").as_bool());
        let is_there = is_there.ok_or_else(|| PEER.fail("endpoint capability is invalid"))?;
        if !is_there {
            let value = fields(value, ENDPOINT, &["available", "reason"], &[])?;
            return Ok(Self {
                reason: Some(name(&value.value("reason"), "endpoint.reason")?),
                ..Self::default()
            });
        }
        let known = ["available", "url", "transport_security"];
        let value = fields(value, ENDPOINT, &known, &[])?;
        let (url, security) = address::checked(&value.value("url"))?;
        if value.value("transport_security") != security {
            let text = "endpoint transport_security does not match its URL";
            return Err(PEER.fail(text));
        }
        Ok(Self {
            url: Some(url),
            reason: None,
            security: Some(security.to_owned()),
        })
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::{super::VERSION, *};

    pub(in crate::gateway::automation::rooms::links) fn catalog() -> Dictionary {
        let mut mapping = Dictionary::default();
        mapping.put("installation_id", "install-peer");
        mapping.put("protocol_versions", vec![VERSION]);
        mapping.put("link_modes", vec!["direct"]);
        mapping.put("persistent_process", true);
        mapping.put("text", true);
        mapping.put("attachments", false);
        let policy = super::super::policy::tests::policy().mapping();
        mapping.put("execution_policy", json!(policy));
        let endpoint = json!({"available": false, "reason": "not_configured"});
        mapping.put("endpoint", endpoint);
        mapping.put("catalog_digest", hash_of(&mapping));
        mapping
    }

    #[test]
    fn a_changed_catalog_is_refused() {
        let right = Catalog::of(&json!(catalog())).unwrap();
        assert_eq!(hash_of(&right.mapping()), right.catalog_digest);
        for (name, value) in [
            ("attachments", json!(true)),
            ("text", json!(1)),
            ("protocol_versions", json!([])),
            ("protocol_versions", json!([0])),
            ("link_modes", json!(["telepathy"])),
            ("endpoint", json!({"available": false})),
            ("more", json!(1)),
        ] {
            let mut changed = catalog();
            changed.put(name, value);
            Catalog::of(&json!(changed)).unwrap_err();
        }
    }

    #[test]
    fn the_connection_must_be_the_one_of_the_address() {
        let of = |security: &str| {
            let url = "http://127.0.0.1:9000";
            Endpoint::of(&json!({"available": true, "url": url, "transport_security": security}))
        };
        assert_eq!(
            of("loopback").unwrap().security.as_deref(),
            Some("loopback")
        );
        assert!(of("tls").is_err());
    }
}
