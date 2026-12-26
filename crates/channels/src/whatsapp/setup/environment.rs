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

use crate::python::{json_type, os_error, str_repr, strip, utf8_error};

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

fn optional(path: &Path) -> Result<Option<String>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error.raw_os_error().map_or_else(
                || error.to_string(),
                |n| format!("{}: {}", os_error(n), str_repr(&path.to_string_lossy())),
            ));
        }
    };
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    let text = std::str::from_utf8(bytes).map_err(|e| utf8_error(bytes, e))?;
    Ok(Some(text.replace("\r\n", "\n").replace('\r', "\n")))
}

fn legacy(home: &Path) -> Value {
    let path = home.join("gateway.json");
    let loaded = optional(&path).and_then(|file| {
        file.as_deref()
            .map(crate::web_client::json::parse)
            .transpose()
    });
    match loaded {
        Ok(None) => Value::Null,
        Ok(Some(data)) => {
            tracing::info!(target:"gateway.config","Loaded legacy {} — consider moving settings to config.yaml", path.display());
            data
        }
        Err(error) => {
            warn!(target:"gateway.config","Failed to load {}: {error}", path.display());
            Value::Null
        }
    }
}

fn yaml_error(text: &str, error: &serde_saphyr::Error) -> String {
    use serde_saphyr::{Error, ExternalMessageSource, granit_parser::ErrorKind};
    if let Error::ExternalMessage { source, .. } = error.original_error()
        && let ExternalMessageSource::Parser(parser) = source.as_ref()
        && matches!(
            parser.kind(),
            ErrorKind::UnclosedFlowCollection { .. }
                | ErrorKind::UnexpectedEofFlowSequence
                | ErrorKind::UnexpectedEofFlowMapping
        )
        && text.trim_end().ends_with(['[', '{', ','])
    {
        let mut lines = text.split('\n');
        let last = lines.next_back().unwrap_or_default();
        let line = lines.count() + 1;
        let column = last.chars().count() + 1;
        let marker = " ".repeat(column - 1);
        return format!(
            "while parsing a flow node\nexpected the node content, but found '<stream end>'\n  \
             in \"<unicode string>\", line {line}, column {column}:\n    {last}\n    {marker}^ (line: {line})"
        );
    }
    error.to_string()
}

fn layer(path: &Path, values: &BTreeMap<String, String>) -> Result<Value, String> {
    let Some(yaml) = optional(path)? else {
        return Ok(Value::Null);
    };
    let options = serde_saphyr::options! {
        with_snippet: false,
        duplicate_keys: serde_saphyr::DuplicateKeyPolicy::Error,
        reject_unsupported_tags: true,
    };
    let mut parsed = serde_saphyr::from_str_with_options::<Option<Value>>(&yaml, options)
        .map_err(|error| yaml_error(&yaml, &error))?
        .unwrap_or_default();
    if parsed.is_object() {
        expand(&mut parsed, values);
    }
    Ok(parsed)
}

fn managed_layer(dir: Option<&Path>, values: &BTreeMap<String, String>) -> Value {
    let Some(dir) = dir else { return Value::Null };
    let path = dir.join("config.yaml");
    layer(&path, values).unwrap_or_else(|error| {
        warn!(target:"hermes_cli.managed_scope","managed scope: failed to parse {}: {error} — IGNORING this managed file. Admin policy from this file is NOT being applied. Fix and restart.", path.display());
        Value::Null
    })
}

fn validate_blocks(yaml: &Value) -> Result<(), String> {
    fn entries(layer: &Value) -> impl Iterator<Item = (&String, &Value)> {
        layer.as_object().into_iter().flatten()
    }
    let gateway = &yaml["gateway"];
    for (_, block) in entries(&gateway["platforms"])
        .chain(entries(&yaml["platforms"]))
        .chain(entries(gateway).filter(|(name, _)| crate::Platform::from_name(name).is_some()))
    {
        if let Some(extra) = block.get("extra").filter(|extra| !extra.is_object()) {
            return Err(format!("'{}' object is not a mapping", json_type(extra)));
        }
    }
    Ok(())
}

fn yaml_layers(
    home: &Path,
    managed_dir: Option<&Path>,
    values: &BTreeMap<String, String>,
) -> Result<(Value, Value), String> {
    let mut yaml = layer(&home.join("config.yaml"), values)?;
    let overlay = managed_layer(managed_dir, values);
    if overlay.is_object() {
        crate::python::overlay(&mut yaml, &overlay);
    }
    validate_blocks(&yaml)?;
    // Hermes reads the managed document again to identify administrator
    // overrides across layouts. Neither pass expands a merged value.
    Ok((yaml, managed_layer(managed_dir, values)))
}

// Legacy gateway.json is the unexpanded base. A root block takes precedence
// over nested shorthand but not over explicit platforms.whatsapp.extra.
// Case variants remain distinct until the last matching platform is selected.
fn config(
    home: &Path,
    managed_dir: Option<&Path>,
    values: &BTreeMap<String, String>,
) -> Map<String, Value> {
    let mut base = legacy(home);
    let (yaml, managed) = yaml_layers(home, managed_dir, values).unwrap_or_else(|error| {
        warn!(target:"gateway.config","Failed to process config.yaml — falling back to .env / gateway.json values. Check {} for syntax errors. Error: {error}", home.join("config.yaml").display());
        base = legacy(home);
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

fn substitute(raw: &str, reference: &str, values: &BTreeMap<String, String>) -> String {
    let reference = strip(reference);
    let name = if let Some(name) = reference.strip_prefix("env:") {
        let name = strip(name);
        if name.is_empty() {
            return raw.to_owned();
        }
        name
    } else if let Some((source, _)) = reference.split_once(':')
        && source
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_lowercase)
        && source
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
    {
        warn!(target:"hermes_cli.config","Config ref {} uses source {} which is not resolvable in config.yaml — external secret sources inject env vars at startup, so reference the variable as ${{env:NAME}} instead", str_repr(raw), str_repr(source));
        return raw.to_owned();
    } else {
        reference
    };
    values.get(name).cloned().unwrap_or_else(|| {
        if reference.starts_with("env:") {
            warn!(target:"hermes_cli.config","Config ref {}: {name} is not set (check ~/.hermes/.env); keeping the literal placeholder", str_repr(raw));
        }
        raw.to_owned()
    })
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
                    substitute(&m[0], &m[1], values)
                })
                .into_owned();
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
        let extra = config(&home, managed.as_deref(), &values);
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
        self.save_value(key, value)
    }

    fn save_value(&mut self, key: &str, value: &str) -> io::Result<()> {
        ferrmes_storage::make_profile_dir(&self.home, Some(&self.home))
            .map_err(io::Error::other)?;
        let target = crate::atomic::publication_target(&self.home.join(".env"))?;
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
        env.save_value("WHATSAPP_MODE", "self-chat").unwrap();
        let first = snapshot();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
        env.save_value("WHATSAPP_MODE", "bot").unwrap();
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
                .map(|vars| serde_json::from_value(vars.clone()).unwrap())
                .unwrap_or_default();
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
