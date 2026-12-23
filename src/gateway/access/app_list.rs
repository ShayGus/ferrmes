//! The list of the chat apps: whether an app can start here, and the start of its adapter. It is the part of
//! `gateway/platform_registry.py` of Hermes that decides.
//!
//! The list itself stays in Python, because each of its rows has the Python code of an app, and the program loads that
//! code only when somebody asks for the app.

use std::collections::{BTreeSet, HashMap};

use serde_json::{Value, json};

use super::{
    adapters::text,
    ask::{Done, except, must},
};
use crate::gateway::{
    python::strip,
    rules::{
        Rule,
        live::Live,
        values::{Member, Truth, Tuple, is_true},
    },
};

const MODULE: &str = "gateway.platform_registry:platform_registry";

/// A function of the module.
macro_rules! list {
    ($name:literal, |$near:ident, $call:ident| $work:expr) => {
        function!(concat!("gateway.platform_registry:", $name), &[], |$call| {
            let $near = Live::name(&$call, MODULE);
            $work.map(|done| json!(done))
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    list!("registered_trait", |near, call| {
        let app: Value = call.get("platform")?;
        let trait_name: String = call.get("field_name")?;
        async {
            let normal = near.given("default");
            let app = name_of(&near, &app).await?;
            if app.is_empty() {
                return Ok(json!(normal));
            }
            // An app that nobody loaded yet stays so, because the caller can be the event loop.
            let Some(entry) = near.make("loaded_entry_any_scope", (app,)).await? else {
                return Ok(json!(normal));
            };
            let args = (entry, trait_name, normal);
            Ok(json!(near.made_by("builtins:getattr", args).await?))
        }
        .await
    }),
    list!("core_ships_platform", |near, call| {
        let app: Value = call.get("name")?;
        is_of_hermes(&near, &app).await
    }),
    list!("PlatformRegistry._resolve_all", |near, call| {
        let wanted = Live::optional(&call, "wanted");
        let all = Apps::of(&near);
        all.load(wanted.as_ref()).await
    }),
    list!("PlatformRegistry.configured_entries", |near, _call| async {
        let (this, wanted) = (near.given("self"), near.given("wanted"));
        let all = must(this.make("configured_load", (wanted,)).await?)?;
        all.item(0).await
    }
    .await),
    list!("PlatformRegistry.configured_load", |near, _call| {
        Apps::of(&near).wanted(&near.given("wanted")).await
    }),
    list!("PlatformRegistry.plugin_entries", |near, _call| async {
        let entries = must(near.given("self").make("all_entries", ()).await?)?;
        let mut others = Vec::new();
        for index in 0..entries.length().await? {
            let entry = must(entries.item(index).await?)?;
            if entry.field::<Value>("source").await? == "plugin" {
                others.push(entry);
            }
        }
        Ok(others)
    }
    .await),
    list!("PlatformRegistry._deps_present", |near, _call| {
        has_packages(&near.given("entry")).await
    }),
    list!("PlatformRegistry.needs_install", |near, call| {
        let app: Value = call.get("name")?;
        async {
            let all = Apps::of(&near);
            let Some(entry) = all.entry(&app).await? else {
                return Ok(false);
            };
            let can_install = entry.child("ensure_deps_fn").await?.is_some();
            Ok(can_install && !all.has_packages(&entry).await?)
        }
        .await
    }),
    list!("PlatformRegistry.ensure_deps", |near, call| {
        let app: Value = call.get("name")?;
        Apps::of(&near).packages(&app).await
    }),
    list!("PlatformRegistry.create_adapter", |near, call| {
        let app: Value = call.get("name")?;
        Apps::of(&near).adapter(&app, &near.given("config")).await
    }),
];

/// The name of an app, from the name itself or from the member of the enumeration.
async fn name_of(near: &Live<'_>, app: &Value) -> Done<String> {
    let app = if app.get("$enum").is_some() {
        &app["v"]
    } else {
        app
    };
    if !is_true(app) {
        return Ok(String::new());
    }
    Ok(strip(&text(near, app).await?).to_lowercase())
}

/// Whether Hermes itself has the app. A plugin of the user can bring another adapter for it, but it can never say that
/// the app has no people. For such an app nobody checks who writes.
async fn is_of_hermes(near: &Live<'_>, app: &Value) -> Done<bool> {
    let app = name_of(near, app).await?;
    let apps = near.other("gateway.config:Platform");
    let names: Vec<String> = apps.field("_member_names_").await?;
    let members = apps.part("__members__").await?;
    let members = near.function("builtins:dict", (members,));
    let members: HashMap<String, Member<String>> = members.await?;
    // The enumeration also gets the apps of plugins, but not in the list of its names.
    let is_member = |name: &String| members.get(name).is_some_and(|member| member.value == app);
    if names.iter().any(is_member) {
        return Ok(true);
    }
    let found = must(apps.make("_scan_bundled_plugin_platforms", ()).await?)?;
    must(found.item(0).await?)?
        .call("__contains__", (app,))
        .await
}

/// Whether the packages of an app are there. After an installation they can appear while the gateway runs.
async fn has_packages(entry: &Live<'_>) -> Done<bool> {
    if finds_packages(entry).await? {
        return Ok(true);
    }
    let adopt = "hermes_cli.plugins_loader:adopt_published_dependencies";
    let Truth(is_new) = entry.function(adopt, ()).await?;
    Ok(is_new && finds_packages(entry).await?)
}

async fn finds_packages(entry: &Live<'_>) -> Done<bool> {
    match except(entry.call("check_fn", ()).await)? {
        Ok(Truth(is_there)) => Ok(is_there),
        Err(error) => {
            let label: String = entry.field("label").await?;
            tracing::warn!("Platform '{label}' check_fn raised: {error}");
            Ok(false)
        }
    }
}

/// The list of the apps.
struct Apps<'a> {
    this: Live<'a>,
}

impl<'a> Apps<'a> {
    fn of(near: &Live<'a>) -> Self {
        let this = near.given("self");
        Self { this }
    }

    async fn entry(&self, app: &Value) -> Done<Option<Live<'a>>> {
        self.this.make("get", (app,)).await
    }

    async fn has_packages(&self, entry: &Live<'_>) -> Done<bool> {
        self.this.call("_deps_present", (entry,)).await
    }

    /// Loads the apps that nobody loaded yet, or only those that the caller wants.
    async fn load(&self, wanted: Option<&Live<'_>>) -> Done<()> {
        let home: Value = self.this.call("current_scope_key", ()).await?;
        let names: Vec<Value> = self.this.call("_pending_names", (&home,)).await?;
        for name in names {
            let is_wanted = match wanted {
                Some(wanted) => wanted.call("", (&name,)).await?,
                None => Truth(true),
            };
            if let Truth(true) = is_wanted {
                self.this.call::<()>("_resolve", (name, &home)).await?;
            }
        }
        Ok(())
    }

    /// All loaded apps, after the wanted ones are loaded, and whether one of the wanted ones could not load.
    async fn wanted(&self, wanted: &Live<'_>) -> Done<Tuple<(Live<'a>, bool)>> {
        let this = &self.this;
        this.call::<()>("_resolve_all", (wanted,)).await?;
        let look = async {
            let home: Value = this.call("current_scope_key", ()).await?;
            let all = this.made_by("builtins:dict", (this.part("_entries").await?,));
            let all = must(all.await?)?;
            if let Some(own) = this.make("_scoped_entries.get", (&home,)).await? {
                all.call::<()>("update", (own,)).await?;
            }
            let entries = this.made_by("builtins:list", (all.make("values", ()).await?,));
            let names: Vec<Value> = this.function("builtins:list", (all,)).await?;
            let mut missing = Vec::new();
            for list in ["_consumed_loaders", "_failed_loads"] {
                let list = this.function("builtins:list", (this.part(list).await?,));
                let list: Vec<Tuple<(Value, Value)>> = list.await?;
                let own = list.into_iter().map(|row| row.items);
                let own = own.filter(|(owner, _)| owner.is_null() || *owner == home);
                missing.extend(own.map(|(_, name)| name));
            }
            missing.retain(|name| !names.contains(name));
            Ok((must(entries.await?)?, missing))
        };
        let (entries, missing) = this.hold("_lock", look).await?;
        let missing: BTreeSet<String> = missing
            .iter()
            .filter_map(|name| name.as_str().map(str::to_owned))
            .collect();
        for name in missing {
            if let Truth(true) = wanted.call("", (name,)).await? {
                let items = (entries, true);
                return Ok(Tuple { items });
            }
        }
        let items = (entries, false);
        Ok(Tuple { items })
    }

    /// Looks for the packages of the app, and installs them when they are missing. This is the only place that
    /// installs something. `None` is an app that nobody knows.
    async fn packages(&self, app: &Value) -> Done<Option<bool>> {
        let Some(entry) = self.entry(app).await? else {
            return Ok(None);
        };
        // The gateway can have the answer already, because an installation must not stop the event loop.
        let known = "gateway.platform_registry:_OFF_LOOP_DEPS_RESULT.get";
        if let Some(known) = self.this.function(known, ()).await? {
            return Ok(Some(known));
        }
        if self.has_packages(&entry).await? {
            return Ok(Some(true));
        }
        let label: String = entry.field("label").await?;
        if let Some(install) = entry.child("ensure_deps_fn").await? {
            tracing::info!("Platform '{label}' dependencies missing — attempting install...");
            match except(install.call("", ()).await)? {
                Ok(Truth(true)) => return Ok(Some(true)),
                Ok(Truth(false)) => {}
                Err(error) => {
                    tracing::warn!("Platform '{label}' dependency install raised: {error}");
                }
            }
        }
        let hint: Value = entry.field("install_hint").await?;
        let hint = match hint.as_str() {
            Some(hint) if !hint.is_empty() => format!(" ({hint})"),
            _ => String::new(),
        };
        tracing::warn!("Platform '{label}' requirements not met{hint}");
        Ok(Some(false))
    }

    /// The adapter of the app. `None` is an app that cannot start here.
    async fn adapter(&self, app: &Value, settings: &Live<'_>) -> Done<Option<Live<'a>>> {
        let Some(entry) = self.entry(app).await? else {
            return Ok(None);
        };
        let has_packages: Option<Truth> = self.this.call("ensure_deps", (app,)).await?;
        let Some(Truth(true)) = has_packages else {
            return Ok(None);
        };
        let label: String = entry.field("label").await?;
        if let Some(check) = entry.child("validate_config").await? {
            match except(check.call("", (settings,)).await)? {
                Ok(Truth(true)) => {}
                Ok(Truth(false)) => {
                    tracing::warn!("Platform '{label}' config validation failed");
                    return Ok(None);
                }
                Err(error) => {
                    tracing::warn!("Platform '{label}' config validation error: {error}");
                    return Ok(None);
                }
            }
        }
        let adapter = match except(entry.make("adapter_factory", (settings,)).await)? {
            Ok(adapter) => adapter,
            Err(error) => {
                tracing::error!("Failed to create adapter for platform '{label}': {error}");
                return Ok(None);
            }
        };
        let Truth(has_one_owner) = entry.field("credential_exclusive").await?;
        if let Some(adapter) = adapter.as_ref().filter(|_| !has_one_owner) {
            adapter.set("credential_exclusive", &json!(false)).await?;
        }
        Ok(adapter)
    }
}
