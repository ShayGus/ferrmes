//! Where a plugin may write: only to a chat of its own profile, and only if that chat may use the gateway.

use serde_json::{Value, json};

use super::super::tools::attributes;
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
        steps::member,
    },
    busy::made,
    python::{repr, str_of},
    rules::{
        Rule,
        live::Live,
        values::{Object, Tuple, is_true},
    },
};

const AUTHORITY: &str = "gateway.session_authorities:authority_for_home";
const HOME_KEY: &str = "hermes_constants:hermes_home_key";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._plugin_injection_authorized",
        |call, plugin_id: Value, target: Value| async {
            let run = Live::argument(call, "self");
            let [plugin, target] = [&plugin_id, &target].map(str_of);
            let named = json!({"allow_adapter_delegation": false});
            let source = [Object::argument("source")];
            let may = run.call_named("_is_user_authorized_for_source", source, named);
            let Ok(may) = except(may.await)? else {
                tracing::warn!(
                    "Plugin message injection authorization check failed: plugin={plugin} {target}"
                );
                return Ok(Value::from(false));
            };
            if !is_true(&may) {
                tracing::warn!(
                    "Plugin message injection denied by current gateway authorization: plugin={plugin} {target}"
                );
            }
            Ok(may)
        }
    ),
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._plugin_session_key_admissible",
        |call, plugin_home: Value, plugin_id: Value| async {
            let run = Live::argument(call, "self");
            let key = Object::argument("session_key");
            let entry = run
                .make("session_store.lookup_by_session_key", [&key])
                .await?;
            let Some(entry) = entry else {
                return Ok(true);
            };
            if entry.child("origin").await?.is_none() {
                return Ok(true);
            }
            let named = json!({"plugin_home": plugin_home, "plugin_id": plugin_id});
            let source = restored(&run, &entry).await?;
            if member(&source, "platform").await? == "local" {
                let find = "_plugin_local_session";
                let live = run.make_named(find, (source, key), named).await?;
                return Ok(live.is_some());
            }
            let owned = "_plugin_messaging_session_owned";
            Ok(is_true(&run.call_named(owned, [key], named).await?))
        }
    ),
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._plugin_messaging_session_owned",
        |call, session_key: Value, plugin_home: Value, plugin_id: Value| async {
            if plugin_home.is_null() {
                return Ok(true);
            }
            let run = Live::argument(call, "self");
            let profile = "_served_profile_for_home";
            let profile: Value = run.call(profile, [plugin_home]).await?;
            let mut owner = profile.clone();
            if !profile.is_null() && has_many_profiles(&run).await? {
                let read = "session_keys:profile_from_session_key";
                owner = run.function(read, [&session_key]).await?;
            }
            if !profile.is_null() && owner == profile {
                return Ok(true);
            }
            let [plugin, key, owner, profile] =
                [&plugin_id, &session_key, &owner, &profile].map(str_of);
            tracing::warn!(
                "Plugin message injection refused: plugin={plugin} session={key} belongs to profile {owner}, not the \
                 plugin's profile {profile}"
            );
            Ok(false)
        }
    ),
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._plugin_local_session",
        |call, session_key: Value, plugin_home: Value, plugin_id: Value| async {
            let run = Live::argument(call, "self");
            let owner = if plugin_home.is_null() {
                None
            } else {
                run.made_by(AUTHORITY, (&run, &plugin_home)).await?
            };
            let live = match owner {
                Some(owner) => {
                    let chat = Object::argument("source.chat_id");
                    owner.make("sessions.get", [chat]).await?
                }
                None => None,
            };
            if let Some(live) = live
                && live.field::<Value>("route").await? == session_key
            {
                return Ok(Some(live));
            }
            let [plugin, key, home] = [&plugin_id, &session_key, &plugin_home].map(str_of);
            tracing::warn!(
                "Plugin message injection refused: plugin={plugin} session={key} is not a live local session of the \
                 plugin's profile home {home}"
            );
            Ok(None)
        }
    ),
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._served_profile_for_home",
        |call, home: Value| async {
            if home.is_null() {
                return Ok(Value::Null);
            }
            let run = Live::argument(call, "self");
            let key: Value = run.function(HOME_KEY, [home]).await?;
            let config = run.child("config").await?;
            let many = match &config {
                Some(config) => config.is_on("multiplex_profiles").await?,
                None => false,
            };
            if many {
                let served = "gateway.run:_multiplex_profile_homes";
                let served = run.function::<Vec<Tuple<(Value, Value)>>>(served, [config]);
                let Ok(served) = except(served.await)? else {
                    tracing::warn!("Plugin message injection: served-profile set unavailable");
                    return Ok(Value::Null);
                };
                for Tuple {
                    items: (name, home),
                } in served
                {
                    if run.function::<Value>(HOME_KEY, [home]).await? == key {
                        return Ok(name);
                    }
                }
                return Ok(Value::Null);
            }
            let home = "hermes_constants:get_routing_process_hermes_home";
            let home: Value = run.function(home, ()).await?;
            if run.function::<Value>(HOME_KEY, [home]).await? != key {
                return Ok(Value::Null);
            }
            let name: Option<Value> = run.known_field("_primary_profile_name").await?;
            match name.filter(is_true) {
                Some(name) => Ok(name),
                None => run.call("_active_profile_name", ()).await,
            }
        }
    ),
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._plugin_origin_source",
        |call, plugin_home: Value, plugin_id: Value| async {
            let run = Live::argument(call, "self");
            let found = Box::pin(source_of(&run, &plugin_home)).await?;
            found.map_or_else(
                |why| {
                    let plugin = str_of(&plugin_id);
                    tracing::warn!("Plugin message injection refused: plugin={plugin} {why}");
                    Ok(None)
                },
                |source| Ok(Some(source)),
            )
        }
    ),
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._plugin_origin_admissible",
        |call, plugin_home: Value, plugin_id: Value| async {
            let run = Live::argument(call, "self");
            let source = run.given("source");
            let owner = if plugin_home.is_null() {
                None
            } else {
                run.made_by(AUTHORITY, (&run, plugin_home)).await?
            };
            let Some(owner) = owner else {
                return Ok(true);
            };
            let key: Value = run.call("_session_key_for_source", [&source]).await?;
            let entry = run
                .make("session_store.lookup_by_session_key", [key])
                .await?;
            if let Some(entry) = entry {
                let route = "gateway.session_automation:committed_route_envelope";
                if run.made_by(route, (owner, entry)).await?.is_some() {
                    return Ok(true);
                }
            }
            let app = member(&source, "platform").await?;
            let chat = str_of(&source.field("chat_id").await?);
            let plugin = str_of(&plugin_id);
            tracing::warn!(
                "Plugin message injection refused: plugin={plugin} origin={app}/{chat} has no human message admitted \
                 yet; a plugin can continue a chat, not open one"
            );
            Ok(false)
        }
    ),
];

/// `getattr(getattr(run, "config", None), "multiplex_profiles", False) is True`.
pub(super) async fn has_many_profiles(run: &Live<'_>) -> Done<bool> {
    let Some(config) = run.child("config").await? else {
        return Ok(false);
    };
    let [many] = attributes(&config, ["multiplex_profiles"]).await?;
    Ok(many == true)
}

/// The person and the chat of a stored conversation, as a new object.
pub(super) async fn restored<'a>(run: &Live<'a>, entry: &Live<'a>) -> Done<Live<'a>> {
    let source = run.make("_restored_source", [entry]).await?;
    let copy = "gateway.session_identity:replace_source";
    must(run.made_by(copy, [source]).await?)
}

/// The chat that a plugin names, or the reason why the plugin may not write there.
async fn source_of<'a>(run: &Live<'a>, home: &Value) -> Done<Result<Live<'a>, String>> {
    let profile: Value = run.call("_served_profile_for_home", [home]).await?;
    if profile.is_null() {
        let home = str_of(home);
        return Ok(Err(format!(
            "its profile home {home} is not served by this gateway"
        )));
    }
    let name = str_of(&profile);
    let fields: Value = run
        .function("builtins:dict", [Object::argument("origin")])
        .await?;
    let mut fields = Dictionary::or_empty(Some(&fields));
    let asked = fields.take("profile");
    if is_true(&asked) && asked != profile {
        let asked = repr(&asked);
        return Ok(Err(format!(
            "origin names profile {asked}; plugins may only start sessions in their own profile ({name})"
        )));
    }
    let read = run.made_by("gateway.session:SessionSource.from_dict", [json!(fields)]);
    let source = match read.await {
        Err(error) => {
            let classes = [
                "builtins:KeyError",
                "builtins:TypeError",
                "builtins:ValueError",
            ];
            if !is_a(run, &error, &classes).await? {
                return Err(error);
            }
            return Ok(Err(format!("invalid origin ({})", error.text())));
        }
        source => must(source?)?,
    };
    let app = member(&source, "platform").await?;
    let chat = str_of(&source.field("chat_id").await?);
    let adapters = run.part_of("_adapters_for_profile", [&profile]).await?;
    let platform = made("builtins:getattr", &(&source, "platform"));
    let Some(adapter) = adapters.make("get", [platform]).await? else {
        return Ok(Err(format!(
            "no connected {app} adapter for profile {name}"
        )));
    };
    // The same mark as on a message of a person, so the gateway finds the same bot and the same profile.
    source
        .set("_transport_adapter_ref", made("weakref:ref", &[adapter]))
        .await?;
    let Some(identity) = run.make("_canonicalize", [&source]).await? else {
        return Ok(Err(format!(
            "origin {app}/{chat} does not resolve to a served profile"
        )));
    };
    let runs_in: Value = identity.field("runtime_profile").await?;
    if runs_in != profile {
        let runs_in = str_of(&runs_in);
        return Ok(Err(format!(
            "origin {app}/{chat} routes to profile {runs_in}, not the plugin's profile {name}"
        )));
    }
    Ok(Ok(source))
}
