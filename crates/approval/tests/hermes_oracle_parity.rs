//! Differential parity suite comparing `ferrmes-approval` against recorded Hermes Agent v1.0.8
//! oracle answers (`tests/fixtures/hermes_v1_0_8_oracle.json`, MIT, see `test-kit/HERMES-LICENSE`).
//! `test-kit/approval_oracle.py` records them.

use std::collections::BTreeSet;
use std::path::PathBuf;

use ferrmes_approval::detection::home_fold::HomeFoldContext;
use ferrmes_approval::detection::runtime_protection::RuntimeProtectionConfig;
use ferrmes_approval::{
    AnswerPolicy, Answerer, ApprovalConfig, ApprovalTransport, DenyRules, DetectionEnv,
    FileSafetyConfig, OsFamily, PromptAuthority, SlashAccessPolicy, ThreatScope,
    approval_key_aliases, check_sudo_stdin_guard, detect_content_rule_keys,
    detect_dangerous_command, detect_hardline_command, detect_remote_writes,
    frontmatter_description, get_read_block_error, get_write_denied_error,
    hardline_scan_incomplete, has_allowlist_shell_operator, is_blocked_device_path,
    is_credential_name, is_project_env_basename, is_pseudo_filesystem_write_path,
    is_write_approval_required, is_write_denied, match_user_deny_rule,
    matching_permanent_allowlist_entry, may_answer, scan_for_threats, strip_shell_comments,
    write_approval_key,
};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

#[derive(Deserialize)]
struct OracleMeta {
    home: String,
    hermes_home: String,
    temp_dir: String,
}

/// A command is a text, or a list of parts with the number of times that each one comes.
fn command<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Command {
        Text(String),
        Parts(Vec<(String, usize)>),
    }
    Ok(match Command::deserialize(from)? {
        Command::Text(text) => text,
        Command::Parts(parts) => parts.iter().map(|(part, n)| part.repeat(*n)).collect(),
    })
}

#[derive(Deserialize)]
struct HardlineCase {
    #[serde(deserialize_with = "command")]
    cmd: String,
    result: (bool, Option<String>),
    incomplete: bool,
}

#[derive(Deserialize)]
struct DangerousCase {
    #[serde(deserialize_with = "command")]
    cmd: String,
    result: (bool, Option<String>, Option<String>),
}

#[derive(Deserialize)]
struct ContentRuleCase {
    #[serde(deserialize_with = "command")]
    cmd: String,
    keys: Vec<String>,
}

#[derive(Deserialize)]
struct SudoStdinCase {
    #[serde(deserialize_with = "command")]
    cmd: String,
    has_sudo_password: bool,
    error: (bool, Option<String>),
}

#[derive(Deserialize)]
struct RemoteVcsCase {
    #[serde(deserialize_with = "command")]
    cmd: String,
    writes: Vec<String>,
}

#[derive(Deserialize)]
struct UserDenyCase {
    #[serde(deserialize_with = "command")]
    cmd: String,
    patterns: Vec<String>,
    matched: Option<String>,
}

#[derive(Deserialize)]
struct AllowlistOpCase {
    cmd: String,
    has_op: bool,
}

#[derive(Deserialize)]
struct AllowlistCase {
    cmd: String,
    entry: String,
    matched: Option<String>,
}

#[derive(Deserialize)]
struct StripCommentsCase {
    cmd: String,
    stripped: String,
}

#[derive(Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "deserializes independent boolean fields of Hermes file_safety oracle fixture"
)]
struct FileSafetyCase {
    path: String,
    write_denied: bool,
    write_denied_error: Option<String>,
    write_approval_required: bool,
    write_approval_key: Option<String>,
    read_block_error: Option<String>,
    is_credential_name: bool,
    is_project_env_basename: bool,
    is_blocked_device: bool,
    is_pseudo_fs: bool,
}

#[derive(Deserialize)]
struct ThreatCase {
    text: String,
    #[serde(default)]
    scope: Option<String>,
    finding: Vec<String>,
}

#[derive(Deserialize)]
struct SkillDescriptionCase {
    content: String,
    description: String,
}

#[derive(Deserialize)]
struct AliasCase {
    key: String,
    aliases: Vec<String>,
}

#[derive(Deserialize)]
struct AnswererCase {
    authority: PromptAuthority,
    actor: String,
    choice: String,
    admitted: bool,
    #[serde(default)]
    extra: Value,
    #[serde(default)]
    admins: BTreeSet<String>,
    #[serde(default)]
    allowed: BTreeSet<String>,
    may: bool,
}

#[derive(Deserialize)]
struct ConfigCase {
    text: String,
    #[serde(flatten)]
    answers: serde_json::Map<String, Value>,
}

#[derive(Deserialize)]
struct TransportCase {
    text: String,
    transport: String,
    fallback: Option<String>,
}

#[derive(Deserialize)]
struct OracleFixture {
    meta: OracleMeta,
    hardline: Vec<HardlineCase>,
    dangerous: Vec<DangerousCase>,
    content_rules: Vec<ContentRuleCase>,
    sudo_stdin: Vec<SudoStdinCase>,
    remote_vcs: Vec<RemoteVcsCase>,
    user_deny: Vec<UserDenyCase>,
    allowlist_shell_op: Vec<AllowlistOpCase>,
    allowlist: Vec<AllowlistCase>,
    strip_comments: Vec<StripCommentsCase>,
    file_safety: Vec<FileSafetyCase>,
    threats: Vec<ThreatCase>,
    skill_description: Vec<SkillDescriptionCase>,
    aliases: Vec<AliasCase>,
    answerer: Vec<AnswererCase>,
    config: Vec<ConfigCase>,
    transport: Vec<TransportCase>,
}

fn load_fixture() -> OracleFixture {
    let raw = include_str!("fixtures/hermes_v1_0_8_oracle.json");
    serde_json::from_str(raw).unwrap_or_else(|e| unreachable!("valid oracle JSON: {e}"))
}

fn oracle_env(meta: &OracleMeta) -> DetectionEnv {
    DetectionEnv {
        home_fold: HomeFoldContext {
            user_homes: vec![meta.home.clone()],
            hermes_homes: vec![meta.hermes_home.clone()],
            env_home: meta.home.clone(),
            env_local_appdata: String::new(),
            env_appdata: String::new(),
            env_userprofile: String::new(),
            os_family: OsFamily::Linux,
        },
        runtime_protection: RuntimeProtectionConfig::default(),
        temp_dir: PathBuf::from(&meta.temp_dir),
        current_profile: None,
        host_interpreter_name: String::new(),
        sudo_password_configured: false,
        os_family: OsFamily::Linux,
    }
}

fn oracle_file_safety(meta: &OracleMeta) -> FileSafetyConfig {
    let home = PathBuf::from(&meta.home);
    let hermes_home = PathBuf::from(&meta.hermes_home);
    FileSafetyConfig {
        guard_homes: vec![home],
        hermes_home: hermes_home.clone(),
        hermes_root: hermes_home,
        profile_homes: Vec::new(),
        safe_write_roots: Vec::new(),
        cwd: PathBuf::from("/"),
        os_family: OsFamily::Linux,
        protected_instruction_files: true,
        protected_instruction_extra_patterns: Vec::new(),
        runtime_protection: RuntimeProtectionConfig::default(),
        this_computer_name: "test-host".to_owned(),
        tool_home: None,
    }
}

#[test]
fn hermes_v1_0_8_oracle_hardline_parity() {
    let fixture = load_fixture();
    let env = oracle_env(&fixture.meta);
    let mut diffs = Vec::new();
    for case in &fixture.hardline {
        let got = detect_hardline_command(&case.cmd, &env);
        let got_inc = hardline_scan_incomplete(&case.cmd, &env);
        if got != case.result || got_inc != case.incomplete {
            diffs.push(format!(
                "cmd={:?}: rust=({got:?}, inc={got_inc}) vs hermes=({:?}, inc={})",
                case.cmd, case.result, case.incomplete
            ));
        }
    }
    assert!(
        diffs.is_empty(),
        "hardline parity mismatches ({}):\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}

#[test]
fn hermes_v1_0_8_oracle_dangerous_parity() {
    let fixture = load_fixture();
    let env = oracle_env(&fixture.meta);
    let mut diffs = Vec::new();
    for case in &fixture.dangerous {
        let got = detect_dangerous_command(&case.cmd, &env);
        if got != case.result {
            diffs.push(format!(
                "cmd={:?}: rust={got:?} vs hermes={:?}",
                case.cmd, case.result
            ));
        }
    }
    assert!(
        diffs.is_empty(),
        "dangerous parity mismatches ({}):\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}

#[test]
fn hermes_v1_0_8_oracle_content_sudo_remote_floors_smart_threats_parity() {
    let fixture = load_fixture();
    let env = oracle_env(&fixture.meta);
    let mut diffs = Vec::new();

    for case in &fixture.content_rules {
        let got = detect_content_rule_keys(&case.cmd, &env);
        if got != case.keys {
            diffs.push(format!(
                "content_rules cmd={:?}: rust={got:?} vs hermes={:?}",
                case.cmd, case.keys
            ));
        }
    }

    for case in &fixture.sudo_stdin {
        let mut senv = env.clone();
        senv.sudo_password_configured = case.has_sudo_password;
        let (blocked, msg) = check_sudo_stdin_guard(&case.cmd, &senv);
        let got = (blocked, msg.map(str::to_owned));
        if got != case.error {
            diffs.push(format!(
                "sudo_stdin cmd={:?} pw={}: rust={got:?} vs hermes={:?}",
                case.cmd, case.has_sudo_password, case.error
            ));
        }
    }

    for case in &fixture.remote_vcs {
        let got: Vec<String> = detect_remote_writes(&case.cmd, &env)
            .into_iter()
            .map(str::to_owned)
            .collect();
        if got != case.writes {
            diffs.push(format!(
                "remote_vcs cmd={:?}: rust={got:?} vs hermes={:?}",
                case.cmd, case.writes
            ));
        }
    }

    for case in &fixture.user_deny {
        let rules = DenyRules::Patterns(&case.patterns);
        let got = match_user_deny_rule(&case.cmd, rules, &env);
        if got != case.matched {
            diffs.push(format!(
                "user_deny cmd={:?} pats={:?}: rust={got:?} vs hermes={:?}",
                case.cmd, case.patterns, case.matched
            ));
        }
    }

    for case in &fixture.allowlist_shell_op {
        let got = has_allowlist_shell_operator(&case.cmd);
        if got != case.has_op {
            diffs.push(format!(
                "allowlist_op cmd={:?}: rust={got} vs hermes={}",
                case.cmd, case.has_op
            ));
        }
    }

    for case in &fixture.allowlist {
        let got = matching_permanent_allowlist_entry(&case.cmd, [&case.entry]);
        if got != case.matched {
            diffs.push(format!(
                "allowlist cmd={:?} entry={:?}: rust={got:?} vs hermes={:?}",
                case.cmd, case.entry, case.matched
            ));
        }
    }

    for case in &fixture.strip_comments {
        let got = strip_shell_comments(&case.cmd);
        if got != case.stripped {
            diffs.push(format!(
                "strip_comments cmd={:?}: rust={got:?} vs hermes={:?}",
                case.cmd, case.stripped
            ));
        }
    }

    for case in &fixture.threats {
        let scope = match case.scope.as_deref() {
            None | Some("all") => ThreatScope::All,
            Some("context") => ThreatScope::Context,
            Some("strict") => ThreatScope::Strict,
            Some(other) => unreachable!("no scope of Hermes: {other}"),
        };
        let mut got = scan_for_threats(&case.text, scope);
        got.sort();
        if got != case.finding {
            diffs.push(format!(
                "threat text={:?}: rust={got:?} vs hermes={:?}",
                case.text, case.finding
            ));
        }
    }

    assert!(
        diffs.is_empty(),
        "oracle parity mismatches ({}):\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}

#[test]
fn hermes_v1_0_8_oracle_file_safety_parity() {
    let fixture = load_fixture();
    let cfg = oracle_file_safety(&fixture.meta);
    let mut diffs = Vec::new();
    for case in &fixture.file_safety {
        let basename = std::path::Path::new(&case.path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let wd = is_write_denied(&case.path, &cfg);
        let wde = get_write_denied_error(&case.path, "Write", false, &cfg);
        let war = is_write_approval_required(&case.path, &cfg);
        let wak = write_approval_key(&case.path, &cfg);
        let rbe = get_read_block_error(&case.path, &cfg);
        let cred = is_credential_name(basename);
        let penv = is_project_env_basename(basename);
        let bdev = is_blocked_device_path(&case.path);
        let pfs = is_pseudo_filesystem_write_path(&case.path, OsFamily::Linux);

        if wd != case.write_denied
            || wde != case.write_denied_error
            || war != case.write_approval_required
            || wak != case.write_approval_key.as_deref()
            || rbe != case.read_block_error
            || cred != case.is_credential_name
            || penv != case.is_project_env_basename
            || bdev != case.is_blocked_device
            || pfs != case.is_pseudo_fs
        {
            diffs.push(format!(
                "path={:?}:\n  rust:   wd={wd} wde={wde:?} war={war} wak={wak:?} rbe={rbe:?} cred={cred} penv={penv} bdev={bdev} pfs={pfs}\n  hermes: wd={} wde={:?} war={} wak={:?} rbe={:?} cred={} penv={} bdev={} pfs={}",
                case.path,
                case.write_denied,
                case.write_denied_error,
                case.write_approval_required,
                case.write_approval_key,
                case.read_block_error,
                case.is_credential_name,
                case.is_project_env_basename,
                case.is_blocked_device,
                case.is_pseudo_fs,
            ));
        }
    }
    assert!(
        diffs.is_empty(),
        "file_safety parity mismatches ({}):\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}

/// The answers that a saved "always" gives to a key of an older version.
#[test]
fn hermes_v1_0_8_oracle_approval_key_aliases_parity() {
    for case in load_fixture().aliases {
        let got: BTreeSet<String> = approval_key_aliases(&case.key).into_iter().collect();
        assert_eq!(got, BTreeSet::from_iter(case.aliases), "{}", case.key);
    }
}

#[test]
fn hermes_v1_0_8_oracle_skill_description_parity() {
    for case in load_fixture().skill_description {
        let got = frontmatter_description(&case.content);
        assert_eq!(got, case.description, "{:?}", case.content);
    }
}

#[test]
fn hermes_v1_0_8_oracle_answerer_parity() {
    for case in load_fixture().answerer {
        let extra = ferrmes_yaml::safe_load(&case.extra.to_string()).unwrap();
        let chat = SlashAccessPolicy {
            enabled: !case.admins.is_empty(),
            admin_user_ids: case.admins,
            user_allowed_commands: case.allowed,
            same_principal: None,
        };
        let person = Answerer {
            actor_id: &case.actor,
            policy: if case.extra.is_null() {
                AnswerPolicy::Chat(&chat)
            } else {
                AnswerPolicy::Extra(&extra)
            },
            admitted: case.admitted,
        };
        let got = may_answer(&case.authority, &person, &case.choice);
        assert_eq!(
            got, case.may,
            "{person:?} {} {:?}",
            case.choice, case.authority
        );
    }
}

#[test]
fn hermes_v1_0_8_oracle_config_parity() {
    let fixture = load_fixture();
    let env = oracle_env(&fixture.meta);
    for case in fixture.config {
        let config = ApprovalConfig::from_yaml_text(&case.text, Clone::clone);
        let deny = if config.deny_unverifiable {
            DenyRules::Unverifiable
        } else {
            DenyRules::Patterns(&config.deny)
        };
        let set = |texts: &[String]| json!(texts.iter().collect::<BTreeSet<_>>());
        let got = json!({
            "mode": config.mode.as_str(),
            "timeout": config.timeout_seconds,
            "cron_mode": config.cron_mode.as_str(),
            "single_query_mode": config.single_query_mode.as_str(),
            "unattended_mode": config.unattended_mode.as_str(),
            "denies_ls": match_user_deny_rule("ls", deny, &env).is_some(),
            "approvers": set(&config.approvers),
            "approvers_only": config.approvers_only,
            "breaker": config.denial_breaker_threshold,
            "command_allowlist": set(&config.command_allowlist),
            "redact_secrets": config.redact_secrets,
        });
        for (name, expected) in &case.answers {
            // Null: Hermes stops with an error here, so there is no answer to compare with.
            if !expected.is_null() {
                assert_eq!(&got[name], expected, "{name} of {:?}", case.text);
            }
        }
    }
}

#[test]
fn hermes_v1_0_8_oracle_transport_parity() {
    for case in load_fixture().transport {
        let config = ApprovalConfig::from_yaml_text(&case.text, Clone::clone);
        // The built-in way never fails, so its fallback says nothing.
        let expected = (case.transport != "builtin").then(|| ApprovalTransport {
            name: case.transport,
            falls_back: case.fallback.is_some(),
        });
        assert_eq!(config.transport, expected, "{:?}", case.text);
    }
}
