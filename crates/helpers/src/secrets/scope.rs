//! Which secrets the current task can see. It is `agent.secret_scope`.
//!
//! With more than one profile in one program, a variable of the environment can belong to another profile. So a task
//! has the secrets of its own profile, and without them it gets an error in place of a wrong secret.

use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::{dotenv, env_files::is_global};
use crate::{
    helpers::{
        env::var,
        homes::{bound, key, of_routing},
        paths::sent,
        scope::{current, push},
    },
    python::{is_space, quoted, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::AnyPath,
    },
    step::Step,
};

macro_rules! secret {
    ($name:literal) => {
        concat!("agent.secret_scope:", $name)
    };
}

const MEMO: &str = secret!("_OVERRIDE_SCOPE_MEMO");
const CONTEXT: &str = secret!("_MULTIPLEX_CONTEXT");
const LAUNCH: &str = secret!("_LAUNCH_BODY_SCOPE");

pub(super) const RULES: &[Rule] = &[
    flow!(
        secret!("set_multiplex_active"),
        |call, active: Value| async move {
            serve_many(&Live::name(call, MEMO), crate::python::is_true(&active)).await
        }
    ),
    flow!(secret!("set_multiplex_context"), |call| async {
        let active = Live::argument(call, "active").is_true().await?;
        Live::name(call, CONTEXT).make("set", [active]).await
    }),
    flow!(secret!("reset_multiplex_context"), |call| async {
        Live::name(call, CONTEXT)
            .call::<Value>("reset", [Live::argument(call, "token")])
            .await
    }),
    flow!(secret!("is_multiplex_active"), |call| async {
        is_multiplex(&Live::name(call, MEMO)).await
    }),
    flow!(secret!("serves_routed_profile"), |call| async {
        serves_other(&Live::name(call, MEMO)).await
    })
    .alone(),
    flow!(secret!("override_names_routed_home"), |call| async {
        is_other_home(&Live::name(call, MEMO)).await
    })
    .alone(),
    flow!(
        secret!("override_home_secret"),
        |call, name: String| async move { of_other_home(&Live::name(call, MEMO), &name).await }
    ),
    flow!(secret!("_bound_secrets"), |call| async {
        current(&Live::name(call, MEMO))
            .await?
            .child("secrets")
            .await
    })
    .alone(),
    flow!(secret!("set_launch_body_scope"), |call| async {
        Live::name(call, LAUNCH)
            .make("set", [Live::argument(call, "resolver")])
            .await
    }),
    flow!(secret!("reset_launch_body_scope"), |call| async {
        Live::name(call, LAUNCH)
            .call::<Value>("reset", [Live::argument(call, "token")])
            .await
    }),
    flow!(
        secret!("UnscopedSecretError.__init__"),
        |call, secret_name: String, developer_detail: String| async move {
            let me = Live::argument(call, "self");
            let is_text = !secret_name.is_empty()
                && developer_detail.is_empty()
                && secret_name.contains(is_space);
            let (name, detail) = if is_text {
                (String::new(), secret_name)
            } else {
                (secret_name, developer_detail)
            };
            let what = if name.is_empty() { "API key" } else { &name };
            let text = format!(
                "Hermes could not read this profile's {what} (an internal profile-scoping bug on the multiplexed gateway, not your configuration). Run `hermes gateway restart`; if it keeps happening, report it with `hermes debug share`."
            );
            me.other("builtins:RuntimeError.__init__")
                .call::<Value>("", (&me, text))
                .await?;
            me.set("secret_name", &name).await?;
            me.set("developer_detail", &detail).await?;
            if !detail.is_empty() {
                me.call::<Value>("add_note", [&detail]).await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(secret!("set_secret_scope"), |call,
                                        profile_home: Option<
        AnyPath,
    >| async move {
        let near = Live::name(call, MEMO);
        let secrets = Live::optional(call, "secrets");
        let home = profile_home
            .map(|home| crate::helpers::paths::text(&home.0))
            .filter(|home| home != ".");
        if current(&near).await?.child("scope").await?.is_some() {
            let Some(secrets) = &secrets else {
                let text = "set_secret_scope(None) inside a bound scope would leave its home and terminal policy without their secrets; bind a scope at the activity's entry point";
                return Err(HermesError::new("hermes_scope:ScopeSwitchRefused", text));
            };
            let home = match &home {
                Some(home) => json!(home),
                None => json!(sent(of_routing(&near).await?)),
            };
            let switch = near.other("agent.runtime_scope:legacy_switch");
            if let Some(switched) = switch
                .make_named("", [home], json!({"secrets": secrets}))
                .await?
            {
                return Ok(json!(switched));
            }
        }
        let secrets = match secrets {
            None => Value::Null,
            Some(secrets) => json!(
                near.other("hermes_scope:BoundSecrets")
                    .part_of("", (secrets, home))
                    .await?
            ),
        };
        push(&near, json!({"secrets": secrets}))
            .await
            .map(|token| json!(token))
    }),
    flow!(secret!("reset_secret_scope"), |call| async {
        Live::argument(call, "token")
            .call::<Value>("reset", ())
            .await
    }),
    flow!(secret!("current_secret_scope"), |call| async {
        let near = Live::name(call, MEMO);
        match current(&near).await?.child("secrets").await? {
            Some(bound) => bound.child("mapping").await,
            None => Ok(None),
        }
    })
    .alone(),
    flow!(secret!("current_secret_scope_home"), |call| async {
        home_of_scope(&Live::name(call, MEMO)).await
    })
    .alone(),
    flow!(
        secret!("_environ_or"),
        |call, name: String, default: Value| async move {
            let known = var(&Live::name(call, MEMO), &name).await?;
            Ok::<_, HermesError>(known.map_or(default, Value::from))
        }
    ),
    flow!(
        secret!("get_secret"),
        |call, name: String, default: Value| async move {
            let found = get(&Live::name(call, MEMO), &name).await?;
            Ok::<_, HermesError>(found.unwrap_or(default))
        }
    )
    .alone(),
    flow!(
        secret!("get_secret_str"),
        |call, name: String, default: Value| async move {
            let found = get(&Live::name(call, MEMO), &name).await?;
            Ok::<_, HermesError>(found.unwrap_or(default))
        }
    )
    .alone(),
    flow!(
        secret!("secret_source_label"),
        |call, name: String| async move {
            Live::name(call, "hermes_cli.env_loader:format_secret_source_suffix")
                .call::<Value>("", [name])
                .await
        }
    ),
    plain!(
        secret!("_parse_env_value"),
        &[],
        |call, raw_value: String| parsed(&raw_value)
    ),
    flow!(
        secret!("build_profile_secret_scope"),
        |call, hermes_home: AnyPath| async move {
            let named = json!({
                "process_home": Live::argument(call, "process_home"), "template_env": Live::argument(call, "template_env"),
            });
            let build = Live::name(
                call,
                "hermes_cli.secret_snapshot:build_profile_secret_snapshot",
            );
            build
                .part_of_named("", [sent(hermes_home.0)], named)
                .await?
                .call::<Value>("as_env", ())
                .await
        }
    ),
    flow!(
        secret!("refresh_installed_secret_scope"),
        |call, hermes_home: AnyPath| async move {
            let near = Live::name(call, MEMO);
            let Some(bound) = current(&near).await?.child("secrets").await? else {
                return Ok(false);
            };
            let scope = bound.part("mapping").await?;
            if !scope.is_one_of(&["builtins:dict"]).await? {
                return Ok(false);
            }
            let owner = match bound.field::<Option<String>>("profile_home").await? {
                Some(home) if !home.is_empty() => PathBuf::from(home),
                _ => of_routing(&near).await?,
            };
            if key(&near, &owner).await? != key(&near, &hermes_home.0).await? {
                return Ok(false);
            }
            let make = near.other("tui_gateway.launch_profile_policy:owner_secret_scope");
            let made: Map<String, Value> = make.call("", [sent(hermes_home.0)]).await?;
            scope.call::<Value>("update", [&made]).await?;
            for name in near
                .other("builtins:list")
                .call::<Vec<String>>("", [&scope])
                .await?
            {
                if !made.contains_key(&name) {
                    scope.call::<Value>("pop", (name, Value::Null)).await?;
                }
            }
            Ok::<_, HermesError>(true)
        }
    ),
];

/// Whether this program works for more than one profile.
pub(crate) async fn is_multiplex(near: &Live<'_>) -> Step<bool> {
    if near.other(secret!("_MULTIPLEX_ACTIVE")).field("").await? {
        return Ok(true);
    }
    near.other(CONTEXT).call("get", ()).await
}

/// From now on, the home of this program stays the same, also when a task works for another profile.
async fn serve_many(near: &Live<'_>, active: bool) -> Step<()> {
    let state = near.other(secret!("__dict__"));
    let pin = near.other("hermes_constants:pin_process_hermes_home");
    state.put("", "_MULTIPLEX_ACTIVE", active).await?;
    let pinned: Option<AnyPath> = near.other(secret!("_AUTO_PINNED_HOME")).field("").await?;
    if active {
        if !near
            .function::<bool>("hermes_constants:process_hermes_home_is_pinned", ())
            .await?
        {
            let home = sent(of_routing(near).await?);
            state.put("", "_AUTO_PINNED_HOME", &home).await?;
            pin.call::<Value>("", [home]).await?;
        }
    } else if let Some(pinned) = pinned {
        if of_routing(near).await? == pinned.0 {
            pin.call::<Value>("", [Value::Null]).await?;
        }
        state.put("", "_AUTO_PINNED_HOME", Value::Null).await?;
    }
    Ok(())
}

async fn home_of_scope(near: &Live<'_>) -> Step<Option<String>> {
    match current(near).await?.child("secrets").await? {
        Some(bound) => bound.field("profile_home").await,
        None => Ok(None),
    }
}

/// Whether the current task can work for another profile than the one of this program.
pub(crate) async fn serves_other(near: &Live<'_>) -> Step<bool> {
    if is_multiplex(near).await? {
        return Ok(true);
    }
    if let Some(home) = home_of_scope(near).await?.filter(|home| !home.is_empty())
        && key(near, &PathBuf::from(home)).await? != key(near, &of_routing(near).await?).await?
    {
        return Ok(true);
    }
    is_other_home(near).await
}

/// Whether the task has another home than this program.
pub(crate) async fn is_other_home(near: &Live<'_>) -> Step<bool> {
    let Some(home) = bound(near).await? else {
        return Ok(false);
    };
    Ok(key(near, &PathBuf::from(home)).await? != key(near, &of_routing(near).await?).await?)
}

async fn secrets_of(near: &Live<'_>, home: &str) -> Step<Value> {
    let build = near.other(secret!("build_profile_secret_scope"));
    build.call("", [sent(home.into())]).await
}

pub(crate) async fn of_other_home(near: &Live<'_>, name: &str) -> Step<Option<Value>> {
    let Some(home) = bound(near).await?.filter(|home| !home.is_empty()) else {
        return Ok(None);
    };
    let Some(memo) = near.other(MEMO).make("get", ()).await? else {
        return Ok(dotenv::table(&secrets_of(near, &home).await?).remove(name));
    };
    let key = key(near, &PathBuf::from(&home)).await?;
    if !memo.call::<bool>("__contains__", [&key]).await? {
        memo.put("", &key, secrets_of(near, &home).await?).await?;
    }
    memo.part_of("get", [&key]).await?.call("get", [name]).await
}

/// The secret with this name for the current task. `None` when there is none.
pub(crate) async fn get(near: &Live<'_>, name: &str) -> Step<Option<Value>> {
    let environ = async || Ok(var(near, name).await?.map(Value::from));
    if is_global(name) {
        return environ().await;
    }
    if let Some(bound) = current(near).await?.child("secrets").await? {
        let known: Value = bound.part("mapping").await?.call("get", [name]).await?;
        return match known {
            Value::Null if serves_other(near).await? => Ok(None),
            Value::Null => environ().await,
            known => Ok(Some(known)),
        };
    }
    if !is_multiplex(near).await? {
        return environ().await;
    }
    if let Some(secrets) = near.other(LAUNCH).make("get", ()).await? {
        return secrets.part_of("", ()).await?.call("get", [name]).await;
    }
    let detail = format!(
        "get_secret({}) called with no profile secret scope active while multiplexing is on. This credential read must run inside a set_secret_scope(...) block (the per-turn / per-adapter profile scope). Reading os.environ here would risk leaking another profile's value. See apps/docs/content/en/developer-guide/multiplexing-gateway.md (Workstream A).",
        quoted(name)
    );
    let class = secret!("UnscopedSecretError");
    let error = near.other(class).part_of("", (name, detail)).await?;
    Err(HermesError::made(class, &error))
}

fn parsed(raw: &str) -> String {
    let value = strip(raw);
    let inside = |sign: char| {
        let rest = value.strip_prefix(sign)?.strip_suffix(sign)?;
        Some(rest)
    };
    if let Some(text) = inside('"') {
        let (mut done, mut letters) = (String::new(), text.chars().peekable());
        while let Some(letter) = letters.next() {
            let next = letters.next_if(|next| letter == '\\' && ['"', '\\'].contains(next));
            done.push(next.unwrap_or(letter));
        }
        return done;
    }
    inside('\'').unwrap_or(value).to_owned()
}
