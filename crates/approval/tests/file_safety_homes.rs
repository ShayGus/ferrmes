//! Write guards for homes, roots and systems that the cases of `hermes_oracle_parity.rs` do not have. The expected
//! answers come from Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`), run once with the same settings.

use std::path::{Path, PathBuf};

use ferrmes_approval::detection::runtime_protection::RuntimeProtectionConfig;
use ferrmes_approval::{
    ApprovalConfig, ApprovalContext, ApprovalState, DetectionEnv, FileSafetyConfig, GuardParams,
    OsFamily, check_approval_required_write, check_sensitive_path, get_write_denied_error,
    is_write_denied, protected_instruction_reason, write_approval_key,
};

fn settings(home: &Path, hermes_home: PathBuf) -> FileSafetyConfig {
    FileSafetyConfig {
        guard_homes: vec![home.to_owned()],
        tool_home: None,
        hermes_home,
        hermes_root: home.join(".hermes"),
        profile_homes: Vec::new(),
        safe_write_roots: Vec::new(),
        cwd: PathBuf::from("/"),
        os_family: OsFamily::Linux,
        protected_instruction_files: true,
        protected_instruction_extra_patterns: Vec::new(),
        runtime_protection: RuntimeProtectionConfig::default(),
        this_computer_name: String::new(),
    }
}

fn test_user() -> FileSafetyConfig {
    let home = Path::new("/home/testuser");
    settings(home, home.join(".hermes"))
}

/// `write_approval_key`: macOS finds `~/.ssh/config` under each spelling with the same casefold.
#[test]
fn a_ligature_names_the_ssh_config_on_macos_only() {
    let path = "/home/testuser/.ssh/con\u{fb01}g";
    let linux = test_user();
    let macos = FileSafetyConfig {
        os_family: OsFamily::Darwin,
        ..linux.clone()
    };
    assert_eq!(write_approval_key(path, &macos), Some("ssh_config_write"));
    assert_eq!(write_approval_key(path, &linux), None);
}

/// `_hermes_exempt_homes`: `~/.hermes` is free of the rule for project folders only as the active home, or as the home
/// that the active profile is in.
#[test]
fn only_the_active_home_and_the_root_of_its_profile_are_exempt() {
    let home = Path::new("/home/testuser");
    let file = "/home/testuser/.hermes/foo";
    let reason = |hermes_home: &str| {
        protected_instruction_reason(file, &settings(home, PathBuf::from(hermes_home)))
    };
    assert_eq!(reason("/tmp/custom-hermes").as_deref(), Some(file));
    assert_eq!(reason("/home/testuser/.hermes/profiles/work"), None);
    assert_eq!(reason("/home/testuser/.hermes"), None);
}

/// `HERMES_WRITE_SAFE_ROOT=~/b:/srv/a:~/b:/srv/a`
#[test]
fn the_safe_roots_know_the_home_sign_and_come_once_and_in_order() {
    let cfg = FileSafetyConfig {
        safe_write_roots: ["~/b", "/srv/a", "~/b", "/srv/a"]
            .map(PathBuf::from)
            .to_vec(),
        ..test_user()
    };
    assert_eq!(
        get_write_denied_error("/tmp/x", "Write", false, &cfg).as_deref(),
        Some(
            "Write denied: '/tmp/x' is outside HERMES_WRITE_SAFE_ROOT (/home/testuser/b:/srv/a). Unset the variable or add this path's directory prefix."
        )
    );
    assert!(!is_write_denied("~/b/x", &cfg));
}

/// `_same_existing_file`: a second name of the settings file is the settings file.
#[test]
fn a_hard_link_to_the_settings_file_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let hermes_home = folder.path().join(".hermes");
    std::fs::create_dir(&hermes_home).unwrap();
    let config = hermes_home.join("config.yaml");
    std::fs::write(&config, "a: 1\n").unwrap();
    let link = folder.path().join("notes.yaml");
    std::fs::hard_link(&config, &link).unwrap();
    let other = folder.path().join("other.yaml");
    std::fs::write(&other, "a: 1\n").unwrap();

    let cfg = settings(folder.path(), hermes_home);
    let link = link.to_string_lossy();
    let refusal = check_sensitive_path(&link, &cfg).unwrap();
    let first_line = refusal.lines().next();
    assert_eq!(
        first_line,
        Some(format!("Refusing to write to Hermes config file: {link}").as_str())
    );
    assert_eq!(check_sensitive_path(&other.to_string_lossy(), &cfg), None);
}

/// `_check_approval_required_write`: the refusal names the file that a link leads to.
#[cfg(unix)]
#[test]
fn a_refused_write_through_a_link_names_the_real_file() {
    let folder = tempfile::tempdir().unwrap();
    let link = folder.path().join("keys");
    std::os::unix::fs::symlink("/home/testuser/.ssh/authorized_keys", &link).unwrap();
    let state = ApprovalState::new(false);
    let params = GuardParams {
        state: &state,
        config: &ApprovalConfig::default(),
        ctx: &ApprovalContext::interactive_cli("session"),
        env: &DetectionEnv::default(),
        prompter: None,
        smart_reviewer: None,
        blocked_scripts_hermes_home: None,
    };
    assert_eq!(
        check_approval_required_write(&[&link.to_string_lossy()], &test_user(), &params).as_deref(),
        Some(
            "Write denied: '/home/testuser/.ssh/authorized_keys' is a protected system/credential file."
        )
    );
}
