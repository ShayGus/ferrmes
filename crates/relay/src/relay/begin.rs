//! How the parts of the relay begin: the fields of each new object, and the entry of the relay in the list of the chat
//! apps.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{here, line};
use crate::{
    apps::kit::{begin, fill},
    commands::step::{Step, named, new},
    python::{is_true, json_dumps_utf8, sorted, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{Truth, Tuple, dumped},
    },
};

const MAKE: &str = "gateway.relay:register_relay_adapter.<locals>._factory";
const IS_READY: &str = "gateway.relay:register_relay_adapter.<locals>.<lambda>";

pub const RULES: &[Rule] = &[
    here!("_launch_profile_scope", |own| async {
        // Before the first message, no turn has a profile yet.
        let is_on = own.other("agent.secret_scope:is_multiplex_active");
        if !is_true(&is_on.call("", ()).await?) {
            return own.other("contextlib:nullcontext").part_of("", ()).await;
        }
        let home = own.other("hermes_constants:get_process_hermes_home");
        let home = home.part_of("", ()).await?;
        let scope = own.other("gateway.run:_profile_runtime_scope");
        scope.part_of("", [home]).await
    }),
    here!(
        "register_relay_adapter",
        |own, force: Truth, url: Option<String>| async {
            let name = |name: &str| own.other(&format!("gateway.relay:{name}"));
            if is_true(&name("relay_explicitly_disabled").call("", ()).await?) {
                return Ok(false);
            }
            let url = match url {
                Some(url) => Some(url),
                None => name("relay_url").call("", ()).await?,
            };
            let url = url.filter(|url| !url.is_empty());
            if let Some(url) = &url {
                let forget = own.other("gateway.relay.ws_transport:forget_credentials_refusal");
                forget.call::<IgnoredAny>("", [url]).await?;
            } else if !force.0 {
                return Ok(false);
            }
            let (app, bot) = name("relay_platform_identity")
                .call::<Tuple<(Value, Value)>>("", ())
                .await?
                .items;
            let known = json!({"platform": app, "bot_id": bot, "resolved_url": url});
            let entry = json!({
                "name": "relay",
                "label": "Relay",
                "adapter_factory": own.callback(MAKE, known, &["config"]).await?,
                "check_fn": own.callback(IS_READY, json!({}), &[]).await?,
                "source": "builtin",
                "emoji": "\u{1f50c}",
            });
            let entry = new("gateway.platform_registry:PlatformEntry", (), entry);
            let apps = own.other("gateway.platform_registry:platform_registry");
            apps.call::<IgnoredAny>("register", [entry]).await?;
            Ok(true)
        }
    ),
    inner!(IS_READY, |_call| async { Ok(true) }),
    inner!(MAKE, |call,
                  platform: Value,
                  bot_id: Value,
                  resolved_url: Option<String>| async {
        let config = Live::argument(call, "config");
        // The connector says what it can do when the line is there. Until then the adapter has this.
        let usual = json!({
            "contract_version": config.other("gateway.relay.descriptor:CONTRACT_VERSION"),
            "platform": platform,
            "label": "Relay",
            "max_message_length": 4096,
            "supports_draft_streaming": false,
            "supports_edit": true,
            "supports_threads": false,
            "markdown_dialect": "plain",
            "len_unit": "chars",
        });
        let usual = new("gateway.relay.descriptor:CapabilityDescriptor", (), usual);
        let line = match resolved_url {
            None => None,
            Some(url) => {
                let login = config.other("gateway.relay:relay_connection_auth");
                let login: Tuple<(Value, Value)> = login.call("", ()).await?;
                let all = config.other("gateway.relay:relay_platform_identities");
                let about = json!({
                    "identities": all.part_of("", ()).await?,
                    "gateway_id": login.items.0,
                    "upgrade_secret": login.items.1,
                    "reconnect": true,
                });
                let class = config.other("gateway.relay.ws_transport:WebSocketRelayTransport");
                Some(
                    class
                        .part_of_named("", (url, platform, bot_id), about)
                        .await?,
                )
            }
        };
        let class = config.other("gateway.relay.adapter:RelayAdapter");
        let about = json!({"transport": line});
        class.part_of_named("", (&config, usual), about).await
    }),
    flow!(
        "gateway.relay.adapter:RelayAdapter.__init__",
        |call| async { begin_adapter(&Live::argument(call, "self")).await }
    ),
    line!(
        "__init__",
        |line, url: Value, platform: Value, bot_id: Value, identities: Option<Vec<Value>>| async {
            let is_there = line.other("gateway.relay.ws_transport:WEBSOCKETS_AVAILABLE");
            if !is_true(&is_there.field("").await?) {
                return Err(HermesError::new(
                    "builtins:RuntimeError",
                    "WebSocketRelayTransport requires the 'websockets' package (a hermes-agent core dependency).",
                ));
            }
            let address = line.other("gateway.relay.ws_transport:_ws_dial_url");
            let address: Value = address.call("", [url]).await?;
            // The connector gets one greeting for each of these. The first one is the usual one.
            let identities = identities.filter(|all| !all.is_empty());
            let identities = identities.unwrap_or_else(|| {
                let items = (&platform, &bot_id);
                vec![json!(Tuple { items })]
            });
            let fields = json!({
                "_url": address, "_platform": platform, "_bot_id": bot_id, "_identities": identities,
            });
            fill(line, fields).await?;
            begin_line(line).await
        }
    ),
    line!("_reconnect_backoff_s", |line| async {
        line.part("_redial.first_window_s").await
    }),
    line!("_reconnect_backoff_s.fset", |line, value: f64| async {
        let first = value.max(0.0);
        line.set("_redial.first_window_s", first).await?;
        let most: f64 = line.field("_redial.max_window_s").await?;
        line.set("_redial.max_window_s", most.max(first)).await
    }),
    line!("_reconnect_max_backoff_s", |line| async {
        line.part("_redial.max_window_s").await
    }),
    line!("_reconnect_max_backoff_s.fset", |line, value: f64| async {
        let first: f64 = line.field("_redial.first_window_s").await?;
        line.set("_redial.max_window_s", first.max(value)).await
    }),
    line!("auth_revoked", |line| async {
        line.field::<Value>("_auth_revoked").await
    }),
    // The answer to one request. It knows what the request was.
    flow!(
        "gateway.relay.ws_transport:_PendingRequest.__init__",
        |call| async {
            let this = Live::argument(call, "self");
            let base = this.other("asyncio:Future.__init__");
            let about = json!({"loop": this.given("loop")});
            base.call_named::<IgnoredAny>("", [&this], about).await?;
            this.set("op", this.given("op")).await
        }
    ),
    // The login is in each request, also after the server sends the gateway to another address.
    flow!(
        "gateway.relay.ws_transport:_TlsOrLoopbackHops.handshake",
        |call| async {
            let this = Live::argument(call, "self");
            let address = this.part("protocol.uri").await?;
            if !is_true(&address.field("secure").await?) {
                let host: String = address.field("host").await?;
                let is_here = this.other("gateway.relay.ws_transport:is_loopback_host");
                if !is_true(&is_here.call("", [&host]).await?) {
                    let why = format!(
                        "relay redirect to ws://{host} refused: credentials go only over wss:// or to localhost"
                    );
                    return Err(HermesError::new("builtins:ConnectionError", why));
                }
            }
            let mut args = vec![this.clone()];
            args.extend(this.given("args").items().await?);
            let about = named(&this.given("kwargs")).await?;
            let base = this.other("gateway.relay.ws_transport:_ClientConnection.handshake");
            base.call_named::<IgnoredAny>("", args, about)
                .await
                .map(drop)
        }
    ),
    flow!(
        "gateway.relay.ws_transport:_LoopbackConnect.create_connection",
        |call| async {
            let this = Live::argument(call, "self");
            // The address changes when the server sends the gateway to another one.
            let address: String = this.field("uri").await?;
            let is_safe = address.to_lowercase().starts_with("wss://");
            this.set("proxy", is_safe.then_some(true)).await?;
            let base =
                this.other("gateway.relay.ws_transport:websockets.connect.create_connection");
            base.part_of("", [&this]).await
        }
    ),
    flow!(
        "gateway.relay.media:RelayMediaClient.__init__",
        |call, base_url: String, gateway_id: Option<String>, secret: Option<String>| async {
            let fields = json!({
                "_base_url": base_url.trim_end_matches('/'),
                "_gateway_id": gateway_id.unwrap_or_default(),
                "_secret": secret.unwrap_or_default(),
                "_warned_foreign_rehosts": new("builtins:set", (), json!({})),
            });
            fill(&Live::argument(call, "self"), fields).await
        }
    ),
    flow!(
        "gateway.relay.redial_backoff:RedialBackoff.__init__",
        |call, first_window_s: f64, max_window_s: f64, rng: Value| async {
            let this = Live::argument(call, "self");
            let first = first_window_s.max(0.0);
            let chance = if rng.is_null() {
                new("gateway.relay.redial_backoff:random.Random", (), json!({}))
            } else {
                json!(this.given("rng"))
            };
            let fields = json!({
                "first_window_s": first,
                "max_window_s": first.max(max_window_s),
                "stable_after_s": this.given("stable_after_s"),
                "_rng": chance,
                "_clock": this.given("clock"),
                "attempt": 0,
                "_up": null,
            });
            fill(&this, fields).await
        }
    ),
    flow!("gateway.relay.link:RelayLinkError.__init__", |call| async {
        let this = Live::argument(call, "self");
        let base = this.other("builtins:RuntimeError.__init__");
        base.call::<IgnoredAny>("", (&this, this.given("message")))
            .await?;
        fill(
            &this,
            json!({"code": this.given("code"), "status": this.given("status")}),
        )
        .await
    }),
    flow!(
        "gateway.relay.descriptor:CapabilityDescriptor.to_json",
        |call| async {
            let fields = Live::name(call, "dataclasses:asdict");
            let fields: Value = fields.call("", [Live::argument(call, "self")]).await?;
            json_dumps_utf8(&sorted(dumped(fields)?))
                .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))
        }
    ),
    plain!(
        "gateway.relay.command_manifest:_cmd",
        &[],
        |_call, name: String, description: String, options: Tuple<Vec<Value>>| {
            let mut row = json!({"name": name, "description": description});
            if !options.items.is_empty() {
                row["options"] = options.items.into();
            }
            row
        }
    ),
];

/// The adapter knows only the number of a chat when it sends something. So it keeps what the connector said before about
/// each chat.
async fn begin_adapter(this: &Live<'_>) -> Step<()> {
    begin(this, this.other("gateway.config:Platform.RELAY")).await?;
    this.set("_transport", this.given("transport")).await?;
    let known = this.given("descriptor");
    this.call::<IgnoredAny>("_apply_descriptor", [&known])
        .await?;
    let app: Option<Value> = known.known_field("platform").await?;
    let app = app.filter(is_true).map(|app| str_of(&app).to_lowercase());
    let own: Value = this
        .function("gateway.relay.adapter:secrets.token_hex", [3])
        .await?;
    let mut fields = json!({
        // A live answer in Slack is the message itself. In other apps, the answer is a new message at the end.
        "draft_stream_is_message": app.as_deref() == Some("slack"),
        "_lifecycle_ack_tasks": new("builtins:set", (), json!({})),
        "_revocation_monitor": null,
        "_media_client": null,
        // All gateways of a person get each press of a button. This says which gateway asked the question.
        "_prompt_owner_nonce": own,
        "_resolved_prompts": new("collections:OrderedDict", (), json!({})),
    });
    for name in [
        "_scope_by_chat",
        "_dm_user_by_chat",
        "_chat_type_by_chat",
        "_last_inbound_ts_by_chat",
        "_platform_by_chat",
        "_profile_by_chat",
        "_auto_thread_by_chat",
        "_auto_thread_waiters",
        "_seen_inbound",
        "_discord_chat_labels",
        "_discord_labels_recorded",
        "_admission_lanes",
        "_open_draft_by_chat",
        "_sealed_draft_by_chat",
        "_tombstone_swallow_logged",
        "_pending_prompts",
    ] {
        fields[name] = json!({});
    }
    fill(this, fields).await
}

/// The other fields of the line. They say what the gateway waits for, and if it calls again after the line breaks.
async fn begin_line(line: &Live<'_>) -> Step<()> {
    let own = |name: &str| line.other(&format!("gateway.relay.ws_transport:{name}"));
    let waits = (
        line.given("reconnect_backoff_s"),
        line.given("reconnect_max_backoff_s"),
    );
    let event = || new("gateway.relay.ws_transport:asyncio.Event", (), json!({}));
    let set = || new("builtins:set", (), json!({}));
    let mut fields = json!({
        "_connect_timeout_s": line.given("connect_timeout_s"),
        "_outbound_timeout_s": line.given("outbound_timeout_s"),
        "_gateway_id": line.given("gateway_id"),
        "_upgrade_secret": line.given("upgrade_secret"),
        "_reconnect": line.given("reconnect"),
        "_redial": new("gateway.relay.ws_transport:RedialBackoff", waits, json!({})),
        "_redial_sleep": own("asyncio.sleep"),
        "_dormant_generation": 0,
        "_wake_progress": event(),
        "_served_platforms": set(),
        "_dormant_redial_s": 1.0,
        "_redial_release": event(),
        "_redial_hold_max_s": own("REDIAL_HOLD_MAX_S"),
        "write_attempts": 0,
        "_inbound_acks": set(),
        "_descriptors_by_platform": {},
        "_pending": {},
        "_dial_generation": 0,
    });
    for name in [
        "_supervisor",
        "_ws",
        "_reader",
        "_inbound",
        "_on_platform_ready",
        "_interrupt_inbound_handler",
        "_passthrough_handler",
        "_descriptor",
        "_descriptor_ready",
        "_going_idle_ack",
        "_auth_retry",
        "_auth_retry_generation",
    ] {
        fields[name] = Value::Null;
    }
    for name in [
        "_dormant",
        "_wake_pending",
        "_redial_held",
        "_closing",
        "_handshake_succeeded",
        "_auth_revoked",
        "_auth_retry_pending",
        "_dialed_without_credentials",
    ] {
        fields[name] = false.into();
    }
    fill(line, fields).await
}
