//! The webhook command reads platforms.webhook directly from the launch
//! profile. See test-kit/HERMES-LICENSE for the upstream setup message.

use super::{
    super::value::{text, truth},
    display::display_home,
};
use ferrmes_yaml::safe_load;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    env,
    path::Path,
};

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

  Then start the gateway: ferrmes gateway run
"#
    )
}

fn dotenv(home: &Path) -> HashMap<String, String> {
    let outer: BTreeMap<String, String> = env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    ferrmes_settings::env_values(home, &outer)
        .unwrap_or_default()
        .into_iter()
        .collect()
}

fn effective(home: &Path, managed: Option<&Path>) -> Value {
    let file = std::cell::LazyCell::new(|| dotenv(home));
    let layer = |dir: &Path, user: bool| {
        let mut data = ferrmes_settings::read_optional_utf8(&dir.join("config.yaml"))
            .ok()
            .flatten()
            .and_then(|raw| safe_load(&raw).ok())
            .map_or(Value::Null, |config| config.to_json());
        for path in [
            "/timezone",
            "/platforms/webhook/enabled",
            "/platforms/webhook/extra/host",
            "/platforms/webhook/extra/port",
        ] {
            if let Some(value) = data.pointer_mut(path) {
                ferrmes_settings::expand_json(value, &|name| {
                    (if user { file.get(name).cloned() } else { None })
                        .or_else(|| env::var(name).ok())
                });
            }
        }
        data
    };
    let mut config = layer(home, true);
    if let Some(dir) = managed {
        let policy = layer(dir, false);
        if policy.is_object() {
            ferrmes_settings::overlay_json(&mut config, &policy);
        }
    }
    config
}

pub(super) fn settings(home: &Path) -> Value {
    let managed = ferrmes_settings::managed_dir();
    let dir = managed.as_deref();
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

#[test]
fn hermes_managed_webhook_overrides_expanded_user_configuration() {
    use std::fs;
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

/// Rule YAML-001, with the answers of `test-kit/yaml_oracle.py`.
#[test]
fn each_form_of_a_port_is_the_one_of_hermes() {
    use std::fs;
    let answers = include_str!("../../../hermes/config_port_answers.json");
    let answers: Vec<Value> = serde_json::from_str(answers).unwrap();
    assert_ne!(answers.len(), 0);
    for hermes in answers {
        let port = hermes["port"].as_str().unwrap();
        let home = tempfile::tempdir().unwrap();
        fs::write(
            home.path().join("config.yaml"),
            format!("platforms: {{webhook: {{enabled: true, extra: {{port: {port}}}}}}}"),
        )
        .unwrap();
        let url = base_url(home.path(), &effective(home.path(), None));
        if hermes["check"]["status"] == "ok" {
            assert_eq!(url.unwrap(), hermes["url"], "{port}");
        } else {
            assert!(url.is_err(), "{port}");
        }
    }
}

/// Intent: `ferrmes-9xd` / `ferrmes-l3j.43` — webhook settings read `.env` with python-dotenv rules
/// so unquoted `$` values are never truncated.
#[test]
fn webhook_dotenv_keeps_unquoted_dollar_values() {
    use std::fs;
    let home = tempfile::tempdir().unwrap();
    fs::write(home.path().join(".env"), "WH_HOST=host$part\n").unwrap();
    fs::write(
        home.path().join("config.yaml"),
        "platforms: {webhook: {enabled: true, extra: {host: '${WH_HOST}', port: 8644}}}\n",
    )
    .unwrap();
    let url = base_url(home.path(), &effective(home.path(), None)).unwrap();
    assert_eq!(url, "http://host$part:8644");
}
