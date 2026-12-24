//! A plugin can add its own handlers to the program library of a chat app. When the plugin changes, the gateway takes
//! the old handlers out and puts the new ones in, without a new connection.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, except, must, things},
    busy::made,
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple},
    },
    turn::tools::{given, is_dict, new, or_nothing, run_in, tell},
};

macro_rules! rewire {
    ($name:literal) => {
        concat!("gateway.run_plugin_rewire:", $name)
    };
}

const CLEAN: &str = rewire!("_build_native_handler_cleanup.<locals>._cleanup");
/// Where the libraries keep handlers in groups, and the method that takes one out. Telegram, Discord and Matrix.
const TABLES: [(&str, Option<&str>); 4] = [
    ("handlers", Some("remove_handler")),
    ("extra_events", Some("remove_listener")),
    ("event_handlers", None),
    ("event_middlewares", None),
];
/// Where they keep handlers without groups. Slack and Matrix.
const LISTS: [&str; 2] = ["_async_listeners", "global_event_handlers"];
const LIST_OR_DICT: &[&str] = &["builtins:list", "builtins:dict"];

pub(in crate::profiles) const RULES: &[Rule] = &[
    flow!(rewire!("_snapshot_native_handlers"), |call| async {
        match Live::optional(call, "native") {
            Some(native) => snapshot(&native).await,
            None => Ok(None),
        }
    })
    .keeps(KEPT),
    flow!(rewire!("_build_native_handler_cleanup"), |call| async {
        match Live::optional(call, "before") {
            Some(before) => added(&before).await,
            None => Ok(None),
        }
    })
    .keeps(KEPT),
    inner!(CLEAN, |call| async {
        remove(&Live::argument(call, "native")).await
    })
    .keeps(&["native", "tables", "lists"]),
    flow!(rewire!("_drop_native_entries"), |call| async {
        let container = Live::argument(call, "container");
        let drop: Vec<u64> = container
            .function("builtins:list", [given("drop_ids")])
            .await?;
        let is_dict = is_dict(&container).await?;
        let mut keep = Vec::new();
        for handler in things(&container, json!(container)).await? {
            if !drop.contains(&id_of(&handler).await?) {
                keep.push(json!(handler));
            } else if is_dict {
                container.make("pop", (handler, Value::Null)).await?;
            }
        }
        if is_dict {
            return Ok(());
        }
        let all = made("builtins:slice", &[Value::Null]);
        tell(&container, "__setitem__", (all, keep)).await
    })
    .keeps(KEPT),
    flow!(rewire!("_retire_native_handlers"), |call| async {
        let Some(clean) = Live::optional(call, "cleanup") else {
            return Ok(());
        };
        if let Err(error) = except(clean.make("", ()).await)? {
            let plugin = or_nothing(&call.get("plugin_name").unwrap_or_default());
            let app: Value = clean.given("adapter").field("name").await?;
            tracing::warn!(
                "[{}] Failed retiring prior native handlers for plugin '{plugin}': {}",
                str_of(&app),
                error.text()
            );
        }
        Ok(())
    })
    .keeps(KEPT),
    flow!(rewire!("snapshot_platform_factories"), |call| async {
        let manager = Live::argument(call, "manager");
        let find = async {
            let all = "get_platform_handler_factories";
            let all = manager.part_of(all, [given("platform")]).await?;
            let mut found = Vec::new();
            for pair in things(&manager, json!(all)).await? {
                let part = |place: usize| made("operator:getitem", &(&pair, place));
                let (factory, name) = (part(0), part(1));
                let owner = made(
                    rewire!("factory_owner_module"),
                    &(&factory, &manager, &name),
                );
                found.push(json!(Tuple {
                    items: (factory, name, owner)
                }));
            }
            Ok::<_, HermesError>(found)
        };
        // A search for plugins can end at the same time. An old factory must not get the module of the new one.
        match manager.child("_discovery_lock").await? {
            Some(lock) => lock.hold("", find).await,
            None => find.await,
        }
    })
    .keeps(KEPT),
    flow!(rewire!("wire_platform_handlers"), |call| async {
        wire(&Live::argument(call, "adapter")).await
    })
    .keeps(KEPT),
    flow!(rewire!("factory_owner_module"), |call| async {
        owner(&Live::argument(call, "factory")).await
    })
    .keeps(&["factory", "manager"]),
];

const KEPT: &[&str] = &[
    "native",
    "before",
    "container",
    "drop_ids",
    "cleanup",
    "adapter",
    "manager",
    "factories",
    "factory",
];

async fn id_of(object: &Live<'_>) -> Done<u64> {
    object.function("builtins:id", [object]).await
}

/// `{id(handler) for handler in all}`.
fn ids(all: &Live<'_>) -> Value {
    let id = Object::name("builtins:id");
    made("builtins:set", &[made("builtins:map", &(id, all))])
}

/// A list or a dictionary in a field, or nothing.
async fn collection<'a>(of: &Live<'a>, field: &str, classes: &[&str]) -> Done<Option<Live<'a>>> {
    match of.child(field).await? {
        Some(all) if all.is_one_of(classes).await? => Ok(Some(all)),
        _ => Ok(None),
    }
}

/// The groups of a table, with their handlers.
async fn groups<'a>(table: &Live<'a>) -> Done<Vec<(Live<'a>, Live<'a>)>> {
    let mut groups = Vec::new();
    for group in things(table, made("builtins:list", &[table])).await? {
        let handlers = must(table.make("__getitem__", [&group]).await?)?;
        if handlers.is_one_of(LIST_OR_DICT).await? {
            groups.push((group, handlers));
        }
    }
    Ok(groups)
}

/// The handlers that a library has now.
async fn snapshot(native: &Live<'_>) -> Done<Option<Value>> {
    let (tables, lists) = (
        new(native, "builtins:dict").await?,
        new(native, "builtins:dict").await?,
    );
    for (field, _) in TABLES {
        let Some(table) = collection(native, field, &["builtins:dict"]).await? else {
            continue;
        };
        let known = new(native, "builtins:dict").await?;
        for (group, handlers) in groups(&table).await? {
            known.put("", group, ids(&handlers)).await?;
        }
        tables.put("", field, known).await?;
    }
    for field in LISTS {
        if let Some(handlers) = collection(native, field, LIST_OR_DICT).await? {
            lists.put("", field, ids(&handlers)).await?;
        }
    }
    let has_some = tables.is_true().await? || lists.is_true().await?;
    Ok(has_some.then(|| {
        json!(Tuple {
            items: (tables, lists)
        })
    }))
}

/// The handlers that are not in this list of ids.
async fn new_ones<'a>(handlers: &Live<'a>, known: Option<Live<'_>>) -> Done<Vec<Live<'a>>> {
    let known = match known {
        Some(known) => json!(known),
        None => json!([]),
    };
    let known: Vec<u64> = handlers.function("builtins:list", [known]).await?;
    let mut new = Vec::new();
    for handler in things(handlers, json!(handlers)).await? {
        if !known.contains(&id_of(&handler).await?) {
            new.push(handler);
        }
    }
    Ok(new)
}

/// The function that takes out the handlers that a plugin added since `before`, or nothing if there are none.
async fn added<'a>(before: &Live<'a>) -> Done<Option<Live<'a>>> {
    let native = before.given("native");
    let (old_tables, old_lists) = (
        before.part_of("__getitem__", [0]).await?,
        before.part_of("__getitem__", [1]).await?,
    );
    let (mut tables, mut lists) = (Vec::new(), Vec::new());
    for (field, remover) in TABLES {
        let Some(old) = old_tables.make("get", [field]).await? else {
            continue;
        };
        let Some(table) = collection(&native, field, &["builtins:dict"]).await? else {
            continue;
        };
        for (group, handlers) in groups(&table).await? {
            let new = new_ones(&handlers, old.make("get", [&group]).await?).await?;
            if !new.is_empty() {
                tables.push(json!([field, remover, group, new]));
            }
        }
    }
    for field in LISTS {
        let Some(old) = old_lists.make("get", [field]).await? else {
            continue;
        };
        if let Some(handlers) = collection(&native, field, LIST_OR_DICT).await? {
            let new = new_ones(&handlers, Some(old)).await?;
            if !new.is_empty() {
                lists.push(json!([field, new]));
            }
        }
    }
    if tables.is_empty() && lists.is_empty() {
        return Ok(None);
    }
    let known = json!({"native": native, "tables": tables, "lists": lists});
    native.callback(CLEAN, known, &[]).await
}

/// Takes out the handlers of a plugin.
async fn remove(native: &Live<'_>) -> Done<()> {
    let drop = native.other(rewire!("_drop_native_entries"));
    for row in things(native, given("tables")).await? {
        let field: String = row.value(0).await?;
        let table = collection(native, &field, &["builtins:dict"]).await?;
        let remover: Option<String> = row.value(1).await?;
        let remover = match remover {
            Some(remover) => native.child(&remover).await?,
            None => None,
        };
        let Some(table) = table else {
            continue;
        };
        let group = made("operator:getitem", &(&row, 2));
        for handler in things(native, made("operator:getitem", &(&row, 3))).await? {
            if let Some(remover) = &remover
                && native.function("builtins:callable", [remover]).await?
                && table.call("__contains__", [&group]).await?
            {
                match remover.make("", (&handler, &group)).await {
                    Ok(_) => continue,
                    Err(error)
                        if ["KeyError", "ValueError", "TypeError"]
                            .contains(&error.class_name()) =>
                    {
                        tracing::debug!("a handler goes out of its table: {}", error.text());
                    }
                    Err(error) => return Err(error),
                }
            }
            let Some(handlers) = table.make("get", [&group]).await? else {
                continue;
            };
            if handlers.is_one_of(LIST_OR_DICT).await? {
                let ids = made("builtins:set", &[[made("builtins:id", &[&handler])]]);
                tell(&drop, "", (&handlers, ids)).await?;
                if !handlers.is_true().await? {
                    table.make("pop", (&group, Value::Null)).await?;
                }
            }
        }
    }
    for row in things(native, given("lists")).await? {
        let field: String = row.value(0).await?;
        if let Some(handlers) = collection(native, &field, LIST_OR_DICT).await? {
            let old = row.part_of("__getitem__", [1]).await?;
            tell(&drop, "", (handlers, ids(&old))).await?;
        }
    }
    Ok(())
}

/// Puts the handlers of the plugins into the library. The ones of an older version of a plugin go out before.
async fn wire(adapter: &Live<'_>) -> Done<()> {
    let wired = adapter.part("_plugin_handlers_wired").await?;
    let retire = adapter.other(rewire!("_retire_native_handlers"));
    let (native, item) = (given("native"), "operator:getitem");
    let mut plugins = Vec::new();
    for row in things(adapter, given("factories")).await? {
        let part = |place: usize| made(item, &(&row, place));
        let factory = row.part_of("__getitem__", [0]).await?;
        let mut name: Value = factory
            .known_field("__qualname__")
            .await?
            .unwrap_or_default();
        if !is_true(&name) {
            name = adapter.function("builtins:repr", [&factory]).await?;
        }
        let key = Tuple {
            items: (part(1), name),
        };
        let key = adapter.other("builtins:tuple").part_of("", [key]).await?;
        plugins.push((key, factory, part(1), row.make("__getitem__", [2]).await?));
    }
    let keys: Vec<_> = plugins.iter().map(|(key, ..)| key).collect();
    let keys = adapter.other("builtins:set").part_of("", [keys]).await?;
    for old in things(adapter, made("builtins:list", &[&wired])).await? {
        if !keys.call("__contains__", [&old]).await? {
            let clean = made(item, &(wired.part_of("pop", [&old]).await?, 1));
            tell(&retire, "", (clean, adapter, made(item, &(&old, 0)))).await?;
        }
    }
    for (key, factory, plugin, module) in &plugins {
        if let Some(old) = wired.make("get", [key]).await? {
            let is_same = match (module, old.make("__getitem__", [0]).await?) {
                (None, _) => true,
                (Some(module), Some(old)) => match old.make("", ()).await? {
                    Some(old) => old.same(module).await?,
                    None => false,
                },
                _ => false,
            };
            if is_same {
                continue;
            }
            tell(&retire, "", (made(item, &(old, 1)), adapter, plugin)).await?;
        }
        let before = adapter
            .made_by(rewire!("_snapshot_native_handlers"), [&native])
            .await?;
        let result = except(factory.make("", (&native, adapter)).await)?;
        let app = str_of(&adapter.field("name").await?);
        let shown = str_of(&key.value(0).await?);
        match result {
            Ok(_) => tracing::info!("[{app}] Wired native handlers from plugin '{shown}'"),
            Err(error) => {
                let error = error.text();
                tracing::error!("[{app}] Plugin '{shown}' handler factory raised: {error}");
            }
        }
        let clean = adapter
            .made_by(rewire!("_build_native_handler_cleanup"), (&native, before))
            .await?;
        let module = match module {
            Some(module) => made("weakref:ref", &[module]),
            None => Value::Null,
        };
        let row = Tuple {
            items: (module, clean),
        };
        wired.put("", key, row).await?;
    }
    Ok(())
}

/// The module that a factory comes from. A plugin that was loaded again has a new module, and then its handlers change.
async fn owner<'a>(factory: &Live<'a>) -> Done<Option<Live<'a>>> {
    const MODULE: &[&str] = &["types:ModuleType"];
    let (manager, name) = (factory.given("manager"), given("plugin_name"));
    if let Some(plugins) = collection(&manager, "_plugins", &["builtins:dict"]).await? {
        let mut loaded = plugins.make("get", [&name]).await?;
        if loaded.is_none() {
            for plugin in things(&plugins, run_in(&plugins, "values", Vec::new())).await? {
                let shown = plugin.child("manifest.name").await?;
                if let Some(shown) = shown
                    && shown.function("operator:eq", (&shown, &name)).await?
                {
                    loaded = Some(plugin);
                    break;
                }
            }
        }
        if let Some(plugin) = loaded
            && let Some(module) = plugin.child("module").await?
            && module.is_one_of(MODULE).await?
        {
            return Ok(Some(module));
        }
    }
    let (mut target, mut seen) = (factory.clone(), Vec::new());
    loop {
        let id = id_of(&target).await?;
        if seen.contains(&id) {
            break;
        }
        seen.push(id);
        if target.is_one_of(&["functools:partial"]).await? {
            target = target.part("func").await?;
            continue;
        }
        let Some(fields) = collection(&target, "__dict__", &["builtins:dict"]).await? else {
            break;
        };
        match fields.make("get", ["__wrapped__"]).await? {
            Some(inner) => target = inner,
            None => break,
        }
    }
    let function = target.child("__func__").await?;
    let function = function.unwrap_or_else(|| target.clone());
    let mut module: Value = function
        .known_field("__module__")
        .await?
        .unwrap_or_default();
    if !is_true(&module) {
        let class = target.other("builtins:type").part_of("", [&target]).await?;
        module = class.known_field("__module__").await?.unwrap_or_default();
    }
    if !module.is_string() {
        return Ok(None);
    }
    match target.other("sys:modules").make("get", [module]).await? {
        Some(module) if module.is_one_of(MODULE).await? => Ok(Some(module)),
        _ => Ok(None),
    }
}
