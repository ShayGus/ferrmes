//! Wizard settings are saved as soon as the corresponding answer is given.
//! Only the final successful pairing enables the platform.
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value};

use crate::env_file;
use crate::profile_config::{legacy_settings, warn_unusable_yaml, yaml_layers};

// Legacy gateway.json is the unexpanded base. A root block takes precedence
// over nested shorthand but not over explicit platforms.whatsapp.extra.
// Case variants remain distinct until the last matching platform is selected.
fn config(
    home: &Path,
    managed_dir: Option<&Path>,
    values: &BTreeMap<String, String>,
) -> Map<String, Value> {
    let mut base = legacy_settings(home);
    let (yaml, managed) = yaml_layers(home, managed_dir, values).unwrap_or_else(|error| {
        warn_unusable_yaml(home, &error);
        base = legacy_settings(home);
        (Value::Null, Value::Null)
    });
    let gateway = &yaml["gateway"];
    let mut blocks = indexmap::IndexMap::<String, Map<String, Value>>::new();
    let mut explicit = Map::new();
    for (i, layer) in [
        &base["platforms"],
        &gateway["platforms"],
        &yaml["platforms"],
        gateway,
    ]
    .into_iter()
    .enumerate()
    {
        let Some(layer) = layer.as_object() else {
            continue;
        };
        for (name, block) in layer {
            if !name.eq_ignore_ascii_case("whatsapp") || !block.is_object() {
                continue;
            }
            let dst = blocks.entry(name.clone()).or_default();
            let mut extra = dst
                .remove("extra")
                .and_then(|x| x.as_object().cloned())
                .unwrap_or_default();
            for (field, value) in block.as_object().into_iter().flatten() {
                if field != "extra" {
                    dst.insert(field.clone(), value.clone());
                }
            }
            if let Some(attrs) = block["extra"].as_object() {
                extra.extend(attrs.clone());
                if name == "whatsapp" && i != 0 {
                    explicit.extend(attrs.clone());
                }
            }
            dst.insert("extra".into(), Value::Object(extra));
        }
    }
    if let Some(root) = yaml["whatsapp"].as_object() {
        let block = blocks.entry("whatsapp".to_owned()).or_default();
        let mut extra = block
            .remove("extra")
            .and_then(|x| x.as_object().cloned())
            .unwrap_or_default();
        extra.extend(root.clone());
        if let Some(nested) = root.get("extra").and_then(Value::as_object) {
            extra.extend(nested.clone());
        }
        explicit.retain(|k, _| {
            managed["whatsapp"].get(k).is_none() && managed["whatsapp"]["extra"].get(k).is_none()
        });
        extra.extend(explicit);
        block.insert("extra".into(), Value::Object(extra));
    }
    let mut selected = blocks.pop().map_or_default(|(_, v)| v);
    if let Some(Value::Object(extra)) = selected.remove("extra") {
        selected.extend(extra);
    }
    selected
}

/// The variables of the process and of the profile. Those of an administrator win, and then those of the profile.
pub(crate) fn variables(home: &Path) -> io::Result<BTreeMap<String, String>> {
    let mut values: BTreeMap<_, _> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    values.extend(env_file::env_values(home, &values)?);
    if let Some(dir) = crate::python::managed_dir() {
        values.extend(env_file::env_values(&dir, &values)?);
    }
    Ok(values)
}

pub(super) struct Environment {
    pub(super) home: PathBuf,
    pub(super) values: BTreeMap<String, String>,
    pub(super) extra: Map<String, Value>,
}

impl Environment {
    pub(super) fn load(home: PathBuf) -> io::Result<Self> {
        let mut values = variables(&home)?;
        let extra = config(&home, crate::python::managed_dir().as_deref(), &values);
        values.retain(|k, _| k.starts_with("WHATSAPP_"));
        Ok(Self {
            home,
            values,
            extra,
        })
    }

    pub(super) fn value(&self, key: &str) -> &str {
        self.values.get(key).map_or("", String::as_str)
    }

    pub(super) fn save(&mut self, key: &str, value: &str) -> io::Result<()> {
        env_file::save_env_value(&self.home, key, value)?;
        self.values.insert(key.to_owned(), value.to_owned());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::testing::read_json;
    use serde_json::json;
    use tempfile::tempdir;

    #[test]
    fn linked_environment_creates_and_locks_the_shared_target() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let home = tempdir().unwrap();
        let shared = home.path().join("shared");
        fs::create_dir(&shared).unwrap();
        let target = shared.join("profile.env");
        let link = home.path().join(".env");
        symlink(&target, &link).unwrap();
        let mut env = Environment {
            home: home.path().into(),
            values: BTreeMap::new(),
            extra: Map::new(),
        };
        let snapshot = || {
            json!([
                fs::read_to_string(&target).unwrap(),
                target.metadata().unwrap().permissions().mode() & 0o777
            ])
        };
        env.save("WHATSAPP_MODE", "self-chat").unwrap();
        let first = snapshot();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
        env.save("WHATSAPP_MODE", "bot").unwrap();
        assert_eq!(
            json!({
                "first":first, "updated":snapshot(), "linked":link.is_symlink(),
                "lock":shared.join("profile.env.lock").is_file(),
                "local_lock":home.path().join(".env.lock").exists()
            }),
            read_json::<Value>("support_answers.json")["linked"]["env"]
        );
    }

    #[test]
    fn pairing_pin_expansion_fallback_and_diagnostics_match_hermes() {
        use crate::{testing::Log, whatsapp::settings::web_version};

        let cases: Value = read_json("whatsapp_cases.json");
        let answers: Value = read_json("whatsapp_answers.json");
        let cases = cases["profile_pins"].as_array().unwrap();
        let answers = answers["profile_pins"].as_array().unwrap();
        assert_eq!(cases.len(), 15);
        assert_eq!(cases.len(), answers.len());
        for (case, expected) in cases.iter().zip(answers) {
            let dir = tempdir().unwrap();
            let home = dir.path();
            let managed = home.join("managed");
            fs::create_dir(&managed).unwrap();
            for (name, contents) in case["files"].as_object().unwrap() {
                if contents.is_null() {
                    fs::create_dir(home.join(name)).unwrap();
                } else {
                    fs::write(home.join(name), contents.as_str().unwrap()).unwrap();
                }
            }
            let variables = case
                .get("variables")
                .map_or_default(|vars| serde_json::from_value(vars.clone()).unwrap());
            Log::start();
            let mut extra = config(home, Some(&managed), &variables);
            let raw = extra.remove("web_version").unwrap_or_default();
            let version = match web_version(&raw) {
                Ok(Some((text, _))) => json!(text),
                Ok(None) => json!(""),
                Err(error) => json!({"error":error}),
            };
            let log: Vec<_> = Log::lines()
                .iter()
                .map(|line| line.replace(home.to_str().unwrap(), "$HOME"))
                .collect();
            pretty_assertions::assert_eq!(
                &json!({"raw":raw,"version":version,"log":log}),
                expected,
                "{case}"
            );
        }
    }

    #[test]
    fn pairing_pin_precedence_matches_all_gateway_layouts() {
        let home = tempdir().unwrap();
        let managed = tempdir().unwrap();
        let cases: Value = read_json("whatsapp_cases.json");
        let answers: Value = read_json("whatsapp_answers.json");
        let sites = cases["pin_sites"].as_array().unwrap();
        let doc = |mask: usize| {
            let mut result = json!({});
            for (index, site) in sites.iter().enumerate() {
                if mask & (1 << index) == 0 {
                    continue;
                }
                let mut node = &mut result;
                for step in site.as_str().unwrap().split('.') {
                    node = &mut node[step];
                }
                node["web_version"] = json!(format!("2.3000.{}", index + 1));
            }
            result
        };
        let pin = |yaml: Value, overlay: Option<&Path>| {
            fs::write(home.path().join("config.yaml"), yaml.to_string()).unwrap();
            config(home.path(), overlay, &BTreeMap::new())
                .remove("web_version")
                .unwrap_or(Value::Null)
        };
        for mask in 0..1 << sites.len() {
            assert_eq!(
                pin(doc(mask), None),
                answers["pins"]["versions"][mask],
                "mask {mask}"
            );
        }
        fs::write(
            managed.path().join("config.yaml"),
            "whatsapp:\n  web_version: 2.3000.111\n",
        )
        .unwrap();
        for index in 0..sites.len() {
            assert_eq!(
                pin(doc(1 << index), Some(managed.path())),
                answers["pins"]["overlays"][index],
                "overlay {index}"
            );
        }
        fs::write(
            home.path().join("gateway.json"),
            json!({"platforms":{"whatsapp":{"enabled":true,"extra":{"web_version":"2.3000.333"}}}})
                .to_string(),
        )
        .unwrap();
        assert_eq!(pin(json!({}), None), answers["pins"]["legacy"][0]);
        assert_eq!(
            pin(
                json!({"whatsapp":{"web_version":"2.3000.444"},"platforms":{"telegram":{"extra":null}}}),
                None
            ),
            answers["pins"]["legacy"][1]
        );
    }
}

#[test]
fn hermes_wizard_normalizes_padded_and_damaged_assignments() {
    use std::fs;
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(".env");
    fs::write(&path, b" OTHER=ok \r\n # comment \r\nBAD=\xff\n").unwrap();
    let mut env = Environment::load(root.path().to_owned()).unwrap();
    env.save("WHATSAPP_ENABLED", "true").unwrap();
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .starts_with("OTHER=ok\n # comment \nBAD=\u{fffd}\n")
    );
}

#[test]
fn hermes_setup_expands_embedded_and_nested_profile_variables() {
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join(".env"),
        "WA_BUILD=1023456789\nWA_USER=123\n",
    )
    .unwrap();
    fs::write(dir.path().join("config.yaml"),"whatsapp:\n  web_version: '2.3000.${env:WA_BUILD}'\n  allow_from: ['${WA_USER}']\n  home_channel: 'room-${WA_USER}'\n").unwrap();
    let env = Environment::load(dir.path().to_owned()).unwrap();
    assert_eq!(env.extra["web_version"], "2.3000.1023456789");
    assert_eq!(env.extra["allow_from"][0], "123");
    assert_eq!(env.extra["home_channel"], "room-123");
}
