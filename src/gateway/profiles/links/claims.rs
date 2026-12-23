//! Which profile has which bot token and which port. Two bots with one token would take the messages from each other,
//! and two programs cannot use one port.

use base16ct::lower;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    BOTS, ENDING, HELD, WAITING, app_of, entries, gateway, healer, is_running, name_of, own,
    profile_of, read, set_in,
};
use crate::gateway::{
    profiles::{
        bots::{keys, of_profile},
        http::{later, made, part_of},
        served::{dict_in, first_profile},
    },
    python::{integer, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple, members},
    },
};

const FINGERPRINT: &str = "gateway.run:GatewayRunner._adapter_credential_fingerprint";
const OWNERS: &str = "_profile_bot_platforms";
const RESCANS: &str = "_rescan_on_release_keys";
/// Where the apps have the token of a bot, or something else that only one bot can have.
const TOKENS: [&str; 11] = [
    ".adapter.token",
    ".adapter.bot_token",
    ".adapter._token",
    ".adapter.api_token",
    ".adapter._bot_token",
    ".adapter._project_secret",
    ".adapter._app_id",
    ".adapter._client_id",
    ".adapter._bot_id",
    ".adapter.config.token",
    ".adapter.config.bot_token",
];
const ADDRESS: &str = ".adapter._sidecar_bind";
const PORT: &str = ".adapter._sidecar_port";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        gateway!("_adapter_credential_fingerprint"),
        &TOKENS,
        |call| {
            for place in TOKENS {
                // Only Python can read a text with half of a surrogate pair.
                let token: Option<Value> = call.need(place);
                let token = token.unwrap_or_default();
                if token["$codes"].is_array() {
                    return None;
                }
                let token = strip(token.as_str().unwrap_or_default());
                if !token.is_empty() {
                    let hash = Sha256::digest(format!("hermes-mux:{token}"));
                    return Some(Answer::from(lower::encode_string(&hash[..8])));
                }
            }
            Some(Answer::from(Value::Null))
        },
    ),
    Rule::flow(gateway!("_adapter_credential_claim"), &[], |call| {
        Box::pin(async move { Some(Answer::result(credential(&call).await)) })
    }),
    Rule::plain(
        gateway!("_adapter_listener_claim"),
        &[ADDRESS, PORT],
        |call| {
            let address: Option<Value> = call.need(ADDRESS);
            let address = address.unwrap_or_default();
            let address = strip(address.as_str().unwrap_or_default());
            if name_of(&app_of(call)) != "photon" || address.is_empty() {
                return Some(Answer::from(Value::Null));
            }
            let port: Option<Value> = call.need(PORT);
            let port = match port.unwrap_or_default() {
                Value::Null => return Some(Answer::from(Value::Null)),
                Value::Number(port) => port.as_i64()?,
                Value::String(port) => match integer(&port) {
                    Some(port) => port,
                    None => return Some(Answer::from(Value::Null)),
                },
                _ => return None,
            };
            Some(Answer::from(json!(Tuple {
                items: ("listener", "photon", address.to_lowercase(), port),
            })))
        },
    ),
    Rule::flow(gateway!("_primary_resource_claims"), &[], |call| {
        Box::pin(async move { Some(Answer::result(of_first_profile(&call).await)) })
    }),
    Rule::plain(healer!("_adapter_claims"), &[], |_| {
        let args = json!([Object::argument("platform"), Object::argument("adapter")]);
        let claim = |method| later(Object::argument("self"), method, args.clone(), json!({}));
        Some(Answer::from(json!(Tuple {
            items: (
                claim("_adapter_credential_claim"),
                claim("_adapter_listener_claim")
            ),
        })))
    }),
    Rule::flow(healer!("_claim_secondary_platform"), &[], |call| {
        Box::pin(async move { Some(Answer::result(take(&call).await)) })
    }),
    Rule::flow(healer!("_disown_secondary_platform"), &[], |call| {
        Box::pin(async move {
            let own = own(&call);
            let disown = async {
                let profile = profile_of(&call);
                if let Some(apps) = of_profile(&own, OWNERS, &profile).await? {
                    apps.call::<Value>("discard", [app_of(&call)]).await?;
                }
                Ok(Value::Null)
            };
            Some(Answer::result(disown.await))
        })
    }),
    Rule::flow(healer!("_hold_secondary_claims"), &[], |call| {
        Box::pin(async move { Some(Answer::result(hold(&call).await)) })
    }),
    Rule::flow(healer!("_release_secondary_claims"), &[], |call| {
        Box::pin(async move { Some(Answer::result(release(&call).await)) })
    }),
    Rule::flow(healer!("_rescan_on_release"), &[], |call| {
        Box::pin(async move {
            let set = set_in(&own(&call), RESCANS).await;
            Some(Answer::result(set.map(|set| json!(set))))
        })
    }),
    Rule::flow(healer!("_held_claim_owners"), &[], |call| {
        Box::pin(async move { Some(Answer::result(held(&call).await)) })
    }),
    Rule::flow(healer!("_current_claim_owners"), &[], |call| {
        Box::pin(async move { Some(Answer::result(now(&call).await)) })
    }),
    Rule::flow(healer!("_external_claim_owners"), &[], |call| {
        Box::pin(async move { Some(Answer::result(of_others(&call).await)) })
    }),
    Rule::flow(healer!("_stage_or_defer_adapter"), &[], |call| {
        Box::pin(async move { Some(Answer::result(stage(&call).await)) })
    }),
];

/// The owner of each token and of each port.
#[derive(Default)]
struct Owners(Vec<(Value, Value)>);

impl Owners {
    fn of(dict: &Value) -> Self {
        Self(entries(dict))
    }

    fn set(&mut self, claim: Value, owner: Value) {
        match self.0.iter_mut().find(|(known, _)| *known == claim) {
            Some((_, known)) => *known = owner,
            None => self.0.push((claim, owner)),
        }
    }

    fn add(&mut self, others: Self) {
        for (claim, owner) in others.0 {
            self.set(claim, owner);
        }
    }

    fn has(&self, claim: &Value) -> bool {
        self.0.iter().any(|(known, _)| known == claim)
    }

    fn to_python(&self) -> Value {
        json!({"$map": self.0})
    }
}

/// The claims that are there. A bot can have a token, a port, both or nothing.
fn real(claims: &Value) -> impl Iterator<Item = &Value> {
    let claims = members(claims).into_iter().flatten();
    claims.filter(|claim| !claim.is_null())
}

async fn credential(call: &Call) -> Result<Value, HermesError> {
    let bot = Live::argument(call, "adapter");
    // Some apps can have more than one bot with the same token.
    let is_alone: Option<Value> = bot.known_field("credential_exclusive").await?;
    if is_alone == Some(json!(false)) {
        return Ok(Value::Null);
    }
    let print: Option<String> = Live::name(call, FINGERPRINT).call("", [bot]).await?;
    let claim = |print| Tuple {
        items: (Object::argument("platform"), print),
    };
    Ok(json!(print.map(claim)))
}

/// What the first profile has, also for its bots that wait for their next try.
async fn of_first_profile(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let owner = json!(Object::argument("active"));
    let mut owners = Owners::default();
    let bots = own.part(BOTS).await?;
    for app in keys(&bots).await? {
        let bot = bots.part_of("__getitem__", [&app]).await?;
        let is_alone: Option<Value> = bot.known_field("credential_exclusive").await?;
        if is_alone != Some(json!(false)) {
            let print: Option<String> = own.call("_adapter_credential_fingerprint", [&bot]).await?;
            if let Some(print) = print {
                owners.set(
                    json!(Tuple {
                        items: (&app, print)
                    }),
                    owner.clone(),
                );
            }
        }
        let port: Value = own
            .call("_adapter_listener_claim", json!([app, bot]))
            .await?;
        if !port.is_null() {
            owners.set(port, owner.clone());
        }
    }
    let Some(waiting) = own.child(WAITING).await? else {
        return Ok(owners.to_python());
    };
    for app in keys(&waiting).await? {
        let entry = waiting.part_of("__getitem__", [&app]).await?;
        for name in ["credential_claim", "listener_claim"] {
            let claim: Value = entry.call("get", [name]).await?;
            if claim["$tuple"].is_array() {
                owners.set(claim, owner.clone());
            }
        }
    }
    Ok(owners.to_python())
}

/// Gives a bot to a profile, unless another profile has its token or its port.
async fn take(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let given = Object::argument;
    let (profile, app) = (profile_of(call), app_of(call));
    let args = json!([app, given("adapter")]);
    let claims: Value = own.call("_adapter_claims", args).await?;
    let [credential, port] = members(&claims).map_or(&[][..], Vec::as_slice) else {
        return Err(HermesError::new(
            "builtins:ValueError",
            "two claims are needed",
        ));
    };
    let owners = Owners::of(&call.get("claimed").unwrap_or_default());
    let owner = owners.0.iter().find(|(claim, _)| claim == credential);
    let mut origins = json!({"owner_origin": null, "incoming_origin": null});
    if let Some((_, owner)) = owner.filter(|(_, owner)| *owner != json!("")) {
        let args = json!([owner, profile, given("profile_home"), app, given("adapter")]);
        let places: Tuple<(Value, Value)> = own.call("_duplicate_credential_origins", args).await?;
        let (owner, incoming) = places.items;
        origins = json!({"owner_origin": owner, "incoming_origin": incoming});
    }
    let refuse = "_refuse_duplicate_claim";
    let args = json!([credential, given("claimed"), profile, app, "credential"]);
    let Truth(is_refused) = own.call_named(refuse, args, origins).await?;
    if is_refused {
        return Ok(Value::Null);
    }
    let args = json!([port, given("claimed"), profile, app, "listener"]);
    let Truth(is_refused) = own.call(refuse, args).await?;
    if is_refused {
        return Ok(Value::Null);
    }
    // From now on the bot belongs to the profile, with or without a connection. The timed jobs read this in another
    // thread.
    let owners = dict_in(&own, OWNERS).await?;
    let apps = json!([profile, made("builtins:set", json!([]))]);
    let apps = owners.part_of("setdefault", apps).await?;
    apps.call::<Value>("add", [app]).await?;
    Ok(claims)
}

fn key(call: &Call) -> Value {
    json!(Tuple {
        items: (profile_of(call), app_of(call)),
    })
}

/// Holds the token and the port of a bot that has no connection now, so no other profile takes them. A task gives them
/// back when it ends, and a bot when somebody says so. An old owner never gives back what a new one holds.
async fn hold(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let held = dict_in(&own, HELD).await?;
    let (key, owner) = (key(call), Live::argument(call, "owner"));
    let before: Option<Tuple<(Value, Value)>> = held.call("get", [&key]).await?;
    let entry = Tuple {
        items: (&owner, Object::argument("claims")),
    };
    held.call::<Value>("__setitem__", json!([key, entry]))
        .await?;
    let known: Value = call.get("owner").unwrap_or_default();
    let is_new = before.is_none_or(|before| before.items.0 != known);
    if is_new && owner.is_one_of(&["asyncio:Future"]).await? {
        let release = part_of(&own, "_release_secondary_claims");
        let release = json!([release, profile_of(call), app_of(call)]);
        owner
            .call::<Value>("add_done_callback", [made("functools:partial", release)])
            .await?;
    }
    Ok(Value::Null)
}

async fn release(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let (this, owner): (_, Value) = (key(call), call.get("owner").unwrap_or_default());
    let mut free = Vec::new();
    let held = read(&own, HELD).await?;
    let mut held = held.into_iter();
    if held.any(|(key, entry)| key == this && part(&entry, 0) == &owner) {
        own.call::<Value>(&format!("{HELD}.__delitem__"), [&this])
            .await?;
        free.push(this);
    }
    // The profile can be gone already.
    let ending = read(&own, ENDING).await?.into_iter();
    for (number, entry) in ending.filter(|(_, entry)| part(entry, 0) == &owner) {
        own.call::<Value>(&format!("{ENDING}.__delitem__"), [number])
            .await?;
        free.push(part(&entry, 1).clone());
    }
    for key in free {
        let rescans = own.part("_rescan_on_release").await?;
        let Truth(waits) = rescans.call("__contains__", [&key]).await?;
        if waits {
            rescans.call::<Value>("discard", [&key]).await?;
            let args = json!([part(&key, 0), "claim-released"]);
            own.call::<Value>("_schedule_platform_reconcile", args)
                .await?;
        }
    }
    Ok(Value::Null)
}

/// A thing in a tuple.
fn part(tuple: &Value, place: usize) -> &Value {
    members(tuple)
        .and_then(|items| items.get(place))
        .unwrap_or(&Value::Null)
}

async fn held(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let without: Value = call.get("exclude").unwrap_or_default();
    let mut owners = Owners::default();
    let mut add = |key: &Value, claims: &Value| {
        if *key != without {
            for claim in real(claims) {
                owners.set(claim.clone(), part(key, 0).clone());
            }
        }
    };
    for (key, entry) in read(&own, HELD).await? {
        add(&key, part(&entry, 1));
    }
    for (_, entry) in read(&own, ENDING).await? {
        add(part(&entry, 1), part(&entry, 2));
    }
    Ok(owners.to_python())
}

/// The owners at this moment. A list from before an `await` can be wrong.
async fn now(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let first = first_profile(&own).await?;
    let without = [Object::argument("exclude")];
    let mut owners = Owners::of(&own.call("_held_claim_owners", without).await?);
    owners.add(Owners::of(
        &own.call("_live_resource_claims", [first]).await?,
    ));
    Ok(owners.to_python())
}

/// The owners without the bots that this start brought itself.
async fn of_others(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let this = key(call);
    let ending = read(&own, ENDING).await?;
    let is_ending = ending.iter().any(|(_, entry)| part(entry, 1) == &this);
    let mine = if is_ending { this } else { Value::Null };
    let list = if is_running(&own).await? {
        "_current_claim_owners"
    } else {
        "_held_claim_owners"
    };
    let owners: Value = own.call(list, [&mine]).await?;
    let started: Value = call.get("staged_owners").unwrap_or_default();
    let started = members(&started).cloned().unwrap_or_default();
    if started.is_empty() {
        return Ok(owners);
    }
    let held = read(&own, HELD).await?;
    let is_new = |key: &Value, entry: &Value| {
        started.contains(&part(entry, 0)["$ref"]) && (mine.is_null() || *key != mine)
    };
    let new = held.iter().filter(|(key, entry)| is_new(key, entry));
    let new: Vec<_> = new.flat_map(|(_, entry)| real(part(entry, 1))).collect();
    let mut owners = Owners::of(&owners);
    owners.0.retain(|(claim, _)| !new.contains(&claim));
    Ok(owners.to_python())
}

/// Puts a bot into this round of the start, or into a later one when a bot of this round has the same token or port.
async fn stage(call: &Call) -> Result<bool, HermesError> {
    let own = own(call);
    let (item, batch) = (
        Live::argument(call, "candidate"),
        Live::argument(call, "batch"),
    );
    let field = |name| part_of(&item, name);
    let profile: String = item.field("profile_name").await?;
    let app: Value = item.field("platform").await?;
    let claims: Value = own
        .call("_adapter_claims", json!([app, field("adapter")]))
        .await?;
    item.set("claims", &claims).await?;
    let mut owners = Owners::of(&call.get("claimed").unwrap_or_default());
    let args = json!([profile, app, part_of(&batch, "staged_owners")]);
    let others: Value = own.call("_external_claim_owners", args).await?;
    owners.add(Owners::of(&others));
    let take = async || {
        let args = json!([
            profile,
            field("profile_home"),
            app,
            field("adapter"),
            owners.to_python()
        ]);
        own.call::<Value>("_claim_secondary_platform", args).await
    };
    if real(&claims).any(|claim| owners.has(claim)) {
        // This writes the refusal to the log and to the state of the bot.
        take().await?;
        return Ok(false);
    }
    let Truth(must_wait) = batch
        .call("has_pending_conflict", [field("wave_keys")])
        .await?;
    if must_wait {
        batch.call::<Value>("defer", [&item]).await?;
        return Ok(true);
    }
    let claims = take().await?;
    if claims.is_null() {
        return Ok(false);
    }
    item.set("claims", &claims).await?;
    let args = json!([field("adapter"), profile, app]);
    own.call::<Value>("_configure_profile_adapter", args)
        .await?;
    let args = json!([profile, app, field("adapter"), claims]);
    own.call::<Value>("_hold_secondary_claims", args).await?;
    batch.call::<Value>("stage", [&item]).await?;
    Ok(true)
}
