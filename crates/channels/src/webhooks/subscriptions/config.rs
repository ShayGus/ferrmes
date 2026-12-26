//! The webhook command reads platforms.webhook directly from the launch
//! profile. See test-kit/HERMES-LICENSE for the upstream setup message.

use super::{
    super::{
        pattern,
        value::{text, truth},
    },
    display::display_home,
};
use crate::python::strip;
use serde_json::Value;
use std::{collections::HashMap, env, fs, path::Path, sync::LazyLock};

fn setup(home: &Path) -> String {
    let home = display_home(home);
    format!(
        r#"
  Webhook platform is not enabled. To set it up:

  1. Run the gateway setup wizard:
     hermes gateway setup

  2. Or manually add to {home}/config.yaml:
     platforms:
       webhook:
         enabled: true
         extra:
           port: 8644
           secret: "your-global-hmac-secret"

  3. Or set environment variables in {home}/.env:
     WEBHOOK_ENABLED=true
     WEBHOOK_PORT=8644
     WEBHOOK_SECRET=your-global-secret

  Then start the gateway: hermes gateway run
"#
    )
}

fn dotenv(home: &Path) -> HashMap<String, String> {
    let Ok(bytes) = fs::read(home.join(".env")) else {
        // An absent or unreadable profile file leaves process variables active.
        return HashMap::new();
    };
    let contents = String::from_utf8(bytes)
        .unwrap_or_else(|e| e.into_bytes().into_iter().map(char::from).collect());
    // Like python-dotenv, skip individual assignments which cannot be parsed.
    dotenvy::from_read_iter(contents.as_bytes())
        .filter_map(Result::ok)
        .collect()
}

fn effective(home: &Path, managed: Option<&Path>) -> Value {
    static REF: LazyLock<regex::Regex> = LazyLock::new(|| pattern(r"\$\{([^}]+)\}"));
    let file = std::cell::LazyCell::new(|| dotenv(home));
    let layer = |dir: &Path, user: bool| {
        let mut data = fs::read_to_string(dir.join("config.yaml"))
            .ok()
            .and_then(|raw| serde_saphyr::from_str::<Value>(&raw).ok())
            .unwrap_or_default();
        for path in [
            "/platforms/webhook/enabled",
            "/platforms/webhook/extra/host",
            "/platforms/webhook/extra/port",
        ] {
            if let Some(Value::String(s)) = data.pointer_mut(path) {
                *s = REF
                    .replace_all(s, |captures: &regex::Captures<'_>| {
                        let raw = strip(&captures[1]);
                        let name = raw.strip_prefix("env:").map_or(raw, strip);
                        (if user { file.get(name).cloned() } else { None })
                            .or_else(|| env::var(name).ok())
                            .unwrap_or_else(|| captures[0].to_owned())
                    })
                    .into_owned();
            }
        }
        data
    };
    let mut config = layer(home, true);
    if let Some(dir) = managed {
        let policy = layer(dir, false);
        if policy.is_object() {
            crate::python::overlay(&mut config, &policy);
        }
    }
    config
}

pub(super) fn settings(home: &Path) -> Value {
    let dir = env::var("HERMES_MANAGED_DIR").unwrap_or_default();
    let dir = if !dir.trim().is_empty() {
        Some(Path::new(dir.trim()))
    } else if cfg!(unix) && env::var_os("PYTEST_CURRENT_TEST").is_none() {
        Some(Path::new("/etc/hermes"))
    } else {
        None
    };
    effective(home, dir)
}

pub(super) fn base_url(home: &Path, settings: &Value) -> Result<String, String> {
    let config = &settings["platforms"]["webhook"];
    let enabled = &config["enabled"];
    if !truth(enabled) {
        return Err(setup(home));
    }
    let extra = &config["extra"];
    let host = extra["host"].as_str().unwrap_or_default().to_owned();
    let host = match host.as_str() {
        "" | "0.0.0.0" | "::" => "localhost".to_owned(),
        name if name.contains(':') && !name.starts_with('[') => format!("[{name}]"),
        _ => host,
    };
    let port = match extra.get("port") {
        Some(value) => text(value),
        None => "8644".to_owned(),
    };
    Ok(format!("http://{host}:{port}"))
}

// FTP is specific to urllib's redirect handling. The rest of the channels
// use HTTP proxies only.
pub(super) struct Proxies {
    pub(super) web: crate::Proxies,
    pub(super) ftp: Option<String>,
}

// Proxy selection uses only profile and process variables. In-process tests
// never inherit a machine's proxy settings. Binary tests clear their own env.
pub(super) fn proxies(home: &Path) -> Proxies {
    let mut variables = dotenv(home);
    if !cfg!(test) {
        for (name, value) in env::vars_os() {
            let Ok(name) = name.into_string() else {
                continue;
            };
            if (name == "REQUEST_METHOD" || name.to_ascii_lowercase().ends_with("_proxy"))
                && let Ok(value) = value.into_string()
            {
                variables.entry(name).or_insert(value);
            }
        }
    }
    // As in getproxies_environment, a lowercase _proxy suffix takes
    // precedence even if the value disables an uppercase setting.
    let ftp = variables
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("ftp_proxy"))
        .max_by_key(|(name, _)| name.ends_with("_proxy"))
        .map(|(_, value)| value)
        .filter(|value| !value.is_empty())
        .cloned();
    Proxies {
        web: crate::Proxies::from_variables(variables),
        ftp,
    }
}

pub(super) fn platform(config: &Value, target: &str) -> bool {
    const DEFERRED: &[&str] = &[
        "a2a",
        "buzz",
        "google_chat",
        "irc",
        "line",
        "ntfy",
        "photon",
        "raft",
        "simplex",
        "teams",
        "whatsapp_cloud",
    ];
    if !DEFERRED.contains(&target) {
        return false;
    }
    !config["plugins"]["disabled"].as_array().is_some_and(|ids| {
        ids.iter().any(|id| {
            id == target || id.as_str().and_then(|s| s.strip_suffix("-platform")) == Some(target)
        })
    })
}

#[test]
fn hermes_deferred_platform_requires_registration() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("plugins/custom_chat");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("plugin.yaml"),
        "name: custom_chat-platform\nkind: platform\n",
    )
    .unwrap();
    fs::write(
        tmp.path().join("config.yaml"),
        "plugins:\n  enabled: [custom_chat]\n",
    )
    .unwrap();
    assert!(platform(&settings(tmp.path()), "teams"));
    assert!(!platform(&settings(tmp.path()), "custom_chat"));
}

#[test]
fn hermes_managed_webhook_overrides_expanded_user_configuration() {
    let home = tempfile::tempdir().unwrap();
    let admin = tempfile::tempdir().unwrap();
    let resolve = || base_url(home.path(), &effective(home.path(), Some(admin.path())));
    let policy = admin.path().join("config.yaml");
    fs::write(
        &policy,
        "platforms: {webhook: {enabled: true, extra: {host: admin, port: 1234}}}",
    )
    .unwrap();
    assert_eq!(resolve().unwrap(), "http://admin:1234");
    fs::write(
        home.path().join("config.yaml"),
        "platforms: {webhook: {enabled: true, extra: {host: user, port: 9876}}}",
    )
    .unwrap();
    fs::write(&policy, "platforms: {webhook: {enabled: false}}").unwrap();
    assert!(resolve().is_err());
    fs::write(&policy, "platforms: {webhook: {extra: {host: admin}}}").unwrap();
    assert_eq!(resolve().unwrap(), "http://admin:9876");
}
