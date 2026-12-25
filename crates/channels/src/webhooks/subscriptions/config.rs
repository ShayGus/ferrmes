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

pub(super) fn base_url(home: &Path) -> Result<String, String> {
    static REF: LazyLock<regex::Regex> = LazyLock::new(|| pattern(r"\$\{([^}]+)\}"));
    // WEBHOOK_ENABLED alone does not enable this command. Unreadable config
    // and a missing enabled flag both produce the setup hint.
    let raw = fs::read_to_string(home.join("config.yaml")).map_err(|_| setup(home))?;
    let config = serde_saphyr::from_str::<Value>(&raw).map_err(|_| setup(home))?;
    let config = &config["platforms"]["webhook"];
    let file = std::cell::LazyCell::new(|| dotenv(home));
    let expand = |s: &str| {
        REF.replace_all(s, |captures: &regex::Captures<'_>| {
            let raw = strip(&captures[1]);
            let name = raw.strip_prefix("env:").map_or(raw, strip);
            file.get(name)
                .cloned()
                .or_else(|| env::var(name).ok())
                .unwrap_or_else(|| captures[0].to_owned())
        })
        .into_owned()
    };
    let enabled = &config["enabled"];
    if !enabled
        .as_str()
        .map_or_else(|| truth(enabled), |s| !expand(s).is_empty())
    {
        return Err(setup(home));
    }
    let extra = &config["extra"];
    let host = expand(extra["host"].as_str().unwrap_or_default());
    let host = match host.as_str() {
        "" | "0.0.0.0" | "::" => "localhost".to_owned(),
        name if name.contains(':') && !name.starts_with('[') => format!("[{name}]"),
        _ => host,
    };
    let port = match extra.get("port") {
        Some(Value::String(s)) => expand(s),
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

pub(super) fn platform(home: &Path, target: &str) -> bool {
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
    let config = fs::read_to_string(home.join("config.yaml"))
        .ok()
        .and_then(|raw| serde_saphyr::from_str::<Value>(&raw).ok());
    !config
        .as_ref()
        .and_then(|v| v["plugins"]["disabled"].as_array())
        .is_some_and(|ids| {
            ids.iter().any(|id| {
                id == target
                    || id.as_str().and_then(|s| s.strip_suffix("-platform")) == Some(target)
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
    assert!(platform(tmp.path(), "teams"));
    assert!(!platform(tmp.path(), "custom_chat"));
}
