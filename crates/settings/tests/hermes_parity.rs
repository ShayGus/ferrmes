//! Parity tests for `ferrmes-settings` against Hermes Agent v1.0.8 (`python-dotenv` 1.2.4,
//! `hermes_cli/config.py`, and `hermes_cli/config_effective.py`).
//!
//! All passwords, tokens, and keys in this file are synthetic made-up values.

use std::{
    collections::BTreeMap,
    fs,
    sync::{Arc, Mutex, PoisonError},
};

use ferrmes_settings::{
    Environment, LiveSettings, env_values, expand_variables, expand_yaml, newest_good_copy,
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

/// Intent: FERR-174 architecture review (34 `.env` lines judged against `python-dotenv` 1.2.4)
/// and FERR-89 (`ferrmes-l3j.43`): unquoted `$` keeps its text, `${NAME:-default}` resolves,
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

        let via_env = Environment::from_bytes_with_outer(&content, &outer);
        assert_eq!(via_env.file_values(), &expected, "Environment case {index}");
    }
}

/// Intent: FERR-89 (`ferrmes-l3j.43`) — values with spaces emit no warning, while unparseable
/// statements emit `dotenv.main` warnings with exact 1-indexed line numbers.
#[test]
fn dotenv_logs_parse_errors_with_line_numbers_and_never_warns_on_spaces() {
    let outer = BTreeMap::new();
    let (env, logs) = CapturedLogs::record(|| {
        Environment::from_bytes_with_outer(b"SPACED=hello world\nGOOD=pa$word\n", &outer)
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
        Environment::from_bytes_with_outer(b"GOOD=1\nno value here\n'also bad\n", &outer)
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

/// Intent: FERR-33 (`ferrmes-l3j.38`) — exact two warnings on `hermes_cli.config` for unset
/// `${env:NAME}` and non-env sources such as `${vault:NAME}`, with zero warnings for unset
/// plain `${NAME}`, empty `${env:}`, or resolved references.
#[test]
fn config_ref_expansion_logs_exact_two_hermes_warnings() {
    let lookup = |name: &str| match name {
        "SET_VAR" => Some("resolved-value".to_owned()),
        "EMPTY_VAR" => Some(String::new()),
        _ => None,
    };

    let (expanded, logs) = CapturedLogs::record(|| {
        let yaml = safe_load(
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
        expand_yaml(&yaml, lookup)
    });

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

    assert_eq!(
        logs,
        vec![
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
        ]
    );

    // Unset plain ${NAME} produces zero warnings on its own.
    let (plain, plain_logs) =
        CapturedLogs::record(|| expand_variables("prefix-${NO_SUCH}", |_| None));
    assert_eq!(plain, "prefix-${NO_SUCH}");
    assert!(plain_logs.is_empty(), "unexpected logs: {plain_logs:?}");
}

/// Intent: `ferrmes-l3j.42` — when `config.yaml` is broken at startup, `LiveSettings` and
/// `newest_good_copy` recover the newest good copy from `backups/config/`.
#[test]
fn broken_config_recovers_newest_good_backup_copy() {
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
    let loaded = live.read_before_the_log(home).unwrap();
    assert_eq!(
        loaded
            .get("agent")
            .unwrap()
            .get("restart_drain_timeout")
            .unwrap()
            .to_integer(),
        Some(42)
    );
}
