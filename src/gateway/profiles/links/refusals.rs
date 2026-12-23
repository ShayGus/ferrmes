//! Why a profile does not get a bot of its own, as a person sees it.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{
    BOTS, WAITING, app_of, entries, gateway, has, name_of, own, profile_of, set_in, status,
};
use crate::gateway::{
    profiles::{
        http::{ask, made},
        served::says,
    },
    python::strip,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Truth, Tuple, members},
    },
};

const UNSERVED: &str = "_unserved_secondary_platforms";
/// The apps that all profiles get through the listener of the first one.
const SHARED: [&str; 2] = ["api_server", "webhook"];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(gateway!("_credential_claim_origin"), &[], |call| {
        Box::pin(async move { Some(Answer::result(origin(&call).await)) })
    }),
    Rule::flow(gateway!("_duplicate_credential_origins"), &[], |call| {
        Box::pin(async move { Some(Answer::result(origins(&call).await)) })
    }),
    Rule::flow(gateway!("_refuse_duplicate_claim"), &[], |call| {
        Box::pin(async move { Some(Answer::result(refuse(&call).await)) })
    }),
    Rule::flow(gateway!("_note_unserved_secondary_platform"), &[], |call| {
        Box::pin(async move { Some(Answer::result(unserved(&call).await)) })
    }),
    Rule::flow(gateway!("_default_owns_platform"), &[], |call| {
        Box::pin(async move {
            let (own, app) = (own(&call), app_of(&call));
            let is_there =
                async { Ok(has(&own, BOTS, &app).await? || has(&own, WAITING, &app).await?) };
            Some(Answer::result(is_there.await))
        })
    }),
    Rule::flow(gateway!("_unserved_shared_ingress_warnings"), &[], |call| {
        Box::pin(async move { Some(Answer::result(warnings(&call).await)) })
    }),
    Rule::flow(gateway!("_serves_on_shared_listener"), &[], |call| {
        Box::pin(async move { Some(Answer::result(is_on_shared_listener(&call).await)) })
    }),
    Rule::flow(gateway!("_refuse_listenerless_secondary"), &[], |call| {
        Box::pin(async move { Some(Answer::result(without_listener(&call).await)) })
    }),
];

pub(super) fn is_shared(app: &Value) -> bool {
    SHARED.contains(&name_of(app))
}

/// Where a profile has a token: its own `.env`, or the environment of this program. `None` is another place. The answer
/// never has the token.
async fn origin(call: &Call) -> Result<Value, HermesError> {
    let names = "gateway.config:PLATFORM_TOKEN_ENV_NAMES.get";
    let name: Option<String> = ask(call, names, json!([app_of(call)])).await?;
    let token: Option<String> = call.get("token");
    let (Some(name), Some(token)) = (name.filter(|name| !name.is_empty()), token) else {
        return Ok(Value::Null);
    };
    let token = strip(&token);
    if token.is_empty() {
        return Ok(Value::Null);
    }
    let is_token = |value: &Value| value.as_str().is_some_and(|value| strip(value) == token);
    let home: Value = call.get("profile_home").unwrap_or_default();
    if crate::gateway::rules::values::is_true(&home) {
        let read = Live::name(call, super::module!("resolve_home_dotenv"));
        let home = made("pathlib:Path", json!([home]));
        let file = read.make_named("", [home], json!({"include_managed": false}));
        let value = async {
            match file.await? {
                Some(file) => file.call::<Value>("get", [&name]).await,
                None => Ok(Value::Null),
            }
        };
        // A file that nobody can read has no token.
        let value = crate::gateway::profiles::served::quiet(value, |_| ()).await?;
        if is_token(&value) {
            let profile: Option<String> = call.get("profile_name");
            let profile = profile.filter(|name| !name.is_empty() && name != "default");
            return Ok(json!(match profile {
                Some(profile) => format!("profiles/{profile}/.env"),
                None => ".env".to_owned(),
            }));
        }
    }
    let value: Value = ask(call, "os:environ.get", json!([name])).await?;
    Ok(if is_token(&value) {
        json!(format!("env {name}"))
    } else {
        Value::Null
    })
}

async fn origins(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let bot = Live::argument(call, "adapter");
    let mut token = None;
    for place in ["token", "bot_token", "config.token"] {
        let value = match place.split_once('.') {
            Some((config, field)) => match bot.child(config).await? {
                Some(config) => config.known_field::<Value>(field).await?,
                None => None,
            },
            None => bot.known_field::<Value>(place).await?,
        };
        let value = value.unwrap_or_default();
        let value = strip(value.as_str().unwrap_or_default());
        if !value.is_empty() {
            token = Some(value.to_owned());
            break;
        }
    }
    let none = json!(Tuple {
        items: (Value::Null, Value::Null),
    });
    let Some(token) = token else {
        return Ok(none);
    };
    let app = app_of(call);
    let find = async |profile: &str, home: Value| {
        let args = json!([profile, home, app, token]);
        own.call::<Value>("_credential_claim_origin", args).await
    };
    let home: Value = call.get("profile_home").unwrap_or_default();
    let incoming = find(&profile_of(call), home).await?;
    let owner: String = call.get("owner").unwrap_or_default();
    let home = async {
        if owner == "default" {
            ask(call, "hermes_constants:get_default_hermes_root", json!([])).await
        } else {
            ask(call, "hermes_cli.profiles:get_profile_dir", json!([owner])).await
        }
    };
    let home: Value = crate::gateway::profiles::served::quiet(home, |_| ()).await?;
    let of_owner = if crate::gateway::rules::values::is_true(&home) {
        find(&owner, home).await?
    } else {
        Value::Null
    };
    Ok(json!(Tuple {
        items: (of_owner, incoming),
    }))
}

/// Refuses a bot whose token or port another profile has. It does not disconnect the bot: the bot has no connection,
/// and for some apps this would stop the bot of the owner.
async fn refuse(call: &Call) -> Result<bool, HermesError> {
    let claim: Value = call.get("claim").unwrap_or_default();
    let claimed = entries(&call.get("claimed").unwrap_or_default());
    let owner = claimed.into_iter().find(|(known, _)| *known == claim);
    let Some(owner) = owner.and_then(|(_, owner)| Some(owner.as_str()?.to_owned())) else {
        return Ok(false);
    };
    if claim.is_null() {
        return Ok(false);
    }
    let (profile, app) = (profile_of(call), app_of(call));
    let name = name_of(&app);
    let kind: String = call.get("kind").unwrap_or_default();
    let origin = |of| call.get::<Option<String>>(of).flatten();
    let (of_owner, of_new) = (origin("owner_origin"), origin("incoming_origin"));
    let is_from_environment = |origin: &Option<String>| {
        origin
            .as_ref()
            .is_some_and(|origin| origin.starts_with("env "))
    };
    let shows = is_from_environment(&of_owner) || is_from_environment(&of_new);
    let who = |name: &str, origin: &Option<String>| match origin {
        Some(origin) if shows && !origin.is_empty() => format!("{name} ({origin})"),
        _ => name.to_owned(),
    };
    let (first, second) = (who(&owner, &of_owner), who(&profile, &of_new));
    let head = format!("Profile '{first}' and '{second}' both configure {name} ");
    let text = if kind == "credential" {
        tracing::error!(
            "Profile '{first}' and '{second}' both configure {name} with the same credential — refusing to start the \
             duplicate (one credential cannot be consumed twice). Give each profile its own {name} credential."
        );
        format!("{head}with the same credential. Give each profile its own {name} credential.")
    } else {
        let items = members(&claim).map_or(&[][..], Vec::as_slice);
        let [.., address, port] = items else {
            return Err(HermesError::new(
                "builtins:ValueError",
                "not enough values to unpack",
            ));
        };
        let address = crate::gateway::python::str_of(address);
        tracing::error!(
            "Profile '{owner}' and '{profile}' both configure {name} sidecars on {address}:{port} — refusing to start \
             the duplicate listener. Set platforms.{name}.extra.sidecar_port to a distinct port for profile \
             '{profile}'."
        );
        format!(
            "{head}sidecars on the same listener. Configure a distinct listener for profile '{profile}'."
        )
    };
    let state = json!({
        "platform_state": "fatal", "error_code": format!("duplicate_{kind}"), "error_message": text,
    });
    status(&own(call), format!("{profile}:{name}"), state).await?;
    Ok(true)
}

/// Says once why an app of a profile has no bot of its own. A relay that the first profile has is no problem: the profile
/// gets its messages through it.
async fn unserved(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let (profile, app) = (profile_of(call), app_of(call));
    let name = name_of(&app);
    let noted = set_in(&own, UNSERVED).await?;
    let key = [Tuple {
        items: (&profile, &app),
    }];
    let Truth(is_known) = noted.call("__contains__", &key).await?;
    if is_known {
        return Ok(Value::Null);
    }
    noted.call::<Value>("add", key).await?;
    let state = |code: &str, text: &str| json!({"platform_state": "disabled", "error_code": code, "error_message": text});
    let place = format!("{profile}:{name}");
    if name == "whatsapp" {
        let text = format!("WhatsApp is not paired; pair it: hermes -p {profile} whatsapp");
        tracing::info!("[MULTIPLEX] Profile '{profile}': {text}");
        status(&own, place, state("whatsapp_unpaired", &text)).await?;
        return Ok(Value::Null);
    }
    let Truth(is_there) = own.call("_default_owns_platform", [&app]).await?;
    if is_there {
        tracing::info!(
            "[MULTIPLEX] Profile '{profile}': {name} is served through the default profile's shared adapter"
        );
        return Ok(Value::Null);
    }
    tracing::info!(
        "[MULTIPLEX] Profile '{profile}': {name} is enabled but not served — {name} is process-level shared ingress \
         owned by the default profile under multiplex. Enable and configure {name} on the default profile (it serves \
         every profile), or disable it in profile '{profile}'."
    );
    let text = "not served under multiplex (shared ingress owned by default)";
    status(&own, place, state("multiplex_shared_ingress", text)).await?;
    Ok(Value::Null)
}

/// One line for each app that a profile wants and that nobody serves.
async fn warnings(call: &Call) -> Result<Value, HermesError> {
    let own = own(call);
    let noted: Option<Value> = own.known_field(UNSERVED).await?;
    let noted = noted.unwrap_or_default();
    let mut apps: BTreeMap<String, (Value, Vec<String>)> = BTreeMap::new();
    for item in members(&noted).into_iter().flatten() {
        let Some([profile, app]) = members(item).map(Vec::as_slice) else {
            continue;
        };
        let (_, profiles) = apps
            .entry(name_of(app).to_owned())
            .or_insert_with(|| (app.clone(), Vec::new()));
        profiles.push(profile.as_str().unwrap_or_default().to_owned());
    }
    let mut lines = Vec::new();
    for (name, (app, mut profiles)) in apps {
        if name == "whatsapp" || own.call::<Truth>("_default_owns_platform", [app]).await?.0 {
            continue;
        }
        profiles.sort();
        let profiles = profiles.join(", ");
        lines.push(format!(
            "{name} is enabled in profile(s) {profiles} but not on the default profile — the platform is not being \
             served. Under multiplex {name} is shared ingress: enable and configure it on the default profile, or \
             disable it in those profiles."
        ));
    }
    Ok(json!(lines))
}

/// Whether the bot gets its messages through the listener of the first profile, because its app needs a port.
async fn is_on_shared_listener(call: &Call) -> Result<bool, HermesError> {
    let own = own(call);
    let app = app_of(call);
    let home = own
        .part_of("_routed_profile_home", [profile_of(call)])
        .await?;
    if !says(&own, "_multiplex_on").await? || is_shared(&app) {
        return Ok(false);
    }
    let config = Live::argument(call, "adapter").child("config").await?;
    let extra = match config {
        Some(config) => config.child("extra").await?,
        None => None,
    };
    let home = super::scopes::known_home(Some(home)).await?;
    let has_port = Live::name(call, super::module!("_platform_binds_port"));
    let args = json!([name_of(&app), extra]);
    let Truth(has_port) = has_port.call_named("", args, json!({"home": home})).await?;
    Ok(has_port)
}

async fn without_listener(call: &Call) -> Result<Value, HermesError> {
    let (profile, app) = (profile_of(call), app_of(call));
    let name = name_of(&app);
    tracing::warn!(
        "[MULTIPLEX] Profile '{profile}': {name} binds an inbound port, but under multiplex it is served on the default \
         profile's api_server or webhook listener, and the default runs neither. Not starting it; enable api_server \
         (or webhook) on the default profile."
    );
    let text = format!(
        "not served: the default profile runs no api_server or webhook listener for /p/{profile}/; enable one on the \
         default profile"
    );
    let state = json!({
        "platform_state": "disabled", "error_code": "multiplex_no_shared_listener", "error_message": text,
    });
    status(&own(call), format!("{profile}:{name}"), state).await?;
    Ok(Value::Null)
}
