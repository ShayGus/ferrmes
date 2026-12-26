//! Wizard settings are saved as soon as the corresponding answer is given.
//! Only the final successful pairing enables the platform.
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Map, Value};
use tempfile::NamedTempFile;
use tracing::warn;

use crate::whatsapp::LOG;

fn env_text(path: &Path) -> io::Result<String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        Err(error) => return Err(error),
    };
    let text = String::from_utf8_lossy(&bytes)
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut normalized = String::new();
    for line in text.lines() {
        let trimmed = crate::python::strip(line);
        normalized.push_str(if trimmed.is_empty() || trimmed.starts_with('#') {
            line
        } else {
            trimmed
        });
        normalized.push('\n');
    }
    Ok(normalized)
}

fn optional(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text.trim_start_matches('\u{feff}').to_owned()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error),
    }
}

// Legacy gateway.json is the base. A root block takes precedence over
// nested shorthand, but not over explicit platforms.whatsapp.extra. Case
// variants remain distinct until the last matching platform is selected.
fn layer(home: &Path) -> io::Result<Value> {
    let yaml = optional(&home.join("config.yaml"))?;
    if yaml.is_empty() {
        return Ok(Value::Null);
    }
    if let Ok(parsed) = serde_saphyr::from_str(&yaml) {
        Ok(parsed)
    } else {
        warn!(target:LOG,"Could not read config.yaml; falling back to gateway.json");
        Ok(Value::Null)
    }
}

fn malformed_extra(layer: &Value) -> bool {
    layer.as_object().is_some_and(|platforms| {
        platforms
            .values()
            .any(|block| block.get("extra").is_some_and(|e| !e.is_object()))
    })
}

fn config(home: &Path, managed_dir: Option<&Path>) -> io::Result<Map<String, Value>> {
    let legacy = optional(&home.join("gateway.json"))?;
    let base = if legacy.is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&legacy)?
    };
    let mut yaml = layer(home)?;
    let managed = managed_dir.map(layer).transpose()?.unwrap_or(Value::Null);
    if managed.is_object() {
        crate::python::overlay(&mut yaml, &managed);
    }
    if malformed_extra(&yaml["platforms"]) || malformed_extra(&yaml["gateway"]["platforms"]) {
        warn!(target:LOG,"Failed to process config.yaml — falling back to .env / gateway.json values.");
        yaml = Value::Null;
    }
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
    Ok(selected)
}

pub(super) struct Environment {
    pub(super) home: PathBuf,
    pub(super) values: BTreeMap<String, String>,
    pub(super) extra: Map<String, Value>,
}

fn dotenv_values(dir: &Path) -> io::Result<BTreeMap<String, String>> {
    Ok(
        dotenvy::from_read_iter(env_text(&dir.join(".env"))?.as_bytes())
            .flatten()
            .collect(),
    )
}

#[expect(
    clippy::expect_used,
    reason = "static expression exercised by the setup configuration test"
)]
fn expand(value: &mut Value, values: &BTreeMap<String, String>) {
    static REF: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\$\{([^}]+)\}").expect("environment reference pattern")
    });
    match value {
        Value::String(s) => {
            *s = REF
                .replace_all(s, |m: &regex::Captures<'_>| {
                    let raw = m[1].trim();
                    let key = raw.strip_prefix("env:").map_or(raw, str::trim);
                    values.get(key).cloned().unwrap_or_else(|| m[0].to_owned())
                })
                .into_owned()
        }
        Value::Array(a) => a.iter_mut().for_each(|v| expand(v, values)),
        Value::Object(o) => o.values_mut().for_each(|v| expand(v, values)),
        _ => {}
    }
}

impl Environment {
    pub(super) fn load(home: PathBuf) -> io::Result<Self> {
        let mut values: BTreeMap<_, _> = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect();
        values.extend(dotenv_values(&home)?);
        let managed = crate::python::managed_dir();
        if let Some(dir) = &managed {
            values.extend(dotenv_values(dir)?);
        }
        let mut extra = config(&home, managed.as_deref())?;
        for value in extra.values_mut() {
            expand(value, &values);
        }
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
        if let Some(manager) =
            crate::atomic::managed(&self.home, std::env::var("HERMES_MANAGED").ok())
        {
            eprintln!(
                "Cannot set {key}: this Hermes installation is managed by {manager}.\nUse your package manager to upgrade or reinstall Hermes."
            );
            return Ok(());
        }
        if let Some(dir) = crate::python::managed_dir()
            && dotenv_values(&dir)?.contains_key(key)
        {
            eprintln!(
                "Cannot set {key}: it is managed by your administrator ({}) and cannot be changed.",
                dir.join(".env").display()
            );
            return Ok(());
        }
        ferrmes_storage::make_profile_dir(&self.home, Some(&self.home))
            .map_err(io::Error::other)?;
        let path = self.home.join(".env");
        let target = if path.is_symlink() {
            path.canonicalize()?
        } else {
            path
        };
        let _lock = lock(&target)?;
        let content = env_text(&target)?;
        let mut lines: Vec<_> = content.lines().map(str::to_owned).collect();
        let line = format!("{key}={}", quote(value));
        if let Some(old) = lines.iter_mut().find(|line| defines(line, key)) {
            *old = line;
        } else {
            lines.push(line);
        }
        let mut next = NamedTempFile::new_in(target.parent().unwrap_or(&self.home))?;
        if target.exists() {
            next.as_file()
                .set_permissions(target.metadata()?.permissions())?;
        }
        writeln!(next, "{}", lines.join("\n"))?;
        next.as_file().sync_all()?;
        crate::atomic::replace(next, &target)?;
        self.values.insert(key.to_owned(), value.to_owned());
        Ok(())
    }
}

fn lock(target: &Path) -> io::Result<File> {
    let mut name = target.as_os_str().to_os_string();
    name.push(".lock");
    let file = File::options().create(true).append(true).open(name)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) if start.elapsed() < Duration::from_secs(15) => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(io::Error::other(format!(
                    "Timed out waiting for the environment file lock ({})",
                    target.display()
                )));
            }
            Err(fs::TryLockError::Error(error)) => return Err(error),
        }
    }
}

fn defines(line: &str, key: &str) -> bool {
    let line = line.trim();
    let line = line.strip_prefix("export ").unwrap_or(line);
    line.split_once('=')
        .is_some_and(|(name, _)| name.trim() == key)
}

fn quote(value: &str) -> String {
    if value.contains(['#', '"', '\'']) || value.contains(char::is_whitespace) {
        format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        value.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::read_json;
    use serde_json::json;
    use tempfile::tempdir;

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
            config(home.path(), overlay)
                .unwrap()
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
