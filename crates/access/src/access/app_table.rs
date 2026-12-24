//! The table of the chat apps. It is the class `PlatformRegistry` of `gateway/platform_registry.py` of Hermes;
//! `app_list.rs` has the functions that decide with it.
//!
//! An app can be in the table for all profiles, or for one home only. Most apps are there first with a loader: a
//! function that loads the plugin of the app when somebody asks for the app the first time. Two threads can ask at the
//! same time. Then one loads the app, and the other one waits for it.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::{
    adapters::text,
    ask::{Done, except, is_a, must, things},
};
use crate::{
    commands::step::bound,
    python::strip,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, Set, Tuple, is_true},
    },
};

const MODULE: &str = "gateway.platform_registry:platform_registry";
const DEPS: &str = "gateway.platform_registry:_OFF_LOOP_DEPS_RESULT";
/// The Python code that asks Rust. In a list of calls, it is not a caller.
const ASKS_RUST: &str = "ferrmes_rules";

/// A function of the module.
macro_rules! list {
    ($name:literal, |$near:ident, $call:ident| $work:expr) => {
        function!(concat!("gateway.platform_registry:", $name), &[], |$call| {
            let $near = Live::name(&$call, MODULE);
            $work.map(|done| json!(done))
        })
    };
}

/// A method of the table that works while no other thread changes the table.
macro_rules! table {
    ($name:literal, |$table:ident, $call:ident| $work:expr) => {
        list!($name, |near, $call| {
            let $table = &Table::of(&near);
            $table.locked($work).await
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    list!("_plugin_scope_from_callable", |near, _call| {
        let find = "tools.registry:registry.plugin_scope_for_callable";
        scope_from(&near, find, json!(near.given("callback"))).await
    }),
    list!("_caller_plugin_scope", |near, _call| async {
        let Ok(module) = except(caller(&near).await)? else {
            return Ok(Value::Null);
        };
        if module.is_empty() {
            // The class of a function without a module is one of Python itself, so it has no plugin.
            return Ok(Value::Null);
        }
        let find = "tools.registry:registry.plugin_scope_for_module";
        scope_from(&near, find, module.into()).await
    }
    .await),
    list!("PlatformEntry.__post_init__", |near, _call| async {
        let entry = near.given("self");
        let factory = entry.part("adapter_factory").await?;
        let class = "gateway.platform_registry:AdapterFactory";
        if factory.is_one_of(&[class]).await?
            && factory.field::<Value>("name").await? != entry.field::<Value>("name").await?
        {
            let text = "The adapter factory and registered platform must have the same name";
            return Err(HermesError::new("builtins:ValueError", text));
        }
        Ok(())
    }
    .await),
    list!("PlatformRegistry.__init__", |near, _call| {
        start(&near.given("self")).await
    }),
    list!("PlatformRegistry.current_scope_key", |near, _call| {
        let key = "gateway.platform_registry:hermes_home_key";
        near.function::<Value>(key, ()).await
    }),
    list!("PlatformRegistry._scope_maps", |near, call| {
        let (scope, create): (Value, Value) = (call.get("scope")?, call.get("create")?);
        let rows = Table::of(&near).rows(&scope, is_true(&create)).await;
        rows.map(|Rows { entries, loaders }| Tuple {
            items: (entries, loaders),
        })
    }),
    list!("PlatformRegistry._registration_state", |near, call| {
        let key = Key::of(call.get("scope")?, call.get("name")?);
        let create: Value = call.get("create")?;
        let state = Table::of(&near).state(&key, is_true(&create)).await;
        state.map(|items| Tuple { items })
    }),
    list!("PlatformRegistry._prune_scope", |near, call| {
        let scope: Value = call.get("scope")?;
        Table::of(&near).drop_empty(&scope).await
    }),
    table!("PlatformRegistry.register_deferred", |table, call| {
        let key = Key::of(call.get("scope")?, call.get("name")?);
        async move {
            let rows = table.rows(key.scope(), true).await?;
            // A new plugin with the name of an old one gets its own try.
            table.forget(&key).await?;
            if !has(&rows.entries, key.name()).await? {
                let loader = table.this.given("loader");
                rows.loaders.put("", key.name(), loader).await?;
            }
            Ok(())
        }
    }),
    list!("PlatformRegistry.note_activation_env", |near, call| {
        let name: Value = call.get("name")?;
        async {
            let table = Table::of(&near);
            let given = near.given("env_names");
            let mut names: BTreeSet<String> = BTreeSet::new();
            if given.is_true().await? {
                for one in things(&near, json!(given)).await? {
                    let one: String = near.function("builtins:str", [one]).await?;
                    names.insert(strip(&one).to_owned());
                }
            }
            names.remove("");
            let add = async {
                let all = table.part("_activation_env").await?;
                let known: Option<Set<String>> = all.call("get", [&name]).await?;
                names.extend(known.into_iter().flat_map(|known| known.items));
                all.put("", &name, frozen(names)).await
            };
            table.locked(add).await
        }
        .await
    }),
    table!("PlatformRegistry.activation_env", |table, call| {
        let name: Value = call.get("name")?;
        async move {
            let names = table.part("_activation_env").await?;
            let names = names.make("get", (name, frozen(BTreeSet::new()))).await?;
            Ok(names)
        }
    }),
    table!("PlatformRegistry.snapshot_registration", |table, call| {
        let key = Key::of(call.get("scope")?, call.get("name")?);
        async move {
            let items = table.state(&key, false).await?;
            Ok(Tuple { items })
        }
    }),
    table!("PlatformRegistry.restore_registration", |table, call| {
        let key = Key::of(call.get("scope")?, call.get("name")?);
        async move {
            let now = table.state(&key, true).await?;
            let (current, before) = (table.this.given("current"), table.this.given("previous"));
            let current = (current.item(0).await?, current.item(1).await?);
            // Somebody else changed the row since the plugin came. That row stays.
            if !is_same(now.0.as_ref(), current.0.as_ref()).await?
                || !is_same(now.1.as_ref(), current.1.as_ref()).await?
            {
                return Ok(false);
            }
            let rows = table.rows(key.scope(), false).await?;
            replace(&rows.entries, key.name(), before.item(0).await?).await?;
            replace(&rows.loaders, key.name(), before.item(1).await?).await?;
            if has(&table.part("_inflight").await?, &key.0).await? {
                let cancelled = table.part("_cancelled_inflight").await?;
                cancelled.run("add", [&key.0]).await?;
            }
            pop(&table.part("_consumed_loaders").await?, &key.0).await?;
            table.drop_empty(key.scope()).await?;
            Ok(true)
        }
    }),
    list!("PlatformRegistry._resolve", |near, call| {
        let (name, scope): (Value, Value) = (call.get("name")?, call.get("scope")?);
        Table::of(&near).load(name, scope).await
    }),
    table!(
        "PlatformRegistry.is_deferred_load_cancelled",
        |table, call| {
            let key = Key::of(call.get("scope")?, call.get("name")?);
            async move { has(&table.part("_cancelled_inflight").await?, &key.0).await }
        }
    ),
    table!("PlatformRegistry._pending_names", |table, call| {
        let scope: Value = call.get("active_scope")?;
        table.waiting(scope)
    }),
    list!("PlatformRegistry.pending_names", |near, _call| async {
        let table = Table::of(&near);
        let scope = table.home().await?;
        table.this.call::<Value>("_pending_names", [scope]).await
    }
    .await),
    table!("PlatformRegistry.loaded_entry_any_scope", |table, call| {
        let name: Value = call.get("name")?;
        async move {
            let home = table.home().await?;
            let own = table.rows(&home, false).await?.entries;
            let general = table.part("_entries").await?;
            for entries in [own, general] {
                if let Some(entry) = entries.make("get", [&name]).await? {
                    return Ok(Some(entry));
                }
            }
            let others = table.part("_scoped_entries").await?;
            let others = others.part_of("values", ()).await?;
            for entries in things(&table.this, json!(others)).await? {
                if has(&entries, &name).await? {
                    return entries.make("__getitem__", [&name]).await;
                }
            }
            Ok(None)
        }
    }),
    table!("PlatformRegistry.loaded_entries", |table, _call| {
        table.entries()
    }),
    table!("PlatformRegistry.register", |table, call| {
        let scope: Value = call.get("scope")?;
        table.add(scope)
    }),
    table!("PlatformRegistry.forget_failed_loads", |table, call| {
        let scope: Value = call.get("scope")?;
        async move {
            let failed = table.this.part_of("_failed_loads.copy", ()).await?;
            for key in keys(&failed).await? {
                if *key.scope() == scope {
                    failed.run("discard", [&key.0]).await?;
                }
            }
            table.this.set("_failed_loads", failed).await
        }
    }),
    table!("PlatformRegistry.unregister", |table, call| {
        let (name, scope): (Value, Value) = (call.get("name")?, call.get("scope")?);
        table.remove(name, scope)
    }),
    list!("PlatformRegistry._load_pending", |near, call| {
        let key = Key::of(call.get("scope")?, call.get("name")?);
        Table::of(&near).must_wait(&key).await
    }),
    list!("PlatformRegistry.get", |near, call| {
        let name: Value = call.get("name")?;
        Table::of(&near).entry(&name).await
    }),
    list!("PlatformRegistry.all_entries", |near, _call| async {
        let table = Table::of(&near);
        table.this.call::<()>("_resolve_all", ()).await?;
        table.locked(table.entries()).await
    }
    .await),
    table!("PlatformRegistry.registered_names", |table, _call| async {
        let own = table.rows(&table.home().await?, false).await?;
        let general = table.rows(&Value::Null, false).await?;
        let mut names = BTreeSet::new();
        for rows in [own, general] {
            for part in [rows.entries, rows.loaders] {
                let part: Vec<String> = part.function("builtins:list", [&part]).await?;
                names.extend(part);
            }
        }
        Ok(free(names))
    }),
    table!(
        "PlatformRegistry.required_env_names",
        |table, _call| async {
            let own = table.rows(&table.home().await?, false).await?;
            let general = table.rows(&Value::Null, false).await?;
            let mut names = BTreeSet::new();
            for rows in [general, own] {
                let entries = rows.entries.part_of("values", ()).await?;
                for entry in things(&table.this, json!(entries)).await? {
                    let needed = entry.part("required_env").await?;
                    let needed: Vec<Value> = entry.function("builtins:list", [needed]).await?;
                    names.extend(needed.iter().filter_map(Value::as_str).map(str::to_owned));
                }
            }
            Ok(free(names))
        }
    ),
    table!("PlatformRegistry.is_registered", |table, call| {
        let name: Value = call.get("name")?;
        async move {
            let home = table.home().await?;
            let own = table.rows(&home, false).await?.entries;
            Ok(has(&own, &name).await?
                || has(&table.part("_entries").await?, &name).await?
                || table.must_wait(&Key::of(home, name)).await?)
        }
    }),
    list!("PlatformRegistry.deps_resolved_off_loop", |_near, call| {
        bound(&call, DEPS, Object::argument("deps_ok")).await
    }),
];

/// A row: the home, or `None` for all homes, and the name of the app.
#[derive(Clone)]
struct Key(Tuple<(Value, Value)>);

impl Key {
    const fn of(scope: Value, name: Value) -> Self {
        let items = (scope, name);
        Self(Tuple { items })
    }

    const fn scope(&self) -> &Value {
        &self.0.items.0
    }

    const fn name(&self) -> &Value {
        &self.0.items.1
    }
}

/// The rows of one home or of all homes.
struct Rows<'a> {
    entries: Live<'a>,
    loaders: Live<'a>,
}

/// What a thread does that asks for an app without an entry.
enum Next<'a> {
    Nothing,
    /// Another thread loads it now.
    Wait(Live<'a>),
    Load {
        loader: Live<'a>,
        key: Key,
        done: Live<'a>,
    },
}

struct Table<'a> {
    this: Live<'a>,
}

impl<'a> Table<'a> {
    fn of(near: &Live<'a>) -> Self {
        let this = near.given("self");
        Self { this }
    }

    async fn locked<T>(&self, work: impl Future<Output = Done<T>>) -> Done<T> {
        self.this.hold("_lock", work).await
    }

    async fn part(&self, name: &str) -> Done<Live<'a>> {
        self.this.part(name).await
    }

    /// The home of the profile that works now.
    async fn home(&self) -> Done<Value> {
        self.this.call("current_scope_key", ()).await
    }

    async fn rows(&self, scope: &Value, create: bool) -> Done<Rows<'a>> {
        let part = async |general: &str, of_homes: &str| {
            if scope.is_null() {
                return self.part(general).await;
            }
            let homes = self.part(of_homes).await?;
            let ask = if create { "setdefault" } else { "get" };
            homes.part_of(ask, (scope, json!({}))).await
        };
        let entries = part("_entries", "_scoped_entries").await?;
        let loaders = part("_deferred", "_scoped_deferred").await?;
        Ok(Rows { entries, loaders })
    }

    /// The entry and the loader of an app. The loader can be at work, or it worked already.
    async fn state(&self, key: &Key, create: bool) -> Done<(Option<Live<'a>>, Option<Live<'a>>)> {
        let rows = self.rows(key.scope(), create).await?;
        let entry = rows.entries.make("get", [key.name()]).await?;
        let mut loader = rows.loaders.make("get", [key.name()]).await?;
        for used in ["_inflight_loaders", "_consumed_loaders"] {
            if entry.is_none() && loader.is_none() {
                loader = self.part(used).await?.make("get", [&key.0]).await?;
            }
        }
        Ok((entry, loader))
    }

    /// Forgets a home without apps.
    async fn drop_empty(&self, scope: &Value) -> Done<()> {
        if scope.is_null() {
            return Ok(());
        }
        for part in ["_scoped_entries", "_scoped_deferred"] {
            let homes = self.part(part).await?;
            let is_empty = match homes.make("get", [scope]).await? {
                Some(rows) => rows.length().await? == 0,
                None => true,
            };
            if is_empty {
                pop(&homes, scope).await?;
            }
        }
        Ok(())
    }

    /// Forgets how the last loader of the app ended.
    async fn forget(&self, key: &Key) -> Done<()> {
        pop(&self.part("_consumed_loaders").await?, &key.0).await?;
        let failed = self.part("_failed_loads").await?;
        failed.run("discard", [&key.0]).await
    }

    /// All loaded apps that the profile of now can use.
    async fn entries(&self) -> Done<Live<'a>> {
        let all = self.this.other("builtins:dict");
        let all = all.part_of("", [self.part("_entries").await?]).await?;
        let own = self.rows(&self.home().await?, false).await?.entries;
        all.run("update", [own]).await?;
        let entries = all.part_of("values", ()).await?;
        must(all.made_by("builtins:list", [entries]).await?)
    }

    /// Whether somebody must load the app first, or loads it now. The table is locked.
    async fn must_wait(&self, key: &Key) -> Done<bool> {
        let name = key.name();
        let own = self.rows(key.scope(), false).await?.loaders;
        if has(&own, name).await? {
            return Ok(true);
        }
        if !has(&self.part("_entries").await?, name).await?
            && has(&self.part("_deferred").await?, name).await?
        {
            return Ok(true);
        }
        let at_work = self.part("_inflight").await?;
        let general = Key::of(Value::Null, name.clone());
        Ok(has(&at_work, &key.0).await? || has(&at_work, &general.0).await?)
    }

    /// The apps that nobody loaded yet, first those of the home.
    async fn waiting(&self, home: Value) -> Done<Vec<String>> {
        let names = async |loaders: Live<'a>| -> Done<BTreeSet<String>> {
            let names: Vec<String> = loaders.function("builtins:list", [&loaders]).await?;
            Ok(names.into_iter().collect())
        };
        let mut own = names(self.rows(&home, false).await?.loaders).await?;
        let mut general = names(self.part("_deferred").await?).await?;
        for key in keys(&self.part("_inflight").await?).await? {
            let name = key.name().as_str().map(str::to_owned);
            if *key.scope() == home {
                own.extend(name);
            } else if key.scope().is_null() {
                general.extend(name);
            }
        }
        general.retain(|name| !own.contains(name));
        Ok(own.into_iter().chain(general).collect())
    }

    /// The entry of an app. It loads the app when nobody did it yet.
    async fn entry(&self, name: &Value) -> Done<Option<Live<'a>>> {
        let home = self.home().await?;
        let look = async {
            let own = self.rows(&home, false).await?.entries;
            Ok(!has(&own, name).await?
                && self.must_wait(&Key::of(home.clone(), name.clone())).await?)
        };
        if self.locked(look).await? {
            self.this.call::<()>("_resolve", (name, &home)).await?;
        }
        let look = async {
            let own = self.rows(&home, false).await?.entries;
            match own.make("get", [name]).await? {
                Some(entry) => Ok(Some(entry)),
                None => self.part("_entries").await?.make("get", [name]).await,
            }
        };
        self.locked(look).await
    }

    /// Adds an app. A newer one with the same name wins.
    async fn add(&self, mut scope: Value) -> Done<()> {
        let near = &self.this;
        let entry = near.given("entry");
        let source: Value = entry.field("source").await?;
        if scope.is_null() && source == "plugin" {
            let of_caller = "gateway.platform_registry:_caller_plugin_scope";
            scope = near.function(of_caller, ()).await?;
            for part in ["adapter_factory", "check_fn"] {
                if !is_true(&scope) {
                    let of_function = "gateway.platform_registry:_plugin_scope_from_callable";
                    let part = [entry.child(part).await?];
                    scope = near.function(of_function, part).await?;
                }
            }
        }
        let key = Key::of(scope, entry.field("name").await?);
        let rows = self.rows(key.scope(), true).await?;
        self.forget(&key).await?;
        // The app is there now, so nobody needs its loader any more.
        pop(&rows.loaders, key.name()).await?;
        let name = text(near, key.name()).await?;
        let source = text(near, &source).await?;
        if let Some(old) = rows.entries.make("get", [key.name()]).await? {
            let old = text(near, &old.field("source").await?).await?;
            tracing::info!("Platform '{name}' re-registered (was {old}, now {source})");
        }
        rows.entries.put("", key.name(), entry).await?;
        tracing::debug!("Registered platform adapter: {name} ({source})");
        Ok(())
    }

    /// Whether the app was in the table.
    async fn remove(&self, name: Value, scope: Value) -> Done<bool> {
        let scope = if scope.is_null() {
            let of_caller = "gateway.platform_registry:_caller_plugin_scope";
            self.this.function(of_caller, ()).await?
        } else {
            scope
        };
        let home = if is_true(&scope) {
            scope.clone()
        } else {
            self.home().await?
        };
        let rows = self.rows(&home, false).await?;
        let is_own = !scope.is_null()
            || has(&rows.entries, &name).await?
            || has(&rows.loaders, &name).await?;
        let rows = if is_own {
            rows
        } else {
            self.rows(&Value::Null, false).await?
        };
        pop(&rows.loaders, &name).await?;
        let is_removed = pop(&rows.entries, &name).await?.is_some();
        if is_own {
            self.drop_empty(&home).await?;
        }
        Ok(is_removed)
    }

    /// Runs the loader of an app, if there is one that did not run yet.
    async fn load(&self, name: Value, scope: Value) -> Done<()> {
        let home = if is_true(&scope) {
            scope
        } else {
            self.home().await?
        };
        let (loader, key, done) = match self.locked(self.next(&name, &home)).await? {
            Next::Nothing => return Ok(()),
            Next::Wait(done) => {
                done.run("wait", ()).await?;
                // The plugin that we waited for can be gone, and an older one with the same name can be back.
                return self.this.call("_resolve", (name, home)).await;
            }
            Next::Load { loader, key, done } => (loader, key, done),
        };
        let loading = self.part("_loading").await?;
        let mine = Set {
            items: vec![key.0.clone()],
            is_frozen: true,
        };
        let now = loading.part_of("get", ()).await?;
        let now = now.part_of("__or__", [mine]).await?;
        let token = loading.part_of("set", [now]).await?;
        let work = match except(loader.run("", ()).await) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => {
                let (name, why) = (text(&self.this, &name).await?, error.text());
                tracing::warn!("Deferred load of platform '{name}' failed: {why}");
                Ok(())
            }
            Err(end) => Err(end),
        };
        loading.run("reset", [token]).await?;
        let is_cancelled = self.locked(self.loaded(&key, loader, &done)).await?;
        work?;
        if is_cancelled {
            return self.this.call("_resolve", (name, home)).await;
        }
        Ok(())
    }

    /// Decides who loads the app. The table is locked.
    async fn next(&self, name: &Value, home: &Value) -> Done<Next<'a>> {
        let rows = self.rows(home, false).await?;
        let is_there = has(&rows.entries, name).await?;
        let at_work = self.part("_inflight").await?;
        let loading = self.part("_loading").await?.part_of("get", ()).await?;
        let mut key = Key::of(home.clone(), name.clone());
        let mut done = at_work.make("get", [&key.0]).await?;
        let mut loader = None;
        if done.is_none() && !is_there {
            if loading.is_true().await? {
                let is_helper = "hermes_cli.plugins_loader:in_plugin_load_worker";
                if self.this.other(is_helper).says("", ()).await? {
                    // The thread that started this one can hold the lock of the other app. The caller sees an app
                    // that is not loaded.
                    return Ok(Next::Nothing);
                }
            }
            loader = pop(&rows.loaders, name).await?;
            if loader.is_none() {
                key = Key::of(Value::Null, name.clone());
                done = at_work.make("get", [&key.0]).await?;
                if done.is_none() {
                    loader = pop(&self.part("_deferred").await?, name).await?;
                }
            }
        }
        if let Some(loader) = loader {
            let done = self.this.other("threading:Event").part_of("", ()).await?;
            at_work.put("", &key.0, &done).await?;
            let loaders = self.part("_inflight_loaders").await?;
            loaders.put("", &key.0, &loader).await?;
            return Ok(Next::Load { loader, key, done });
        }
        let Some(done) = done else {
            return Ok(Next::Nothing);
        };
        if has(&loading, &key.0).await? {
            let name = text(&self.this, name).await?;
            tracing::warn!("Deferred platform '{name}' recursively requested while loading");
            return Ok(Next::Nothing);
        }
        Ok(Next::Wait(done))
    }

    /// Notes the end of a loader, and wakes all who wait for it. The answer is whether the plugin went away meanwhile.
    async fn loaded(&self, key: &Key, loader: Live<'a>, done: &Live<'a>) -> Done<bool> {
        let cancelled = self.part("_cancelled_inflight").await?;
        let is_cancelled = has(&cancelled, &key.0).await?;
        let rows = self.rows(key.scope(), false).await?;
        let is_there = has(&rows.entries, key.name()).await?;
        if !is_there {
            let failed = self.part("_failed_loads").await?;
            failed.run("add", [&key.0]).await?;
        }
        if !is_cancelled && !is_there && !has(&rows.loaders, key.name()).await? {
            let used = self.part("_consumed_loaders").await?;
            used.put("", &key.0, loader).await?;
        }
        for part in ["_inflight", "_inflight_loaders"] {
            pop(&self.part(part).await?, &key.0).await?;
        }
        cancelled.run("discard", [&key.0]).await?;
        done.run("set", ()).await?;
        Ok(is_cancelled)
    }
}

/// Makes an empty table.
async fn start(table: &Live<'_>) -> Done<()> {
    let lock = table.other("threading:RLock").part_of("", ()).await?;
    table.set("_lock", lock).await?;
    for part in [
        "_entries",
        "_scoped_entries",
        "_deferred",
        "_scoped_deferred",
        "_inflight",
        "_inflight_loaders",
        "_consumed_loaders",
        "_activation_env",
    ] {
        table.set(part, json!({})).await?;
    }
    for part in ["_cancelled_inflight", "_failed_loads"] {
        table.set(part, free(BTreeSet::new())).await?;
    }
    // The apps that this task loads now. A thread that the loader starts sees them too.
    let id: Value = table.function("builtins:id", [table]).await?;
    let name = format!("platform_registry_loading_{id}");
    let loading = table.other("contextvars:ContextVar");
    let named = json!({"default": frozen(BTreeSet::new())});
    let loading = loading.part_of_named("", [name], named).await?;
    table.set("_loading", loading).await
}

const fn free(names: BTreeSet<String>) -> Names {
    Names {
        names,
        is_frozen: false,
    }
}

const fn frozen(names: BTreeSet<String>) -> Names {
    Names {
        names,
        is_frozen: true,
    }
}

/// A set of names for Python.
struct Names {
    names: BTreeSet<String>,
    is_frozen: bool,
}

impl serde::Serialize for Names {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let items = self.names.iter().collect();
        let is_frozen = self.is_frozen;
        Set::<&String> { items, is_frozen }.serialize(to)
    }
}

async fn has(collection: &Live<'_>, key: &impl serde::Serialize) -> Done<bool> {
    collection.call("__contains__", [key]).await
}

async fn pop<'a>(table: &Live<'a>, key: &impl serde::Serialize) -> Done<Option<Live<'a>>> {
    table.make("pop", (key, ())).await
}

/// Gives a row its old content.
async fn replace(rows: &Live<'_>, name: &Value, old: Option<Live<'_>>) -> Done<()> {
    match old {
        Some(old) => rows.put("", name, old).await,
        None => pop(rows, name).await.map(drop),
    }
}

async fn keys(table: &Live<'_>) -> Done<Vec<Key>> {
    let keys: Vec<Tuple<(Value, Value)>> = table.function("builtins:list", [table]).await?;
    Ok(keys.into_iter().map(Key).collect())
}

async fn is_same(one: Option<&Live<'_>>, other: Option<&Live<'_>>) -> Done<bool> {
    match (one, other) {
        (Some(one), Some(other)) => one.same(other).await,
        (one, other) => Ok(one.is_none() && other.is_none()),
    }
}

/// The home of the plugin with this function or this module. `None` is code that belongs to no plugin.
async fn scope_from(near: &Live<'_>, find: &str, what: Value) -> Done<Value> {
    match near.function(find, [what]).await {
        Err(error) => {
            let known = ["builtins:ImportError", "builtins:AttributeError"];
            if is_a(near, &error, &known).await? {
                return Ok(Value::Null);
            }
            Err(error)
        }
        scope => scope,
    }
}

/// The module that called the function of the table that asks who its caller is.
async fn caller(near: &Live<'_>) -> Done<String> {
    let mut frame = near.other("sys:_getframe").part_of("", ()).await?;
    let mut still = 2;
    loop {
        let module = frame
            .call::<Value>("f_globals.get", ("__name__", ""))
            .await?;
        if module != ASKS_RUST {
            if still == 0 {
                return Ok(module.as_str().unwrap_or_default().to_owned());
            }
            still -= 1;
        }
        frame = frame.part("f_back").await?;
    }
}
