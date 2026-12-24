//! The hooks of a person: own Python functions that run at some moments of the gateway. It is `gateway/hooks.py` of
//! Hermes.
//!
//! Each folder in `hooks/` has a `HOOK.yaml`, which names the moments, and a `handler.py` with the function. A hook
//! that fails never stops the work of the gateway.

use std::{fs, path::Path};

use serde_json::{Value, json};

use super::{
    homes::as_path,
    objects::{things, wait_for},
};
use crate::gateway::{
    commands::step::{Step, except},
    python::{is_true, repr, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Tuple},
    },
};

const FOLDER: &str = "gateway.hooks:HOOKS_DIR";
const FOLDER_AT_START: &str = "gateway.hooks:_HOOKS_DIR_AT_IMPORT";
const HOME: &str = "gateway.hooks:get_hermes_home()";
const FIND: &str = "gateway.hooks:_resolve_hooks_dir";
const LOAD: &str = "gateway.hooks:_load_hook_dir";
const SKIP: &str = "gateway.hooks:_skip";
const REGISTRY: &str = "gateway.hooks:HookRegistry";

/// A method of a list of hooks. The work gets the list.
macro_rules! method {
    ($name:literal, |$own:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(concat!("gateway.hooks:", $name), |call $(, $param: $type)*| async {
            let $own = &Live::argument(call, "self");
            $work.await
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    plain!(FIND, &[FOLDER, FOLDER_AT_START, HOME], |call| {
        let (folder, usual): (HermesPath, HermesPath) =
            (call.need(FOLDER)?, call.need(FOLDER_AT_START)?);
        // Each profile has hooks of its own. Only a test changes the folder.
        if folder == usual {
            let HermesPath { path } = call.need(HOME)?;
            as_path(path.join("hooks"))
        } else {
            folder
        }
    }),
    flow!(SKIP, |call, name: Value, reason: String| async {
        let near = Live::name(call, "builtins:print");
        say(&near, &format!("Skipping {}: {reason}", str_of(&name))).await
    }),
    flow!(LOAD, |call, hook_dir: HermesPath| async {
        load(&Live::name(call, SKIP), &hook_dir.path).await
    }),
    method!("HookRegistry.__init__", |own| async {
        own.set("_handlers", json!({})).await?;
        own.set("_loaded_hooks", json!([])).await
    }),
    method!("HookRegistry.loaded_hooks", |own| async {
        let hooks = own.part("_loaded_hooks").await?;
        own.other("builtins:list").part_of("", [hooks]).await
    }),
    method!("HookRegistry.discover_and_load", |own| async {
        let folder: HermesPath = own.function(FIND, ()).await?;
        if !folder.path.exists() {
            return Ok(());
        }
        let hooks = fs::read_dir(&folder.path).map_err(|error| HermesError::os(&error))?;
        let mut hooks: Vec<_> = hooks.filter_map(|hook| Some(hook.ok()?.path())).collect();
        hooks.sort();
        for hook in hooks.into_iter().filter(|hook| hook.is_dir()) {
            let path = hook.display().to_string();
            let name = name_of(&hook);
            match except(own.made_by(LOAD, [as_path(hook)]).await)? {
                Ok(Some(hook)) => add(own, &hook, &path).await?,
                Ok(None) => {}
                Err(error) => {
                    let error = error.text();
                    say(own, &format!("Error loading hook {name}: {error}")).await?;
                }
            }
        }
        Ok::<_, HermesError>(())
    }),
    method!(
        "HookRegistry._resolve_handlers",
        |own, event_type: String| async {
            let all = own.other("builtins:list").part_of("", ()).await?;
            let any = event_type
                .split_once(':')
                .map(|(base, _)| format!("{base}:*"));
            for name in [Some(event_type), any].into_iter().flatten() {
                if let Some(some) = own.make("_handlers.get", [name]).await? {
                    all.call::<Value>("extend", [some]).await?;
                }
            }
            Ok::<_, HermesError>(all)
        }
    ),
    method!("HookRegistry.emit", |own, event_type: Value| async {
        let about = own.given("context");
        own.call::<Value>("emit_collect", (event_type, about))
            .await?;
        Ok::<_, HermesError>(())
    }),
    method!(
        "HookRegistry.emit_collect",
        |own, event_type: Value| async { run(own, &event_type).await }
    ),
    method!("ProfileHookRegistries.__init__", |own| async {
        own.set("_by_home", json!({})).await?;
        let lock = own.made_by("gateway.hooks:threading.Lock", ()).await?;
        own.set("_lock", lock).await
    }),
    method!("ProfileHookRegistries._active", |own| async {
        let home: Value = own.function("gateway.hooks:get_hermes_home", ()).await?;
        let key: Value = own
            .function("gateway.hooks:hermes_home_key", [home])
            .await?;
        if let Some(known) = own.make("_by_home.get", [&key]).await? {
            return Ok(known);
        }
        own.hold("_lock", async {
            // Another thread can have loaded them in the meantime.
            if let Some(known) = own.make("_by_home.get", [&key]).await? {
                return Ok(known);
            }
            let hooks = own.other(REGISTRY).part_of("", ()).await?;
            hooks.call::<Value>("discover_and_load", ()).await?;
            own.put("_by_home", &key, &hooks).await?;
            Ok(hooks)
        })
        .await
    }),
    method!("ProfileHookRegistries.loaded_hooks", |own| async {
        let hooks = own.part_of("_active", ()).await?;
        hooks.part("loaded_hooks").await
    }),
    method!("ProfileHookRegistries.discover_and_load", |own| async {
        own.part_of("_active", ()).await?;
        Ok::<_, HermesError>(())
    }),
    method!(
        "ProfileHookRegistries.emit",
        |own, event_type: Value| async {
            let hooks = own.part_of("_active", ()).await?;
            hooks
                .call::<Value>("emit", (event_type, own.given("context")))
                .await?;
            Ok::<_, HermesError>(())
        }
    ),
    method!(
        "ProfileHookRegistries.emit_collect",
        |own, event_type: Value| async {
            let hooks = own.part_of("_active", ()).await?;
            hooks
                .make("emit_collect", (event_type, own.given("context")))
                .await
        }
    ),
];

/// A line on the screen of the person who started the gateway.
async fn say(near: &Live<'_>, text: &str) -> Step<()> {
    let line = format!("[hooks] {text}");
    near.other("builtins:print")
        .call_named("", [line], json!({"flush": true}))
        .await
}

fn name_of(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// The name, the moments, the function and the description of a hook, or `None` for a folder without a hook.
async fn load<'a>(
    near: &Live<'a>,
    folder: &Path,
) -> Step<Option<Tuple<(Value, Live<'a>, Live<'a>, Value)>>> {
    let (about, handler) = (folder.join("HOOK.yaml"), folder.join("handler.py"));
    if !about.exists() || !handler.exists() {
        return Ok(None);
    }
    let name = name_of(folder);
    let skip = async |name: &Value, reason: &str| -> Step<()> {
        near.call::<Value>("", (name, reason)).await?;
        Ok(())
    };
    let text = fs::read(about).map_err(|error| HermesError::os(&error))?;
    let text = String::from_utf8(text)
        .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
    let text = text.trim_start_matches('\u{feff}');
    let read = near.other("gateway.hooks:yaml.safe_load");
    let about = match read.make("", [text]).await? {
        Some(about) if about.is_true().await? && about.is_one_of(&["builtins:dict"]).await? => {
            about
        }
        _ => {
            skip(&name.into(), "invalid HOOK.yaml").await?;
            return Ok(None);
        }
    };
    let name: Value = about.call("get", (json!("name"), name)).await?;
    let events = match about.make("get", ["events"]).await? {
        Some(events) if events.is_true().await? => events,
        _ => {
            skip(&name, "no events declared").await?;
            return Ok(None);
        }
    };
    let module = format!("hermes_hook_{}", str_of(&name));
    let module = near
        .made_by("gateway.hooks:import_user_code", (as_path(handler), module))
        .await?;
    let Some(module) = module else {
        skip(&name, "could not load handler.py").await?;
        return Ok(None);
    };
    let Some(handle) = module.child("handle").await? else {
        skip(&name, "no 'handle' function found").await?;
        return Ok(None);
    };
    let description = about.call("get", ("description", "")).await?;
    Ok(Some(Tuple {
        items: (name, events, handle, description),
    }))
}

/// Puts a loaded hook into the list, once for each of its moments.
async fn add(own: &Live<'_>, hook: &Live<'_>, path: &str) -> Step<()> {
    let name: Value = hook.value(0).await?;
    let (Some(events), Some(handle)) = (hook.item(1).await?, hook.item(2).await?) else {
        return Ok(());
    };
    let empty = async || own.other("builtins:list").part_of("", ()).await;
    for event in things(&events).await? {
        let handlers = own
            .part_of("_handlers.setdefault", (event, empty().await?))
            .await?;
        handlers.call::<Value>("append", [&handle]).await?;
    }
    let about = json!({
        "name": name, "description": hook.value::<Value>(3).await?, "events": events, "path": path,
    });
    own.call::<Value>("_loaded_hooks.append", [about]).await?;
    let events: Value = events.field("").await?;
    say(
        own,
        &format!(
            "Loaded hook '{}' for events: {}",
            str_of(&name),
            repr(&events)
        ),
    )
    .await
}

/// Calls the functions of this moment one after the other. Returns their answers that are not `None`.
async fn run<'a>(own: &Live<'a>, event: &Value) -> Step<Vec<Live<'a>>> {
    let handlers = own.part_of("_resolve_handlers", [event]).await?;
    let handlers = things(&handlers).await?;
    if handlers.is_empty() {
        return Ok(Vec::new());
    }
    let about = match own.given("context").child("").await? {
        Some(about) => about,
        None => own.other("builtins:dict").part_of("", ()).await?,
    };
    let mut answers = Vec::new();
    for handler in handlers {
        let work = async {
            let Some(answer) = handler.later("", (event, &about)).await? else {
                return Ok(None);
            };
            let is_work: Value = own
                .function("gateway.hooks:asyncio.iscoroutine", [&answer])
                .await?;
            if is_true(&is_work) {
                wait_for(&answer).await
            } else {
                Ok(Some(answer))
            }
        };
        match except(work.await)? {
            Ok(answer) => answers.extend(answer),
            Err(error) => {
                let (event, error) = (str_of(event), error.text());
                say(own, &format!("Error in handler for '{event}': {error}")).await?;
            }
        }
    }
    Ok(answers)
}
