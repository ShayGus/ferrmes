//! The web address of a gateway for other gateways. It must use HTTPS, only on the same computer HTTP is right.

use std::net::IpAddr;

use serde_json::{Value, json};

use super::PEER;
use crate::gateway::{
    access::ask::Done,
    automation::tools::fallible,
    delivery::Address,
    python::strip,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Tuple, is_true},
    },
    turn::tools::{or_nothing, tell},
};

const FROM_SETTINGS: &str = "gateway.hosted_room_peer:_room_link_url_from_config";
const LOAD: &str = "gateway.config:load_gateway_config";
const VARIABLE: &str = "HERMES_ROOM_LINK_URL";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    fallible!(
        "gateway.hosted_room_peer:validate_room_link_url",
        |_call, value: Value| checked(&value).map(|(url, security)| Tuple {
            items: (url, security)
        })
    ),
    flow!(
        "gateway.hosted_room_peer:local_room_link_endpoint",
        |call, value: Value| async {
            let near = Live::name(call, "os:getenv");
            let value = if value.is_null() {
                set_by_person(&near).await?
            } else {
                value
            };
            Ok(shown(&value))
        }
    ),
    flow!(
        "gateway.hosted_room_peer:served_room_link_endpoint",
        |call, target_profile: String| async {
            of_profile(&Live::name(call, "os:getenv"), &target_profile).await
        }
    ),
    flow!(FROM_SETTINGS, |call, home: String| async {
        let near = Live::name(call, LOAD);
        let here: Value = near
            .function("hermes_constants:get_hermes_home", ())
            .await?;
        let here = near.function::<String>("builtins:str", [here]).await?;
        let value = if here == home {
            from_settings(&near).await?
        } else {
            let set = near.other("hermes_constants:set_hermes_home_override");
            let old = set.part_of("", [home]).await?;
            let value = from_settings(&near).await;
            let reset = near.other("hermes_constants:reset_hermes_home_override");
            tell(&reset, "", [old]).await?;
            value?
        };
        let value = value.as_str().map(strip).filter(|text| !text.is_empty());
        Ok(value.map(str::to_owned))
    }),
    flow!(
        "gateway.hosted_room_peer:_configured_room_link_url",
        |call| async { set_by_person(&Live::name(call, "os:getenv")).await }
    ),
];

async fn from_settings(near: &Live<'_>) -> Done<Value> {
    near.part_of("", ()).await?.field("room_link_url").await
}

/// The address with its kind of connection: `tls`, or `loopback` for the same computer.
pub(in crate::gateway::automation::rooms) fn checked(
    value: &Value,
) -> Done<(String, &'static str)> {
    let text = or_nothing(value);
    let text = strip(&text).trim_end_matches('/');
    let invalid = || PEER.fail("target_url is invalid");
    let address = Address::parse(text).ok_or_else(invalid)?;
    let host = address.host().ok_or_else(invalid)?;
    let host = host.trim_end_matches('.').to_lowercase();
    // An address with a name and a password shows them to everybody who sees the room.
    if host.is_empty() || address.port().is_err() || address.place.contains('@') {
        return Err(invalid());
    }
    let (rest, fragment) = text.split_once('#').unwrap_or((text, ""));
    let query = rest.split_once('?').map_or("", |(_, query)| query);
    if !query.is_empty() || !fragment.is_empty() {
        return Err(PEER.fail("target_url must not include query or fragment"));
    }
    match address.scheme.as_str() {
        "https" => Ok((text.to_owned(), "tls")),
        "http" if is_here(&host) => Ok((text.to_owned(), "loopback")),
        "http" => Err(PEER.fail("target_url must use https outside the local machine")),
        _ => Err(PEER.fail("target_url must use https")),
    }
}

/// Whether the host is this computer.
fn is_here(host: &str) -> bool {
    let is_local = |address: IpAddr| address.to_canonical().is_loopback();
    host == "localhost" || host.ends_with(".localhost") || host.parse().is_ok_and(is_local)
}

/// What this gateway says about its own address.
fn shown(value: &Value) -> Value {
    if strip(&or_nothing(value)).is_empty() {
        return json!({"available": false, "reason": "not_configured"});
    }
    match checked(value) {
        Ok((url, security)) => {
            json!({"available": true, "url": url, "transport_security": security})
        }
        Err(_) => json!({"available": false, "reason": "invalid_configuration"}),
    }
}

/// The address from the settings: the variable, then the profile, then the first profile of the gateway.
async fn set_by_person(near: &Live<'_>) -> Done<Value> {
    let variable: Value = near.call("", [VARIABLE]).await?;
    if !variable.is_null() {
        return Ok(variable);
    }
    let home: Value = near
        .function("hermes_constants:get_hermes_home", ())
        .await?;
    let own: Value = near
        .function(FROM_SETTINGS, [text(near, &home).await?])
        .await?;
    if is_true(&own) {
        return Ok(own);
    }
    let root: Value = near
        .function("hermes_constants:get_default_hermes_root", ())
        .await?;
    if root == home {
        return Ok(Value::Null);
    }
    near.function(FROM_SETTINGS, [text(near, &root).await?])
        .await
}

async fn text(near: &Live<'_>, path: &Value) -> Done<String> {
    near.function("builtins:str", [path]).await
}

/// The address for a profile. A profile without its own address has a place below the address of the gateway, so that
/// a permit of one profile never opens another one.
async fn of_profile(near: &Live<'_>, profile: &str) -> Done<Value> {
    if profile == "default" {
        return near
            .function("gateway.hosted_room_peer:local_room_link_endpoint", ())
            .await;
    }
    let variable: Value = near.call("", [VARIABLE]).await?;
    let root = if variable.is_null() {
        let home: Value = near
            .function("hermes_cli.profiles:get_profile_dir", [profile])
            .await?;
        let own: Value = near
            .function(FROM_SETTINGS, [text(near, &home).await?])
            .await?;
        if is_true(&own) {
            return Ok(shown(&own));
        }
        let is_shared = "agent.secret_scope:is_multiplex_active";
        if near.function(is_shared, ()).await? {
            let root = "hermes_constants:get_default_hermes_root";
            let root: Value = near.function(root, ()).await?;
            near.function(FROM_SETTINGS, [text(near, &root).await?])
                .await?
        } else {
            Value::Null
        }
    } else {
        variable
    };
    let root = or_nothing(&root);
    let root = strip(&root);
    if root.is_empty() {
        return Ok(shown(&Value::Null));
    }
    let root = root.trim_end_matches('/');
    Ok(shown(&format!("{root}/p/{profile}").into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_computer_can_use_http() {
        let kind = |url: &str| checked(&url.into()).map(|(_, kind)| kind);
        assert_eq!(kind("https://peer.example.test/a/").unwrap(), "tls");
        for url in [
            "http://localhost:80",
            "http://a.localhost.",
            "http://127.0.0.1:9000",
            "http://[::1]:9000",
        ] {
            assert_eq!(kind(url).unwrap(), "loopback", "{url}");
        }
        for url in [
            "http://peer.example.test",
            "http://10.0.0.1",
            "http://localhost.example.test",
            "https://ann:secret@peer.example.test",
            "https://@peer.example.test",
            "https://peer.example.test:99999",
            "https://peer.example.test/?a=1",
            "https://peer.example.test/#a",
            "ftp://peer.example.test",
            "peer.example.test",
            "",
        ] {
            kind(url).unwrap_err();
        }
    }

    #[test]
    fn the_address_has_no_slash_at_its_end() {
        let shown = shown(&json!(" https://peer.example.test/hermes// "));
        assert_eq!(shown["url"], "https://peer.example.test/hermes");
        assert_eq!(super::shown(&json!("  "))["reason"], "not_configured");
        assert_eq!(
            super::shown(&json!("http://a.b"))["reason"],
            "invalid_configuration"
        );
    }
}
