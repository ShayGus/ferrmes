//! The settings and the keys of a profile are read in another thread before a message of the profile needs them. So a
//! slow service for the keys does not stop all other chats.
//!
//! A check of a person never says no because the settings are not there yet: it waits for them. The keys do not leave
//! Python. `scopes.rs` has the scopes, such as `authorization_scope`.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, is_a, must},
    busy::made,
    rules::{
        Call, HermesError, Rule,
        live::{Live, Scope},
        macros::{flow, inner},
        values::{Object, Tuple},
    },
    turn::tools::tell,
};

macro_rules! prefetch {
    ($name:literal) => {
        concat!("gateway.profile_scope_prefetch:", $name)
    };
}

const LOCK: &str = prefetch!("_LAST_LOCK");
const LAST: &str = prefetch!("_LAST_PREPARED");
const EPOCHS: &str = prefetch!("_LAST_EPOCH");
const REFRESHING: &str = prefetch!("_REFRESHING");
const KEY: &str = prefetch!("hermes_home_key");
const PREPARE: &str = prefetch!("prepare_profile_scope");
const CLEAR: &str = prefetch!("_clear_last_prepared");
const SCOPE: &str = prefetch!("authorization_scope");
const IS_READY: &str = prefetch!("authorization_scope_ready");
const MOVED: &str = prefetch!("_ScopeInvalidatedError");
const REFRESH: &str = prefetch!("_refresh_off_loop.<locals>._run_refresh");
const REFRESHED: &str = prefetch!("_refresh_off_loop.<locals>._done");
const PREPARE_CHECK: &str = prefetch!("with_authorization_prepare.<locals>.prepare");
/// The error of a service that has the settings and does not answer. It is a `SystemExit`, and it must not end the
/// gateway.
const UNAVAILABLE: &str = "hermes_cli.config_backend:ConfigBackendUnavailable";

const REMEMBER: &str = prefetch!("remember_prepared");
const PROFILE_SCOPE: &str = "gateway.run:_profile_runtime_scope";

const KEPT: &[&str] = &[
    "profile_home",
    "profile_homes",
    "check",
    "runner",
    "source",
    "scope_cm",
    "handler",
    "event",
    "adapter",
];

pub(super) const RULES: &[Rule] = &[
    flow!(CLEAR, |call| async {
        let home = Live::argument(call, "profile_home");
        // A path that is no path has nothing to forget.
        contained(&home, forget(&home).await).await.map(drop)
    })
    .keeps(KEPT),
    flow!(PREPARE, |call, fresh: bool| async {
        Box::pin(prepare(&Live::argument(call, "profile_home"), fresh)).await
    })
    .keeps(KEPT),
    flow!(prefetch!("_last_prepared"), |call| async {
        let home = Live::argument(call, "profile_home");
        let key: Value = home.function(KEY, [&home]).await?;
        let (lock, last) = (home.other(LOCK), home.other(LAST));
        lock.hold("", last.make("get", [key])).await
    })
    .keeps(KEPT),
    flow!(prefetch!("_refresh_off_loop"), |call| async {
        refresh(&Live::argument(call, "profile_home")).await
    })
    .keeps(KEPT),
    flow!(REFRESH, |call| async {
        let home = Live::argument(call, "profile_home");
        let fresh = json!({"fresh": true});
        let prepared = home.other(PREPARE);
        let prepared = prepared.make_named("", [path(&home)], fresh).await;
        if let Err(error) = contained(&home, prepared).await? {
            home.function::<()>(CLEAR, [&home]).await?;
            let home = shown(&home).await?;
            tracing::debug!("Off-loop refresh of {home} failed; cleared stale policy: {error}");
        }
        Ok(())
    })
    .keeps(KEPT),
    inner!(REFRESHED, |call, key: Value| async {
        let lock = Live::name(call, LOCK);
        let running = lock.other(REFRESHING);
        // The task is at its end, so nobody waits for it here.
        let pop = running.later("pop", (key, Value::Null));
        lock.hold("", pop).await.map(drop)
    })
    .keeps(&["_done_task"]),
    flow!(prefetch!("await_authorization_ready"), |call| async {
        let Some(home) = Live::optional(call, "profile_home") else {
            return Ok(());
        };
        if home.function(IS_READY, [&home]).await? {
            return Ok(());
        }
        let wait = async {
            let refresh = home.other(prefetch!("_refresh_off_loop"));
            let refresh = must(refresh.later("", [path(&home)]).await?)?;
            home.function::<Value>("asyncio:shield", [refresh]).await
        };
        // After an error, the check meets the same one, and it knows what to do.
        let waited = wait.await;
        contained(&home, waited).await.map(drop)
    })
    .keeps(KEPT),
    flow!(prefetch!("with_authorization_prepare"), |call| async {
        let check = Live::argument(call, "check");
        let known = json!({"profile_home": Object::argument("profile_home")});
        let prepare = check.callback(PREPARE_CHECK, known, &[]).await?;
        check.set("prepare", prepare).await?;
        Ok(check)
    })
    .keeps(KEPT),
    flow!(PREPARE_CHECK, |call| async {
        let wait = Live::name(call, prefetch!("await_authorization_ready"));
        tell(&wait, "", [Object::argument("profile_home")]).await
    })
    .keeps(KEPT),
    flow!(SCOPE, |call, hydrate_secrets: bool, snapshot: bool| async {
        authorization_scope(call, hydrate_secrets, snapshot).await
    })
    .keeps(KEPT),
    flow!(prefetch!("prepared_profile_runtime_scope"), |call| async {
        let home = Live::argument(call, "profile_home");
        let prepared = home.other(PREPARE).part_of("", [&home]).await?;
        let terminal = json!({"prepared_terminal_scope": part(&prepared, 1)});
        let scope = home.other(PROFILE_SCOPE);
        let known = home.other(REMEMBER);
        let work = known.within("", (&home, read(&prepared), part(&prepared, 2)), body(call));
        let place = (path(&home), part(&prepared, 0));
        scope.within_named("", place, terminal, work).await
    })
    .keeps(KEPT),
    flow!(
        prefetch!("prefetched_profile_scopes"),
        |call, launch: bool, fresh: bool| async {
            let mut scopes = Vec::new();
            let mut done = Box::pin(prefetch(call, launch, fresh, &mut scopes)).await;
            if done.is_ok() {
                done = body(call).await;
            }
            for scope in scopes.into_iter().rev() {
                done = scope.leave(done).await;
            }
            done
        }
    )
    .keeps(KEPT),
    flow!(
        prefetch!("under_authorization_home"),
        |call, settle: bool| async {
            let check = Live::argument(call, "check");
            let Some(home) = Live::optional(call, "profile_home") else {
                return check.later("", ()).await;
            };
            if settle {
                let settled = home.other(prefetch!("authorize_under"));
                return settled.later("", (path(&home), check)).await;
            }
            let scope = home.other(SCOPE);
            scope.within("", [path(&home)], check.later("", ())).await
        }
    )
    .keeps(KEPT),
    flow!(
        prefetch!("authorize_under"),
        |call, hydrate_secrets: bool| async {
            let check = Live::argument(call, "check");
            authorize(&check, hydrate_secrets).await
        }
    )
    .keeps(KEPT),
    flow!(IS_READY, |call| async {
        let Some(home) = Live::optional(call, "profile_home") else {
            return Ok(true);
        };
        if !home.function(prefetch!("_on_loop"), ()).await? {
            return Ok(true);
        }
        let known = home.other(prefetch!("prepared_for"));
        if known.make("", [path(&home)]).await?.is_some() {
            return Ok(true);
        }
        let is_loaded = "hermes_cli.env_loader:secret_sources_ready";
        home.function(is_loaded, [path(&home)]).await
    })
    .keeps(KEPT),
    flow!(prefetch!("_on_loop"), |call| async {
        has_loop(&Live::name(call, LOCK)).await
    }),
    flow!(prefetch!("authorize_prepared"), |call| async {
        Box::pin(authorize_prepared(&Live::argument(call, "runner"))).await
    })
    .keeps(KEPT),
    flow!(prefetch!("run_platform_event_in_scope"), |call| async {
        let scope = Live::argument(call, "scope_cm");
        let handler = scope.given("handler");
        let work = handler.make("", (scope.given("event"), scope.given("source")));
        match scope.hold("", work).await {
            Err(error) if is_a(&scope, &error, &[UNAVAILABLE]).await? => {
                let home = scope.given_or_none("profile_home");
                let name = match &home {
                    Some(home) => {
                        home.function::<()>(CLEAR, [home]).await?;
                        shown(home).await?
                    }
                    None => "None".to_owned(),
                };
                tracing::warn!(
                    "Dropping platform event for {name}: config backend unavailable: {error}"
                );
                Ok(None)
            }
            done => done,
        }
    })
    .keeps(KEPT),
    flow!(prefetch!("prefetched_delivery_scopes"), |call| async {
        for_delivery(&Live::argument(call, "adapter")).await
    })
    .keeps(KEPT),
];

/// Whether the thread of this call has an event loop. Other chats wait when it stops.
pub async fn has_loop(near: &Live<'_>) -> Done<bool> {
    match near.made_by("asyncio:get_running_loop", ()).await {
        Ok(_) => Ok(true),
        Err(error) if error.is("builtins:RuntimeError") => Ok(false),
        Err(error) => Err(error),
    }
}

/// `except (Exception, ConfigBackendUnavailable):`.
async fn contained<T>(near: &Live<'_>, result: Done<T>) -> Done<Done<T>> {
    match result {
        Err(error) if error.is_cancel() && !is_a(near, &error, &[UNAVAILABLE]).await? => Err(error),
        result => Ok(result),
    }
}

/// `Path(home)`.
fn path(home: &Live<'_>) -> Value {
    made("pathlib:Path", &[home])
}

/// The path for a line of the log.
async fn shown(home: &Live<'_>) -> Done<String> {
    home.function("builtins:str", [home]).await
}

/// The settings of the profile are not good any more, also those that another thread reads at this moment.
async fn forget(home: &Live<'_>) -> Done<()> {
    let key: Value = home.function(KEY, [path(home)]).await?;
    let (lock, last, epochs) = (home.other(LOCK), home.other(LAST), home.other(EPOCHS));
    let work = async {
        last.make("pop", (&key, Value::Null)).await?;
        let epoch: u64 = epochs.call("get", (&key, 0)).await?;
        epochs.put("", &key, epoch + 1).await
    };
    lock.hold("", work).await
}

/// The keys, the settings of the terminal and the number of the scope.
async fn prepare<'a>(home: &Live<'a>, is_fresh: bool) -> Done<Live<'a>> {
    let number = home.other(prefetch!("scope_generation"));
    let with_number = |prepared: Live<'a>, number: Value| {
        let number = Tuple { items: (number,) };
        home.other("operator:add").part_of("", (prepared, number))
    };
    let (lock, last, epochs) = (home.other(LOCK), home.other(LAST), home.other(EPOCHS));
    let moved = |text: String| HermesError::new(MOVED, text);
    for _ in 0..2 {
        let before: Value = number.call("", ()).await?;
        if !is_fresh {
            let known = home.made_by(prefetch!("prepared_for"), [home]).await?;
            if let Some(known) = known {
                return with_number(known, before).await;
            }
        }
        let key: Value = home.function(KEY, [home]).await?;
        let epoch: u64 = lock.hold("", epochs.call("get", (&key, 0))).await?;
        let read = [
            json!(Object::name(
                "gateway.run_profile_scope:prepare_profile_runtime_scope"
            )),
            path(home),
            json!(Object::name("gateway.run:_load_profile_secret_scope")),
            json!(Object::name("gateway.run:_profile_runtime_scope")),
        ];
        let prepared = home.other("asyncio:to_thread").part_of("", read).await?;
        let work = async {
            if epochs.call::<u64>("get", (&key, 0)).await? != epoch {
                return Ok(None);
            }
            let is_same = number.call::<Value>("", ()).await? == before;
            if is_same {
                last.put("", &key, &prepared).await?;
            }
            Ok(Some(is_same))
        };
        match lock.hold("", work).await? {
            Some(true) => return with_number(prepared, before).await,
            Some(false) => {}
            None => {
                let home = shown(home).await?;
                let what = "was invalidated during preparation";
                return Err(moved(format!("profile scope for {home} {what}")));
            }
        }
    }
    let home = shown(home).await?;
    let what = "changed during preparation";
    Err(moved(format!("profile scope generation for {home} {what}")))
}

/// The task that reads the settings again. There is only one for a profile at a time.
async fn refresh<'a>(home: &Live<'a>) -> Done<Live<'a>> {
    let key: Value = home.function(KEY, [home]).await?;
    let (lock, running) = (home.other(LOCK), home.other(REFRESHING));
    let work = async {
        if let Some(task) = running.later("get", [&key]).await? {
            return Ok((task, false));
        }
        let work = home.callback(REFRESH, json!({"profile_home": home}), &[]);
        let work = made("operator:call", &[work.await?]);
        let start = home
            .other("asyncio:get_running_loop")
            .part_of("", ())
            .await?;
        let task = must(start.later("create_task", [work]).await?)?;
        running.put("", &key, &task).await?;
        Ok((task, true))
    };
    let (task, is_new) = lock.hold("", work).await?;
    if is_new {
        let end = home.callback(REFRESHED, json!({"key": key}), &["_done_task"]);
        tell(&task, "add_done_callback", [end.await?]).await?;
    }
    Ok(task)
}

/// Asks whether a person may write, with the settings of the profile. A no from old settings does not count.
async fn authorize<'a>(check: &Live<'a>, hydrate: bool) -> Done<Option<Live<'a>>> {
    let home = check.given("profile_home");
    let home = home.made_by("pathlib:Path", [&home]).await?;
    let home = must(home)?;
    let scope = home.other(SCOPE);
    let is_ready: bool = home.function(IS_READY, [&home]).await?;
    let last = home.other(prefetch!("_last_prepared"));
    if is_ready || last.make("", [&home]).await?.is_some() {
        let named = json!({"hydrate_secrets": hydrate});
        let work = async {
            let verdict = check.later("", ()).await?;
            let is_yes = match &verdict {
                Some(verdict) => verdict.is_true().await?,
                None => false,
            };
            Ok((is_yes || is_ready).then_some(verdict))
        };
        if let Some(verdict) = scope.within_named("", [&home], named, work).await? {
            return Ok(verdict);
        }
    }
    let named = json!({"snapshot": false});
    let work = check.later("", ());
    scope.within_named("", [&home], named, work).await
}

/// The same check for a message, which can wait until the settings are there.
async fn authorize_prepared<'a>(run: &Live<'a>) -> Done<Option<Live<'a>>> {
    let source = run.given("source");
    let own = run.given_or_none("check");
    let check = || match &own {
        Some(check) => check.later("", ()),
        None => run.later("_is_user_authorized_for_source", [&source]),
    };
    let find = "_authorization_home_for_source";
    let Some(home) = run.make(find, [&source]).await? else {
        return check().await;
    };
    let prepared = run.other(PREPARE).part_of("", [path(&home)]).await;
    let prepared = match contained(run, prepared).await? {
        Ok(prepared) => prepared,
        Err(error) if is_a(run, &error, &[MOVED]).await? => {
            let home = shown(&home).await?;
            tracing::debug!(
                "Authorization preparation for {home} was invalidated; checking as main: {error}"
            );
            return check().await;
        }
        Err(error) => {
            // Without the settings nobody may write.
            run.function::<()>(CLEAR, [&home]).await?;
            let home = shown(&home).await?;
            tracing::debug!(
                "Off-loop authorization preparation for {home} failed; refusing: {error}"
            );
            return match own {
                Some(_) => Ok(None),
                None => run.made_by("builtins:bool", ()).await,
            };
        }
    };
    let known = (&home, read(&prepared), part(&prepared, 2));
    run.other(REMEMBER).within("", known, check()).await
}

/// One of the three things that [`prepare`] gives.
fn part(prepared: &Live<'_>, index: u8) -> Value {
    made("operator:getitem", &(prepared, index))
}

/// The keys and the settings of the terminal.
fn read(prepared: &Live<'_>) -> Tuple<(Value, Value)> {
    Tuple {
        items: (part(prepared, 0), part(prepared, 1)),
    }
}

/// The work of the caller inside of a scope.
async fn body(call: &Call) -> Done<()> {
    call.give::<Value>(Value::Null).await.map(drop)
}

/// The scope for a check of a person that cannot wait. While the keys of the profile come from a service, the last known
/// ones answer, and another thread reads the new ones.
async fn authorization_scope(call: &Call, hydrate: bool, use_last: bool) -> Done<()> {
    let home = Live::argument(call, "profile_home");
    let home = must(home.made_by("pathlib:Path", [&home]).await?)?;
    let key: Value = home.function(KEY, [&home]).await?;
    let (lock, known, epochs) = (home.other(LOCK), home.other(LAST), home.other(EPOCHS));
    let epoch: u64 = lock.hold("", epochs.call("get", (&key, 0))).await?;
    let is_ready: bool = home.function(IS_READY, [&home]).await?;
    let last = if is_ready || !use_last {
        None
    } else {
        home.made_by(prefetch!("_last_prepared"), [&home]).await?
    };
    if last.is_some() {
        let refresh = home.other(prefetch!("_refresh_off_loop"));
        refresh.later("", [&home]).await?;
    }
    let of_last = |index| last.as_ref().map(|last| part(last, index));
    let pull = hydrate || !(is_ready || use_last);
    let work = async {
        let is_new = last.is_none() && (is_ready || pull);
        if is_new && home.function(prefetch!("_on_loop"), ()).await? {
            let bound = home.other("hermes_scope:current_state");
            let bound = bound.part_of("", ()).await?;
            if let Some(secrets) = bound.child("secrets").await? {
                let secrets = made("builtins:dict", &[secrets.part("mapping").await?]);
                let items = (secrets, bound.child("terminal").await?);
                let keep = async {
                    if epochs.call::<u64>("get", (&key, 0)).await? == epoch {
                        known.put("", &key, Tuple { items }).await?;
                    }
                    Ok(())
                };
                lock.hold("", keep).await?;
            }
        }
        body(call).await
    };
    let named = json!({"hydrate_secrets": pull, "prepared_terminal_scope": of_last(1)});
    let scope = home.other(PROFILE_SCOPE);
    scope
        .within_named("", (&home, of_last(0)), named, work)
        .await
}

/// Reads the settings of several profiles for the work of the caller. A profile that fails has its error later, where
/// the work needs its settings.
async fn prefetch<'a>(
    call: &'a Call,
    with_launch: bool,
    is_fresh: bool,
    scopes: &mut Vec<Scope<'a>>,
) -> Done<()> {
    let homes = Live::argument(call, "profile_homes");
    let known = homes.other(REMEMBER);
    let mut seen = Vec::new();
    for home in homes.items().await? {
        let name: Value = home.field("").await?;
        if seen.contains(&name) {
            continue;
        }
        seen.push(name);
        let named = json!({"fresh": is_fresh});
        let prepared = home.other(PREPARE).part_of_named("", [path(&home)], named);
        let prepared = prepared.await;
        let scope = match contained(&home, prepared).await? {
            Ok(prepared) => (&home, json!(read(&prepared)), part(&prepared, 2)),
            Err(error) => {
                home.function::<()>(CLEAR, [&home]).await?;
                let name = shown(&home).await?;
                tracing::debug!(
                    "Off-loop scope preparation for {name} failed; the body binds it inline: {error}"
                );
                if !is_fresh {
                    continue;
                }
                // The old settings must not answer either.
                let number = made(prefetch!("scope_generation"), &json!([]));
                (&home, Value::Null, number)
            }
        };
        scopes.push(known.open("", scope, json!({})).await?);
    }
    if with_launch {
        let launch = homes.other("tui_gateway.launch_profile_policy:prepare_launch_profile_scope");
        let launch = launch.make("", ()).await;
        match contained(&homes, launch).await? {
            Ok(Some(launch)) => {
                let scope = (
                    part(&launch, 0),
                    part(&launch, 1),
                    part(&launch, 2),
                    "launch",
                );
                scopes.push(known.open("", scope, json!({})).await?);
            }
            Ok(None) => {}
            Err(error) => tracing::debug!(
                "Off-loop launch scope preparation failed; the body binds it inline: {error}"
            ),
        }
    }
    Ok(())
}

/// The settings that an answer needs: those of the bot, those of the profile of the chat and those of the gateway.
async fn for_delivery<'a>(adapter: &Live<'a>) -> Done<Live<'a>> {
    let run = adapter.child("gateway_runner").await?;
    let source = adapter.given("event").child("source").await?;
    let (Some(run), Some(source)) = (run, source) else {
        let nothing = adapter.other("contextlib:nullcontext");
        return nothing.part_of("", ()).await;
    };
    let mut homes = Vec::new();
    if run.is_on("config.multiplex_profiles").await? {
        let find = async {
            let of_bot = run
                .make("_authorization_home_for_source", [&source])
                .await?;
            let of_chat = run
                .make("_resolve_profile_home_for_source", [&source])
                .await?;
            Ok(vec![of_bot, of_chat])
        };
        let found = find.await;
        match contained(&run, found).await? {
            Ok(found) => homes = found,
            Err(error) => {
                let source = shown(&source).await?;
                tracing::debug!(
                    "Delivery scope homes unresolvable for {source}; binding inline: {error}"
                );
            }
        }
    }
    let scopes = adapter.other(prefetch!("prefetched_profile_scopes"));
    let named = json!({"launch": true});
    scopes.part_of_named("", [homes], named).await
}
