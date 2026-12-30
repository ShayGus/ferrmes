//! Delivery diagnostics for platforms that Hermes moved into plugins.
//! Reporting an unloaded plugin must not require resolving profile secrets.

use ferrmes_yaml::safe_load;
use serde_json::Value;
use std::path::Path;
use tokio::fs;

pub(super) struct Plugin {
    name: &'static str,
    label: &'static str,
}

pub(super) fn plugin(platform: &str) -> Option<Plugin> {
    let (name, label) = match platform {
        "dingtalk" => ("dingtalk", "DingTalk"),
        "homeassistant" => ("homeassistant", "Home Assistant"),
        "yuanbao" => ("yuanbao", "Yuanbao"),
        "wecom" => ("wecom", "WeCom"),
        "wecom_callback" => ("wecom", "WeCom callback"),
        "weixin" => ("weixin", "Weixin"),
        "qqbot" => ("qqbot", "QQ Bot"),
        "feishu" => ("feishu", "Feishu / Lark"),
        _ => return None,
    };
    Some(Plugin { name, label })
}

fn command(profile: Option<&str>) -> String {
    profile
        .filter(|s| !s.is_empty() && *s != "default")
        .map_or_else(|| "hermes".to_owned(), |name| format!("hermes -p {name}"))
}

impl Plugin {
    pub(super) fn refusal(&self, platform: &str, profile: Option<&str>) -> String {
        let cmd = command(profile);
        let detail = format!(
            "run \x60{cmd} plugins install {}\x60: the '{platform}' platform moved out of core into a plugin",
            self.name
        );
        format!(
            "not_found: {}",
            detail.chars().take(160).collect::<String>()
        )
    }

    pub(super) async fn hint(&self, home: &Path, profile: Option<&str>) -> String {
        let cmd = command(profile);
        let label = self.label;
        let name = self.name;
        let intro = format!("{label} moved out of core into the '{name}' plugin");
        let present = fs::metadata(home.join("plugins").join(name))
            .await
            .is_ok_and(|m| m.is_dir());
        let mut config = layer(home).await;
        if let Some(dir) = crate::python::managed_dir() {
            let managed = layer(&dir).await;
            if managed.is_object() {
                crate::python::overlay(&mut config, &managed);
            }
        }
        let key = format!("platforms/{name}");
        let legacy = format!("{name}-platform");
        let listed = |list: &str| {
            config["plugins"][list].as_array().is_some_and(|names| {
                names.iter().any(|entry| {
                    entry == name
                        || name != "homeassistant"
                            && (entry == key.as_str() || entry == legacy.as_str())
                })
            })
        };
        let enabled = listed("enabled");
        let disabled = listed("disabled");
        if (!present || !(enabled || disabled)) && installing(home, name, present).await {
            return format!(
                "{intro}; another Hermes process is installing plugins right now: retry in a minute, once it finishes"
            );
        }
        if !present {
            return format!("{intro}: install it with \x60{cmd} plugins install {name}\x60");
        }
        if enabled && !disabled {
            format!(
                "{intro}, which is enabled but did not load: see \x60{cmd} logs\x60 for the cause"
            )
        } else {
            format!("{intro}, which is installed but off: run \x60{cmd} plugins enable {name}\x60")
        }
    }
}

async fn layer(home: &Path) -> Value {
    match fs::read_to_string(home.join("config.yaml")).await {
        Ok(raw) => safe_load(&raw).map_or(Value::Null, |config| config.to_json()),
        Err(_) => Value::Null,
    }
}

async fn installing(home: &Path, name: &str, present: bool) -> bool {
    use rustix::process::{Pid, test_kill_process};
    let launch = std::env::var_os("HERMES_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.to_owned(), std::path::PathBuf::from);
    let profiles = super::subscriptions::profile::profiles(&launch);
    let root = profiles.parent().unwrap_or(&launch);
    let Ok(raw) = fs::read_to_string(root.join("cache/default-plugins.lock")).await else {
        return false;
    };
    let Some(pid) = raw
        .trim_start_matches('\u{feff}')
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<i32>().ok())
        .filter(|p| *p > 0)
        .and_then(Pid::from_raw)
    else {
        return false;
    };
    if pid == rustix::process::getpid() || test_kill_process(pid) == Err(rustix::io::Errno::SRCH) {
        return false;
    }
    if !present {
        return true;
    }
    for source in ["default-plugins", "left-core"] {
        for state in ["placed", "installing"] {
            if fs::try_exists(home.join(format!("cache/{source}.{state}-{name}")))
                .await
                .unwrap_or(false)
            {
                return true;
            }
        }
    }
    false
}

#[tokio::test]
async fn hermes_legacy_plugin_identity_applies_to_both_lists() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    fs::create_dir_all(home.join("plugins/dingtalk"))
        .await
        .unwrap();
    let plugin = plugin("dingtalk").unwrap();
    for (disabled, expected) in [
        ("[]", "hermes logs"),
        ("[platforms/dingtalk]", "hermes plugins enable dingtalk"),
    ] {
        fs::write(
            home.join("config.yaml"),
            format!("plugins:\n  enabled: [dingtalk-platform]\n  disabled: {disabled}\n"),
        )
        .await
        .unwrap();
        assert!(plugin.hint(home, None).await.contains(expected));
    }
}

#[tokio::test]
async fn installing_hint_keeps_hermes_log_text() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    fs::create_dir_all(home.join("cache")).await.unwrap();
    fs::write(home.join("cache/default-plugins.lock"), "1\n")
        .await
        .unwrap();
    let plugin = plugin("dingtalk").unwrap();
    let hint = plugin.hint(home, None).await;
    assert_eq!(
        hint,
        "DingTalk moved out of core into the 'dingtalk' plugin; another Hermes process is installing plugins right now: retry in a minute, once it finishes"
    );
}
