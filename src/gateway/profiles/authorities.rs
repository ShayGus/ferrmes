//! The owner of the chats of each profile. A gateway with more than one profile has one owner for each home, and code
//! that works for a profile finds only the owner of that profile.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::http::{Halt, all_of, ask, finish, later, made, or_python, part_of};
use crate::gateway::{
    python::str_of,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

macro_rules! registry {
    ($name:literal) => {
        concat!("gateway.session_authorities:SessionAuthorities.", $name)
    };
}
macro_rules! module {
    ($name:literal) => {
        concat!("gateway.session_authorities:", $name)
    };
}
const OWNERS: &str = "_by_key";
const LAUNCH: &str = "launch_key";
const HAS_MORE: &str = "multiplexed";
/// The home that the code works for. There is none outside the work for a profile.
const SCOPE: &str = ":get_hermes_home_override()";

pub(super) const RULES: &[Rule] = &[
    Rule::flow(registry!("add"), &[], |call| {
        Box::pin(async move { Some(Answer::result(add(&call).await)) })
    }),
    Rule::flow(registry!("replace"), &[], |call| {
        Box::pin(async move { Some(Answer::result(replace(&call).await)) })
    }),
    Rule::flow(registry!("remove"), &[LAUNCH], |call| {
        Box::pin(async move { finish(remove(&call).await) })
    }),
    Rule::flow(registry!("_end_start"), &[], |call| {
        Box::pin(async move {
            let key = json!([Object::argument("key"), null]);
            let start = Live::argument(&call, "self")
                .make("_starting.pop", key)
                .await;
            Some(Answer::result(match start {
                Ok(Some(start)) => start.call::<Value>("set", ()).await,
                Ok(None) => Ok(Value::Null),
                Err(error) => Err(error),
            }))
        })
    }),
    Rule::flow(registry!("starting"), &[], |call| {
        Box::pin(async move { Some(Answer::result(starting(&call).await)) })
    }),
    Rule::plain(registry!("starting_homes"), &[], |_| {
        Some(made("builtins:list", json!([own("_starting")])).into())
    }),
    Rule::flow(registry!("profile_name"), &[LAUNCH], |call| {
        Box::pin(async move { finish(profile_name(&call).await) })
    }),
    Rule::plain(registry!("__len__"), &[], |_| {
        Some(made("builtins:len", json!([built()])).into())
    }),
    Rule::plain(registry!("__iter__"), &[], |_| {
        Some(made("builtins:iter", json!([built()])).into())
    }),
    Rule::plain(registry!("__contains__"), &[], |_| {
        let has = later(
            own(OWNERS),
            "__contains__",
            json!([key_of("home")]),
            json!({}),
        );
        Some(has.into())
    }),
    Rule::plain(registry!("launch"), &[LAUNCH], |call| {
        Some(of_key(&call.need(LAUNCH)?).into())
    }),
    Rule::plain(registry!("for_home"), &[], |_| {
        Some(owner_of(&key_of("home")).into())
    }),
    Rule::flow(registry!("require"), &[], |call| {
        Box::pin(async move {
            let owner = Live::argument(&call, "self");
            let owner = owner.make("for_home", [Object::argument("home")]).await;
            Some(Answer::result(match owner {
                Ok(None) => Err(refused("profile_mismatch")),
                owner => owner.map(|owner| json!(owner)),
            }))
        })
    }),
    Rule::plain(registry!("active"), &[HAS_MORE, LAUNCH, SCOPE], |call| {
        let Truth(has_more) = call.need(HAS_MORE)?;
        // Without a scope it is the start, the end or a watcher of the gateway. The work for a profile that this gateway
        // does not serve has no owner, and it never gets the one of the first profile.
        if !has_more || call.need::<Value>(SCOPE)?.is_null() {
            return Some(of_key(&call.need(LAUNCH)?).into());
        }
        let home = made("gateway.session_authorities:get_hermes_home", json!([]));
        let key = made("gateway.session_authorities:hermes_home_key", json!([home]));
        Some(owner_of(&key).into())
    }),
    Rule::flow(registry!("serving"), &[], |call| {
        Box::pin(async move { Some(Answer::result(serving(&call).await)) })
    }),
    Rule::flow(registry!("served_profiles"), &[], |call| {
        Box::pin(async move {
            let ids = served_ids(&call).await;
            let shown = |id: Value| json!({"profile_id": id, "home": id});
            Some(Answer::result(ids.map(|ids| {
                Value::from(ids.into_iter().map(shown).collect::<Vec<_>>())
            })))
        })
    }),
    Rule::flow(registry!("profile_ids"), &[], |call| {
        Box::pin(async move {
            let ids = served_ids(&call).await;
            Some(Answer::result(
                ids.map(|ids| made("builtins:frozenset", json!([ids]))),
            ))
        })
    }),
    Rule::flow(module!("local_bots"), &[], |call| {
        Box::pin(async move { Some(Answer::result(bots(&call).await)) })
    }),
    Rule::flow(module!("served_profile_name"), &[], |call| {
        Box::pin(async move {
            let name = "hermes_constants:profile_name_for_home";
            let name = ask::<Option<String>>(&call, name, json!([Object::argument("home")]));
            Some(Answer::result(name.await.map(|name| {
                let name = name.filter(|name| !name.is_empty());
                name.unwrap_or_else(|| "default".to_owned())
            })))
        })
    }),
    Rule::flow(module!("authority_for_home"), &[], |call| {
        Box::pin(async move {
            let owner = owner_of_home(&call).await;
            Some(Answer::result(owner.map(|owner| json!(owner))))
        })
    }),
    Rule::plain(module!("authority_for_profile_id"), &[], |_| {
        let home = made("pathlib:Path", json!([Object::argument("profile_id")]));
        let args = json!([Object::argument("runner"), home]);
        Some(made(module!("authority_for_home"), args).into())
    }),
    Rule::flow(module!("active_authority"), &[], |call| {
        Box::pin(async move {
            let owner = active(&call).await;
            Some(Answer::result(owner.map(|owner| json!(owner))))
        })
    }),
    Rule::flow(module!("require_active_authority"), &[], |call| {
        Box::pin(async move { Some(Answer::result(must_be_active(&call).await)) })
    }),
    Rule::flow(module!("all_authorities"), &[], |call| {
        Box::pin(async move { Some(Answer::result(all(&call).await)) })
    }),
    Rule::flow(module!("serving_authorities"), &[], |call| {
        Box::pin(async move { Some(Answer::result(all_serving(&call).await)) })
    }),
    Rule::flow(module!("require_serving"), &[], |call| {
        Box::pin(async move {
            let owner = Live::argument(&call, "authority");
            let is_retired = owner.known_field::<Truth>("retired").await;
            Some(Answer::result(match is_retired {
                Ok(Some(Truth(true))) => Err(refused("runtime_retired")),
                Ok(_) => Ok(Value::Null),
                Err(error) => Err(error),
            }))
        })
    }),
    Rule::flow(module!("admission_owner"), &[], |call| {
        Box::pin(async move { Some(Answer::result(first_chat(&call).await)) })
    }),
    Rule::flow(module!("holds_admission"), &[], |call| {
        Box::pin(async move { finish(has_work(&call).await) })
    }),
    Rule::flow(module!("_prepare_owner_scope"), &[], |call| {
        Box::pin(async move { Some(Answer::result(prepare_scope(&call).await)) })
    }),
    Rule::flow(module!("owner_scope"), &[], |call| {
        Box::pin(async move { Some(Answer::result(scope(&call).await)) })
    }),
];

fn refused(reason: &str) -> HermesError {
    super::http::refusal(reason, None, None)
}

/// A field of the registry.
fn own(field: &str) -> Value {
    part_of(Object::argument("self"), field)
}

/// The owner with this key, or nothing.
fn owner_of(key: &Value) -> Value {
    later(own(OWNERS), "get", json!([key]), json!({}))
}

/// The key of the home in an argument. Two paths to the same folder have one key.
fn key_of(name: &str) -> Value {
    made(
        "gateway.session_authorities:hermes_home_key",
        json!([Object::argument(name)]),
    )
}

fn of_key(key: &Value) -> Value {
    made("operator:getitem", json!([own(OWNERS), key]))
}

/// The owners that exist. The place of an owner that still starts is empty.
fn built() -> Value {
    let is_there = json!([Object::name("operator:is_not"), null]);
    let is_there = made("functools:partial", is_there);
    let all = later(own(OWNERS), "values", json!([]), json!({}));
    let all = made("builtins:list", json!([all]));
    made(
        "builtins:list",
        json!([made("builtins:filter", json!([is_there, all]))]),
    )
}

async fn key(call: &Call, home: Value) -> Result<String, HermesError> {
    ask(
        call,
        "gateway.session_authorities:hermes_home_key",
        json!([home]),
    )
    .await
}

async fn add(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    let home = Object::argument("home");
    let key = key(call, json!(home)).await?;
    if own.call("_by_key.__contains__", [&key]).await? {
        let home = str_of(&ask(call, "builtins:str", json!([home])).await?);
        let text = format!("duplicate session authority for {home}");
        return Err(HermesError::new("builtins:RuntimeError", text));
    }
    let owner = Object::argument("authority");
    own.call::<Value>("_by_key.__setitem__", json!([key, owner]))
        .await?;
    own.call::<Value>("_names.__setitem__", json!([key, Object::argument("name")]))
        .await?;
    if Live::optional(call, "authority").is_none() {
        let start = made("asyncio:Event", json!([]));
        own.call::<Value>("_starting.__setitem__", json!([key, start]))
            .await?;
    }
    let launch: String = own.field(LAUNCH).await?;
    if key != launch {
        own.set(HAS_MORE, true).await?;
    }
    Ok(Value::Null)
}

async fn replace(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    let home = Object::argument("home");
    let key = key(call, json!(home)).await?;
    let is_known: bool = own.call("_by_key.__contains__", [&key]).await?;
    if !is_known || own.make("_by_key.get", [&key]).await?.is_some() {
        let home = str_of(&ask(call, "builtins:str", json!([home])).await?);
        let text = format!("no reserved session authority slot for {home}");
        return Err(HermesError::new("builtins:RuntimeError", text));
    }
    let owner = json!([key, Object::argument("authority")]);
    own.call::<Value>("_by_key.__setitem__", owner).await?;
    own.call("_end_start", [key]).await
}

/// Takes a profile out: its start failed, or a person removed it. The first profile always stays.
async fn remove(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let key = key(call, json!(Object::argument("home"))).await?;
    let launch: String = or_python(call.need(LAUNCH))?;
    if key == launch {
        let text = "the launch session authority cannot be removed";
        return Err(HermesError::new("builtins:RuntimeError", text).into());
    }
    let nothing = json!([key, null]);
    own.call::<Value>("_names.pop", &nothing).await?;
    own.call::<Value>("_end_start", [&key]).await?;
    Ok(json!(own.make("_by_key.pop", nothing).await?))
}

/// The place of a profile whose owner still starts, with the event that tells its end.
async fn starting(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    let keys: Vec<String> = ask(call, "builtins:list", json!([part_of(&own, "_starting")])).await?;
    for key in keys {
        let start = own.make("_starting.get", [&key]).await?;
        let home = made("pathlib:Path", json!([key]));
        let is_it = "hermes_cli.profiles:profile_matches_home";
        let args = json!([Object::argument("profile"), home]);
        let Truth(is_it) = ask(call, is_it, args).await?;
        if let (true, Some(start)) = (is_it, start) {
            return Ok(made("builtins:tuple", json!([[key, start]])));
        }
    }
    Ok(Value::Null)
}

/// The name of the profile of an owner. The first profile has none: its chats have names from the time of one profile.
async fn profile_name(call: &Call) -> Result<Value, Halt> {
    let id = part_of(Object::argument("authority"), "profile_id");
    let key = key(call, id).await?;
    let launch: String = or_python(call.need(LAUNCH))?;
    if key == launch {
        return Ok(Value::Null);
    }
    let own = Live::argument(call, "self");
    Ok(own.call("_names.get", [key]).await?)
}

/// `getattr(object, field, None)` for each object of a list.
fn fields_of(list: impl serde::Serialize, field: &str) -> Value {
    let name = made("itertools:repeat", json!([field]));
    let nothing = made("itertools:repeat", json!([null]));
    let get = json!([Object::name("builtins:getattr"), list, name, nothing]);
    made("builtins:list", json!([made("builtins:map", get)]))
}

/// The owners in a list that take new work.
fn not_retiring(list: &Live<'_>) -> Value {
    let is_ending = json!([Object::name("operator:not_"), fields_of(list, "retiring")]);
    let args = json!([list, made("builtins:map", is_ending)]);
    made("builtins:list", json!([made("itertools:compress", args)]))
}

async fn serving(call: &Call) -> Result<Value, HermesError> {
    let list = Live::name(call, "builtins:list")
        .part_of("", [built()])
        .await?;
    Ok(not_retiring(&list))
}

async fn served_ids(call: &Call) -> Result<Vec<Value>, HermesError> {
    let list = later(Object::argument("self"), "serving", json!([]), json!({}));
    ask(
        call,
        "builtins:list",
        json!([fields_of(list, "profile_id")]),
    )
    .await
}

/// The registry of the gateway. The gateway of a test does not always have one.
async fn registry_of(call: &Call) -> Result<Option<Live<'_>>, HermesError> {
    Live::argument(call, "runner")
        .child("session_authorities")
        .await
}

/// The one owner of a gateway without a registry.
async fn single(call: &Call) -> Result<Option<Live<'_>>, HermesError> {
    Live::argument(call, "runner")
        .child("session_authority")
        .await
}

/// The bots of this computer. A client finds a bot by its name, so a name that two homes have, or that is not the real
/// name of its home, has a problem.
async fn bots(call: &Call) -> Result<Value, HermesError> {
    let canonical =
        async |id: &Value| ask::<String>(call, module!("served_profile_name"), json!([id])).await;
    let mut found: Vec<(String, String, Live<'_>, Value)> = Vec::new();
    if let Some(registry) = registry_of(call).await? {
        let owners = later(&registry, "_by_key.values", json!([]), json!({}));
        let owners = Live::name(call, "builtins:list")
            .part_of("", [owners])
            .await?;
        for place in 0..owners.length().await? {
            let Some(owner) = owners.item(place).await? else {
                continue;
            };
            let id: Value = owner.field("profile_id").await?;
            let real = canonical(&id).await?;
            let name: Option<String> = registry.call("profile_name", [&owner]).await?;
            let name = name.filter(|name| !name.is_empty());
            found.push((name.unwrap_or_else(|| real.clone()), real, owner, id));
        }
    } else if let Some(owner) = single(call).await? {
        let id: Value = owner.field("profile_id").await?;
        let real = canonical(&id).await?;
        found.push((real.clone(), real, owner, id));
    }
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for (name, ..) in &found {
        *counts.entry(name).or_default() += 1;
    }
    let bots = found.iter().map(|(name, real, owner, id)| {
        let problem = if counts.get(name.as_str()).is_some_and(|count| *count > 1) {
            Some("two served homes answer to that name")
        } else {
            (name != real).then_some("a linked profile home is not supported yet")
        };
        let is_ending = json!([owner, "retiring", false]);
        let is_ending = made(
            "builtins:bool",
            json!([made("builtins:getattr", is_ending)]),
        );
        let home = made("pathlib:Path", json!([id]));
        made(
            module!("LocalBot"),
            json!([name, home, owner, problem, is_ending]),
        )
    });
    Ok(bots.collect())
}

async fn owner_of_home(call: &Call) -> Result<Option<Live<'_>>, HermesError> {
    let home = Object::argument("home");
    if let Some(registry) = registry_of(call).await? {
        return registry.make("for_home", [home]).await;
    }
    let Some(owner) = single(call).await? else {
        return Ok(None);
    };
    let find = "gateway.session_persistence:authority_persistence";
    let Some(store) = owner.made_by(find, [&owner]).await? else {
        return Ok(None);
    };
    let home = later(
        made("pathlib:Path", json!([home])),
        "resolve",
        json!([]),
        json!({}),
    );
    let same = json!([part_of(store, "scope.profile_dir"), home]);
    let Truth(is_it) = ask(call, "operator:eq", same).await?;
    Ok(is_it.then_some(owner))
}

async fn active(call: &Call) -> Result<Option<Live<'_>>, HermesError> {
    match registry_of(call).await? {
        Some(registry) => registry.make("active", ()).await,
        None => single(call).await,
    }
}

/// The owner of the profile that the code works for. A profile that still starts refuses for now, and any other one for
/// good. The storage of the caller must be the one of this owner.
async fn must_be_active(call: &Call) -> Result<Value, HermesError> {
    let runner = Object::argument("runner");
    let owner = Live::name(call, module!("active_authority"));
    let owner = owner.make("", [&runner]).await?;
    let Some(owner) = owner else {
        let refuse = "gateway.run_runtime:refuse_parked_scope";
        ask::<Value>(call, refuse, json!([runner])).await?;
        return Err(refused("profile_mismatch"));
    };
    if let Some(store) = Live::optional(call, "store") {
        let store = store.make("", ()).await?;
        let is_its = json!([store, part_of(&owner, "persistence")]);
        if !ask(call, "operator:is_", is_its).await? {
            return Err(refused("profile_mismatch"));
        }
    }
    Ok(json!(owner))
}

async fn all(call: &Call) -> Result<Value, HermesError> {
    if let Some(registry) = registry_of(call).await? {
        return Ok(made("builtins:list", json!([registry])));
    }
    let owner = single(call).await?;
    Ok(json!(owner.into_iter().collect::<Vec<_>>()))
}

async fn all_serving(call: &Call) -> Result<Value, HermesError> {
    if let Some(registry) = registry_of(call).await? {
        return Ok(json!(registry.make("serving", ()).await?));
    }
    let Some(owner) = single(call).await? else {
        return Ok(json!([]));
    };
    let is_ending: Option<Truth> = owner.known_field("retiring").await?;
    let is_ending = is_ending.is_some_and(|Truth(is)| is);
    Ok(if is_ending { json!([]) } else { json!([owner]) })
}

/// The chat under whose id the waiting work of this chat is saved: the first one before Hermes made it shorter, or
/// before a person started it again.
async fn first_chat(call: &Call) -> Result<Value, HermesError> {
    let owner = Live::argument(call, "authority");
    let id: Value = owner
        .call("logical_owner", [Object::argument("session_id")])
        .await?;
    if !crate::gateway::python::is_true(&id) {
        return Ok(id);
    }
    let find = "gateway.session_persistence:authority_persistence";
    let store = Live::name(call, find).part_of("", [owner]).await?;
    store.call("bindings.lineage_owner", [id]).await
}

/// Whether work for the chat waits in the storage. A profile that ends and cannot answer counts as yes, so that no turn
/// runs two times.
async fn has_work(call: &Call) -> Result<Value, Halt> {
    let owner = Live::argument(call, "authority");
    let chat = Object::argument("session_id");
    let find = "gateway.session_persistence:authority_persistence";
    let work = async {
        let first = made(module!("admission_owner"), json!([owner, chat]));
        let chats = made("builtins:tuple", json!([[chat, first]]));
        let store = Live::name(call, find).part_of("", [&owner]).await?;
        store
            .call_named::<Value>("admissions.has_pending", (), json!({"session_ids": chats}))
            .await
    };
    let error = match work.await {
        Err(error) if !error.is_cancel() => error,
        has_work => return Ok(has_work?),
    };
    let is_ending: Option<Truth> = owner.known_field("retiring").await?;
    if !is_ending.is_some_and(|Truth(is)| is) {
        return Err(error.into());
    }
    let id: Option<Value> = owner.known_field("profile_id").await?;
    let id = id.as_ref().map_or_else(|| "?".to_owned(), str_of);
    let chat: String = or_python(call.get("session_id"))?;
    let kind = error.class_name();
    let text = format!("Skipping auto-resume of {chat}: retained store {id} cannot answer: {kind}");
    // This module of Hermes has no log of its own.
    let log = Live::name(call, "logging:getLogger");
    let log = log.part_of("", ["gateway.run"]).await?;
    log.call::<Value>("warning", ["%s", &text]).await?;
    Ok(true.into())
}

/// Reads the secrets and the terminal settings of a profile in a worker thread.
async fn prepare_scope(call: &Call) -> Result<Value, HermesError> {
    let home = Live::argument(call, "home");
    if !home.call("is_dir", ()).await? {
        return Ok(Value::Null);
    }
    let read = async {
        let secrets = made("agent.secret_scope:current_secret_scope", json!([]));
        let terminal = made(
            "terminal_backends.terminal_scope:get_terminal_scope",
            json!([]),
        );
        let both = Live::name(call, "builtins:tuple");
        both.part_of("", [[secrets, terminal]]).await
    };
    let enter = Live::name(call, "gateway.run:_profile_runtime_scope");
    let how = json!({"hydrate_secrets": false});
    let both = enter.within_named("", [&home], how, read).await?;
    Ok(json!(both))
}

/// The settings and the secrets of the profile of an owner, for as long as the work runs. A gateway with one profile
/// reads nothing here.
async fn scope(call: &Call) -> Result<Value, HermesError> {
    let owner = Live::argument(call, "authority");
    let has_more = match owner.child("runner").await? {
        Some(runner) => {
            runner
                .known_field::<Truth>("config.multiplex_profiles")
                .await?
        }
        None => None,
    };
    if !has_more.is_some_and(|Truth(has)| has) {
        let enter = "tui_gateway.launch_profile_policy:launch_profile_scope_if_multiplexed";
        let scope = Live::name(call, enter).make("", ()).await?;
        return Ok(json!(scope));
    }
    let home = made("builtins:str", json!([part_of(&owner, "profile_id")]));
    let home = Live::name(call, "pathlib:Path").part_of("", [home]).await?;
    let [is_whole, is_there] =
        ["is_absolute", "is_dir"].map(|check| later(&home, check, json!([]), json!({})));
    let [is_whole, is_there] = all_of(call, [is_whole, is_there]).await?;
    if is_whole != true || is_there != true {
        return Ok(made("contextlib:nullcontext", json!([])));
    }
    let enter = Live::name(call, "gateway.run:_profile_runtime_scope");
    let how = json!({"hydrate_secrets": Object::argument("hydrate_secrets")});
    let scope = enter.make_named("", [home], how).await?;
    Ok(json!(scope))
}
