//! The keys that a client gives at the start of a chat. They live only in the memory of the gateway. After a restart,
//! the client must give the same key again.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    Config, Path, Policy, own, present, refusal, refuse,
    route::holds,
    secrets::{PREFIX, are_same, dictionary, pairs, reference, sum},
    storage,
};
use crate::gateway::{
    busy::{Step, made},
    python::strip,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{answer, flow, for_python},
        values::{Plain, Set, Tuple, is_true, is_word},
    },
};

const KEYS: &str = "_local_launch_keys";
const OWNERS: &str = "_local_owner_key_requests";
const SECRETS: &str = "_local_config_secrets";
const LOST: &str = "launch_credentials_unavailable";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.session_policy:_extract_config_secrets",
        &[],
        |call| {
            Box::pin(async move {
                let Plain(mut value) = call.get("value")?;
                let start: Tuple<Path> = call.get("path")?;
                let near = Live::argument(&call, "value");
                let private = near.given_or_none("private");
                let done = async {
                    let found = split(&near, &mut value, &start.items).await?;
                    keep(private.as_ref(), &found).await
                };
                let done = answer(done.await)?;
                Some(if value.is_object() || value.is_array() {
                    done.changes("value", json!(Plain(value)))
                } else {
                    done
                })
            })
        },
    )
    .in_step(),
    flow!(
        "gateway.session_policy:bind_launch_key",
        |call, session_id: String, policy: Policy, api_key: Option<String>, owner_key: bool| async {
            let owner = Live::argument(call, "authority");
            let secrets: Value = call.get("config_secrets").unwrap_or_default();
            let secrets = if is_true(&secrets) {
                pairs(secrets).ok_or_else(for_python)?
            } else {
                Vec::new()
            };
            let start = Start {
                owner: &owner,
                session: session_id,
                key: api_key,
                is_of_owner: owner_key,
            };
            start
                .bind(policy, secrets)
                .await
                .map(|policy| json!(policy))
        }
    ),
    flow!(
        "gateway.session_policy:_key_slot",
        |call, credential_ref: String| async { Ok(slot(&credential_ref).to_owned()) }
    ),
    flow!(
        "gateway.session_policy:rebind_launch_key",
        |call, api_key: Value| async {
            give_again(&Live::argument(call, "authority"), &api_key).await
        }
    ),
    flow!("gateway.session_policy:_secret_refs", |call,
                                                  retired: Set<
        String,
    >| async {
        let items = used(&Live::argument(call, "authority"), &retired.items).await?;
        Ok(Set {
            items,
            is_frozen: false,
        })
    }),
    flow!(
        "gateway.session_policy:release_launch_secrets",
        |call| async {
            let owner = Live::argument(call, "authority");
            let ids = made(
                "builtins:map",
                &(owner.other("builtins:str"), owner.given("session_ids")),
            );
            release(&owner, owner.function("builtins:list", [ids]).await?).await
        }
    ),
    flow!("gateway.session_policy:launch_key", |call| async {
        let owner = Live::argument(call, "authority");
        let reference: Option<String> = owner.given("policy").field("credential_ref").await?;
        let Some(reference) = reference else {
            return Ok(None);
        };
        let key = match owner.child(KEYS).await? {
            Some(keys) => {
                keys.call::<Option<String>>("get", [slot(&reference)])
                    .await?
            }
            None => None,
        };
        key.map(Some).ok_or_else(|| refusal(LOST, None, None))
    }),
    flow!(
        "gateway.session_policy:route_launch_key",
        |call, policy: Policy, config: Plain| async {
            let owner = Live::argument(call, "authority");
            let bound = present(policy.fields.config_json.value.clone());
            let of = |config: &Value| config.get("model").cloned().unwrap_or_default();
            let bound = Value::Object(bound);
            // The profile can move to another address. The key stays with the old one.
            if !holds(&owner, (&of(&bound), &bound), (&of(&config.0), &config.0)).await? {
                return Ok(Value::Null);
            }
            own(&owner, "launch_key")
                .call("", (&owner, owner.given("policy")))
                .await
        }
    ),
];

/// The name of a key in the memory. The text in the database has the check sum of the key after it.
fn slot(reference: &str) -> &str {
    reference
        .split_once('#')
        .map_or(reference, |(slot, _)| slot)
}

/// These keys of the settings have a list or a dictionary with secrets.
const BOXES: [&str; 7] = [
    "env",
    "headers",
    "extra_headers",
    "docker_env",
    "docker_extra_args",
    "terminal_docker_env",
    "terminal_docker_extra_args",
];

/// Takes the secrets out of the settings of a chat, and gives them to the memory of the gateway.
pub(super) async fn take_secrets(
    near: &Live<'_>,
    private: Option<&Live<'_>>,
    config: &mut Config,
    start: &[Value],
) -> Step<()> {
    let mut value = Value::Object(std::mem::take(config));
    let found = split(near, &mut value, start).await?;
    if let Value::Object(value) = value {
        *config = value;
    }
    keep(private, &found).await
}

async fn keep(private: Option<&Live<'_>>, found: &[(Path, Value)]) -> Step<()> {
    if found.is_empty() {
        return Ok(());
    }
    let private = private.ok_or_else(|| refusal(LOST, None, None))?;
    private
        .call::<Value>("update", [dictionary(found)])
        .await
        .map(drop)
}

/// Takes the secrets out. Hermes decides by the name of a key whether its value is one.
pub(super) async fn split(
    near: &Live<'_>,
    value: &mut Value,
    start: &[Value],
) -> Step<Vec<(Path, Value)>> {
    let mut names = Vec::new();
    all_names(value, &mut names);
    names.sort();
    names.dedup();
    let check = near.other("agent.credential_persistence:_is_secret_payload_key");
    let answers = made("builtins:map", &(check, &names));
    let answers: Vec<bool> = near.function("builtins:list", [answers]).await?;
    let known = near.other("hermes_cli.config:_SECRET_CONFIG_KEYS");
    let known: Vec<String> = near.function("builtins:list", [known]).await?;
    let is_secret = |name: &str| {
        let short = name.to_lowercase();
        let at = names.binary_search_by(|known| known.as_str().cmp(name));
        known.contains(&short) || BOXES.contains(&short.as_str()) || at.is_ok_and(|at| answers[at])
    };
    let mut found = Vec::new();
    take(value, &mut start.to_vec(), &is_secret, &mut found);
    Ok(found)
}

fn all_names(value: &Value, names: &mut Vec<String>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| all_names(item, names)),
        Value::Object(map) => {
            names.extend(map.keys().cloned());
            map.values().for_each(|item| all_names(item, names));
        }
        _ => {}
    }
}

fn take(
    value: &mut Value,
    path: &mut Path,
    is_secret: &impl Fn(&str) -> bool,
    found: &mut Vec<(Path, Value)>,
) {
    match value {
        Value::Array(items) => {
            for (index, item) in items.iter_mut().enumerate() {
                path.push(json!(index));
                take(item, path, is_secret, found);
                path.pop();
            }
        }
        Value::Object(map) => {
            for (name, item) in map {
                path.push(json!(name));
                if is_secret(name)
                    && crate::gateway::python::is_true(item)
                    && *item != "{}"
                    && *item != "[]"
                {
                    found.push((path.clone(), item.take()));
                } else {
                    take(item, path, is_secret, found);
                }
                path.pop();
            }
        }
        _ => {}
    }
}

/// A dictionary of the `SessionAuthority`. The first use makes it.
async fn table<'a>(owner: &Live<'a>, name: &str) -> Step<Live<'a>> {
    super::table(owner, name, "builtins:dict").await
}

fn conflict() -> HermesError {
    refusal("admission_conflict", None, None)
}

/// A new chat with the keys of its client.
pub(super) struct Start<'a, 'b> {
    pub(super) owner: &'b Live<'a>,
    pub(super) session: String,
    pub(super) key: Option<String>,
    /// The key is not from the client. The gateway found it with the short name of the model.
    pub(super) is_of_owner: bool,
}

impl Start<'_, '_> {
    pub(super) async fn bind(
        self,
        mut policy: Policy,
        mut secrets: Vec<(Path, Value)>,
    ) -> Step<Policy> {
        let owner = self.owner;
        let editor = json!(["editor_mcp"]);
        let servers = secrets.iter().position(|(path, _)| json!(path) == editor);
        let servers = servers.map(|index| secrets.remove(index).1);
        if let Some(servers) = servers.filter(is_true) {
            let bind = "gateway.session_local_mcp:bind_editor_mcp";
            policy = owner
                .function(bind, json!([owner, self.session, policy, servers]))
                .await?;
        }
        if self.key.is_none() && secrets.is_empty() {
            policy.fields.credential_ref = None;
            policy.fields.config_secret_ref = None;
            return Ok(policy);
        }
        let keys = table(owner, KEYS).await?;
        let (instance, epoch): (Value, Value) =
            crate::gateway::busy::fields(owner, &["instance_id", "epoch"]).await?;
        let text = crate::gateway::python::str_of;
        let slot = format!("{}:{}:{}", text(&instance), text(&epoch), self.session);
        let old: Option<String> = keys.call("get", [&slot]).await?;
        let owners = table(owner, OWNERS).await?;
        let mut key = self.key.clone();
        if let Some(old) = old.as_ref().filter(|_| self.is_of_owner && key.is_some())
            && let Some(saved) = owners.make("get", [&slot]).await?
        {
            // The same request came two times. A key that changed between them is no other request.
            let asked = owner.given_or_none("client_request");
            let asked = asked.map_or_else(|| json!({}), |asked| json!(asked));
            let is_same = "session_rules.local_create:same_create_retry";
            if owner
                .function(is_same, json!([saved, policy.fields.request_json, asked]))
                .await?
            {
                key = Some(old.clone());
            }
        }
        if let (Some(old), Some(key)) = (&old, &key)
            && !are_same(old, key)
        {
            return Err(conflict());
        }
        let config_slot = self.keep_secrets(&policy, &secrets, &slot).await?;
        if let Some(key) = &key {
            if old.is_none() && self.is_of_owner {
                let settings = &policy.fields;
                let saved = json!({
                    "request_json": settings.request_json, "client_env_json": settings.client_env_json,
                    "client_env_rules_json": settings.client_env_rules_json,
                });
                owners.put("", &slot, saved).await?;
            }
            keys.put("", &slot, key).await?;
        }
        policy.fields.credential_ref =
            key.map(|key| format!("{slot}#{}", sum(&key).unwrap_or_else(|| "None".to_owned())));
        policy.fields.config_secret_ref = config_slot;
        Ok(policy)
    }

    /// Keeps the secrets of the settings in the memory. The answer is their name for the database.
    async fn keep_secrets(
        &self,
        policy: &Policy,
        secrets: &[(Path, Value)],
        slot: &str,
    ) -> Step<Option<String>> {
        let table = table(self.owner, SECRETS).await?;
        let mut name = slot.to_owned();
        if !secrets.is_empty() && self.owner.child("persistence").await?.is_some() {
            name = reference(self.owner, json!(self.session), policy, secrets).await?;
        }
        let known: Value = table.call("get", [&name]).await?;
        if !known.is_null() {
            let known = pairs(known).ok_or_else(for_python)?;
            let is_same =
                known.len() == secrets.len() && known.iter().all(|entry| secrets.contains(entry));
            if !is_same {
                return Err(conflict());
            }
        }
        if secrets.is_empty() {
            return Ok(None);
        }
        table.put("", &name, dictionary(secrets)).await?;
        Ok(Some(name))
    }
}

/// The client gives the key of its chat again after a restart. Only the same key is good.
async fn give_again(owner: &Live<'_>, key: &Value) -> Step<()> {
    let Some(key) = key.as_str().filter(|key| !strip(key).is_empty()) else {
        return refuse("api_key", "must be a non-empty string");
    };
    let id: Value = owner.given("session").field("session_id").await?;
    let live = owner.part_of("sessions.__getitem__", [&id]).await?;
    let app: Option<Value> = live.known_field("source.platform").await?;
    if !app.is_some_and(|app| is_word(&app, "local")) {
        return Err(conflict());
    }
    let receipt = storage(owner)
        .await?
        .part_of("bindings.receipt", [id])
        .await?;
    let policy = own(owner, "restore_policy")
        .part_of("", [receipt.part("policy").await?])
        .await?;
    let Some(reference) = policy.field::<Option<String>>("credential_ref").await? else {
        return Err(conflict());
    };
    let keys = table(owner, KEYS).await?;
    let held: Option<String> = keys.call("get", [slot(&reference)]).await?;
    if let Some(held) = held {
        return if are_same(&held, key) {
            Ok(())
        } else {
            Err(conflict())
        };
    }
    let known = reference.split_once('#').map_or("", |(_, sum)| sum);
    if known.is_empty() || !are_same(known, &sum(key).unwrap_or_default()) {
        return Err(conflict());
    }
    keys.put("", slot(&reference), key).await
}

/// The names of the keys that other chats still use. A branch uses the keys of its first chat.
async fn used(owner: &Live<'_>, retired: &[String]) -> Step<Vec<String>> {
    let is_kept = |id: &String| !retired.contains(id);
    let ids: Vec<String> = owner
        .function("builtins:list", [owner.part("sessions").await?])
        .await?;
    let ids: Vec<_> = ids.into_iter().filter(is_kept).collect();
    let getter = |names: &[&str]| made("operator:attrgetter", &names);
    let lives = made(
        "builtins:map",
        &(owner.part("sessions.__getitem__").await?, ids),
    );
    let sources = made("builtins:map", &(getter(&["source"]), lives));
    let places = made("builtins:filter", &(Value::Null, sources));
    let places = made("builtins:map", &(getter(&["platform", "chat_id"]), places));
    let places: Vec<Tuple<(Value, Value)>> = owner.function("builtins:list", [places]).await?;
    let places = places.into_iter().map(|place| place.items);
    let mut chats: Vec<_> = places
        .filter(|(app, _)| is_word(app, "local"))
        .map(|(_, chat)| chat)
        .collect();
    if let Some(closed) = owner.child("retired_local").await? {
        let closed: Vec<String> = owner.function("builtins:list", [closed]).await?;
        chats.extend(closed.into_iter().filter(is_kept).map(Value::String));
    }
    let pending = match owner.child("_pending_branch_policies").await? {
        Some(pending) => made("builtins:list", &[pending.part_of("values", ()).await?]),
        None => json!([]),
    };
    let mut policies = Vec::new();
    if !chats.is_empty()
        && let Some(found) = adapter_policies(owner).await?
    {
        policies.push(made("builtins:map", &(found.part("get").await?, chats)));
    }
    policies.push(pending);
    let all = made(
        "builtins:filter",
        &(Value::Null, made("itertools:chain", &policies)),
    );
    let names = made(
        "operator:attrgetter",
        &["credential_ref", "config_secret_ref"],
    );
    let found: Vec<Tuple<(Option<String>, Option<String>)>> = owner
        .function("builtins:list", [made("builtins:map", &(names, all))])
        .await?;
    let mut used = Vec::new();
    for Tuple {
        items: (key, secrets),
    } in found
    {
        used.extend(key.map(|key| slot(&key).to_owned()));
        used.extend(secrets);
    }
    used.retain(|name| !name.is_empty());
    used.sort();
    used.dedup();
    Ok(used)
}

/// The settings of all chats of the clients on this computer.
async fn adapter_policies<'a>(owner: &Live<'a>) -> Step<Option<Live<'a>>> {
    let find = "gateway.session_local_recovery:local_adapter_map";
    let adapters = owner.other(find).part_of("", [owner]).await?;
    let local = owner.other("gateway.config:Platform.LOCAL");
    let Some(adapter) = adapters.make("get", [local]).await? else {
        return Ok(None);
    };
    adapter.child("policies").await
}

/// Forgets the keys of chats that are gone. A key that another chat uses stays.
async fn release(owner: &Live<'_>, retired: Vec<String>) -> Step<()> {
    if retired.is_empty() {
        return Ok(());
    }
    let kept = used(owner, &retired).await?;
    let ids: (Value, Value) =
        crate::gateway::busy::fields(owner, &["instance_id", "epoch"]).await?;
    let text = crate::gateway::python::str_of;
    let start = format!("{}:{}:", text(&ids.0), text(&ids.1));
    let names = async |table: &Option<Live<'_>>| match table {
        Some(table) => {
            owner
                .function::<Vec<String>>("builtins:list", [table])
                .await
        }
        None => Ok(Vec::new()),
    };
    let forget = async |table: &Option<Live<'_>>, name: &str| match table {
        Some(table) => table.make("pop", (name, Value::Null)).await.map(drop),
        None => Ok(()),
    };
    let (keys, owners) = (owner.child(KEYS).await?, owner.child(OWNERS).await?);
    for name in names(&keys).await? {
        // A key that came again after a restart has the name of the gateway that ran before.
        let session = name.splitn(3, ':').last().unwrap_or(&name);
        if retired.iter().any(|id| id == session) && !kept.contains(&name) {
            forget(&keys, &name).await?;
            forget(&owners, &name).await?;
        }
    }
    let secrets = owner.child(SECRETS).await?;
    for name in names(&secrets).await? {
        let session = match name.strip_prefix(PREFIX) {
            Some(known) => {
                let known: Value = serde_json::from_str(known).unwrap_or_default();
                known["session"].as_str().map(str::to_owned)
            }
            None => name.strip_prefix(&start).map(str::to_owned),
        };
        if session.is_some_and(|session| retired.contains(&session)) && !kept.contains(&name) {
            forget(&secrets, &name).await?;
        }
    }
    let editors = owner.child("_local_editor_mcp").await?;
    let profile = text(&owner.field::<Value>("profile_id").await?);
    for id in retired {
        let sum = base16ct::lower::encode_string(&Sha256::digest(format!("{profile}:{id}")));
        forget(&editors, &format!("editor-session:{sum}")).await?;
    }
    Ok(())
}
