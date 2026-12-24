//! The way to the servers of the chat apps: with or without a proxy, and whether other computers can reach a server of
//! this gateway.

use std::net::IpAddr;

use serde_json::{Value, json};

use super::{Result, caught};
use crate::gateway::{
    delivery::{
        media::is_missing_module,
        objects::shown,
        python_text::strip,
        values::{dictionary, is_true},
    },
    python::yes_or_no,
    rules::{
        Rule,
        live::Live,
        values::{AnyText, Object, Tuple},
    },
};

const BASE: &str = "gateway.platforms.base";
const KNOWN: &str = ":_macos_proxy_cache";
const NOW: &str = ":time.monotonic()";
const SYSTEM: &str = ":sys.platform";
const SECONDS: &str = ":_MACOS_PROXY_TTL_SECONDS";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base:_config_section",
        &[],
        |call, name: Value| async {
            let read = Live::name(call, "hermes_cli.config:load_config_readonly");
            // Settings that nobody can read count as no settings.
            let part = async { read.part_of("", ()).await?.call("get", [name]).await };
            let part = caught(part.await)?.unwrap_or_default();
            Ok(dictionary(&part).cloned().unwrap_or_default())
        }
    ),
    flow!(
        "gateway.platforms.base:is_network_accessible",
        &[],
        |call, host: Option<String>| async {
            let any = Live::argument(call, "host");
            if let Some(address) = host.as_deref().and_then(address) {
                return Ok(!is_own(address));
            }
            let find = any.other("socket:getaddrinfo");
            let [any_kind, stream] = ["socket:AF_UNSPEC", "socket:SOCK_STREAM"].map(Object::name);
            // Without an answer, other computers count as able to reach it.
            let found = match find
                .part_of("", (&host, Value::Null, any_kind, stream))
                .await
            {
                Err(error) if error.has("errno") || error.class_name() == "gaierror" => {
                    return Ok(true);
                }
                found => found?,
            };
            for index in 0..found.length().await? {
                let Some(place) = found.item(index).await? else {
                    continue;
                };
                let Some(place) = place.item(4).await? else {
                    continue;
                };
                let AnyText(place) = place.value(0).await?;
                if !address(&place).is_some_and(is_own) {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    ),
    flow!(
        "gateway.platforms.base:_detect_macos_system_proxy",
        &[SYSTEM, KNOWN, NOW, SECONDS],
        |call| async {
            if call.need::<String>(SYSTEM).as_deref() != Some("darwin") {
                return Ok(None);
            }
            let now: f64 = call.need(NOW).unwrap_or_default();
            let known: Option<Tuple<(f64, Option<String>)>> = call.need(KNOWN);
            let seconds: f64 = call.need(SECONDS).unwrap_or_default();
            if let Some(Tuple {
                items: (time, known),
            }) = known
                && now - time < seconds
            {
                return Ok(known);
            }
            // The program needs a moment, and this runs for each message. So the answer stays for a minute.
            let run = Live::name(call, "subprocess:check_output");
            let about = json!({
                "timeout": 3, "text": true, "encoding": "utf-8", "errors": "replace",
                "stderr": Object::name("subprocess:DEVNULL"),
            });
            let said = run.call_named::<String>("", [["scutil", "--proxy"]], about);
            let proxy = caught(said.await)?
                .ok()
                .and_then(|said| proxy_of_mac(&said));
            keep(
                &run,
                json!(Tuple {
                    items: (now, &proxy)
                }),
            )
            .await?;
            Ok(proxy)
        }
    ),
    flow!(
        "gateway.platforms.base:reset_macos_proxy_cache",
        &[],
        |call| async { keep(&Live::name(call, "builtins:object"), Value::Null).await }
    ),
    flow!(
        "gateway.platforms.base:should_bypass_proxy",
        &[],
        |call| async {
            let check = Live::name(call, "gateway.platforms.base:_should_bypass_proxy");
            check.call::<Value>("", [check.given("target_hosts")]).await
        }
    ),
    flow!(
        "gateway.platforms.base:is_host_excluded_by_no_proxy",
        &[],
        |call| async {
            let check = Live::name(call, "gateway.platforms.base:_should_bypass_proxy");
            let about = json!({"no_proxy_value": check.given("no_proxy_value")});
            check
                .call_named::<Value>("", [check.given("hostname")], about)
                .await
        }
    ),
    flow!(
        "gateway.platforms.base:resolve_proxy_url",
        &[],
        |call, platform_env_var: Option<String>, configured: Option<AnyText>| async {
            let any = Live::name(call, "gateway.platforms._shared:get_scoped_secret");
            let base = |name: &str| any.other(&format!("{BASE}:{name}"));
            let mut proxy = String::new();
            if let Some(name) = platform_env_var.filter(|name| !name.is_empty()) {
                let own: Option<String> = any.call("", (name, "")).await?;
                strip(&own.unwrap_or_default()).clone_into(&mut proxy);
            }
            if proxy.is_empty()
                && let Some(configured) = configured
            {
                strip(&configured.0).clone_into(&mut proxy);
            }
            let mut proxy = json!(proxy);
            if proxy == "" {
                // The user can say that the gateway must not use the proxy of the system.
                if !base("gateway_trust_env").says("", ()).await? {
                    return Ok(None);
                }
                proxy = base("first_proxy_env_value").call("", ()).await?;
            }
            if !is_true(&proxy) {
                proxy = base("_detect_macos_system_proxy").call("", ()).await?;
            }
            let proxy: Option<String> = base("normalize_proxy_url").call("", [proxy]).await?;
            if proxy.as_ref().is_some_and(|proxy| !proxy.is_empty()) {
                let without = base("should_bypass_proxy");
                if without.says("", [any.given("target_hosts")]).await? {
                    return Ok(None);
                }
            }
            Ok(proxy)
        }
    ),
    flow!(
        "gateway.platforms.base:_aiohttp_socks_connector",
        &[],
        |call, proxy_url: String| async {
            connector(&Live::argument(call, "proxy_url"), &proxy_url).await
        }
    ),
    flow!(
        "gateway.platforms.base:proxy_kwargs_for_bot",
        &[],
        |call, proxy_url: Option<String>| async {
            let url = proxy_url.unwrap_or_default();
            if url.is_empty() {
                return Ok(json!({}));
            }
            if !is_socks(&url) {
                return Ok(json!({"proxy": url}));
            }
            let make = Live::name(call, "gateway.platforms.base:_aiohttp_socks_connector");
            let connector = make.make("", [url]).await?;
            Ok(connector.map_or(json!({}), |connector| json!({"connector": connector})))
        }
    ),
    flow!(
        "gateway.platforms.base:proxy_kwargs_for_aiohttp",
        &[],
        |call, proxy_url: Option<String>| async {
            let url = proxy_url.unwrap_or_default();
            let both = |session: Value, request: Value| Tuple {
                items: (session, request),
            };
            if url.is_empty() {
                return Ok(both(json!({}), json!({})));
            }
            let make = Live::name(call, "gateway.platforms.base:_aiohttp_socks_connector");
            if let Some(connector) = make.make("", [&url]).await? {
                return Ok(both(json!({"connector": connector}), json!({})));
            }
            let request = if is_socks(&url) {
                json!({})
            } else {
                json!({"proxy": url})
            };
            Ok(both(json!({}), request))
        }
    ),
    flow!(
        "gateway.platforms.base:gateway_trust_env",
        &[],
        |call| async {
            let settings = Live::name(call, "gateway.platforms.base:_config_section");
            let settings = settings.part_of("", ["gateway"]).await?;
            let value: Value = settings.call("get", ("trust_env", true)).await?;
            Ok(match &value {
                Value::Null => true,
                Value::String(text) => yes_or_no(strip(text), true),
                value => is_true(value),
            })
        }
    ),
];

/// The address of a computer. A name is no address.
fn address(host: &str) -> Option<IpAddr> {
    let (number, zone) = match host.split_once('%') {
        Some((number, zone)) => (number, Some(zone)),
        None => (host, None),
    };
    let address: IpAddr = number.parse().ok()?;
    let is_right =
        zone.is_none_or(|zone| address.is_ipv6() && !zone.is_empty() && !zone.contains('%'));
    is_right.then_some(address)
}

/// Whether only programs on this computer reach the address.
fn is_own(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => address.is_loopback(),
        IpAddr::V6(address) => {
            address.is_loopback()
                || address
                    .to_ipv4_mapped()
                    .is_some_and(|old| old.is_loopback())
        }
    }
}

fn is_socks(url: &str) -> bool {
    url.to_lowercase().starts_with("socks")
}

/// Keeps the proxy of macOS in the module, where a test can look at it.
async fn keep(any: &Live<'_>, proxy: Value) -> Result<()> {
    let module = any.other("importlib:import_module");
    let module = module.part_of("", [BASE]).await?;
    module.set("_macos_proxy_cache", proxy).await
}

/// The proxy that the settings of macOS name.
fn proxy_of_mac(said: &str) -> Option<String> {
    let find = |name: &str| {
        let lines = said
            .lines()
            .filter_map(|line| strip(line).split_once(" : "));
        let mut values = lines.filter(|(key, _)| strip(key) == name);
        values.next_back().map(|(_, value)| strip(value))
    };
    [
        ["HTTPSEnable", "HTTPSProxy", "HTTPSPort"],
        ["HTTPEnable", "HTTPProxy", "HTTPPort"],
    ]
    .iter()
    .find_map(|[is_on, host, port]| {
        let is_on = find(is_on) == Some("1");
        let (host, port) = (find(host)?, find(port)?);
        (is_on && !host.is_empty() && !port.is_empty()).then(|| format!("http://{host}:{port}"))
    })
}

/// The part of `aiohttp` that speaks with a proxy. It needs a library that is not always there.
async fn connector<'a>(any: &Live<'a>, url: &str) -> Result<Option<Live<'a>>> {
    let make = any.other("aiohttp_socks:ProxyConnector.from_url");
    // The proxy finds the address of the server too. Some networks give wrong addresses.
    let result = make.make_named("", [url], json!({"rdns": true})).await;
    if !matches!(&result, Err(error) if is_missing_module(error)) {
        return result;
    }
    if is_socks(url) {
        let safe = any.other("gateway.platforms.base:safe_proxy_url_for_log");
        let safe = shown(&safe.call("", [url]).await?);
        tracing::warn!(
            "aiohttp_socks not installed — SOCKS proxy {safe} ignored. Use an HTTP proxy instead."
        );
    }
    Ok(None)
}
