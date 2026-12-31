//! Parity tests for `ferrmes-settings` against Hermes Agent v1.0.8 (`python-dotenv` 1.2.4,
//! `hermes_cli/config.py`, `hermes_cli/managed_scope.py`, and `hermes_cli/config_effective.py`).
//!
//! All passwords, tokens, and keys in this file are synthetic made-up values.

use std::{
    collections::BTreeMap,
    fs,
    sync::{Arc, Mutex, PoisonError},
};

use ferrmes_settings::{
    Environment, LiveSettings, apply_managed_overlay, env_values, expand_variables,
    newest_good_copy,
};
use ferrmes_yaml::safe_load;
use pretty_assertions::assert_eq;
use tracing::{
    Event, Subscriber,
    field::{Field, Visit},
};
use tracing_subscriber::{
    Layer,
    layer::{Context, SubscriberExt as _},
};

#[derive(Clone, Default)]
struct CapturedLogs(Arc<Mutex<Vec<(String, String)>>>);

impl CapturedLogs {
    fn record<T>(work: impl FnOnce() -> T) -> (T, Vec<(String, String)>) {
        let logs = Self::default();
        let subscriber = tracing_subscriber::registry().with(logs.clone());
        let value = tracing::dispatcher::with_default(&subscriber.into(), work);
        let entries = logs
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        (value, entries)
    }
}

struct MessageVisitor(String);

impl Visit for MessageVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            value.clone_into(&mut self.0);
        }
    }
}

impl<S: Subscriber> Layer<S> for CapturedLogs {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let mut visitor = MessageVisitor(String::new());
        event.record(&mut visitor);
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((event.metadata().target().to_owned(), visitor.0));
    }
}

/// Intent: `ferrmes-9xd` and `ferrmes-l3j.43` — all 34 `.env` lines judged against
/// `python-dotenv` 1.2.4: unquoted `$` keeps its text, `${NAME:-default}` resolves,
/// spaces/quotes/escapes/BOM/Latin-1/multiline/bare keys match Hermes v1.0.8.
#[test]
fn all_34_hermes_dotenv_review_lines_match_python_dotenv() {
    type DotenvCase = (&'static [u8], &'static [(&'static str, &'static str)]);
    let cases: &[DotenvCase] = &[
        (b"KEY=pa$word", &[("KEY", "pa$word")]),
        (b"KEY=sk-abc$def-xyz", &[("KEY", "sk-abc$def-xyz")]),
        (b"KEY=a${NOPE:-fallback}b", &[("KEY", "afallbackb")]),
        (b"KEY=${NOPE}x", &[("KEY", "x")]),
        (b"A=1\nKEY=${A}2", &[("A", "1"), ("KEY", "12")]),
        (b"KEY='pa$word'", &[("KEY", "pa$word")]),
        (b"KEY=\"pa$word\"", &[("KEY", "pa$word")]),
        (b"\xef\xbb\xbfKEY=v", &[("KEY", "v")]),
        (b"KEY=caf\xe9", &[("KEY", "caf\u{e9}")]),
        (b"KEY=a b c", &[("KEY", "a b c")]),
        (b"KEY=a#b", &[("KEY", "a#b")]),
        (b"KEY=a #b", &[("KEY", "a")]),
        (b"KEY='it''s'", &[]),
        (b"KEY=\"a\\nb\"", &[("KEY", "a\nb")]),
        (b"KEY=a\\nb", &[("KEY", "a\\nb")]),
        (b"export KEY=v", &[("KEY", "v")]),
        (b"KEY = v", &[("KEY", "v")]),
        (b"KEY=v\r\nB=2\r\n", &[("B", "2"), ("KEY", "v")]),
        (b"KEY=it's", &[("KEY", "it's")]),
        (b"KEY=a\"b", &[("KEY", "a\"b")]),
        (b"KEY=\\$x", &[("KEY", "\\$x")]),
        (b"KEY='a\\$b'", &[("KEY", "a\\$b")]),
        (b"KEY=", &[("KEY", "")]),
        (b"KEY", &[]),
        (b"my-key=v", &[("my-key", "v")]),
        (b"KEY='multi\nline'", &[("KEY", "multi\nline")]),
        (b"KEY=a=b==", &[("KEY", "a=b==")]),
        (b"KEY=p@ss!w(rd)", &[("KEY", "p@ss!w(rd)")]),
        (b"KEY=v;x", &[("KEY", "v;x")]),
        (b"KEY=a\\b", &[("KEY", "a\\b")]),
        (
            b"KEY=\xd7\xa9\xd7\x9c\xd7\x95\xd7\x9d",
            &[("KEY", "\u{5e9}\u{5dc}\u{5d5}\u{5dd}")],
        ),
        (b"1KEY=v", &[("1KEY", "v")]),
        (b"KEY=$1abc", &[("KEY", "$1abc")]),
        (b"KEY=a$$b", &[("KEY", "a$$b")]),
    ];
    assert_eq!(cases.len(), 34);

    let outer = BTreeMap::new();
    for (index, (raw, expected)) in cases.iter().enumerate() {
        let dir = tempfile::tempdir().unwrap();
        let mut content = raw.to_vec();
        content.push(b'\n');
        fs::write(dir.path().join(".env"), &content).unwrap();

        let expected: BTreeMap<String, String> = expected
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();

        let via_file = env_values(dir.path(), &outer).unwrap();
        assert_eq!(via_file, expected, "env_values case {index}");

        let via_env = Environment::from_layers(&content, None, &outer);
        assert_eq!(via_env.file_values(), &expected, "Environment case {index}");
    }
}

/// Intent: `ferrmes-l3j.43` — values with spaces emit no warning, while unparseable
/// statements emit `dotenv.main` warnings with exact 1-indexed line numbers.
#[test]
fn dotenv_logs_parse_errors_with_line_numbers_and_never_warns_on_spaces() {
    let outer = BTreeMap::new();
    let (env, logs) = CapturedLogs::record(|| {
        Environment::from_layers(b"SPACED=hello world\nGOOD=pa$word\n", None, &outer)
    });
    assert_eq!(
        env.file_values().get("SPACED").map(String::as_str),
        Some("hello world")
    );
    assert_eq!(
        env.file_values().get("GOOD").map(String::as_str),
        Some("pa$word")
    );
    assert!(logs.is_empty(), "unexpected logs: {logs:?}");

    let (env, logs) = CapturedLogs::record(|| {
        Environment::from_layers(b"GOOD=1\nno value here\n'also bad\n", None, &outer)
    });
    assert_eq!(env.file_values().get("GOOD").map(String::as_str), Some("1"));
    assert_eq!(
        logs,
        vec![
            (
                "dotenv.main".to_owned(),
                "python-dotenv could not parse statement starting at line 2".to_owned(),
            ),
            (
                "dotenv.main".to_owned(),
                "python-dotenv could not parse statement starting at line 3".to_owned(),
            ),
        ]
    );
}

/// Intent: `ferrmes-9xd` — `env_values` runs `_dotenv_rewrite` before parsing, matching
/// `dotenv_text_for_load` in `hermes_cli/env_loader.py` for padded multiline values and
/// non-UTF-8 files with padded assignments.
#[test]
fn env_values_tidies_multiline_and_non_utf8_with_spaces() {
    let outer = BTreeMap::new();
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(".env"), b"  KEY='first\n  second'  \n").unwrap();
    let parsed = env_values(dir.path(), &outer).unwrap();
    assert_eq!(parsed.get("KEY").map(String::as_str), Some("first\nsecond"));

    fs::write(dir.path().join(".env"), b"  KEY=caf\xe9  \n").unwrap();
    let parsed = env_values(dir.path(), &outer).unwrap();
    assert_eq!(parsed.get("KEY").map(String::as_str), Some("caf\u{fffd}"));
}

/// Intent: `ferrmes-9xd` — administrator `.env` is applied last and overrides user `.env`
/// (`_apply_managed_env` in `hermes_cli/env_loader.py`).
#[test]
fn admin_env_overrides_user_env() {
    let outer = BTreeMap::new();
    let env = Environment::from_layers(
        b"SHARED=from_user\nONLY_USER=u\n",
        Some(b"SHARED=from_admin\nDERIVED=${ONLY_USER}-admin\n"),
        &outer,
    );
    assert_eq!(env.value("SHARED").as_deref(), Some("from_admin"));
    assert_eq!(env.value("ONLY_USER").as_deref(), Some("u"));
    assert_eq!(env.value("DERIVED").as_deref(), Some("u-admin"));
}

/// Intent: `ferrmes-l3j.38` — `LiveSettings::all` emits the exact two Hermes warnings on
/// `hermes_cli.config` once per load (not repeated on cached calls), with zero warnings for
/// unset plain `${NAME}`, empty `${env:}`, or resolved references.
#[test]
fn live_settings_all_logs_exact_two_hermes_warnings_once_per_load() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fs::write(home.join(".env"), "SET_VAR=resolved-value\nEMPTY_VAR=\n").unwrap();
    fs::write(
        home.join("config.yaml"),
        "\
plain_set: ${SET_VAR}
env_set: ${env:SET_VAR}
env_empty_val: ${env:EMPTY_VAR}
plain_missing: ${PLAIN_MISSING}
env_empty_ref: ${env:}
env_missing: ${env:MISSING_TOKEN}
vault_ref: ${vault:API_SECRET}
bitwarden_ref: ${bitwarden:db_pass}
",
    )
    .unwrap();

    let live = LiveSettings::new(|_| ());
    let (expanded, first_logs) = CapturedLogs::record(|| live.all(home));
    let (second, second_logs) = CapturedLogs::record(|| live.all(home));
    assert_eq!(expanded, second);

    assert_eq!(
        expanded.get("plain_set").unwrap().to_text(),
        "resolved-value"
    );
    assert_eq!(expanded.get("env_set").unwrap().to_text(), "resolved-value");
    assert_eq!(expanded.get("env_empty_val").unwrap().to_text(), "");
    assert_eq!(
        expanded.get("plain_missing").unwrap().to_text(),
        "${PLAIN_MISSING}"
    );
    assert_eq!(expanded.get("env_empty_ref").unwrap().to_text(), "${env:}");
    assert_eq!(
        expanded.get("env_missing").unwrap().to_text(),
        "${env:MISSING_TOKEN}"
    );
    assert_eq!(
        expanded.get("vault_ref").unwrap().to_text(),
        "${vault:API_SECRET}"
    );
    assert_eq!(
        expanded.get("bitwarden_ref").unwrap().to_text(),
        "${bitwarden:db_pass}"
    );

    let expected_warnings = vec![
        (
            "hermes_cli.config".to_owned(),
            "Config ref '${env:MISSING_TOKEN}': MISSING_TOKEN is not set (check ~/.hermes/.env); keeping the literal placeholder".to_owned(),
        ),
        (
            "hermes_cli.config".to_owned(),
            "Config ref '${vault:API_SECRET}' uses source 'vault' which is not resolvable in config.yaml — external secret sources inject env vars at startup, so reference the variable as ${env:NAME} instead".to_owned(),
        ),
        (
            "hermes_cli.config".to_owned(),
            "Config ref '${bitwarden:db_pass}' uses source 'bitwarden' which is not resolvable in config.yaml — external secret sources inject env vars at startup, so reference the variable as ${env:NAME} instead".to_owned(),
        ),
    ];
    assert_eq!(first_logs, expected_warnings);
    assert!(
        second_logs.is_empty(),
        "cached read must not repeat warnings: {second_logs:?}"
    );

    // Updating .env to define MISSING_TOKEN invalidates the cache and suppresses its warning.
    fs::write(
        home.join(".env"),
        "SET_VAR=resolved-value\nEMPTY_VAR=\nMISSING_TOKEN=now-set\n",
    )
    .unwrap();
    let (reloaded, third_logs) = CapturedLogs::record(|| live.all(home));
    assert_eq!(reloaded.get("env_missing").unwrap().to_text(), "now-set");
    assert_eq!(third_logs.len(), 2);

    // Unset plain ${NAME} produces zero warnings on its own.
    let (plain, plain_logs) =
        CapturedLogs::record(|| expand_variables("prefix-${NO_SUCH}", |_| None));
    assert_eq!(plain, "prefix-${NO_SUCH}");
    assert!(plain_logs.is_empty(), "unexpected logs: {plain_logs:?}");
}

/// Intent: `ferrmes-9xd` — `apply_managed_overlay` matches `apply_managed_overlay` and
/// `_normalize_root_model_keys` in Hermes v1.0.8 for all three model-section cases.
#[test]
fn apply_managed_overlay_normalizes_and_promotes_model_sections() {
    let id = |s: String| s;

    // (1) Admin bare `model: admin-model` overrides only `model.default`, keeping user endpoint/provider/key.
    let user = safe_load(
        "model:\n  default: user-model\n  provider: custom\n  base_url: http://127.0.0.1:8000/v1\n  api_key: synthetic-key\n",
    )
    .unwrap();
    let admin = safe_load("model: admin-model\n").unwrap();
    let merged = apply_managed_overlay(Some(&user), Some(&admin), &id, &id);
    let model = merged.get("model").unwrap();
    assert_eq!(model.get("default").unwrap().to_text(), "admin-model");
    assert_eq!(model.get("provider").unwrap().to_text(), "custom");
    assert_eq!(
        model.get("base_url").unwrap().to_text(),
        "http://127.0.0.1:8000/v1"
    );
    assert_eq!(model.get("api_key").unwrap().to_text(), "synthetic-key");

    // (2) Admin root `provider:` / `base_url:` and `model: {model: x}` win over user's `model.*`.
    let admin_root = safe_load(
        "provider: custom\nbase_url: http://127.0.0.1:9000/v1\nmodel:\n  model: pinned-model\n",
    )
    .unwrap();
    let merged = apply_managed_overlay(Some(&user), Some(&admin_root), &id, &id);
    let model = merged.get("model").unwrap();
    assert_eq!(model.get("default").unwrap().to_text(), "pinned-model");
    assert_eq!(
        model.get("base_url").unwrap().to_text(),
        "http://127.0.0.1:9000/v1"
    );
    assert!(merged.get("base_url").is_none());
    assert!(model.get("model").is_none());

    // (3) User bare `model: user-bare` is preserved as `model.default` when admin sets a mapping.
    let user_bare = safe_load("model: user-bare\n").unwrap();
    let admin_map =
        safe_load("model:\n  provider: custom\n  base_url: http://127.0.0.1:9001/v1\n").unwrap();
    let merged = apply_managed_overlay(Some(&user_bare), Some(&admin_map), &id, &id);
    let model = merged.get("model").unwrap();
    assert_eq!(model.get("default").unwrap().to_text(), "user-bare");
    assert_eq!(model.get("provider").unwrap().to_text(), "custom");
    assert_eq!(
        model.get("base_url").unwrap().to_text(),
        "http://127.0.0.1:9001/v1"
    );

    // (4) Nested model mapping with extra unsupported keys warns once per discarded key.
    let nested =
        safe_load("model:\n  default:\n    model: nested-model\n    temperature: 0.5\n").unwrap();
    let (merged, logs) =
        CapturedLogs::record(|| apply_managed_overlay(Some(&nested), None, &id, &id));
    assert_eq!(
        merged
            .get("model")
            .unwrap()
            .get("default")
            .unwrap()
            .to_text(),
        "nested-model"
    );
    assert_eq!(
        logs,
        vec![(
            "hermes_cli.config".to_owned(),
            "config.yaml: unsupported model.default.temperature is discarded when normalizing the model ID; move it to model.temperature if intended".to_owned(),
        )]
    );
}

/// Intent: `ferrmes-l3j.42` — broken `config.yaml` recovers the newest good copy from
/// `backups/config/`, whereas a list-only `config.yaml` reads as empty under `LiveSettings::read_root`
/// (`load_user_config_effective`) and takes no copy.
#[test]
fn broken_config_recovers_newest_good_backup_copy_and_list_takes_none() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let backups = home.join("backups/config");
    fs::create_dir_all(&backups).unwrap();
    fs::write(home.join("config.yaml"), "agent: [\n").unwrap();
    fs::write(
        backups.join("config.yaml.good.20260101-000001"),
        "agent:\n  restart_drain_timeout: 11\n",
    )
    .unwrap();
    fs::write(
        backups.join("config.yaml.good.20260101-000002"),
        "agent:\n  restart_drain_timeout: 42\n",
    )
    .unwrap();

    let copy = newest_good_copy(home).unwrap().unwrap();
    assert_eq!(
        copy.get("agent")
            .unwrap()
            .get("restart_drain_timeout")
            .unwrap()
            .to_integer(),
        Some(42)
    );

    let live = LiveSettings::new(|_| ());
    let loaded = live.read_root(home).unwrap();
    assert_eq!(
        loaded
            .get("agent")
            .unwrap()
            .get("restart_drain_timeout")
            .unwrap()
            .to_integer(),
        Some(42)
    );

    // A list-only file is treated as an empty config (no backup copy) by load_user_config_effective.
    let list_dir = tempfile::tempdir().unwrap();
    let list_home = list_dir.path();
    let list_backups = list_home.join("backups/config");
    fs::create_dir_all(&list_backups).unwrap();
    fs::write(list_home.join("config.yaml"), "- a\n").unwrap();
    fs::write(
        list_backups.join("config.yaml.good.20260101-000002"),
        "agent:\n  restart_drain_timeout: 42\n",
    )
    .unwrap();
    let live_list = LiveSettings::new(|_| ());
    assert!(live_list.read_root(list_home).is_none());
}
