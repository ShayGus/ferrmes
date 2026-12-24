//! The list of all commands is made one time for each home and each folder, and again when something in it changed.
//! What was made before stays in Python, because its key has functions of Python.

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::gateway::{
    commands::{
        loose::text,
        step::{Step, except, new},
    },
    rules::{
        HermesError, Rule,
        live::Live,
        values::{HermesPath, Tuple, is_true, to_text},
    },
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain("tui_gateway.command_discovery:_item", &[], |call| {
        let (item, meta): (Value, Value) = (call.get("text")?, call.get("meta")?);
        let shown: Option<Value> = call.get("display")?;
        let shown = shown.unwrap_or_else(|| item.clone());
        Some(json!({"text": item, "display": shown, "meta": meta}).into())
    }),
    function!("tui_gateway.command_discovery:_Catalog.__init__", |call| {
        begin(&Live::argument(&call, "self")).await
    }),
    function!("tui_gateway.command_discovery:_Catalog.add", |call| {
        let list = Live::argument(&call, "self");
        let (key, about): (String, Value) = (call.get("key")?, call.get("desc")?);
        add(&list, &key, &about, call.get("cat")?).await
    }),
    function!(
        "tui_gateway.command_discovery:note_skills_changed",
        |call| { count_up(&Live::name(&call, LOCK), "_skills_changed_epoch").await }
    ),
    Rule::plain("tui_gateway.command_discovery:_stat_stamp", &[], |call| {
        let path: HermesPath = call.get("path")?;
        Some(stamp(&path).into())
    }),
    function!(
        "tui_gateway.command_discovery:_plugin_registration_tag",
        |call| {
            let Some(plugins) = Live::optional(&call, "plugins_mod") else {
                return Some(Value::Null.into());
            };
            except(of_plugins(&plugins).await).map(Result::unwrap_or_default)
        }
    ),
    function!(
        "tui_gateway.command_discovery:_catalog_scope_state",
        |call| {
            let source = Source::of(
                Live::argument(&call, "load_cfg"),
                Live::argument(&call, "module_loader"),
            );
            source.state().await.map(|state| json!(state))
        }
    ),
    Rule::plain(
        "tui_gateway.command_discovery:_copy_command_meta",
        &[],
        |call| Some(call.get::<Value>("meta")?.into()),
    ),
    function!("tui_gateway.command_discovery:_copy_catalog", |call| {
        let list: Map<String, Value> = call.get("payload")?;
        parts(&list)
    }),
    function!(
        "tui_gateway.command_discovery:_lookup_catalog_entry",
        |call| {
            let entry = known(&Live::argument(&call, "scope_key")).await;
            entry.map(|entry| json!(entry))
        }
    ),
    function!("tui_gateway.command_discovery:_next_build_seq", |call| {
        count_up(&Live::name(&call, LOCK), "_catalog_build_seq").await
    }),
    function!(
        "tui_gateway.command_discovery:_store_catalog_entry_locked",
        |call| {
            let entry = Live::argument(&call, "entry");
            keep(&Live::argument(&call, "scope_key"), &entry).await
        }
    ),
    function!(
        "tui_gateway.command_discovery:_store_catalog_entry",
        |call| {
            let (key, entry) = (
                Live::argument(&call, "scope_key"),
                Live::argument(&call, "entry"),
            );
            let kept = Live::name(&call, LOCK).hold("", keep(&key, &entry)).await;
            kept.map(|_| Value::Null)
        }
    ),
    function!(
        "tui_gateway.command_discovery:_make_catalog_entry",
        |call| {
            let (list, number): (_, i64) =
                (Live::argument(&call, "payload"), call.get("build_seq")?);
            let (before, after) = (
                Live::argument(&call, "before"),
                Live::argument(&call, "after"),
            );
            let is_incomplete = call.get::<Value>("degraded")?;
            entry(&list, &before, &after, number, &is_incomplete)
                .await
                .map(|entry| json!(entry))
        }
    ),
    function!(
        "tui_gateway.command_discovery:_disk_skill_sig_moved",
        |call| { moved(&Live::argument(&call, "entry")).await }
    ),
    function!(
        "tui_gateway.command_discovery:_schedule_catalog_refresh",
        |call| {
            let key = Live::argument(&call, "scope_key");
            let source = Source::of(
                Live::argument(&call, "load_cfg"),
                Live::argument(&call, "module_loader"),
            );
            let tell = Live::optional(&call, "on_refresh");
            let old = Live::argument(&call, "stale_payload");
            source.refresh_later(&key, &old, tell.as_ref()).await
        }
    ),
    function!(REFRESH, |call| {
        let key = Live::argument(&call, "scope_key");
        let source = Source::of(
            Live::argument(&call, "load_cfg"),
            Live::argument(&call, "module_loader"),
        );
        let tell = Live::optional(&call, "on_refresh");
        let old = Live::argument(&call, "stale_payload");
        let kept: i64 = call.get("cache_gen")?;
        source.refresh(&key, old, tell.as_ref(), kept).await
    }),
    function!("tui_gateway.command_discovery:command_catalog", |call| {
        let settings = Live::optional(&call, "load_cfg")
            .unwrap_or_else(|| Live::name(&call, "hermes_cli.config:load_config_readonly"));
        let source = Source::of(settings, Live::argument(&call, "module_loader"));
        let tell = Live::optional(&call, "on_refresh");
        let list = Box::pin(source.list(tell.as_ref()));
        match Live::optional(&call, "scope") {
            Some(scope) => scope.hold("", list).await,
            None => list.await,
        }
    }),
];

const LOCK: &str = "tui_gateway.command_discovery:_CATALOG_LOCK";
const REFRESH: &str = "tui_gateway.command_discovery:_schedule_catalog_refresh.<locals>._refresh";

/// A name of the module of Hermes, which has the state.
fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("tui_gateway.command_discovery:{name}"))
}

async fn begin(list: &Live<'_>) -> Step<Value> {
    for (name, start) in [
        ("pairs", json!([])),
        ("canon", json!({})),
        ("commands", json!({})),
        ("cat_map", json!({})),
        ("plugin_commands", json!({})),
        ("plugin_busy_commands", json!([])),
    ] {
        list.set(name, start).await?;
    }
    Ok(Value::Null)
}

async fn add(list: &Live<'_>, key: &str, about: &Value, group: Value) -> Step<Value> {
    list.put("canon", key.to_lowercase(), key).await?;
    list.call::<Value>("pairs.append", [[&key.into(), about]])
        .await?;
    let group = list
        .part_of("cat_map.setdefault", (group, json!([])))
        .await?;
    group.call("append", [[&key.into(), about]]).await
}

/// `global number; number += 1`, with the lock.
async fn count_up(lock: &Live<'_>, name: &str) -> Step<Value> {
    let next = async {
        let next = own(lock, name).field::<i64>("").await? + 1;
        let module = new(
            "importlib:import_module",
            ["tui_gateway.command_discovery"],
            json!({}),
        );
        lock.function::<Value>("builtins:setattr", (module, name, next))
            .await?;
        Ok(next)
    };
    let next = lock.hold("", next).await?;
    Ok(if name == "_catalog_build_seq" {
        next.into()
    } else {
        Value::Null
    })
}

/// The time, the size and the number of a file.
fn stamp(path: &HermesPath) -> Value {
    use std::os::unix::fs::MetadataExt;
    let about = path.path.metadata().ok();
    let items = about.map(|about| {
        let time = i128::from(about.mtime()) * 1_000_000_000 + i128::from(about.mtime_nsec());
        (time, about.size(), about.ino())
    });
    json!(items.map(|items| Tuple { items }))
}

/// What the plugins added. `None` when a plugin gives something that this does not know.
async fn of_plugins(plugins: &Live<'_>) -> Step<Value> {
    let get = "get_plugin_manager";
    let can_get: bool = plugins.function("builtins:hasattr", (plugins, get)).await?;
    if !can_get {
        return Ok(Value::Null);
    }
    let all = plugins.part_of("get_plugin_manager", ()).await?;
    let commands: Option<Option<Map<String, Value>>> = all.known_field("_plugin_commands").await?;
    let commands = commands.flatten().unwrap_or_default();
    let mut commands: Vec<_> = commands
        .iter()
        .filter_map(|(name, about)| {
            let about = about.as_object()?;
            let field = |name: &str| about.get(name).cloned().unwrap_or_default();
            let items = (
                name,
                text(&field("description")),
                field("busy_policy"),
                field("argument_mode"),
                field("args_hint"),
            );
            Some(Tuple { items })
        })
        .collect();
    commands.sort_by_key(|command| command.items.0);
    let skills: Vec<Map<String, Value>> = all.call("list_plugin_skill_metadata", ()).await?;
    let skills: Vec<_> = skills
        .iter()
        .map(|skill| skill.get("name").map_or_default(text))
        .collect();
    let is_ready: Option<Value> = all.known_field("_discovered").await?;
    let is_ready = is_ready.is_some_and(|is_ready| is_true(&is_ready));
    let items = (is_ready, Tuple { items: commands }, Tuple { items: skills });
    Ok(json!(Tuple { items }))
}

/// A copy that a client can change.
fn parts(list: &Map<String, Value>) -> Step<Value> {
    let part = |name: &str| {
        let part = list.get(name).cloned();
        part.ok_or_else(|| HermesError::new("builtins:KeyError", name))
    };
    let mut copy = Map::new();
    for name in [
        "pairs",
        "sub",
        "canon",
        "commands",
        "categories",
        "skills",
        "skill_count",
        "warning",
        "plugin_discovery_error",
        "plugin_commands",
        "plugin_busy_commands",
        "retired",
    ] {
        copy.insert(name.to_owned(), part(name)?);
    }
    Ok(copy.into())
}

const KEPT: &str = "_CATALOG_CACHE";

/// What was made for this key. The one that was used last is the last to go.
async fn known<'a>(key: &Live<'a>) -> Step<Option<Live<'a>>> {
    let all = own(key, KEPT);
    own(key, "_CATALOG_LOCK")
        .hold("", async {
            let entry = all.make("get", [key]).await?;
            if let Some(entry) = &entry {
                all.call::<Value>("pop", (key, Value::Null)).await?;
                all.put("", key, entry).await?;
            }
            Ok(entry)
        })
        .await
}

/// Keeps the list, except when one that began later is already there.
async fn keep(key: &Live<'_>, entry: &Live<'_>) -> Step<bool> {
    let all = own(key, KEPT);
    if let Some(current) = all.make("get", [key]).await?
        && current.field::<i64>("build_seq").await? > entry.field("build_seq").await?
    {
        return Ok(false);
    }
    all.call::<Value>("pop", (key, Value::Null)).await?;
    all.put("", key, entry).await?;
    let most: usize = own(key, "_MAX_CATALOG_SCOPES").field("").await?;
    while all.length().await? > most {
        let first = new("builtins:iter", [&all], json!({}));
        let first = new("builtins:next", [first], json!({}));
        all.call::<Value>("pop", (first, Value::Null)).await?;
    }
    Ok(true)
}

/// `thing.name` as an argument. It stays in Python.
fn field(thing: &Live<'_>, name: &str) -> Value {
    new("builtins:getattr", (thing, name), json!({}))
}

async fn is_same(any: &Live<'_>, one: impl Serialize, other: impl Serialize) -> Step<bool> {
    any.function("operator:eq", (one, other)).await
}

/// The list with the state in which it was made. When the plugins changed while it was made, it gets the older state,
/// and the next question makes it again.
async fn entry<'a>(
    list: &Live<'a>,
    before: &Live<'a>,
    after: &Live<'a>,
    number: i64,
    is_incomplete: &Value,
) -> Step<Live<'a>> {
    let (old, tag) = (field(before, "plugin_tag"), field(after, "plugin_tag"));
    let was_ready: Option<Tuple<Vec<Value>>> = before.field("plugin_tag").await?;
    let was_ready = was_ready.is_some_and(|tag| tag.items.first().is_some_and(is_true));
    let tag = if was_ready && !is_same(before, &old, &tag).await? {
        old
    } else {
        tag
    };
    let fields = json!({
        "payload": list, "plugin_tag": tag, "config_stamp": field(before, "config_stamp"),
        "skill_sig": field(after, "skill_sig"), "reload_gen": field(before, "reload_gen"),
        "skills_epoch": field(before, "skills_epoch"),
        "built_at": new("tui_gateway.command_discovery:time.monotonic", (), json!({})),
        "degraded": is_incomplete, "build_seq": number,
    });
    own(list, "_CatalogCacheEntry")
        .part_of_named("", (), fields)
        .await
}

/// Whether the folders of the skills changed after the list was made.
async fn moved(entry: &Live<'_>) -> Step<bool> {
    let now = new("agent.skill_commands:_skill_dirs_signature", (), json!({}));
    let same = is_same(entry, now, field(entry, "skill_sig")).await;
    Ok(!except(same)?.unwrap_or_default())
}

/// How old a list can be before a look at everything is worth it, in seconds.
const FRESH: &str = "_CATALOG_REVALIDATE_FLOOR_S";

/// What gives the settings and the modules. A test gives its own functions.
struct Source<'a> {
    settings: Live<'a>,
    modules: Live<'a>,
}

impl<'a> Source<'a> {
    fn of(settings: Live<'a>, modules: Live<'a>) -> Self {
        Self { settings, modules }
    }

    async fn module(&self, name: &str) -> Step<Value> {
        let module = except(self.modules.make("", [name]).await)?;
        Ok(json!(module.ok().flatten()))
    }

    /// Everything that a list depends on. Two equal states have the same list.
    async fn state(&self) -> Step<Live<'a>> {
        let any = &self.modules;
        let skills = |name: &str| format!("agent.skill_commands:{name}");
        let mut place: Vec<Value> = Vec::new();
        for name in ["platform", "home", "project"] {
            let ask = skills(&format!("_resolve_skill_commands_{name}"));
            place.push(any.function(&ask, ()).await?);
        }
        let (plugins, of_skills) = (
            self.module("hermes_cli.plugins").await?,
            self.module("agent.skill_commands").await?,
        );
        let get = |module: &Value, name: &str| {
            new("builtins:getattr", (module, name, Value::Null), json!({}))
        };
        let items = (
            &place[0],
            &place[1],
            &place[2],
            &self.settings,
            &self.modules,
            get(&plugins, "get_plugin_commands"),
            get(&of_skills, "get_interactive_skill_commands"),
        );
        let key = any
            .other("builtins:tuple")
            .part_of("", [Tuple { items }])
            .await?;
        let key = match any.function::<Value>("builtins:hash", [&key]).await {
            Ok(_) => Some(key),
            Err(error) if error.is("builtins:TypeError") => None,
            Err(error) => return Err(error),
        };
        let home = to_text(&place[1]).filter(|home| !home.is_empty());
        let file = |name: &str| {
            home.as_ref().map(|home| {
                let path = std::path::Path::new(home).join(name);
                stamp(&HermesPath { path })
            })
        };
        let settings = Tuple {
            items: (file("config.yaml"), file("skills/.usage.json")),
        };
        let changes = async { own(any, "_skills_changed_epoch").field::<Value>("").await };
        let changes = own(any, "_CATALOG_LOCK").hold("", changes).await?;
        let place = Tuple { items: place };
        let state = json!({
            "scope_key": key,
            "plugin_tag": new("tui_gateway.command_discovery:_plugin_registration_tag", [plugins], json!({})),
            "config_stamp": settings,
            "skill_sig": new(&skills("published_skill_signature"), [place], json!({})),
            "reload_gen": new(&skills("skill_commands_reload_generation"), (), json!({})),
            "skills_epoch": changes,
        });
        own(any, "_CatalogScopeState")
            .part_of_named("", (), state)
            .await
    }

    async fn own_state(&self) -> Step<Live<'a>> {
        let state = own(&self.modules, "_catalog_scope_state");
        state.part_of("", (&self.settings, &self.modules)).await
    }

    /// The list and whether a part of it is missing.
    async fn make(&self) -> Step<(Live<'a>, Value)> {
        let build = own(&self.modules, "_build_command_catalog");
        let both = build.part_of("", (&self.settings, &self.modules)).await?;
        let list = both.item(0).await?;
        let list = list.ok_or_else(|| HermesError::new("builtins:TypeError", "no list"))?;
        Ok((list, both.value(1).await?))
    }

    async fn list(&self, tell: Option<&Live<'a>>) -> Step<Value> {
        let any = &self.modules;
        let state = self.own_state().await?;
        let key = state.child("scope_key").await?;
        if let Some(key) = &key
            && let Some(entry) = own(any, "_lookup_catalog_entry").make("", [key]).await?
            && is_same(
                any,
                field(&entry, "reload_gen"),
                field(&state, "reload_gen"),
            )
            .await?
            && is_same(
                any,
                field(&entry, "plugin_tag"),
                field(&state, "plugin_tag"),
            )
            .await?
        {
            let is_old = self.is_old(&entry, &state, tell.is_some()).await?;
            if !is_old || tell.is_some() {
                let list = entry.part("payload").await?;
                if is_old {
                    let refresh = own(any, "_schedule_catalog_refresh");
                    let args = (key, &list, &self.settings, &self.modules, tell);
                    refresh.call::<Value>("", args).await?;
                }
                return parts(&list.field("").await?);
            }
        }
        let number: i64 = own(any, "_next_build_seq").call("", ()).await?;
        let (list, is_incomplete) = self.make().await?;
        if let Some(key) = &key {
            let after = self.own_state().await?;
            let entry = entry(&list, &state, &after, number, &is_incomplete).await?;
            let keep = own(any, "_store_catalog_entry");
            keep.call::<Value>("", (key, entry)).await?;
        }
        parts(&list.field("").await?)
    }

    async fn is_old(&self, entry: &Live<'a>, state: &Live<'a>, can_tell: bool) -> Step<bool> {
        let any = &self.modules;
        if is_true(&entry.field("degraded").await?) {
            return Ok(true);
        }
        let now: f64 = own(any, "time.monotonic").call("", ()).await?;
        let made: f64 = entry.field("built_at").await?;
        if now - made >= own(any, FRESH).field("").await? {
            return Ok(true);
        }
        for name in ["config_stamp", "skills_epoch", "skill_sig"] {
            if !is_same(any, field(entry, name), field(state, name)).await? {
                return Ok(true);
            }
        }
        // Without a later message the answer must be right now, so this looks at the disk.
        let moved = own(any, "_disk_skill_sig_moved");
        Ok(!can_tell && moved.call("", [entry]).await?)
    }

    /// Makes the list again in its own thread. For each key there is only one such thread.
    async fn refresh_later(
        &self,
        key: &Live<'a>,
        old: &Live<'a>,
        tell: Option<&Live<'a>>,
    ) -> Step<Value> {
        let any = &self.modules;
        let (lock, running) = (own(any, "_CATALOG_LOCK"), own(any, "_CATALOG_INFLIGHT"));
        let begin = async {
            if running.call("__contains__", [key]).await? {
                return Ok(None);
            }
            running.call::<Value>("add", [key]).await?;
            let kept: i64 = own(any, "_catalog_cache_gen").field("").await?;
            Ok(Some(kept))
        };
        let Some(kept) = lock.hold("", begin).await? else {
            return Ok(Value::Null);
        };
        let known = json!({
            "scope_key": key, "stale_payload": old, "load_cfg": self.settings, "module_loader": self.modules,
            "on_refresh": tell, "cache_gen": kept,
        });
        let start = async {
            let refresh = any.callback(REFRESH, known, &[]).await?;
            let start = any.other("agent.memory_provider:spawn_context_thread");
            let named = json!({"name": "catalog-revalidate", "daemon": true});
            let thread = start.part_of_named("", [refresh], named).await?;
            thread.call::<Value>("start", ()).await
        };
        if let Err(error) = start.await {
            let end = running.call::<Value>("discard", [key]);
            lock.hold("", end).await?;
            return Err(error);
        }
        Ok(Value::Null)
    }

    async fn refresh(
        &self,
        key: &Live<'a>,
        old: Live<'a>,
        tell: Option<&Live<'a>>,
        kept: i64,
    ) -> Step<Value> {
        let any = &self.modules;
        let lock = own(any, "_CATALOG_LOCK");
        let (changes, is_kept) = (own(any, "_skills_changed_epoch"), async || {
            Step::Ok(own(any, "_catalog_cache_gen").field::<i64>("").await? == kept)
        });
        let begun: i64 = lock.hold("", changes.field("")).await?;
        let work = async {
            let number: i64 = own(any, "_next_build_seq").call("", ()).await?;
            let before = self.own_state().await?;
            let (list, is_incomplete) = self.make().await?;
            let after = self.own_state().await?;
            let entry = entry(&list, &before, &after, number, &is_incomplete).await?;
            let is_new = async {
                Ok(is_kept().await?
                    && keep(key, &entry).await?
                    && !is_same(any, &list, &old).await?)
            };
            Ok(lock.hold("", is_new).await?.then_some(list))
        };
        let new = except(work.await).map(|new| {
            new.unwrap_or_else(|error| {
                tracing::debug!(
                    "background command_catalog refresh failed: {}",
                    error.text()
                );
                None
            })
        });
        let end = async {
            let running = own(any, "_CATALOG_INFLIGHT");
            running.call::<Value>("discard", [key]).await?;
            // The skills changed while this looked at them, and the client got the older list.
            Ok(is_kept().await? && changes.field::<i64>("").await? != begun)
        };
        let again = lock.hold("", end).await?;
        let new = new?;
        let is_new = new.is_some();
        if again {
            let list = new.unwrap_or(old);
            let refresh = own(any, "_schedule_catalog_refresh");
            let args = (key, list, &self.settings, &self.modules, tell);
            except(refresh.call::<Value>("", args).await)?.ok();
        }
        if let Some(tell) = tell.filter(|_| is_new)
            && let Err(error) = except(tell.make("", ()).await)?
        {
            tracing::debug!("command_catalog refresh notify failed: {}", error.text());
        }
        Ok(Value::Null)
    }
}
