//! The profile whose settings and secrets a message uses. A bot of one profile never works with the secrets of another
//! one: when the home of its profile is gone, it has no secrets at all.

use serde_json::{Value, json};

use super::{gateway, module, own, profile_of};
use crate::gateway::{
    profiles::{
        http::{ask, later, made, part_of},
        served::says,
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

/// The home of a profile that is not there any more. It is not `None`: that is the first profile.
const GONE: &str = module!("UNRESOLVED_PROFILE_HOME");
const SCOPE: &str = "gateway.run:_async_profile_runtime_scope";
const HOME: &str = "gateway.run:get_hermes_home";
const REGISTER: &str = "gateway.session_ingress_context:register_transport_home";
const NATIVE: &str = "gateway.session_ingress_context:native_callback";
const EVENT_IN_SCOPE: &str = "gateway.profile_scope_prefetch:run_platform_event_in_scope";
const BUSY: &str = "_handle_active_session_busy_message";
const PLATFORM_EVENT: &str = "_handle_gateway_platform_event";

const MESSAGE: &str = gateway!("_make_profile_message_handler.<locals>._handler");
const BUSY_MESSAGE: &str = gateway!("_make_profile_busy_session_handler.<locals>._handler");
const EVENT: &str = gateway!("_make_profile_platform_event_handler.<locals>._handler");
const FIRST_MESSAGE: &str = gateway!("_make_default_profile_message_handler.<locals>._handler");
const FIRST_BUSY_MESSAGE: &str =
    gateway!("_make_default_profile_busy_session_handler.<locals>._handler");
const FIRST_EVENT: &str =
    gateway!("_make_default_profile_platform_event_handler.<locals>._handler");
const ALONE: &str = gateway!("_standalone_scoped.<locals>._handler");

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_routed_profile_home"), &[], |call| {
        Box::pin(async move { Some(Answer::result(home_of(&call).await)) })
    }),
    Rule::flow(gateway!("_scope_or_null"), &[], |call| {
        Box::pin(async move {
            let first = "tui_gateway.launch_profile_policy:launch_profile_scope_if_multiplexed";
            Some(Answer::result(scope(&call, first).await))
        })
    }),
    Rule::flow(gateway!("_async_scope_or_null"), &[], |call| {
        Box::pin(async move {
            let first =
                "tui_gateway.launch_profile_policy:async_launch_profile_scope_if_multiplexed";
            Some(Answer::result(scope(&call, first).await))
        })
    }),
    Rule::flow(gateway!("_canonicalize"), &[], |call| {
        Box::pin(async move { Some(Answer::result(identity(&call).await)) })
    }),
    Rule::flow(gateway!("_routed_runtime_home"), &[], |call| {
        Box::pin(async move { Some(Answer::result(runtime_home(&call).await)) })
    }),
    Rule::flow(gateway!("_admit_primary_source"), &[], |call| {
        Box::pin(async move { Some(Answer::result(admit(&call).await)) })
    }),
    Rule::flow(gateway!("_make_profile_message_handler"), &[], |call| {
        Box::pin(async move { Some(Answer::result(for_messages(&call).await)) })
    }),
    Rule::flow(MESSAGE, &[], |call| {
        Box::pin(async move { Some(Answer::result(message(&call).await)) })
    })
    .in_step(),
    Rule::flow(
        gateway!("_make_profile_busy_session_handler"),
        &[],
        |call| {
            Box::pin(async move {
                Some(Answer::result(
                    for_profile(&call, BUSY_MESSAGE, &["event", "_session_key"]).await,
                ))
            })
        },
    ),
    Rule::flow(BUSY_MESSAGE, &[], |call| {
        Box::pin(async move { Some(Answer::result(busy_message(&call).await)) })
    })
    .in_step(),
    Rule::flow(
        gateway!("_make_profile_platform_event_handler"),
        &[],
        |call| {
            Box::pin(async move {
                Some(Answer::result(
                    for_profile(&call, EVENT, &["event", "source"]).await,
                ))
            })
        },
    ),
    Rule::flow(EVENT, &[], |call| {
        Box::pin(async move { Some(Answer::result(event(&call).await)) })
    })
    .in_step(),
    Rule::flow(
        gateway!("_make_default_profile_message_handler"),
        &[],
        |call| {
            Box::pin(async move {
                let make = async {
                    let home = first_home(&call).await?;
                    ask::<Value>(&call, REGISTER, json!([own(&call), null, home])).await?;
                    let names = ["_runner", "event"];
                    let handler = for_first_profile(&call, FIRST_MESSAGE, home, &names).await?;
                    Ok(as_method(&call, handler))
                };
                Some(Answer::result(make.await))
            })
        },
    ),
    Rule::flow(FIRST_MESSAGE, &[], |call| {
        Box::pin(async move { Some(Answer::result(first_message(&call).await)) })
    })
    .in_step(),
    Rule::flow(
        gateway!("_make_default_profile_busy_session_handler"),
        &[],
        |call| {
            Box::pin(async move {
                let make = async {
                    let home = first_home(&call).await?;
                    let names = ["event", "_session_key"];
                    for_first_profile(&call, FIRST_BUSY_MESSAGE, home, &names).await
                };
                Some(Answer::result(make.await))
            })
        },
    ),
    Rule::flow(FIRST_BUSY_MESSAGE, &[], |call| {
        Box::pin(async move { Some(Answer::result(first_busy_message(&call).await)) })
    })
    .in_step(),
    Rule::flow(
        gateway!("_make_default_profile_platform_event_handler"),
        &[],
        |call| {
            Box::pin(async move {
                let make = async {
                    let home = first_home(&call).await?;
                    for_first_profile(&call, FIRST_EVENT, home, &["event", "source"]).await
                };
                Some(Answer::result(make.await))
            })
        },
    ),
    Rule::flow(FIRST_EVENT, &[], |call| {
        Box::pin(async move { Some(Answer::result(first_event(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_standalone_scoped"), &[], |call| {
        Box::pin(async move {
            let known = json!({
                "self": Object::argument("self"), "handler": Object::argument("handler"),
            });
            let own = own(&call);
            let handler = own.callback(ALONE, known, &["first", "second"]).await;
            Some(Answer::result(handler.map(|handler| json!(handler))))
        })
    }),
    Rule::flow(ALONE, &[], |call| {
        Box::pin(async move { Some(Answer::result(alone(&call).await)) })
    })
    .in_step(),
    Rule::flow(gateway!("_primary_message_handler"), &[], |call| {
        Box::pin(async move {
            let handler = async {
                let own = own(&call);
                let is_shared = own.child("session_authority").await?.is_some();
                if is_shared || says(&own, "_multiplex_on").await? {
                    return Ok(later(
                        own,
                        "_make_default_profile_message_handler",
                        json!([]),
                        json!({}),
                    ));
                }
                let handle = json!([part_of(&own, "_handle_message")]);
                Ok(later(own, "_standalone_scoped", handle, json!({})))
            };
            Some(Answer::result(handler.await))
        })
    }),
    Rule::flow(gateway!("_primary_busy_session_handler"), &[], |call| {
        Box::pin(async move {
            let make = "_make_default_profile_busy_session_handler";
            Some(Answer::result(of_first_profile(&call, make, BUSY).await))
        })
    }),
    Rule::flow(gateway!("_primary_platform_event_handler"), &[], |call| {
        Box::pin(async move {
            let make = "_make_default_profile_platform_event_handler";
            Some(Answer::result(
                of_first_profile(&call, make, PLATFORM_EVENT).await,
            ))
        })
    }),
    Rule::plain(
        gateway!("_multiplex_on"),
        &["config.multiplex_profiles"],
        |call| {
            let Truth(is_on) = call.need("config.multiplex_profiles").unwrap_or_default();
            Some(Answer::from(is_on))
        },
    ),
    Rule::flow(gateway!("_handle_gateway_platform_event"), &[], |call| {
        Box::pin(async move { Some(Answer::result(publish_event(&call).await)) })
    })
    .in_step(),
];

/// The home of a named profile. An error never gives `None`, because then the messages of this profile would use the
/// secrets of the first one.
async fn home_of(call: &Call) -> Result<Value, HermesError> {
    let profile = Object::argument("profile_name");
    let find = Live::name(call, "hermes_cli.profiles:get_profile_dir");
    match find.make("", [profile]).await {
        Err(error) if !error.is_cancel() => {
            let (profile, kind) = (profile_of(call), error.class_name());
            tracing::warn!(
                "Profile home for '{profile}' does not resolve; its handlers run with no profile scope (credential reads \
                 fail closed instead of borrowing the launch profile's) ({kind})"
            );
            Ok(json!(Object::name(GONE)))
        }
        home => Ok(home?.map_or(Value::Null, |home| json!(home))),
    }
}

async fn is_gone(home: &Live<'_>) -> Result<bool, HermesError> {
    home.same(&home.other(GONE)).await
}

/// The home, if the profile is still there.
pub(super) async fn known_home(home: Option<Live<'_>>) -> Result<Value, HermesError> {
    match home {
        Some(home) if !is_gone(&home).await? => Ok(json!(home)),
        _ => Ok(Value::Null),
    }
}

/// The settings and the secrets for one piece of work. Without a home it is work of the first profile. For a profile
/// that is gone there is no scope, and then each read of a secret fails.
async fn scope(call: &Call, of_first: &'static str) -> Result<Value, HermesError> {
    let Some(home) = Live::optional(call, "profile_home") else {
        return Ok(made(of_first, json!([])));
    };
    if is_gone(&home).await? {
        return Ok(made("contextlib:nullcontext", json!([])));
    }
    let make = Object::argument("scope_factory");
    Ok(later(make, "__call__", json!([home]), json!({})))
}

/// Who sent a message, through which bot and to which profile. The answer is always the same one for a message.
async fn identity(call: &Call) -> Result<Value, HermesError> {
    let Some(source) = Live::optional(call, "source") else {
        return Ok(Value::Null);
    };
    let find = Live::name(call, "gateway.session_identity:canonical_identity");
    let named = json!({
        "runner": Object::argument("self"),
        "transport_profile": Object::argument("transport_profile"),
        "primary_home": Object::argument("primary_home"),
    });
    let identity = match find.make_named("", [&source], named).await {
        Err(error) if !error.is_cancel() => {
            let kind = error.class_name();
            tracing::debug!("identity resolution failed; legacy readers stay in force ({kind})");
            return Ok(Value::Null);
        }
        identity => identity?,
    };
    let profile: Option<String> = call.get("transport_profile").flatten();
    if let Some(profile) = profile.filter(|profile| !profile.is_empty()) {
        let Truth(has_profile) = source.known_field("profile").await?.unwrap_or_default();
        if !has_profile {
            let set = source.set("profile", profile);
            crate::gateway::profiles::served::quiet(set, |_| ()).await?;
        }
    }
    Ok(json!(identity))
}

/// The bot gets the messages, but a route can give them to another profile. The answer then runs in that profile.
async fn runtime_home(call: &Call) -> Result<Value, HermesError> {
    let home = json!(Object::argument("profile_home"));
    if let Some(identity) = Live::optional(call, "identity") {
        let is_gone = match Live::optional(call, "profile_home") {
            Some(home) => is_gone(&home).await?,
            None => false,
        };
        if !is_gone {
            return Ok(part_of(identity, "runtime_home"));
        }
    }
    Ok(home)
}

/// The home for a message of a bot of the first profile. `None` is a route to a profile that nobody serves.
async fn admit(call: &Call) -> Result<Value, HermesError> {
    let source = Live::argument(call, "source");
    let home = Object::argument("default_home");
    let own = own(call);
    let primary = json!({"primary_home": home});
    if let Some(identity) = own.make_named("_canonicalize", [&source], primary).await? {
        return Ok(part_of(identity, "runtime_home"));
    }
    let is_rejected: Option<Value> = source.known_field("profile_route_rejected").await?;
    Ok(if is_rejected == Some(json!(true)) {
        Value::Null
    } else {
        json!(home)
    })
}

/// `Path(get_hermes_home())`.
async fn first_home(call: &Call) -> Result<Value, HermesError> {
    ask(call, "pathlib:Path", json!([made(HOME, json!([]))])).await
}

/// A function for the bots of a profile. It has the home of the profile from now on.
async fn for_profile(call: &Call, name: &str, names: &[&str]) -> Result<Value, HermesError> {
    let own = own(call);
    let profile = Object::argument("profile_name");
    let home = own.make("_routed_profile_home", [&profile]).await?;
    let known = json!({"self": own, "profile_name": profile, "profile_home": home});
    Ok(json!(own.callback(name, known, names).await?))
}

async fn for_first_profile(
    call: &Call,
    name: &str,
    home: Value,
    names: &[&str],
) -> Result<Value, HermesError> {
    let own = own(call);
    let known = json!({"self": own, "default_home": home});
    Ok(json!(own.callback(name, known, names).await?))
}

/// The function as a method of the gateway. Hermes finds the gateway of a bot through this method.
fn as_method(call: &Call, handler: Value) -> Value {
    later(handler, "__get__", json!([own(call)]), json!({}))
}

/// The function for the bots of the first profile, with or without other profiles in the gateway.
async fn of_first_profile(call: &Call, make: &str, method: &str) -> Result<Value, HermesError> {
    let own = own(call);
    if says(&own, "_multiplex_on").await? {
        return Ok(later(own, make, json!([]), json!({})));
    }
    let handle = json!([part_of(&own, method)]);
    Ok(later(own, "_standalone_scoped", handle, json!({})))
}

async fn for_messages(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let profile = Object::argument("profile_name");
    let home = own.make("_routed_profile_home", [&profile]).await?;
    // Without a home, the message has no place, and the gateway refuses it.
    let place = known_home(home.clone()).await?;
    ask::<Value>(call, REGISTER, json!([own, profile, place])).await?;
    let known = json!({
        "self": own, "profile_name": profile, "profile_home": home, "transport_home": place,
    });
    let handler = own.callback(MESSAGE, known, &["_runner", "event"]);
    Ok(as_method(call, json!(handler.await?)))
}

/// What the function of the gateway gives back stays an object of Python, because it can be a text of a special class.
fn answer(value: Option<Live<'_>>) -> Value {
    value.map_or(Value::Null, |value| json!(value))
}

/// `async with self._async_scope_or_null(scope, home)` around a method of the gateway.
async fn in_scope(
    own: &Live<'_>,
    home: &Value,
    work: impl Future<Output = Result<Option<Live<'_>>, HermesError>>,
) -> Result<Value, HermesError> {
    let args = json!([Object::name(SCOPE), home]);
    own.within("_async_scope_or_null", args, async {
        Ok(answer(work.await?))
    })
    .await
}

async fn message(call: &Call) -> Result<Value, HermesError> {
    let (own, event) = (own(call), Live::argument(call, "event"));
    let profile = Object::argument("profile_name");
    let source = event.child("source").await?;
    // First who sent it. The check of the sender needs the settings of the profile.
    let identity = own
        .make_named(
            "_canonicalize",
            [source],
            json!({"transport_profile": profile}),
        )
        .await?;
    let place = Object::argument("transport_home");
    if Live::optional(call, "transport_home").is_some() {
        let source = event.part("source").await?;
        source.set("_authorization_profile_home", &place).await?;
    }
    let native = Live::name(call, NATIVE);
    let work = async {
        let home = json!([identity, Object::argument("profile_home")]);
        let home = later(&own, "_routed_runtime_home", home, json!({}));
        in_scope(&own, &home, own.make("_handle_message", [&event])).await
    };
    native
        .within("", json!([own, event, place, profile]), work)
        .await
}

async fn handle_busy(own: &Live<'_>, event: &Live<'_>) -> Result<Value, HermesError> {
    let key = json!([part_of(event, "source")]);
    let key = later(own, "_session_key_for_source", key, json!({}));
    Ok(answer(own.make(BUSY, json!([event, key])).await?))
}

async fn busy_message(call: &Call) -> Result<Value, HermesError> {
    let (own, event) = (own(call), Live::argument(call, "event"));
    let named = json!({"transport_profile": Object::argument("profile_name")});
    let source = [part_of(&event, "source")];
    let identity = own.make_named("_canonicalize", source, named).await?;
    let home = json!([identity, Object::argument("profile_home")]);
    let home = later(&own, "_routed_runtime_home", home, json!({}));
    let args = json!([Object::name(SCOPE), home]);
    own.within("_async_scope_or_null", args, handle_busy(&own, &event))
        .await
}

async fn event(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let (source, home) = (Object::argument("source"), Object::argument("profile_home"));
    let named = json!({"transport_profile": Object::argument("profile_name")});
    own.make_named("_canonicalize", [&source], named).await?;
    let scope = json!([Object::name(SCOPE), home]);
    let scope = later(&own, "_async_scope_or_null", scope, json!({}));
    let args = json!([
        scope,
        home,
        part_of(&own, PLATFORM_EVENT),
        Object::argument("event"),
        source
    ]);
    ask(call, EVENT_IN_SCOPE, args).await
}

async fn first_message(call: &Call) -> Result<Value, HermesError> {
    let (own, event) = (own(call), Live::argument(call, "event"));
    let place = Object::argument("default_home");
    let args = json!([part_of(&event, "source"), place]);
    // The gateway drops a message to a profile that nobody serves. It does this in `_handle_message`.
    let home: Value = own.call("_admit_primary_source", args).await?;
    let home = if home.is_null() { json!(place) } else { home };
    let native = Live::name(call, NATIVE);
    let work = async {
        let scope = Live::name(call, SCOPE);
        let handle = async { Ok(answer(own.make("_handle_message", [&event]).await?)) };
        scope.within("", [home], handle).await
    };
    native.within("", json!([own, event, place]), work).await
}

async fn first_busy_message(call: &Call) -> Result<Value, HermesError> {
    let (own, event) = (own(call), Live::argument(call, "event"));
    let args = json!([part_of(&event, "source"), Object::argument("default_home")]);
    let home: Value = own.call("_admit_primary_source", args).await?;
    if home.is_null() {
        return Ok(json!(true));
    }
    let scope = Live::name(call, SCOPE);
    scope.within("", [home], handle_busy(&own, &event)).await
}

async fn first_event(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let source = Object::argument("source");
    let args = json!([source, Object::argument("default_home")]);
    let home: Value = own.call("_admit_primary_source", args).await?;
    if home.is_null() {
        return Ok(Value::Null);
    }
    let args = json!([
        made(SCOPE, json!([home])),
        home,
        part_of(&own, PLATFORM_EVENT),
        Object::argument("event"),
        source
    ]);
    ask(call, EVENT_IN_SCOPE, args).await
}

/// The gateway has one profile. A shared room can bring a second one later, and then the work must still find the secrets
/// of the first profile.
async fn alone(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let given = ["first", "second"];
    let given = given
        .iter()
        .filter(|name| call.get::<Value>(name).is_some());
    let args: Vec<_> = given.map(|name| Object::argument(name)).collect();
    let handler = Live::argument(call, "handler");
    let body = Live::name(call, "tui_gateway.launch_profile_policy:launch_body");
    let work = async { Ok(answer(handler.make("", args).await?)) };
    let scope = own.within("_standalone_launch_scope", (), work);
    body.within("", (), scope).await
}

/// Gives an event of an app to the plugins, if the person may use the gateway.
async fn publish_event(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let name = "gateway_platform_event";
    let publish = async {
        let Truth(has_plugin) = ask(call, "hermes_cli.lifecycle:has_hook", json!([name])).await?;
        if !has_plugin {
            return Ok(());
        }
        let source = [Object::argument("source")];
        let Truth(may_use) = own.call("_authorize_source_prepared", source).await?;
        if may_use {
            let tell = Live::argument(call, "event");
            let event: Value = tell.field("").await?;
            let tell = Live::name(call, "hermes_cli.lifecycle:invoke_hook");
            tell.call_named::<Value>("", [name], event).await?;
        }
        Ok(())
    };
    crate::gateway::profiles::served::quiet(publish, |error| {
        let kind = error.class_name();
        tracing::debug!("gateway_platform_event hook dispatch failed ({kind})");
    })
    .await?;
    Ok(Value::Null)
}
