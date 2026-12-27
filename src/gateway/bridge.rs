//! Lets the original Hermes tests call the private functions of the gateway.
//!
//! The test kit starts this test, and sends one line of JSON for each call of a Hermes function. It is not
//! in the program. `test-kit/switch/hkit_bridge.py` is the other side.

use std::{
    collections::HashMap,
    env,
    io::{self, BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
};

use ferrmes_channels::test_kit::{self, a2a, email};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json, value::RawValue};

use super::{
    home::{HomeError, HomeSources, ProfileHome},
    ownership::{Ownership, OwnershipError},
    privacy::others_can_write,
    text,
};

mod relay;

#[derive(Deserialize)]
struct Call {
    /// The module and the function in Hermes, such as `tui_gateway.ws:_sanitize_ws_text`.
    name: String,
    args: Arguments,
}

#[derive(Deserialize)]
struct Arguments(HashMap<String, Box<RawValue>>);

impl Arguments {
    /// Returns `None` if the gateway has no such kind of argument.
    fn get<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        serde_json::from_str(self.0.get(name)?.get()).ok()
    }

    /// A wire tag such as "$ref" or "$float" is not a JSON dictionary in Hermes.
    fn plain(&self, name: &str) -> Option<Value> {
        self.get(name).filter(untagged)
    }

    fn lock_profiles(&self) -> Option<test_kit::LockProfiles> {
        let launch: Option<PathBuf> = self.get("$HERMES_HOME")?;
        let user: Option<PathBuf> = self.get("$HOME")?;
        let suffix: String = self.get("$HERMES_DATA_DIR_SUFFIX")?;
        Some(test_kit::LockProfiles::new(
            launch.as_deref(),
            user.as_deref(),
            &suffix,
        ))
    }
}

fn untagged(value: &Value) -> bool {
    match value {
        Value::Object(fields) => fields
            .iter()
            .all(|(key, value)| !key.starts_with('$') && untagged(value)),
        Value::Array(items) => items.iter().all(untagged),
        _ => true,
    }
}

/// The wire encodes a nonfinite number in a single "$float" field.
fn seconds(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| {
        let number = value.get("$float")?.as_str()?.parse::<f64>().ok()?;
        (!number.is_finite()).then_some(number)
    })
}

fn batch_config(args: &Arguments, _: &mut Homes) -> Option<Answer> {
    let name: String = args.get("route_name")?;
    let route: Value = args.get("route")?;
    for (key, value) in route.as_object()? {
        if key == "batch"
            && let Some(fields) = value.as_object()
        {
            for (field, limit) in fields {
                if matches!(field.as_str(), "window_seconds" | "max_wait_seconds")
                    && seconds(limit).is_some()
                {
                    continue;
                }
                if field.starts_with('$') || !untagged(limit) {
                    return None;
                }
            }
        } else if key.starts_with('$') || !untagged(value) {
            return None;
        }
    }
    Some(Answer::from_value(
        test_kit::validate_batch_config(&name, &route, seconds).map(|()| Value::Null),
    ))
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Answer {
    Ok(Value),
    Error(HermesError),
    NotPorted,
}

impl Answer {
    fn from_value(result: Result<Value, String>) -> Self {
        match result {
            Ok(value) => Self::Ok(value),
            Err(reason) => Self::Error(HermesError {
                class: "builtins:ValueError",
                args: [reason],
                attrs: None,
            }),
        }
    }
}

#[derive(Serialize)]
struct HermesError {
    #[serde(rename = "$")]
    class: &'static str,
    args: [String; 1],
    #[serde(skip_serializing_if = "Option::is_none")]
    attrs: Option<Value>,
}

/// How `hkit_wire.py` writes a path.
#[derive(Deserialize)]
struct HermesPath {
    #[serde(rename = "$path")]
    path: PathBuf,
}

#[derive(Deserialize)]
struct HermesBytes {
    #[serde(rename = "$bytes")]
    base64: String,
}

/// How `hkit_wire.py` writes a Python object that stays in Python.
#[derive(Deserialize, PartialEq, Eq, Hash)]
struct Object {
    #[serde(rename = "$ref")]
    id: u64,
}

/// The homes that the objects of the class `ProfileOwnership` hold.
type Homes = HashMap<Object, Ownership>;

/// The object that Hermes uses for the gateway itself.
const THE_GATEWAY: Object = Object { id: 0 };

/// Gives the arguments of the Hermes function to the code of the gateway. `None` means that the gateway cannot
/// do what the arguments ask for.
type Ported = fn(&Arguments, &mut Homes) -> Option<Answer>;

/// The Hermes functions that the gateway has.
const PORTED: &[(&str, Ported)] = &[
    (
        "plugins.platforms.email.adapter:_extract_email_address",
        |args, _| {
            let raw = args.get::<Option<String>>("raw")?.unwrap_or_default();
            // Hermes signals an unusable sender with an empty address.
            Some(Answer::Ok(email::address(&raw).unwrap_or_default().into()))
        },
    ),
    (
        "plugins.platforms.email.adapter:_decode_header_value",
        |args, _| {
            let raw: String = args.get("raw")?;
            Some(Answer::Ok(email::header(&raw).into()))
        },
    ),
    ("plugins.platforms.email.adapter:_strip_html", |args, _| {
        let html: String = args.get("html")?;
        Some(Answer::Ok(email::html(&html).into()))
    }),
    ("plugins.platforms.email.adapter:_safe_decode", |args, _| {
        let payload: HermesBytes = args.get("payload")?;
        let charset: Option<String> = args.get("charset")?;
        Some(Answer::Ok(
            email::decode(&payload.base64, charset.as_deref())?.into(),
        ))
    }),
    (
        "plugins.platforms.email.adapter:_verify_sender_authentication",
        |args, _| {
            let headers: Vec<(String, String)> = args.get("msg")?;
            let sender: String = args.get("from_addr")?;
            let pin: String = args.get("authserv_id")?;
            let verdict = email::authentication(&headers, &sender, &pin);
            Some(Answer::Ok(json!({"$tuple": verdict})))
        },
    ),
    (
        "plugins.platforms.telegram.telegram_split:_strip_mdv2",
        |args, _| {
            let text: String = args.get("text")?;
            Some(Answer::Ok(test_kit::telegram_plain(&text).into()))
        },
    ),
    (
        "plugins.platforms.telegram.rich_parts:split_rich_parts",
        |args, _| {
            let text: String = args.get("content")?;
            Some(Answer::Ok(
                test_kit::telegram_split_rich(&text, args.get("limit")?).into(),
            ))
        },
    ),
    ("plugins.platforms.a2a.protocol:now_iso", |_, _| {
        Some(Answer::Ok(a2a::now_iso().into()))
    }),
    ("plugins.platforms.a2a.protocol:build_task", |args, _| {
        let state: String = args.get("state")?;
        Some(Answer::Ok(a2a::task(
            args.get("task_id")?,
            args.get("context_id")?,
            &state,
            args.get("agent_text")?,
        )?))
    }),
    ("plugins.platforms.a2a.protocol:status_update", |args, _| {
        let state: String = args.get("state")?;
        let text: String = args.get("text")?;
        Some(Answer::Ok(a2a::update(
            args.get("task_id")?,
            args.get("context_id")?,
            &state,
            &text,
        )?))
    }),
    (
        "plugins.platforms.a2a.protocol:artifact_update",
        |args, _| {
            let text: String = args.get("text")?;
            Some(Answer::Ok(a2a::artifact_update(
                args.get("task_id")?,
                args.get("context_id")?,
                &text,
            )))
        },
    ),
    ("plugins.platforms.a2a.protocol:extract_text", |args, _| {
        let message = args.plain("message_or_params")?;
        Some(Answer::Ok(a2a::message(&message).into()))
    }),
    (
        "plugins.platforms.a2a.protocol:extract_context_id",
        |args, _| {
            Some(Answer::Ok(
                a2a::extract_context_id(&args.plain("params")?).into(),
            ))
        },
    ),
    (
        "plugins.platforms.a2a.protocol:extract_message_id",
        |args, _| {
            Some(Answer::Ok(
                a2a::extract_message_id(&args.plain("params")?).into(),
            ))
        },
    ),
    ("plugins.platforms.a2a.protocol:text_message", |args, _| {
        let role: String = args.get("role")?;
        let text: String = args.get("text")?;
        let context: String = args.get("context_id")?;
        Some(Answer::Ok(a2a::text_message(&role, &text, &context)))
    }),
    (
        "plugins.platforms.a2a.protocol:jsonrpc_result",
        |args, _| {
            Some(Answer::Ok(a2a::result(
                &args.plain("req_id")?,
                args.plain("result")?,
            )))
        },
    ),
    ("plugins.platforms.a2a.protocol:jsonrpc_error", |args, _| {
        let message: String = args.get("message")?;
        Some(Answer::Ok(a2a::error(
            &args.plain("req_id")?,
            args.get("code")?,
            &message,
        )))
    }),
    ("plugins.platforms.a2a.protocol:sse_data", |args, _| {
        Some(Answer::Ok(
            a2a::data(&args.plain("req_id")?, args.plain("payload")?).into(),
        ))
    }),
    ("plugins.platforms.a2a.protocol:sse_done", |_, _| {
        Some(Answer::Ok(a2a::SSE_DONE.into()))
    }),
    (
        "plugins.platforms.a2a.security:filter_inbound",
        |args, _| {
            let text: String = args.get("text")?;
            Some(Answer::Ok(a2a::filter_inbound(&text).into()))
        },
    ),
    ("plugins.platforms.a2a.security:wrap_inbound", |args, _| {
        let peer: String = args.get("peer")?;
        let text: String = args.get("text")?;
        Some(Answer::Ok(a2a::frame(&peer, &text).into()))
    }),
    ("gateway.status:_profile_label_for_home", |args, _| {
        let path = args
            .get::<PathBuf>("home")
            .or_else(|| args.get::<HermesPath>("home").map(|home| home.path))?;
        Some(Answer::Ok(args.lock_profiles()?.for_home(&path).into()))
    }),
    ("gateway.status:scoped_lock_owner_label", |args, _| {
        let record = args.plain("record")?;
        Some(Answer::Ok(
            args.lock_profiles()?.owner_label(&record).into(),
        ))
    }),
    (
        "gateway.status_scoped_locks:scoped_lock_conflict",
        |args, _| {
            let existing = args.plain("existing")?;
            let desc: String = args.get("resource_desc")?;
            let result = args.lock_profiles()?.conflict(&existing, &desc);
            Some(Answer::Ok(json!({"$tuple":result})))
        },
    ),
    (
        "gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin._coerce_allow_list",
        |args, _| {
            let entries = test_kit::whatsapp_allow_list(&args.plain("raw")?);
            Some(Answer::Ok(json!({"$set": entries, "frozen": false})))
        },
    ),
    (
        "gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin.format_message",
        |args, _| {
            let content: String = args.get("content")?;
            Some(Answer::Ok(test_kit::whatsapp_message(&content).into()))
        },
    ),
    ("gateway.relay.media:media_base_url", relay::media_base),
    ("gateway.relay:_provision_url", relay::provision_url),
    ("gateway.relay.ws_transport:_event_from_wire", relay::event),
    (
        "gateway.relay.ws_transport:_render_relay_context",
        relay::context,
    ),
    (
        "gateway.relay.ws_transport:_normalize_slack_parent_command",
        relay::slack_parent,
    ),
    (
        "gateway.relay.descriptor:CapabilityDescriptor.from_json",
        relay::descriptor,
    ),
    (
        "gateway.relay.descriptor:CapabilityDescriptor.supports_op",
        relay::supports_op,
    ),
    ("gateway.platforms.webhook:_is_usable_secret", |args, _| {
        // The only operation on non-strings, including Python bytes, is a string type check.
        let secret: Value = args.get("secret")?;
        Some(Answer::Ok(
            test_kit::usable_secret(&secret).is_some().into(),
        ))
    }),
    (
        "gateway.platforms.webhook_batch:validate_batch_config",
        batch_config,
    ),
    (
        "gateway.platforms.webhook_delivery:validate_destination",
        |args, _| {
            Some(
                match test_kit::validate_builtin_destination(&args.plain("delivery")?)? {
                    Ok(destination) => Answer::Ok(destination),
                    Err(reason) => Answer::Error(HermesError {
                        class: "persistence.core.errors:AuthorityRefusal",
                        args: [reason.to_owned()],
                        attrs: Some(json!({"reason":reason, "field":null, "detail":null})),
                    }),
                },
            )
        },
    ),
    ("tui_gateway.ws:_sanitize_ws_text", |args, _| {
        let text = &mut serde_json::Deserializer::from_str(args.0.get("text")?.get());
        Some(Answer::Ok(text::readable(text).unwrap().into()))
    }),
    (
        "hermes_cli.gateway_runtime_discovery:home_mode_unsafe",
        |args, _| {
            let HermesPath { path } = args.get("path")?;
            let found = path.symlink_metadata().unwrap();
            Some(Answer::Ok(others_can_write(&path, &found).into()))
        },
    ),
    (
        "gateway.runtime_ownership:ProfileOwnership.__init__",
        |args, homes| {
            homes.remove(&args.get("self")?);
            Some(Answer::Ok(Value::Null))
        },
    ),
    (
        "gateway.runtime_ownership:ProfileOwnership.reserve",
        |args, homes| {
            let owner = args.get("self")?;
            let None::<String> = args.get("purpose")? else {
                return None;
            };
            let Ok::<[HermesPath; 1], _>([home]) = args.get::<Vec<_>>("homes")?.try_into() else {
                return None;
            };
            if homes.contains_key(&owner) {
                return None;
            }
            Some(match claim(home) {
                Ok(ownership) => {
                    homes.insert(owner, ownership);
                    Answer::Ok(Value::Null)
                }
                Err(error) => Answer::Error(error),
            })
        },
    ),
    (
        "gateway.runtime_ownership:ProfileOwnership.close",
        |args, homes| {
            homes.remove(&args.get("self")?);
            Some(Answer::Ok(Value::Null))
        },
    ),
    (
        "gateway.status:acquire_gateway_runtime_lock",
        |args, homes| {
            let path = args.get("$HERMES_HOME")?;
            if homes.contains_key(&THE_GATEWAY) {
                return None;
            }
            let ownership = claim(HermesPath { path }).ok();
            let answer = ownership.is_some();
            homes.extend(ownership.map(|ownership| (THE_GATEWAY, ownership)));
            Some(Answer::Ok(answer.into()))
        },
    ),
    ("gateway.status:release_gateway_runtime_lock", |_, homes| {
        homes.remove(&THE_GATEWAY);
        Some(Answer::Ok(Value::Null))
    }),
];

fn open(HermesPath { path }: HermesPath) -> Result<ProfileHome, HomeError> {
    ProfileHome::open(HomeSources {
        profile: None,
        hermes_home: Some(path),
        user_home: None,
    })
}

fn claim(home: HermesPath) -> Result<Ownership, HermesError> {
    let problem = |class, error: &dyn std::error::Error| HermesError {
        class,
        args: [crate::with_causes(error)],
        attrs: None,
    };
    let home = open(home).map_err(|error| problem("builtins:OSError", &error))?;
    Ownership::claim(&home).map_err(|error| match &error {
        OwnershipError::AlreadyRunning(_) => {
            problem("gateway.runtime_ownership:OwnershipConflict", &error)
        }
        OwnershipError::Write { source, .. }
            if source.kind() != io::ErrorKind::PermissionDenied =>
        {
            problem("builtins:OSError", &error)
        }
        OwnershipError::UnsafeLock
        | OwnershipError::UnsafeLinks
        | OwnershipError::ForeignLock(_)
        | OwnershipError::Write { .. } => problem("builtins:PermissionError", &error),
    })
}

#[test]
#[ignore = "only the test kit can use it"]
fn answer_the_calls_of_a_hermes_test() {
    let path = env::var_os("HKIT_BRIDGE").expect("the test kit names its socket in HKIT_BRIDGE");
    let calls = UnixStream::connect(path).unwrap();
    let mut answers = calls.try_clone().unwrap();
    let mut send = |line: String| answers.write_all((line + "\n").as_bytes()).unwrap();
    let ported: HashMap<_, _> = PORTED.iter().copied().collect();
    let mut homes = Homes::new();
    send(serde_json::to_string(&ported.keys().collect::<Vec<_>>()).unwrap());
    for line in BufReader::new(calls).lines() {
        let Call { name, args } = serde_json::from_str(&line.unwrap()).unwrap();
        let answer = ported
            .get(name.as_str())
            .and_then(|ported| ported(&args, &mut homes))
            .unwrap_or(Answer::NotPorted);
        send(serde_json::to_string(&answer).unwrap());
    }
}
