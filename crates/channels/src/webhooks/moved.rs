//! Delivery diagnostics for platforms that Hermes moved into plugins.
//! Reporting an unloaded plugin must not require resolving profile secrets.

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
        if !fs::metadata(home.join("plugins").join(name))
            .await
            .is_ok_and(|m| m.is_dir())
        {
            return format!("{intro}: install it with \x60{cmd} plugins install {name}\x60");
        }
        // Unreadable YAML cannot enable a plugin. Hermes gives the same
        // diagnostic as it does when the configuration is absent.
        let config = match fs::read_to_string(home.join("config.yaml")).await {
            Ok(raw) => serde_saphyr::from_str::<Value>(&raw).ok(),
            Err(_) => None,
        };
        let listed = |list: &str| {
            config
                .as_ref()
                .and_then(|c| c["plugins"][list].as_array())
                .is_some_and(|names| names.iter().any(|entry| entry == name))
        };
        if listed("enabled") && !listed("disabled") {
            format!(
                "{intro}, which is enabled but did not load: see \x60{cmd} logs\x60 for the cause"
            )
        } else {
            format!("{intro}, which is installed but off: run \x60{cmd} plugins enable {name}\x60")
        }
    }
}
