//! What `webapp:` in the settings says, and where the gateway listens then.

use serde_json::{Value, json};

use super::{
    address::{Address, CHOICES, FIRST_HOST, FIRST_PORT},
    webapp,
};
use crate::gateway::{
    profiles::{
        http::{Made, ask, is_a, made, part_of, text_of},
        served::path,
    },
    python::{is_true, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Tuple},
    },
};

const DOCUMENT: &str = webapp!("_config_document");
const SETTINGS: &str = webapp!("webapp_settings");

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(webapp!("WebappSettings.bind"), &[], |call| {
        Box::pin(async move {
            let own = Live::argument(&call, "self");
            let is_on = own.field::<bool>("enabled").await;
            Some(Answer::result(is_on.map(|is_on| {
                if is_on {
                    json!({"$tuple": [part_of(&own, "host"), part_of(&own, "port")]})
                } else {
                    json!(Tuple {
                        items: (FIRST_HOST, 0)
                    })
                }
            })))
        })
    }),
    Rule::flow(DOCUMENT, &[], |call| {
        Box::pin(async move { Some(Answer::result(document(&call).await)) })
    }),
    Rule::flow(SETTINGS, &[], |call| {
        Box::pin(async move { Some(Answer::result(settings(&call).await)) })
    }),
    Rule::flow(webapp!("listener_plan"), &[], |call| {
        Box::pin(async move { Some(Answer::result(plan(&call).await)) })
    }),
];

/// The settings of a home. Those of this gateway have the values of the variables in them. The ones of another home are
/// as the person wrote them, with the rules of the administrator.
async fn document(call: &Call) -> Result<Value, HermesError> {
    let home = Object::argument("home");
    let full = async |home: Value| ask::<Value>(call, "pathlib:Path.resolve", json!([home])).await;
    let own = path(made("hermes_constants:get_hermes_home", json!([])));
    let same = async { Ok::<_, HermesError>(full(json!(home)).await? == full(own).await?) };
    let is_own = match same.await {
        Err(error) if is_a(call, &error, Object::name("builtins:OSError")).await => false,
        is_own => is_own?,
    };
    // The settings have secrets, so they stay in Python.
    let settings = if is_own {
        let load = Live::name(call, "hermes_cli.config:load_config_readonly");
        load.make("", ()).await?
    } else {
        let file = made("operator:truediv", json!([home, "config.yaml"]));
        let read = made("hermes_cli.config:read_user_config_raw", json!([file]));
        let add = Live::name(call, "hermes_cli.managed_scope:apply_managed_overlay");
        add.make("", [read]).await?
    };
    Ok(json!(settings))
}

/// The part of the settings with this name, or `None` when there is none.
async fn block<'a>(call: &'a Call, home: &Value) -> Result<Option<Live<'a>>, HermesError> {
    let given = Live::optional(call, "document");
    let document = match given {
        None => Live::name(call, DOCUMENT).make("", [home]).await?,
        given => given,
    };
    match document {
        Some(document) if document.is_one_of(&["builtins:dict"]).await? => {
            document.make("get", ["webapp"]).await
        }
        _ => Ok(None),
    }
}

/// Reads `webapp:`. Something wrong in it keeps the web app off, so a typing error never opens the gateway to others.
async fn settings(call: &Call) -> Result<Value, HermesError> {
    let home = path(Object::argument("home"));
    let file = made("operator:truediv", json!([home, "config.yaml"]));
    let file: String = ask(call, "builtins:str", json!([file])).await?;
    let of = |fields: Value| json!(Made::by(webapp!("WebappSettings"), [(); 0], fields));
    let off = |reason: String, mut fields: Value| {
        tracing::warn!("Webapp stays off: {reason}");
        fields["reason"] = reason.into();
        of(fields)
    };
    let errors = [
        "builtins:OSError",
        "builtins:ValueError",
        "ruamel.yaml.error:YAMLError",
    ];
    let errors = Tuple {
        items: errors.map(Object::name),
    };
    let block = match block(call, &home).await {
        Err(error) if is_a(call, &error, errors).await => {
            let why = text_of(call, &error).await;
            return Ok(off(format!("{file} could not be read ({why})"), json!({})));
        }
        block => block?,
    };
    let Some(block) = block else {
        return Ok(of(json!({})));
    };
    if !block.is_one_of(&["builtins:dict"]).await? {
        return Ok(off(
            format!("webapp in {file} must be a mapping"),
            json!({}),
        ));
    }
    let get = async |name: &str, other: Value| block.call::<Value>("get", (name, other)).await;
    let block = json!({
        "host": get("host", json!(FIRST_HOST)).await?,
        "port": get("port", json!(FIRST_PORT)).await?,
        "public_url": get("public_url", Value::Null).await?,
        "enabled": get("enabled", json!(false)).await?,
    });
    let Address {
        host,
        port,
        public_url,
    } = Address::of(call, &block).await?;
    let mut fields = json!({
        "host": host.as_deref().unwrap_or(FIRST_HOST),
        "port": port.clone().unwrap_or_else(|| json!(FIRST_PORT)),
        "public_url": public_url.as_deref().unwrap_or_default(),
    });
    let wrong = match &block["enabled"] {
        Value::Bool(false) => return Ok(of(fields)),
        Value::Bool(true) if host.is_none() => format!("host must be {CHOICES}"),
        Value::Bool(true) if port.is_none() => "port must be a port number (1-65535)".to_owned(),
        Value::Bool(true) if public_url.is_none() => {
            "public_url must be an http:// or https:// address with no credentials, query or fragment"
                .to_owned()
        }
        Value::Bool(true) => {
            fields["enabled"] = json!(true);
            return Ok(of(fields));
        }
        _ => "enabled must be true or false".to_owned(),
    };
    Ok(off(format!("webapp.{wrong} in {file}"), fields))
}

/// Where the gateway listens, what it needs for the web app, and why the web app is off although the settings want it.
async fn plan(call: &Call) -> Result<Value, HermesError> {
    let home = Object::argument("home");
    let given = json!([Object::argument("listen")]);
    let given: Value = ask(call, webapp!("resolve_listen_override"), given).await?;
    let settings: Value = ask(call, SETTINGS, json!([home])).await?;
    let settings = &settings["f"];
    let url = &settings["public_url"];
    let (address, url) = match given {
        Value::Null if !is_true(&settings["enabled"]) => {
            return Ok(json!({"$tuple": [FIRST_HOST, 0, null, settings["reason"]]}));
        }
        Value::Null => (json!([settings["host"], settings["port"]]), url),
        // Without an address of its own, the web app has that of `hermes dashboard`.
        given if str_of(url).is_empty() => (given["$tuple"].clone(), &Value::Null),
        given => (given["$tuple"].clone(), url),
    };
    let folder = made("hermes_cli.config:get_project_root", json!([]));
    let mount = json!({
        "dist": made("hermes_cli.webapp:webapp_dist_dir", json!([folder])),
        "home": path(home),
        "public_url": url,
    });
    let mount = Made::by(webapp!("WebappMount"), [(); 0], mount);
    Ok(json!({"$tuple": [address[0], address[1], mount, null]}))
}
