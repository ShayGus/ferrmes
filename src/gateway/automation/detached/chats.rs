//! The key of an old conversation, and its way out of the chat.

use serde_json::{Value, json};

use super::KEPT;
use crate::gateway::{
    access::ask::Done,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Object, is_true, is_word},
    },
    turn::tools::{attributes, inside},
};

const SLOT: &str = "detached";
pub(super) const ROUTE: &str = "gateway.session_detached:detached_route_of";
pub(super) const REPLACE: &str = "gateway.session_identity:replace_source";
const HINTS: &str = "gateway.session_detached:drop_owner_hints";
const RUNNING: &str = "gateway.session_detached:running_key";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(ROUTE, |call| async {
        let [route] = attributes(&Live::argument(call, "source"), ["detached_route"]).await?;
        Ok(Some(route).filter(Value::is_string))
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_detached:detached_key",
        |_call, route: String, session_id: String| async { Ok(key_of(&route, &session_id)) }
    ),
    flow!(
        "gateway.session_detached:detached_session_id",
        |_call, key: String| async { Ok(chat_in(&key).map(str::to_owned)) }
    ),
    flow!(
        "gateway.session_detached:own_detached_key",
        |_call, key: Value, session_id: Value| async {
            Ok(key
                .as_str()
                .and_then(chat_in)
                .is_some_and(|chat| session_id == chat))
        }
    ),
    flow!(
        "gateway.session_detached:detach",
        |call, session_id: String| async {
            let live = Live::argument(call, "live");
            let Some(source) = live.child("source").await? else {
                return Ok(());
            };
            if route_of(&source).await?.is_some() {
                return Ok(());
            }
            let find = "gateway.session_local_recovery:local_adapter";
            let owner = Object::argument("authority");
            let app = live.other(find).part_of("", [owner]).await?;
            let route: String = live.field("route").await?;
            let route = key_of(&route, &session_id);
            live.set("route", &route).await?;
            // Its answers point at no message, because they go to the window.
            let named = json!({"detached_route": route, "message_id": null});
            let change = live.other(REPLACE);
            let source = change.part_of_named("", [source], named).await?;
            live.set("source", &source).await?;
            app.make("register_source", [source]).await.map(drop)
        }
    )
    .keeps(KEPT),
    flow!("gateway.session_detached:lane_source", |call| async {
        let source = Live::argument(call, "source");
        if route_of(&source).await?.is_none() {
            return Ok(source);
        }
        let named = json!({"detached_route": null});
        let own = source.other(REPLACE);
        own.part_of_named("", [source], named).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_detached:forget_detached",
        |call, key: Value| async {
            let owner = Live::argument(call, "authority");
            let run = owner.part("runner").await?;
            if let Some(forget) = run.child("_evict_cached_agent_at_boundary").await? {
                forget.make("", [&key]).await?;
            }
            let store = inside(&run, "session_store");
            owner.function::<()>(HINTS, (store, &key)).await?;
            let apps = "gateway.session_local_recovery:local_adapter_map";
            let apps = owner.other(apps).part_of("", [&owner]).await?;
            let local = Object::name("gateway.config:Platform.LOCAL");
            if let Some(app) = apps.make("get", [local]).await? {
                app.make("sources.pop", (key, Value::Null)).await?;
            }
            Ok(())
        }
    )
    .keeps(KEPT),
    flow!(HINTS, |call, key: Value| async {
        let store = Live::argument(call, "store");
        let Some(hints) = store.child("_session_owner_hints").await? else {
            return Ok(());
        };
        let all: crate::gateway::access::dictionary::Dictionary = hints.field("").await?;
        for (chat, owner) in all.0 {
            if owner == key {
                hints.make("pop", (chat, Value::Null)).await?;
            }
        }
        Ok(())
    })
    .keeps(KEPT),
    flow!(RUNNING, |call, route: String, session_id: String| async {
        let key = key_of(&route, &session_id);
        let run = Live::argument(call, "runner");
        let runs = match run.child("_running_agents").await? {
            Some(agents) => agents.says("__contains__", [&key]).await?,
            None => false,
        };
        Ok(if runs { key } else { route })
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_detached:chat_running_key",
        |call, route: Value| async {
            let run = Live::argument(call, "runner");
            let find = "gateway.session_authorities:active_authority";
            let Some(owner) = run.made_by(find, [&run]).await? else {
                return Ok(route);
            };
            let entry = match Live::optional(call, "entry") {
                None => {
                    let find = "session_store.lookup_by_session_key";
                    run.make(find, [&route]).await?
                }
                entry => entry,
            };
            let Some(entry) = entry else {
                return Ok(route);
            };
            let chat = inside(&entry, "session_id");
            let chat: Value = owner.call("logical_owner", [chat]).await?;
            run.function(RUNNING, (&run, route, chat)).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_detached:session_env_source",
        |call| async {
            let source = Live::argument(call, "source");
            if let Some(key) = route_of(&source).await? {
                // The work of this turn goes to the window, and never to the chat.
                let run = Live::argument(call, "runner");
                let find = "gateway.session_authorities:active_authority";
                let owner = run.made_by(find, [&run]).await?;
                let args = (owner, chat_in(&key), inside(&source, "user_id"));
                let local = "gateway.session_local_recovery:local_source";
                return run.made_by(local, args).await;
            }
            let [is_shared, kind] = attributes(&source, ["shared_session", "chat_type"]).await?;
            if !is_true(&is_shared) || is_word(&kind, "dm") {
                return Ok(Some(source));
            }
            // A chat of a group belongs to nobody, so the work for "here" must not name the sender.
            let nobody = json!({"user_id": null, "user_id_alt": null, "user_name": null});
            let change = source.other("dataclasses:replace");
            change.make_named("", [source], nobody).await
        }
    )
    .keeps(KEPT),
];

/// The key of an old conversation. It has the profile of its chat.
pub(super) fn key_of(route: &str, chat: &str) -> String {
    let mut parts = route.split(':');
    let profile = match (parts.next(), parts.next()) {
        (Some("agent"), Some(profile)) => profile,
        _ => "main",
    };
    format!("agent:{profile}:{SLOT}:{chat}")
}

/// The conversation that a key of an old conversation names.
pub(super) fn chat_in(key: &str) -> Option<&str> {
    let parts: Vec<_> = key.split(':').collect();
    match parts.as_slice() {
        ["agent", _, SLOT, chat] => Some(chat),
        _ => None,
    }
}

pub(super) async fn route_of(source: &Live<'_>) -> Done<Option<String>> {
    source.function(ROUTE, [source]).await
}

#[cfg(test)]
mod tests {
    use super::{chat_in, key_of};

    #[test]
    fn a_key_names_the_profile_and_the_conversation() {
        let key = key_of("agent:work:telegram:dm:1", "20261224_1");
        assert_eq!(key, "agent:work:detached:20261224_1");
        assert_eq!(chat_in(&key), Some("20261224_1"));
        assert_eq!(key_of("other", "a"), "agent:main:detached:a");
        assert_eq!(chat_in("agent:main:telegram:dm"), None);
    }
}
