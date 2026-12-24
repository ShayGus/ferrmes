//! A plugin sends a message and names no chat. Then the message goes to the chat that the plugin works for, or to the
//! only open `hermes` program of its profile. If that is not clear, no chat gets it.

use serde_json::{Value, json};

use super::{super::tools::attributes, may::has_many_profiles};
use crate::gateway::{
    access::{
        ask::{Done, is_a, must},
        steps::member,
    },
    busy::{NONE, made},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        values::{Object, Tuple, is_true},
    },
};

const REFUSE: &str = "gateway.plugin_keyless_inject:_refuse";
const IS_LOCAL: &str = "gateway.plugin_keyless_inject:_local";
const WARNED: &str = "gateway.plugin_keyless_inject:_warned";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.plugin_keyless_inject:_refuse",
        |call, plugin_id: Value, kind: Value, detail: Value| async {
            let any = Live::name(call, WARNED);
            let now: f64 = any
                .function("gateway.plugin_keyless_inject:time.monotonic", ())
                .await?;
            // The same warning comes one time in this many seconds, because a plugin can ask all the time.
            let window = any.other("gateway.plugin_keyless_inject:_WARN_WINDOW_S");
            let window: f64 = window.field("").await?;
            let key = Tuple {
                items: (&plugin_id, &kind),
            };
            let look = async {
                let rows = made("builtins:list", &[any.part_of("items", ()).await?]);
                let rows: Vec<Tuple<(Value, f64)>> = any.function("builtins:list", [rows]).await?;
                for row in rows {
                    if now - row.items.1 >= window {
                        any.call::<()>("__delitem__", [row.items.0]).await?;
                    }
                }
                let is_known = any.says("__contains__", [&key]).await?;
                if !is_known {
                    any.put("", &key, now).await?;
                }
                Ok(is_known)
            };
            let lock = any.other("gateway.plugin_keyless_inject:_warned_lock");
            let [plugin, detail] = [&plugin_id, &detail].map(str_of);
            if lock.hold("", look).await? {
                tracing::debug!("inject_message from plugin {plugin} refused again: {detail}");
            } else {
                tracing::warn!(
                    "inject_message from plugin {plugin} has no session key and {detail}; nothing was injected. Pass \
                     session_key= (or origin=) to choose the chat."
                );
            }
            Ok(())
        }
    ),
    turn!("gateway.plugin_keyless_inject:_local", |call| async {
        let run = Live::argument(call, "runner");
        let Some(source) = run.given("live").child("source").await? else {
            return Ok(false);
        };
        if member(&source, "platform").await? != "local" {
            return Ok(false);
        }
        let may = "gateway.session_local:authorize_local_source";
        let may: Value = run.function(may, (&run, source)).await?;
        Ok(may == true)
    }),
    turn!(
        "gateway.plugin_keyless_inject:_launched_by_classic_cli",
        |call| async {
            let run = Live::argument(call, "runner");
            let policy = "gateway.session_policy:policy_for_source";
            let source = Object::argument("live.source");
            let policy = match run.made_by(policy, (&run, source)).await {
                Err(error) => {
                    let refused = "persistence.core.errors:AuthorityRefusal";
                    if !is_a(&run, &error, &[refused]).await? {
                        return Err(error);
                    }
                    None
                }
                policy => policy?,
            };
            match policy {
                Some(policy) => Ok(policy.field::<Value>("source").await? == "cli"),
                None => Ok(false),
            }
        }
    ),
    turn!(
        "gateway.plugin_keyless_inject:resolve",
        |call, plugin_home: Value, calling_session_key: Value, plugin_id: Value| async {
            let run = Live::argument(call, "runner");
            let find = async {
                if plugin_home.is_null() {
                    return Ok(None);
                }
                let find = "gateway.session_authorities:authority_for_home";
                run.made_by(find, (&run, &plugin_home)).await
            };
            let refuse = run.other(REFUSE);
            let home = str_of(&plugin_home);
            let Some(owner) = find.await? else {
                let why = format!("its profile home {home} is not served by this gateway");
                refuse.call::<()>("", (&plugin_id, "unserved", why)).await?;
                return Ok(None);
            };
            let is_local = run.other(IS_LOCAL);
            let all = owner.part_of("sessions.values", ()).await?;
            if is_true(&calling_session_key) {
                for live in all.items().await? {
                    if live.field::<Value>("route").await? == calling_session_key
                        && is_local.says("", (&run, &live)).await?
                    {
                        return Ok(Some(Tuple {
                            items: (owner, live),
                        }));
                    }
                }
                if is_of_other_profile(&run, &owner, &calling_session_key).await? {
                    let [plugin, key] = [&plugin_id, &calling_session_key].map(str_of);
                    tracing::warn!(
                        "Plugin message injection refused: plugin={plugin} session={key} is not a live local session \
                         of the plugin's profile home {home}"
                    );
                } else {
                    tracing::warn!(
                        "inject_message: gateway mode requires an existing session_key or an origin"
                    );
                }
                return Ok(None);
            }
            let by_cli = run.other("gateway.plugin_keyless_inject:_launched_by_classic_cli");
            let mut open = Vec::new();
            for live in all.items().await? {
                let [viewers] = attributes(&live, ["subscribers"]).await?;
                if is_true(&viewers)
                    && is_local.says("", (&run, &live)).await?
                    && by_cli.says("", (&run, &live)).await?
                {
                    open.push(live);
                }
            }
            let count = open.len();
            let (kind, why) = match (open.pop(), count) {
                (Some(live), 1) => {
                    return Ok(Some(Tuple {
                        items: (owner, live),
                    }));
                }
                (None, _) => (
                    "none",
                    "no classic CLI session is attached in its profile".to_owned(),
                ),
                _ => (
                    "several",
                    format!("{count} classic CLI sessions are attached in its profile"),
                ),
            };
            refuse.call::<()>("", (&plugin_id, kind, why)).await?;
            Ok(None)
        }
    ),
    turn!("gateway.plugin_keyless_inject:admit", |call| async {
        let run = Live::argument(call, "runner");
        let [owner, live] = ["authority", "live"].map(|name| run.given(name));
        let accepting = "_plugin_injection_accepting";
        if !run.says(accepting, ()).await? {
            return Ok(false);
        }
        let route: Value = live.field("route").await?;
        let find = "async_session_store.lookup_by_session_key";
        let Some(entry) = run.make(find, [&route]).await? else {
            return Ok(false);
        };
        if !run.says(accepting, ()).await? {
            return Ok(false);
        }
        let work = async {
            let now = "gateway.session_authorities:active_authority";
            let is_owner = match run.made_by(now, [&run]).await? {
                Some(now) => now.same(&owner).await?,
                None => false,
            };
            if !is_owner {
                return Ok(false);
            }
            let source = Object::argument("live.source");
            let adapter = run.make("_adapter_for_source", [&source]).await?;
            let named = json!({
                "session_key": route,
                "session_id": entry.field::<Value>("session_id").await?,
                "content": Object::argument("content"),
                "plugin_id": Object::argument("plugin_id"),
            });
            let admit = "_admit_plugin_injection";
            let took: Value = run.call_named(admit, (adapter, source), named).await?;
            Ok(is_true(&took))
        };
        if !has_many_profiles(&run).await? {
            return work.await;
        }
        let home = made("pathlib:Path", &[Object::argument("authority.profile_id")]);
        let scope = run.other("gateway.run:_async_profile_runtime_scope");
        scope.within("", [home], work).await
    }),
];

/// Whether another profile of this gateway has the local chat with this key.
async fn is_of_other_profile(run: &Live<'_>, owner: &Live<'_>, key: &Value) -> Done<bool> {
    let all = "gateway.session_authorities:all_authorities";
    let all = must(run.made_by(all, [run]).await?)?;
    for other in all.items().await? {
        if other.same(owner).await? {
            continue;
        }
        for live in other
            .part_of("sessions.values", NONE)
            .await?
            .items()
            .await?
        {
            if live.field::<Value>("route").await? != *key {
                continue;
            }
            if let Some(source) = live.child("source").await?
                && member(&source, "platform").await? == "local"
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
