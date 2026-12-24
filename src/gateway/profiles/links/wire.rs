//! The functions of the gateway that a bot calls: for a message, for an error, for the check of a person.

use serde_json::{Value, json};

use super::{REGISTRY, app_of, gateway, get, module, name_of, own, profile_of};
use crate::gateway::{
    profiles::{
        http::{ask, later, made, part_of},
        served::{quiet, says},
    },
    python::is_true,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, members},
    },
};

const UNSET: &str = module!("_UNSET");
const CHECK: &str = gateway!("_make_adapter_auth_check.<locals>.check");
const HOME: &str = "gateway.run:get_hermes_home";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_wire_adapter_handlers"), &[], |call| {
        Box::pin(async move { Some(Answer::result(wire(&call).await)) })
    }),
    Rule::flow(gateway!("_configure_profile_adapter"), &[], |call| {
        Box::pin(async move { Some(Answer::result(wire_for_profile(&call).await)) })
    }),
    Rule::flow(gateway!("_make_profile_fatal_error_handler"), &[], |_| {
        Box::pin(async move {
            let handle = part_of(
                Object::argument("self"),
                "_handle_profile_adapter_fatal_error",
            );
            let args = [
                handle,
                json!(Object::argument("profile_name")),
                json!(Object::argument("platform")),
            ];
            Some(Answer::from(made("functools:partial", json!(args))))
        })
    }),
    Rule::flow(gateway!("_make_adapter_auth_check"), &[], |call| {
        Box::pin(async move { Some(Answer::result(for_checks(&call).await)) })
    }),
    Rule::flow(CHECK, &[], |call| {
        Box::pin(async move { Some(Answer::result(check(&call).await)) })
    }),
    Rule::flow(gateway!("_create_adapter"), &[], |call| {
        Box::pin(async move { Some(Answer::result(create(&call).await)) })
    }),
    Rule::flow(gateway!("_instantiate_adapter"), &[], |call| {
        Box::pin(async move { Some(Answer::result(make(&call).await)) })
    }),
];

/// Calls a method that only some bots have.
async fn tell(bot: &Live<'_>, method: &str, value: Value) -> Result<(), HermesError> {
    if let Some(function) = bot.child(method).await? {
        let Truth(is_function) = bot.function("builtins:callable", [&function]).await?;
        if is_function {
            function.call::<Value>("", [value]).await?;
        }
    }
    Ok(())
}

/// Gives a bot the functions of the gateway. The bots of the other profiles get functions that know their profile.
async fn wire(call: &Call) -> Result<Value, HermesError> {
    let (own, bot) = (own(call), Live::argument(call, "adapter"));
    let app: Value = bot.field("platform").await?;
    let or_make = |name: &str, usual: Value| match Live::optional(call, name) {
        Some(given) => json!(given),
        None => usual,
    };
    let make = |method: &str| later(&own, method, json!([]), json!({}));
    let set = async |method: &str, value: Value| bot.call::<Value>(method, [value]).await;
    let messages = or_make("message_handler", make("_primary_message_handler"));
    set("set_message_handler", messages).await?;
    let errors = part_of(&own, "_handle_adapter_fatal_error");
    set(
        "set_fatal_error_handler",
        or_make("fatal_error_handler", errors),
    )
    .await?;
    set("set_session_store", part_of(&own, "session_store")).await?;
    let busy = or_make(
        "busy_session_handler",
        make("_primary_busy_session_handler"),
    );
    set("set_busy_session_handler", busy).await?;
    tell(
        &bot,
        "set_reaction_handler",
        part_of(&own, "_handle_reaction_event"),
    )
    .await?;
    let topics = part_of(&own, "_recover_telegram_topic_thread_id");
    set("set_topic_recovery_fn", topics).await?;
    let transfer = part_of(&own, "_transfer_telegram_root_dm");
    tell(&bot, "set_topic_transfer_fn", transfer).await?;
    let check = later(&own, "_make_adapter_auth_check", json!([app]), json!({}));
    set(
        "set_authorization_check",
        or_make("authorization_check", check),
    )
    .await?;
    let events = make("_primary_platform_event_handler");
    set(
        "set_platform_event_handler",
        or_make("platform_event_handler", events),
    )
    .await?;
    if name_of(&app) == "relay" {
        let replay = "gateway.relay.obligation_replay:wire_relay_obligation_replay";
        ask::<Value>(call, replay, json!([own, bot])).await?;
    }
    let mode = or_make("busy_text_mode", part_of(&own, "_busy_text_mode"));
    bot.set("_busy_text_mode", mode).await?;
    let mut timing: Value = call.get("busy_text_timing").unwrap_or_default();
    if !is_true(&timing) {
        timing = own
            .known_field("_busy_text_timing")
            .await?
            .unwrap_or_default();
    }
    if let Some([wait, most]) = members(&timing).map(Vec::as_slice) {
        bot.set("_busy_text_debounce_seconds", wait).await?;
        bot.set("_busy_text_hard_cap_seconds", most).await?;
    }
    let delay = Live::optional(call, "human_delay");
    let is_unset = match &delay {
        Some(delay) => delay.same(&own.other(UNSET)).await?,
        None => false,
    };
    let delay: Value = if is_unset {
        own.known_field("_human_delay").await?.unwrap_or_default()
    } else {
        call.get("human_delay").unwrap_or_default()
    };
    let is_pair = delay["$tuple"].is_array();
    let delay = if is_pair { delay } else { Value::Null };
    bot.set("_human_delay_range_ms", delay).await?;
    Ok(Value::Null)
}

/// What a dictionary with one value for each profile has for this one. `None` is no dictionary or no value.
async fn of_profile<'a>(
    own: &Live<'a>,
    field: &str,
    profile: &str,
) -> Result<Option<Live<'a>>, HermesError> {
    match own.child(field).await? {
        Some(dict) if dict.is_one_of(&["builtins:dict"]).await? => {
            get(&dict, &json!(profile)).await
        }
        _ => Ok(None),
    }
}

async fn wire_for_profile(call: &Call) -> Result<Value, HermesError> {
    let (own, bot) = (own(call), Live::argument(call, "adapter"));
    let (profile, app) = (profile_of(call), app_of(call));
    let key = format!("{profile}:{}", name_of(&app));
    bot.set("_runtime_status_platform_key", key).await?;
    // Before the first message: the bot makes the key of a chat from this name.
    tell(&bot, "set_owner_profile", json!(profile)).await?;
    let make = |method: &str, args: Value| later(&own, method, args, json!({}));
    let check = json!({"profile_name": profile});
    let mode = match of_profile(&own, "_busy_text_modes_by_profile", &profile).await? {
        Some(mode) => json!(mode),
        None => part_of(&own, "_busy_text_mode"),
    };
    let timing = of_profile(&own, "_busy_text_timing_by_profile", &profile).await?;
    let mut named = json!({
        "message_handler": make("_make_profile_message_handler", json!([profile])),
        "fatal_error_handler": make("_make_profile_fatal_error_handler", json!([profile, app])),
        "busy_session_handler": make("_make_profile_busy_session_handler", json!([profile])),
        "authorization_check": later(&own, "_make_adapter_auth_check", json!([app]), check),
        "platform_event_handler": make("_make_profile_platform_event_handler", json!([profile])),
        "busy_text_mode": mode,
        "busy_text_timing": timing,
    });
    // `None` for a profile means no delay. A profile without a value has the delay of the first one.
    if let Some(delays) = own.child("_human_delay_by_profile").await?
        && delays.is_one_of(&["builtins:dict"]).await?
        && delays.call::<Truth>("__contains__", [&profile]).await?.0
    {
        named["human_delay"] = later(&delays, "get", json!([profile]), json!({}));
    }
    own.call_named::<Value>("_wire_adapter_handlers", [&bot], named)
        .await?;
    own.call::<Value>("_bind_voice_input_callback", [&bot])
        .await?;
    bot.set("_hermes_profile_name", &profile).await?;
    let args = json!([profile, app, bot]);
    let Truth(is_shared) = own.call("_serves_on_shared_listener", args).await?;
    if is_shared {
        bot.set("_shared_listener_profile", &profile).await?;
    }
    Ok(Value::Null)
}

/// The check whether a person may use the bot. The bot calls it for a button, outside of the scope of its profile, so
/// the check enters that scope itself.
async fn for_checks(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let profile = profile_of(call);
    let is_first = call.get::<String>("profile_name").is_none();
    let place = if is_first && says(&own, "_multiplex_on").await? {
        ask(call, "pathlib:Path", json!([made(HOME, json!([]))])).await?
    } else {
        Value::Null
    };
    let home = if profile.is_empty() {
        None
    } else {
        own.make("_routed_profile_home", [&profile]).await?
    };
    let known = json!({
        "self": own,
        "platform": Object::argument("platform"),
        "profile_name": Object::argument("profile_name"),
        "transport_home": place,
        "profile_home": home,
    });
    let check = own
        .callback(CHECK, known, &["user_id", "chat_type", "chat_id"])
        .await?;
    let home = home.map_or(place, |home| json!(home));
    let wrap = later(
        Object::name("gateway.run:_prefetch"),
        "with_authorization_prepare",
        json!([check, home]),
        json!({}),
    );
    Ok(wrap)
}

async fn check(call: &Call) -> Result<bool, HermesError> {
    let own = own(call);
    let user: Value = call.get("user_id").unwrap_or_default();
    if !is_true(&user) {
        return Ok(false);
    }
    let text = |name, usual: &str| {
        let value: Option<String> = call.get::<Option<String>>(name).flatten();
        value
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| usual.to_owned())
    };
    let given = |name| call.get::<Value>(name).unwrap_or_default();
    let named = json!({
        "platform": Object::argument("platform"),
        "chat_id": text("chat_id", ""),
        "chat_type": text("chat_type", "group"),
        "user_id": user,
        "thread_id": given("thread_id"),
        "is_bot": is_true(&given("is_bot")),
        "profile": Object::argument("profile_name"),
    });
    let source = Live::name(call, module!("SessionSource"))
        .part_of_named("", (), named)
        .await?;
    // The rules of the bot that got the message are the ones that count.
    let (profile, app) = (profile_of(call), app_of(call));
    let bot = if profile.is_empty() {
        match own.child(super::BOTS).await? {
            Some(bots) => get(&bots, &app).await?,
            None => None,
        }
    } else {
        super::of_app(&own, super::OTHERS, &profile, &app).await?
    };
    if let Some(bot) = bot {
        let bot = made("weakref:ref", json!([bot]));
        source.set("_transport_adapter_ref", bot).await?;
    }
    if let Some(place) = Live::optional(call, "transport_home") {
        let named = json!({"primary_home": place});
        let identity = own.make_named("_canonicalize", [&source], named).await?;
        if identity.is_none() {
            return Ok(false);
        }
        let Truth(may_use) = own
            .call("_is_user_authorized_for_source", [&source])
            .await?;
        return Ok(may_use);
    }
    let Some(home) = Live::optional(call, "profile_home") else {
        let Truth(may_use) = own.call("_is_user_authorized", [&source]).await?;
        return Ok(may_use);
    };
    let ask_gateway = json!([part_of(&own, "_is_user_authorized"), source]);
    let args = json!([home, made("functools:partial", ask_gateway)]);
    let prefetch = Live::name(call, "gateway.run:_prefetch");
    let Truth(may_use) = prefetch
        .call_named("authorize_under", args, json!({"hydrate_secrets": false}))
        .await?;
    Ok(may_use)
}

/// Makes a bot that knows the gateway. It needs this before its first message, to find the profile of the message.
async fn create(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let args = json!([Object::argument("platform"), Object::argument("config")]);
    let bot = own.make("_instantiate_adapter", args).await?;
    if let Some(bot) = &bot {
        bot.set("gateway_runner", &own).await?;
    }
    Ok(json!(bot))
}

/// Makes a bot with its plugin, or else with the code of Hermes.
async fn make(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let app = app_of(call);
    let name = name_of(&app);
    let config = Live::argument(call, "config");
    if let Some(extra) = config.child("extra").await?
        && extra.is_one_of(&["builtins:dict"]).await?
    {
        let groups: Value = own.field("config.group_sessions_per_user").await?;
        let threads: Option<Value> = own
            .part("config")
            .await?
            .known_field("thread_sessions_per_user")
            .await?;
        let threads = threads.unwrap_or(json!(false));
        for (key, value) in [
            ("group_sessions_per_user", groups),
            ("thread_sessions_per_user", threads),
        ] {
            extra
                .call::<Value>("setdefault", json!([key, value]))
                .await?;
        }
    }
    let registry = Live::name(call, REGISTRY);
    let from_plugin = async {
        let Truth(is_known) = registry.call("is_registered", [name]).await?;
        if !is_known {
            return Ok(None);
        }
        let bot = registry
            .make("create_adapter", json!([name, config]))
            .await?;
        if bot.is_none() {
            tracing::error!(
                "Platform '{name}' is registered but adapter creation failed (check dependencies and config)"
            );
        }
        Ok(Some(json!(bot)))
    };
    let bot = quiet(from_plugin, |error| {
        let kind = error.class_name();
        tracing::debug!("Platform registry lookup for '{name}' failed: {kind}");
    });
    if let Some(bot) = bot.await? {
        return Ok(bot);
    }
    let usual = "gateway.run:_instantiate_builtin_adapter";
    Ok(made(usual, json!([app, config])))
}
