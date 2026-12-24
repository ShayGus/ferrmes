//! What each bot of a profile was made from, and which bots must start, start again or stop after a change.

use base16ct::lower;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{beside, module};
use crate::gateway::{
    profiles::http::{all_of, ask, made, part_of},
    python::sorted,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Record, Truth, Tuple, is_true, members},
    },
};

const PRINT: &str = module!("BuildPrint");
const PLAN: &str = module!("PlatformPlan");
const REGISTRY: &str = "gateway.platform_registry:platform_registry";
const MANAGER: &str = "hermes_cli.plugins:get_plugin_manager";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(module!("BuildPrint.differs"), &[], |call| {
        let (old, new): (Record<Print>, Record<Print>) = (call.get("self")?, call.get("other")?);
        Some(json!(old.fields.differs(&new.fields)).into())
    }),
    Rule::plain(module!("BuildPrint.built"), &[], |call| {
        let print: Record<Print> = call.get("self")?;
        Some(if print.fields.ready.is_none() {
            Object::argument("self").into()
        } else {
            print.fields.built().to_python().into()
        })
    }),
    Rule::plain(module!("PlatformPlan.__bool__"), &[], |call| {
        let plan: Record<Plan> = call.get("self")?;
        Some(json!(plan.fields.has_work()).into())
    }),
    Rule::plain(module!("plan_platform_changes"), &[], |call| {
        let (wanted, built): (Value, Value) = (call.get("wanted")?, call.get("built")?);
        let live: Value = call.get("live")?;
        let plan = Plan::find(&prints(&wanted)?, &prints(&built)?, members(&live)?);
        Some(plan.to_python().into())
    }),
    Rule::flow(module!("platform_build_print"), &[], |call| {
        Box::pin(async move { Some(Answer::result(print(&call).await)) })
    }),
    Rule::flow(module!("_platform_owner"), &[], |call| {
        Box::pin(async move { Some(Answer::result(owner(&call).await)) })
    }),
    Rule::flow(module!("_owner_revision"), &[], |call| {
        Box::pin(async move { Some(Answer::result(revision(&call).await)) })
    }),
    Rule::flow(module!("_requirements_met"), &[], |call| {
        Box::pin(async move { Some(Answer::result(is_ready(&call).await)) })
    }),
    Rule::flow(module!("_runner_read_env"), &[], |call| {
        Box::pin(async move {
            let names = names_of_gateway(&call, Live::optional(&call, "entry").as_ref()).await;
            Some(Answer::result(
                names.map(|names| json!({"$set": names, "frozen": true})),
            ))
        })
    }),
    Rule::plain(module!("_turn_platform"), &[], |call| {
        let key: String = call.get("session_key")?;
        Some(key.split(':').nth(2).unwrap_or_default().into())
    }),
];

/// Hashes of what a bot was made from. They can go to the log.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Print {
    /// The settings of the app, and the plugin that has it with the version of its code.
    config: String,
    /// The values of the app in `.env`. There are none for a bot that reads them again when it connects.
    env: Option<String>,
    /// Whether the app had all that it needs, for an app that did not start.
    ready: Option<bool>,
    /// Only the plugin and its version.
    pub(super) plugin: String,
}

impl Print {
    pub(super) fn differs(&self, new: &Self) -> bool {
        let has_new_env = self.env.is_some() && new.env.is_some() && self.env != new.env;
        let is_ready_now = self.ready == Some(false) && new.ready == Some(true);
        self.config != new.config || has_new_env || is_ready_now
    }

    /// A bot that runs does not care any more whether its app has all that it needs.
    pub(super) fn built(mut self) -> Self {
        self.ready = None;
        self
    }

    pub(super) fn to_python(&self) -> Value {
        json!({"$": PRINT, "f": self})
    }
}

/// The bots of a dictionary of Python, each with what it was made from.
pub(super) fn prints(dict: &Value) -> Option<Vec<(Value, Print)>> {
    let content = dict.as_object()?;
    if content.is_empty() {
        return Some(Vec::new());
    }
    let print = |(app, print)| {
        let print: Record<Print> = serde_json::from_value(print).ok()?;
        Some((app, print.fields))
    };
    let pairs: Vec<(Value, Value)> = match content.get("$map") {
        Some(pairs) => serde_json::from_value(pairs.clone()).ok()?,
        None => content
            .iter()
            .map(|(app, print)| (json!(app), print.clone()))
            .collect(),
    };
    pairs.into_iter().map(print).collect()
}

/// The changes of the bots of one profile.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(from = "PythonPlan", into = "PythonPlan")]
pub(super) struct Plan {
    /// These have no bot yet.
    pub(super) start: Vec<Value>,
    /// These have a bot that was made from old settings.
    pub(super) restart: Vec<Value>,
    /// Nobody wants these any more.
    pub(super) stop: Vec<Value>,
    /// Nobody wants these any more, and they never had a bot.
    pub(super) forget: Vec<Value>,
}

#[derive(Deserialize, Serialize)]
struct PythonPlan {
    start: Tuple<Vec<Value>>,
    restart: Tuple<Vec<Value>>,
    stop: Tuple<Vec<Value>>,
    forget: Tuple<Vec<Value>>,
}

impl From<PythonPlan> for Plan {
    fn from(plan: PythonPlan) -> Self {
        Self {
            start: plan.start.items,
            restart: plan.restart.items,
            stop: plan.stop.items,
            forget: plan.forget.items,
        }
    }
}

impl From<Plan> for PythonPlan {
    fn from(plan: Plan) -> Self {
        let tuple = |items| Tuple { items };
        Self {
            start: tuple(plan.start),
            restart: tuple(plan.restart),
            stop: tuple(plan.stop),
            forget: tuple(plan.forget),
        }
    }
}

impl Plan {
    /// `live` are the apps with a bot, or with one that connects again. Only a bot that came from the settings stops
    /// here. The one for the chats of this computer did not.
    pub(super) fn find(
        wanted: &[(Value, Print)],
        built: &[(Value, Print)],
        live: &[Value],
    ) -> Self {
        let find = |all: &'_ [(Value, Print)], app: &Value| {
            all.iter()
                .find(|(known, _)| known == app)
                .map(|(_, print)| print.clone())
        };
        let mut plan = Self::default();
        for (app, new) in wanted {
            let old = find(built, app);
            let is_changed = old.as_ref().is_some_and(|old| old.differs(new));
            if is_changed && live.contains(app) {
                plan.restart.push(app.clone());
            } else if is_changed || old.is_none() {
                plan.start.push(app.clone());
            }
        }
        for (app, _) in built.iter().filter(|(app, _)| find(wanted, app).is_none()) {
            let list = if live.contains(app) {
                &mut plan.stop
            } else {
                &mut plan.forget
            };
            list.push(app.clone());
        }
        plan
    }

    pub(super) fn has_work(&self) -> bool {
        !(self.start.is_empty() && self.restart.is_empty() && self.stop.is_empty())
    }

    pub(super) fn to_python(&self) -> Value {
        json!({"$": PLAN, "f": self})
    }
}

/// The order of the names in the value does not matter.
/// `gateway.run_platform_reconcile:_digest` of Hermes.
fn digest(value: &Value) -> String {
    lower::encode_string(&Sha256::digest(sorted(value.clone()).to_string())[..8])
}

/// The names of `.env` that the gateway itself reads for each message. A change of them needs no new bot.
async fn names_of_gateway(
    call: &Call,
    entry: Option<&Live<'_>>,
) -> Result<Vec<String>, HermesError> {
    let Some(entry) = entry else {
        return Ok(Vec::new());
    };
    let names = [
        "allowed_users_env",
        "allow_all_env",
        "group_allowed_chats_env",
        "allow_bots_env",
        "cron_deliver_env_var",
    ];
    let names = names.map(|name| made("builtins:getattr", json!([entry, name, ""])));
    let names: Vec<Option<String>> = ask(call, "builtins:list", json!([names])).await?;
    Ok(names
        .into_iter()
        .flatten()
        .filter(|name| !name.is_empty())
        .collect())
}

/// Reads all that a bot of this app would be made from. It can wait for the disk.
async fn print(call: &Call) -> Result<Value, HermesError> {
    let name: Value = Live::argument(call, "platform").field("value").await?;
    let home: Value = call.get("home").unwrap_or_default();
    // While the plugins load again, each of their apps is away for a moment. That is no change.
    let settled = Live::name(call, "hermes_cli.plugins:settled_plugin_registrations");
    let read = async {
        let registry = Live::name(call, REGISTRY);
        let Truth(is_there) = {
            let names = made(
                "operator:call",
                json!([part_of(&registry, "registered_names")]),
            );
            ask(call, "operator:contains", json!([names, name])).await?
        };
        if !is_there {
            return Ok((false, None, String::new(), String::new()));
        }
        let entry = if home.is_null() {
            None
        } else {
            registry.make("get", [&name]).await?
        };
        let owner: String = ask(call, module!("_platform_owner"), json!([name])).await?;
        let revision: String = ask(call, module!("_owner_revision"), json!([owner])).await?;
        Ok((true, entry, owner, revision))
    };
    let (is_there, entry, owner, revision) = settled.within("", (), read).await?;
    let settings = settings(call).await?;
    let config = digest(&json!([settings, is_there, owner, revision]));
    let plugin = if revision.is_empty() {
        String::new()
    } else {
        digest(&json!([owner, revision]))
    };
    let mut print = Print {
        config,
        env: None,
        ready: None,
        plugin,
    };
    if home.is_null() {
        return Ok(print.to_python());
    }
    let prefixes = "hermes_cli.profile_channels:platform_env_prefixes";
    let prefixes: Value = ask(call, prefixes, json!([name])).await?;
    let prefixes: Vec<_> = members(&prefixes)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let not_its = names_of_gateway(call, entry.as_ref()).await?;
    let known: Option<Map<String, Value>> = call.get("dotenv").flatten();
    let values = if let Some(values) = known {
        values
    } else {
        let file = beside(&home, ".env");
        ask(call, module!("load_env_file"), json!([file])).await?
    };
    let is_its = |name: &str| {
        let is_of_gateway = |other: &String| {
            name == other
                || name
                    .strip_prefix(other.as_str())
                    .is_some_and(|rest| rest.starts_with('_'))
        };
        prefixes.iter().any(|prefix| name.starts_with(prefix)) && !not_its.iter().any(is_of_gateway)
    };
    let its: Map<_, _> = values
        .into_iter()
        .filter(|(name, _)| is_its(name))
        .collect();
    print.env = Some(digest(&Value::Object(its)));
    print.ready = ask(call, module!("_requirements_met"), json!([entry])).await?;
    Ok(print.to_python())
}

/// The settings of the app without the ones that are for the gateway.
async fn settings(call: &Call) -> Result<Value, HermesError> {
    let config: Record<Map<String, Value>> = call.get("platform_config").ok_or_else(|| {
        HermesError::new(
            "builtins:TypeError",
            "must be called with a dataclass type or instance",
        )
    })?;
    let fields = made(
        "dataclasses:fields",
        json!([Object::argument("platform_config")]),
    );
    let get = |name: &str| made("operator:attrgetter", json!([name]));
    let hidden = made("itertools:filterfalse", json!([get("compare"), fields]));
    let hidden = made("builtins:map", json!([get("name"), hidden]));
    let hidden: Vec<String> = ask(call, "builtins:list", json!([hidden])).await?;
    let mut settings = config.fields;
    settings.retain(|name, _| name != "home_channel" && !hidden.contains(name));
    if let Some(Value::Object(extra)) = settings.get_mut("extra") {
        for name in ["group_sessions_per_user", "thread_sessions_per_user"] {
            extra.shift_remove(name);
        }
    }
    Ok(Value::Object(settings))
}

/// The plugin that has the app now. Its key is its place, so two plugins with the same name are not the same.
async fn owner(call: &Call) -> Result<String, HermesError> {
    let name = json!(Object::argument("name"));
    let manager = Live::name(call, MANAGER).part_of("", ()).await?;
    let all = manager.other("builtins:list");
    let newest = made(
        "builtins:reversed",
        json!([part_of(&manager, "_registration_order")]),
    );
    let all = all.part_of("", [newest]).await?;
    for place in 0..all.length().await? {
        let Some(held) = all.item(place).await? else {
            continue;
        };
        let its = ["active", "kind", "key", "plugin_key"].map(|field| part_of(&held, field));
        let [active, kind, key, plugin]: [Value; 4] = all_of(call, its).await?;
        if active == true
            && kind == "platform"
            && key == call.get::<Value>("name").unwrap_or_default()
        {
            if let Some(plugin) = plugin.as_str().filter(|plugin| !plugin.is_empty()) {
                return Ok(plugin.to_owned());
            }
            break;
        }
    }
    let registry = Live::name(call, REGISTRY);
    let scope: Value = registry.call("current_scope_key", ()).await?;
    let here = registry
        .part_of_named("snapshot_registration", [&name], json!({"scope": scope}))
        .await?;
    let mut entry = here.item(0).await?;
    if entry.is_none() && here.item(1).await?.is_some() {
        let waiting = made(
            "operator:call",
            json!([part_of(&registry, "pending_names")]),
        );
        if ask(call, "operator:contains", json!([waiting, name])).await? {
            return Ok(String::new());
        }
    }
    if entry.is_none() {
        entry = registry
            .part_of("snapshot_registration", [&name])
            .await?
            .item(0)
            .await?;
    }
    let Some(entry) = entry else {
        return Ok(String::new());
    };
    let plugin: Option<Value> = entry.known_field("plugin_name").await?;
    let plugin = plugin.filter(is_true);
    match plugin {
        Some(plugin) => ask(call, "builtins:str", json!([plugin])).await,
        None => Ok(String::new()),
    }
}

/// The version of the code of a plugin. To load the same code again gives the same version.
async fn revision(call: &Call) -> Result<Value, HermesError> {
    let owner: String = call.get("owner").unwrap_or_default();
    if owner.is_empty() {
        return Ok(json!(""));
    }
    let manager = Live::name(call, MANAGER).part_of("", ()).await?;
    let plugin = manager.make("_plugins.get", [owner]).await?;
    ask(
        call,
        "hermes_cli.plugins_revision:plugin_revision",
        json!([plugin]),
    )
    .await
}

/// Whether the app has all that it needs. This installs nothing.
async fn is_ready(call: &Call) -> Result<Value, HermesError> {
    let Some(entry) = Live::optional(call, "entry") else {
        return Ok(Value::Null);
    };
    let Some(check) = entry.child("check_fn").await? else {
        return Ok(Value::Null);
    };
    match check.call::<Truth>("", ()).await {
        Ok(Truth(is_ready)) => Ok(json!(is_ready)),
        Err(error) if !error.is_cancel() => {
            let kind = error.class_name();
            tracing::debug!("check_fn of a platform raised: {kind}");
            Ok(json!(false))
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn print(config: &str, ready: Option<bool>) -> Print {
        Print {
            config: config.to_owned(),
            env: None,
            ready,
            plugin: String::new(),
        }
    }

    #[test]
    fn a_change_of_the_settings_makes_a_plan() {
        let bots = |all: &[(&str, &str)]| -> Vec<_> {
            all.iter()
                .map(|(app, config)| (json!(app), print(config, None)))
                .collect()
        };
        let built = bots(&[
            ("telegram", "1"),
            ("slack", "1"),
            ("discord", "1"),
            ("irc", "1"),
        ]);
        let wanted = bots(&[("telegram", "1"), ("slack", "2"), ("matrix", "1")]);
        let live = [json!("telegram"), json!("slack"), json!("discord")];
        let plan = Plan::find(&wanted, &built, &live);
        assert_eq!(plan.start, ["matrix"]);
        assert_eq!(plan.restart, ["slack"]);
        assert_eq!(plan.stop, ["discord"]);
        assert_eq!(plan.forget, ["irc"]);
    }

    #[test]
    fn an_app_starts_again_when_it_has_all_that_it_needs() {
        let old = print("1", Some(false));
        assert!(old.differs(&print("1", Some(true))));
        assert!(!old.differs(&print("1", Some(false))));
        assert!(!old.built().differs(&print("1", Some(true))));
    }

    #[test]
    fn the_order_of_the_names_does_not_change_the_digest() {
        assert_eq!(
            digest(&json!({"a": 1, "b": [2, {"d": 3, "c": 4}]})),
            digest(&json!({"b": [2, {"c": 4, "d": 3}], "a": 1})),
        );
        assert_ne!(digest(&json!(["ab"])), digest(&json!(["a", "b"])));
    }
}
