//! The skin: the colours and texts of a terminal and of the website. Each profile can have its own.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    files::{or_nothing, served},
    hermes, home, list_of, put, resolved, runner, server, text,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    commands::step::{Step, new, read},
    files::resolve,
    python,
    rules::{
        Rule,
        live::Live,
        values::{HermesPath, Plain, Tuple, is_true, to_text},
    },
    time::changed_at,
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.change_watcher:resolve_skin", |call| {
        let any = Live::name(&call, "tui_gateway.server:skin_payload");
        let config = new("tui_gateway.server:_load_cfg", (), json!({}));
        any.call::<Value>("", [config]).await
    }),
    function!("tui_gateway.change_watcher:skin_payload", |call| {
        let skin = or_nothing(active(&Live::argument(&call, "config"))).await;
        skin.map(|skin| skin.unwrap_or_else(|| json!({})))
    }),
    Rule::plain("tui_gateway.change_watcher:skin_etag", &[], |call| {
        let Plain(skin) = call.get("payload")?;
        if !is_true(&skin) {
            return Some("".into());
        }
        let text = python::json_dumps_compact(&python::sorted(skin)).ok()?;
        let mut mark = base16ct::lower::encode_string(&Sha256::digest(text));
        mark.truncate(16);
        Some(mark.into())
    }),
    function!("tui_gateway.change_watcher:resolve_skin_snapshot", |call| {
        let any = Live::name(&call, "tui_gateway.server:_skin_resolution");
        known(&any).await.map(|items| json!(Tuple { items }))
    }),
    function!(
        "tui_gateway.change_watcher:resolve_skin_with_etag",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:resolve_skin_snapshot");
            let first = json!({(NEW.as_str()): "builtins:slice", "args": [2], "named": {}});
            match any.part_of("", ()).await {
                Ok(found) => found.make("__getitem__", [first]).await,
                Err(error) => Err(error),
            }
            .map(|found| json!(found))
        }
    ),
    function!("tui_gateway.change_watcher:_skin_sig", |call| {
        sign(&Live::name(&call, "tui_gateway.server:_load_cfg")).await
    }),
    function!("tui_gateway.change_watcher:_skin_sig_key", |call| {
        let any = Live::name(&call, "tui_gateway.server:_resolve_path_cached");
        key(&any, &path_of(&call.get("home")?)?).await
    }),
    function!("tui_gateway.change_watcher:_seed_skin_baseline", |call| {
        let any = Live::name(&call, "tui_gateway.server:_skin_sig_by_home");
        let home = path_of(&call.get("home_str")?)?;
        seed(&any, &home, call.get("sig")?).await
    }),
    Rule::plain(
        "tui_gateway.change_watcher:_skin_home_for",
        &["tui_gateway.server:_hermes_home"],
        |call| {
            let profile = path_of(&call.get("profile_id")?)?;
            let own = path_of(&call.need("tui_gateway.server:_hermes_home")?)?;
            let is_other =
                profile.is_absolute() && profile.is_dir() && resolve(&profile) != resolve(&own);
            Some(is_other.then(|| text(&profile)).into())
        },
    ),
    function!("tui_gateway.change_watcher:_under_home", |call| {
        let home: Value = call.get("home")?;
        under(&home, &Live::argument(&call, "fn"))
            .await
            .map(|found| json!(found))
    }),
    function!("tui_gateway.change_watcher:_note_skin_broadcast", |call| {
        let any = Live::name(&call, "tui_gateway.server:_skin_sig");
        or_nothing(note(&any)).await.map(|_| Value::Null)
    }),
    function!(
        "tui_gateway.change_watcher:_skin_payload_for_profile",
        |call| {
            let skin = Live::argument(&call, "payload");
            of_profile(&skin, &call.get::<Value>("profile")?).await
        }
    ),
    function!("tui_gateway.change_watcher:_skin_transports", |call| {
        clients(&Live::name(&call, "tui_gateway.server:_live_transports")).await
    }),
    function!("tui_gateway.change_watcher:_write_skin_frame", |call| {
        let clients = Live::argument(&call, "peers");
        write(&clients, &json!(clients.given("payload"))).await
    }),
    function!("tui_gateway.change_watcher:_deliver_skin", |call| {
        let clients = Live::argument(&call, "transports");
        let (home, start): (HermesPath, HermesPath) = (call.get("home")?, call.get("launch")?);
        let skin = clients.given("payload");
        deliver(&clients, &home.path, &skin, &start.path).await
    }),
    function!("tui_gateway.change_watcher:_served_skin_roots", |call| {
        let any = Live::name(&call, "sys:modules");
        roots(&any).await.map(|roots| {
            let roots = roots.into_iter().map(hermes);
            json!(roots.collect::<Vec<_>>())
        })
    }),
    Rule::plain("tui_gateway.change_watcher:_off_stock", &[], |call| {
        let Plain(skin) = call.get("payload")?;
        Some(is_special(&skin).into())
    }),
    function!(
        "tui_gateway.change_watcher:resolve_served_profile_skins",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_served_skin_roots");
            of_others(&any, &call.get("own_sig")?).await
        }
    ),
    function!(
        "tui_gateway.change_watcher:_broadcast_profile_skin",
        |call| {
            let skin = Live::argument(&call, "payload");
            let (home, content): (Value, Value) = (call.get("home")?, call.get("payload")?);
            if content.is_object() && is_true(&content) {
                tell(&skin, home).await
            } else {
                Ok(Value::Null)
            }
        }
    ),
    function!(
        "tui_gateway.change_watcher:_broadcast_skin_if_changed",
        |call| { look(&Live::name(&call, "tui_gateway.server:_skin_transports")).await }
    ),
];

/// `Path(str(value))`.
fn path_of(value: &Value) -> Option<PathBuf> {
    let path = match value.get("$path") {
        Some(path) => path.as_str()?.to_owned(),
        None => to_text(value)?,
    };
    Some(path.into())
}

async fn active(config: &Live<'_>) -> Step<Value> {
    let set = "hermes_cli.skin_engine:init_skin_from_config";
    config.function::<Value>(set, [config]).await?;
    let skin = "hermes_cli.skin_engine:get_active_skin";
    let skin = config.other(skin).part_of("", ()).await?;
    let names = [
        "name",
        "colors",
        "light_colors",
        "dark_colors",
        "branding",
        "banner_logo",
        "banner_hero",
        "tool_prefix",
        "custom_css",
    ];
    let Tuple::<Vec<Value>> { items } = read(&skin, &names).await?;
    let mut found: Map<String, Value> = Map::new();
    for (name, value) in names.into_iter().zip(items) {
        if name == "custom_css" {
            let head = found["branding"].get("help_header").cloned();
            found.insert("help_header".to_owned(), head.unwrap_or_else(|| "".into()));
            found.insert("customCSS".to_owned(), value);
        } else {
            found.insert(name.to_owned(), value);
        }
    }
    Ok(Value::Object(found))
}

const MOST_SKINS: usize = 64;

/// The skin, its mark, and the signature that it was read under.
async fn known(cache: &Live<'_>) -> Step<(Value, Value, Value)> {
    let find = server(cache, "resolve_skin");
    let home = text(&home(cache).await?);
    let mut last = (Value::Null, Value::Null);
    for _ in 0..3 {
        let state: Value = server(cache, "_skin_sig").call("", ()).await?;
        let key = json!(Tuple {
            items: (&home, &state, &find)
        });
        let lock = server(cache, "_skin_resolution_lock");
        let done = lock.hold("", async {
            if let Some(found) = cache.make("get", [&key]).await? {
                let found = (found.item(0).await?, found.value(1).await?);
                return Ok(((json!(found.0), found.1), true));
            }
            let skin = find.make("", ()).await?;
            let is_skin = (&skin, cache.other("builtins:dict"));
            let mark = if cache.function("builtins:isinstance", is_skin).await? {
                server(cache, "skin_etag").call("", [&skin]).await?
            } else {
                Value::from("")
            };
            let found = (json!(skin), mark);
            let now: Value = server(cache, "_skin_sig").call("", ()).await?;
            if now != state {
                // The skin can be newer than its signature.
                return Ok((found, false));
            }
            if cache.length().await? >= MOST_SKINS {
                cache.call::<Value>("clear", ()).await?;
            }
            cache.put("", &key, Tuple { items: &found }).await?;
            Ok((found, true))
        });
        let (found, is_settled) = done.await?;
        if is_settled {
            return Ok((found.0, found.1, state));
        }
        last = found;
    }
    // It still moves. The next look must send it again.
    let none = json!(server(cache, "_UNSETTLED_SKIN_SIG"));
    Ok((last.0, last.1, none))
}

/// The name of the skin, and the time of the last change of its file. An own skin of Hermes has no file.
async fn sign(load: &Live<'_>) -> Step<Value> {
    let config = new("tui_gateway.server:_load_cfg", (), json!({}));
    let name = "hermes_cli.skin_engine:configured_skin_name";
    let name: String = load.function(name, [config]).await?;
    let file = home(load).await?.join(format!("skins/{name}.yaml"));
    let time = std::fs::metadata(file).ok();
    let time = time.map(|about| changed_at(&about));
    Ok(json!(Tuple {
        items: (name, time)
    }))
}

async fn key(any: &Live<'_>, home: &Path) -> Step<String> {
    Ok(text(&resolved(any, home).await?))
}

/// Keeps the signature of a home if there is none. The first one who does it gets `true`.
async fn seed(any: &Live<'_>, home: &Path, state: Value) -> Step<bool> {
    let state = if state.is_null() {
        json!(under(&text(home).into(), &server(any, "_skin_sig")).await?)
    } else {
        state
    };
    let (states, key) = (server(any, "_skin_sig_by_home"), key(any, home).await?);
    server(any, "_skin_seed_lock")
        .hold("", async {
            if states.call("__contains__", [&key]).await? {
                return Ok(false);
            }
            states.put("", &key, state).await?;
            Ok(true)
        })
        .await
}

/// Calls the function for the profile with this home.
async fn under<'a>(home: &Value, function: &Live<'a>) -> Step<Option<Live<'a>>> {
    let token = server(function, "set_hermes_home_override")
        .part_of("", [home])
        .await?;
    let found = function.make("", ()).await;
    server(function, "reset_hermes_home_override")
        .call::<Value>("", [token])
        .await?;
    found
}

/// `/skin` told the clients, so the next look must not do it again.
async fn note(state: &Live<'_>) -> Step<()> {
    let own = new("tui_gateway.server:get_hermes_home_override", (), json!({}));
    let home: Value = server(state, "_skin_home_for").call("", [own]).await?;
    let now: Value = state.call("", ()).await?;
    let Some(home) = path_of(&home).filter(|_| is_true(&home)) else {
        return put(state, "_last_skin_sig", now).await;
    };
    let key = key(state, &home).await?;
    let states = server(state, "_skin_sig_by_home");
    server(state, "_skin_seed_lock")
        .hold("", states.put("", key, now))
        .await
}

/// The skin with the name of its profile. An empty one stays empty.
async fn of_profile(skin: &Live<'_>, profile: &Value) -> Step<Value> {
    let content: Value = skin.field("").await?;
    let Value::Object(mut content) = content else {
        return Ok(json!({}));
    };
    if !content.is_empty() {
        content.insert("profile".to_owned(), profile.clone());
    }
    Ok(Value::Object(content))
}

/// The clients of one profile by its home, and the clients that see all profiles.
async fn clients(all: &Live<'_>) -> Step<Value> {
    let lock = server(all, "_live_transports_lock");
    let all = lock.hold("", list_of(all, all)).await?;
    let (mut by_home, mut hosts) = (Map::new(), Vec::new());
    for index in 0..all.length().await? {
        let Some(client) = all.item(index).await? else {
            continue;
        };
        if is_true(&client.known_field("host_scoped").await?.unwrap_or_default()) {
            hosts.push(json!(client));
            continue;
        }
        let home: Value = client.known_field("skin_home").await?.unwrap_or_default();
        if let Some(home) = path_of(&home).filter(|_| is_true(&home)) {
            let home = by_home.entry(text(&home)).or_insert_with(|| json!([]));
            home.as_array_mut()
                .into_iter()
                .for_each(|home| home.push(json!(client)));
        }
    }
    Ok(json!(Tuple {
        items: (by_home, hosts)
    }))
}

/// One client that is gone must not stop the others.
async fn write(clients: &Live<'_>, skin: &Value) -> Step<Value> {
    let count = clients.length().await?;
    if count == 0 {
        return Ok(Value::Null);
    }
    let message = server(clients, "_event_frame");
    let message = message.part_of("", ("skin.changed", "", skin)).await?;
    for index in 0..count {
        if let Some(client) = clients.item(index).await? {
            or_nothing(client.call::<Value>("write", [&message])).await?;
        }
    }
    Ok(Value::Null)
}

/// Sends the skin of a home to the clients of this profile, and with its name to those that see all profiles.
async fn deliver(
    clients: &Live<'_>,
    home: &Path,
    skin: &(impl Serialize + Sync),
    start: &Path,
) -> Step<Value> {
    let (by_home, hosts) = (clients.item(0).await?, clients.item(1).await?);
    let (Some(by_home), Some(hosts)) = (by_home, hosts) else {
        return Ok(Value::Null);
    };
    let start_resolved = resolved(clients, start).await?;
    let target = resolved(clients, home).await?;
    let homes: Vec<String> = clients.function("builtins:list", [&by_home]).await?;
    if target == start_resolved {
        let bound = by_home.part_of("values", ()).await?;
        let bound = new("itertools:chain.from_iterable", [bound], json!({}));
        let known = new("itertools:chain", (bound, &hosts), json!({}));
        let known = new("builtins:set", [known], json!({}));
        server(clients, "_broadcast_global_event")
            .call_named::<Value>("", ("skin.changed", skin), json!({"skip": known}))
            .await?;
    } else {
        let mut own = Vec::new();
        for bound in homes {
            if resolved(clients, Path::new(&bound)).await? == target {
                own.push(by_home.part_of("__getitem__", [bound]).await?);
            }
        }
        let own = new("itertools:chain.from_iterable", [own], json!({}));
        let own = new("builtins:list", [own], json!({}));
        server(clients, "_write_skin_frame")
            .call::<Value>("", (own, skin))
            .await?;
    }
    if hosts.length().await? > 0 {
        let name: String = server(clients, "_profile_name_for_watched_home")
            .call("", (hermes(home), hermes(start), hermes(start_resolved)))
            .await?;
        let named = new(
            "tui_gateway.server:_skin_payload_for_profile",
            (skin, name),
            json!({}),
        );
        server(clients, "_write_skin_frame")
            .call::<Value>("", (hosts, named))
            .await?;
    }
    Ok(Value::Null)
}

/// The home of each profile that this program serves, the own one first.
async fn roots(modules: &Live<'_>) -> Step<Vec<PathBuf>> {
    let mut homes = vec![
        server(modules, "_launch_home")
            .call::<HermesPath>("", ())
            .await?,
    ];
    if let Some(runner) = runner(modules).await?
        && let Some(own) = runner.child("_served_profile_homes").await?
    {
        let own = own.part_of("values", ()).await?;
        let own = new(
            "builtins:map",
            (modules.other("pathlib:Path"), own),
            json!({}),
        );
        homes.extend(
            modules
                .function::<Vec<HermesPath>>("builtins:list", [own])
                .await?,
        );
    }
    homes.extend(served(modules).await?);
    let (mut roots, mut seen) = (Vec::new(), Vec::new());
    for home in homes {
        let real = resolved(modules, &home.path).await?;
        if !seen.contains(&real) {
            seen.push(real);
            roots.push(home.path);
        }
    }
    Ok(roots)
}

fn is_special(skin: &Value) -> bool {
    let style = skin.get("customCSS").filter(|style| is_true(style));
    let has_style = || style.is_some_and(|style| !python::strip(&python::str_of(style)).is_empty());
    is_true(skin) && (skin.get("name").is_some_and(|name| name != "default") || has_style())
}

async fn special(skin: &Live<'_>) -> Step<bool> {
    server(skin, "_off_stock").call("", [skin]).await
}

/// The special skins of the other profiles, for a client that sees all of them.
async fn of_others(any: &Live<'_>, own_state: &Value) -> Step<Value> {
    let own = resolved(any, &home(any).await?).await?;
    let start: HermesPath = server(any, "_launch_home").call("", ()).await?;
    let start_resolved = resolved(any, &start.path).await?;
    let clients = server(any, "_skin_transports").part_of("", ()).await?;
    let open = json!({"$tuple": [{}, clients.item(1).await?]});
    let open = any.other("builtins:tuple").part_of("", [open]).await?;
    let mut found = Map::new();
    for root in server(any, "_served_skin_roots")
        .call::<Vec<HermesPath>>("", ())
        .await?
    {
        let root = root.path;
        let real = resolved(any, &root).await?;
        let is_start = real == start_resolved;
        let one = async {
            let home = Value::from(text(&root));
            if real == own {
                // The client got this skin already. Only the other clients can miss it.
                if is_start || !seed(any, &root, own_state.clone()).await? {
                    return Ok(None);
                }
                let skin = under(&home, &server(any, "resolve_skin_with_etag")).await?;
                if let Some(skin) = first(skin).await?
                    && special(&skin).await?
                {
                    deliver(&open, &root, &skin, &start.path).await?;
                }
                return Ok(None);
            }
            let Some(known) = under(&home, &server(any, "resolve_skin_snapshot")).await? else {
                return Ok(None);
            };
            let state = known.value(2).await?;
            let is_new = !is_start && seed(any, &root, state).await?;
            let Some(skin) = first(Some(known)).await? else {
                return Ok(None);
            };
            if !special(&skin).await? {
                return Ok(None);
            }
            if is_new {
                deliver(&open, &root, &skin, &start.path).await?;
            }
            let name: String = server(any, "_profile_name_for_watched_home")
                .call("", (hermes(&root), &start, hermes(&start_resolved)))
                .await?;
            let skin = of_profile(&skin, &name.clone().into()).await?;
            Ok(Some((name, skin)))
        };
        found.extend(or_nothing(one).await?.flatten());
    }
    Ok(Value::Object(found))
}

async fn first(items: Option<Live<'_>>) -> Step<Option<Live<'_>>> {
    match items {
        Some(items) => items.item(0).await,
        None => Ok(None),
    }
}

/// Sends a skin that a client just set.
async fn tell(skin: &Live<'_>, home: Value) -> Step<Value> {
    let clients = new("tui_gateway.server:_skin_transports", (), json!({}));
    let start = new("tui_gateway.server:_launch_home", (), json!({}));
    server(skin, "_deliver_skin")
        .call("", (home, skin, clients, start))
        .await
}

/// Sends the skins that changed since the last look.
async fn look(find: &Live<'_>) -> Step<Value> {
    let clients = find.part_of("", ()).await?;
    let bound = new("operator:getitem", (&clients, 0), json!({}));
    let bound: Vec<String> = find.function("builtins:list", [bound]).await?;
    let hosts = clients.item(1).await?;
    let has_hosts = match &hosts {
        Some(hosts) => hosts.length().await? > 0,
        None => false,
    };
    let start = home(find).await?;
    let start_resolved = resolved(find, &start).await?;
    let deliver = server(find, "_deliver_skin");
    let send = |home: PathBuf, skin: Option<Live<'_>>, to: Value| {
        let args = (hermes(home), json!(skin), to, hermes(&start));
        deliver.call::<Value>("", json!(args))
    };
    let own = async {
        let now: Value = server(find, "_skin_sig").call("", ()).await?;
        if now != server(find, "_last_skin_sig").field::<Value>("").await? {
            put(find, "_last_skin_sig", now).await?;
            let skin = server(find, "resolve_skin").make("", ()).await?;
            send(start.clone(), skin, json!(clients)).await?;
        }
        Ok(())
    };
    or_nothing(own).await?;
    let roots: Vec<HermesPath> = server(find, "_served_skin_roots").call("", ()).await?;
    let mut homes: Vec<PathBuf> = bound.into_iter().map(Into::into).collect();
    if has_hosts {
        homes.extend(roots.iter().map(|root| root.path.clone()));
    }
    let mut others: Vec<(PathBuf, PathBuf)> = Vec::new();
    for home in homes {
        let real = resolved(find, &home).await?;
        if real != start_resolved && others.iter().all(|(known, _)| *known != real) {
            others.push((real, home));
        }
    }
    let states = server(find, "_skin_sig_by_home");
    let lock = server(find, "_skin_seed_lock");
    for (real, home) in &others {
        let one = async {
            let (name, key) = (Value::from(text(home)), text(real));
            let now = under(&name, &server(find, "_skin_sig")).await?;
            let now: Value = match now {
                Some(now) => now.field("").await?,
                None => Value::Null,
            };
            let old = lock.hold("", async {
                let old: Value = states.call("get", [&key]).await?;
                states.put("", &key, &now).await?;
                Ok(old)
            });
            let old = old.await?;
            // A client that just came has this skin already.
            if now == old || (old.is_null() && !has_hosts) {
                return Ok(());
            }
            let skin = under(&name, &server(find, "resolve_skin")).await?;
            if !old.is_null() {
                send(home.clone(), skin, json!(clients)).await?;
            } else if let Some(skin) = skin
                && special(&skin).await?
            {
                let to = json!({"$tuple": [{}, hosts]});
                send(home.clone(), Some(skin), to).await?;
            }
            Ok(())
        };
        or_nothing(one).await?;
    }
    let mut live: Vec<_> = others.iter().map(|(real, _)| text(real)).collect();
    for root in roots {
        live.push(text(&resolved(find, &root.path).await?));
    }
    for gone in find
        .function::<Vec<String>>("builtins:list", [&states])
        .await?
    {
        if !live.contains(&gone) {
            states.call::<Value>("pop", (gone, Value::Null)).await?;
        }
    }
    Ok(Value::Null)
}
