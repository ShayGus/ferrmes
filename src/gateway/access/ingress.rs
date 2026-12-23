//! The web address of a profile that has no port of its own. It is a part of `gateway/platforms/shared_ingress.py` of
//! Hermes.
//!
//! The default profile has the one web server of the gateway. The bots of the other profiles get their requests from
//! it, under `/p/<profile>/`. A profile without such a bot never gets the bot of another profile. The server itself
//! belongs to another part of the port.

use serde_json::{Value, json};

use super::{adapters::get, source::App};
use crate::gateway::{
    python::strip,
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        values::{Object, Tuple, is_true, to_text},
    },
};

const PROFILE: &str = ".adapter._shared_listener_profile";

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.shared_ingress:is_wildcard_host",
        &[],
        |call| Some(is_everywhere(&call.get("host")?)?.into()),
    ),
    Rule::plain(
        "gateway.platforms.shared_ingress:shared_ingress_profile",
        &[PROFILE],
        |call| {
            let profile: Value = call.need(PROFILE).unwrap_or_default();
            Some(if is_true(&profile) {
                Answer::of(&Object::argument("adapter._shared_listener_profile"))?
            } else {
                Value::Null.into()
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.shared_ingress:listener_base_url",
        &[],
        |call| Some(address(&call.get("host")?, &call.get("port")?)?.into()),
    ),
    Rule::flow(
        "gateway.platforms.shared_ingress:shared_listener_base",
        &[],
        |call| {
            Box::pin(async move {
                Some(match server(&Live::argument(&call, "runner")).await {
                    Ok(Some((host, port))) => address(&host, &port)?.into(),
                    Ok(None) => Value::Null.into(),
                    Err(error) => Answer::raises(error),
                })
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.shared_ingress:publish_shared_ingress",
        &[PROFILE, ".adapter.platform.value"],
        |call| {
            Box::pin(async move {
                let path: String = call.get("ingress_path")?;
                let profile = to_text(&call.need(PROFILE).unwrap_or_default())?;
                let app: Option<String> = call.maybe(".adapter.platform.value").ok()?;
                let app = app.unwrap_or_else(|| "adapter".to_owned());
                let adapter = Live::argument(&call, "adapter");
                Some(Answer::result(
                    publish(&adapter, &app, &profile, &path).await,
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.shared_ingress:shared_ingress_apps",
        &[],
        |call| {
            Box::pin(async move {
                let profile: Option<String> = call.get("profile")?;
                let runner = Live::argument(&call, "runner");
                let bots = bots_of(&runner, &profile.unwrap_or_default()).await;
                Some(Answer::result(bots.map(|bots| json!(bots))))
            })
        },
    ),
];

/// Whether a server with this host listens on all addresses. `None` is a host that only Python can read.
fn is_everywhere(host: &Value) -> Option<bool> {
    let host = match host {
        Value::Null => String::new(),
        host => to_text(host)?,
    };
    Some(["", "0.0.0.0", "::", "*"].contains(&strip(&host)))
}

/// The address for a program on this computer.
fn address(host: &Value, port: &Value) -> Option<String> {
    let mut host = if is_everywhere(host)? {
        "127.0.0.1".to_owned()
    } else {
        to_text(host)?
    };
    if host.contains(':') && !host.starts_with('[') {
        host = format!("[{host}]");
    }
    let port = if is_true(port) {
        to_text(port)?
    } else {
        "0".to_owned()
    };
    Some(format!("http://{host}:{port}"))
}

/// The host and the port of the web server of the default profile.
async fn server(runner: &Live<'_>) -> Result<Option<(Value, Value)>, HermesError> {
    let adapters = runner.child("adapters").await?;
    for app in ["api_server", "webhook"] {
        let app = json!(App(app.to_owned()));
        if let Some(adapter) = get(adapters.as_ref(), &app).await? {
            let field = async |name| adapter.known_field::<Value>(name).await;
            let host = field("_host").await?.unwrap_or_default();
            return Ok(Some((host, field("_port").await?.unwrap_or_default())));
        }
    }
    Ok(None)
}

/// Gives the web program of a bot to the server, and writes down its address.
async fn publish(
    adapter: &Live<'_>,
    app: &str,
    profile: &str,
    path: &str,
) -> Result<(), HermesError> {
    let web = Live::other(
        adapter,
        "gateway.platforms.shared_ingress:shared_listener_base",
    );
    let program = Object::argument("app");
    let freeze = adapter.other("operator:methodcaller");
    if let Some(freeze) = freeze.make("", json!(["freeze"]), json!({})).await? {
        freeze.make("", json!([program]), json!({})).await?;
    }
    adapter.set("_shared_ingress_app", &program).await?;
    let runner = adapter.child("gateway_runner").await?;
    let server: Option<String> = web.call("", json!([runner]), json!({})).await?;
    let prefix = format!("/p/{profile}");
    let base = format!("{}{prefix}", server.as_deref().unwrap_or_default());
    adapter.set("_shared_ingress_base", &base).await?;
    let url = format!("{base}{path}");
    adapter.set("_shared_ingress_url", &url).await?;
    if server.is_some() {
        tracing::info!(
            "[{app}] profile '{profile}' is served on the default profile's shared listener: {url} \
             (point the vendor's callback URL at this path behind your public host)"
        );
    } else {
        tracing::warn!(
            "[{app}] profile '{profile}' is in shared-listener mode but the default profile has no live api_server \
             or webhook listener yet; it will be reachable at <listener>{prefix}{path} once one is up"
        );
    }
    let note = "_write_runtime_status_safe";
    if let Some(write) = super::adapters::method(Some(adapter), note).await? {
        let named = json!({"ingress_url": url});
        write.make("", json!(["shared_ingress"]), named).await?;
    }
    Ok(())
}

/// The bots of a profile that get their requests from the server, each with its web program.
async fn bots_of(runner: &Live<'_>, profile: &str) -> Result<Vec<Value>, HermesError> {
    let mut bots = Vec::new();
    if ["", "default"].contains(&profile) {
        return Ok(bots);
    }
    let profiles = runner.child("_profile_adapters").await?;
    let Some(adapters) = get(profiles.as_ref(), &profile.into()).await? else {
        return Ok(bots);
    };
    let adapters = adapters.make("values", json!([]), json!({})).await?;
    let list = runner.other("builtins:list");
    let Some(adapters) = list.make("", json!([adapters]), json!({})).await? else {
        return Ok(bots);
    };
    for index in 0..adapters.length().await? {
        if let Some(adapter) = adapters.item(index).await?
            && let Some(program) = adapter.child("_shared_ingress_app").await?
        {
            let items = (adapter, program);
            bots.push(json!(Tuple { items }));
        }
    }
    Ok(bots)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_for_all_addresses_is_on_this_computer() {
        let address = |host: Value, port: Value| address(&host, &port).unwrap();
        for host in [
            json!(null),
            json!(""),
            json!(" 0.0.0.0 "),
            json!("::"),
            json!("*"),
        ] {
            assert_eq!(address(host, json!(80)), "http://127.0.0.1:80");
        }
        assert_eq!(address(json!("::1"), json!(null)), "http://[::1]:0");
        assert_eq!(address(json!("[::1]"), json!("8080")), "http://[::1]:8080");
        assert_eq!(address(json!("a.example"), json!(1)), "http://a.example:1");
    }
}
