//! Pure dangerous-command and hardline detection engine.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/` (MIT, see `test-kit/HERMES-LICENSE`).

pub mod ansi_c;
pub mod applescript;
pub mod config_set;
pub mod deny_projection;
pub mod env_split;
pub mod fetch_exec;
pub mod git_options;
pub mod grep_spans;
pub mod hermes_store;
pub mod home_fold;
pub mod lifecycle;
pub mod parser_budget;
pub mod patterns;
pub mod pipe_launchers;
pub mod quoted_args;
pub mod quoted_newlines;
pub mod remote_power;
pub mod remote_vcs;
pub mod runtime_protection;
pub mod shell_heredoc;
pub mod shell_tokens;
pub mod sudo_stdin;
pub mod variation_selectors;
pub mod windows_hardline;
pub mod wmic;
pub mod wrappers;

use std::path::PathBuf;

use crate::detection::home_fold::HomeFoldContext;
use crate::detection::runtime_protection::RuntimeProtectionConfig;
use crate::homes;
use crate::python_path::{process_home, realpath};

/// Operating-system family governing case-folding and Windows path semantics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OsFamily {
    #[default]
    Linux,
    Darwin,
    Windows,
}

impl OsFamily {
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Darwin
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Linux
        }
    }

    #[must_use]
    pub const fn is_case_insensitive_fs(self) -> bool {
        matches!(self, Self::Darwin | Self::Windows)
    }
}

/// Environment snapshot passed to pure command detectors (no hidden global state needed in tests).
#[derive(Clone, Debug)]
pub struct DetectionEnv {
    pub home_fold: HomeFoldContext,
    pub runtime_protection: RuntimeProtectionConfig,
    pub temp_dir: PathBuf,
    pub current_profile: Option<String>,
    pub host_interpreter_name: String,
    pub sudo_password_configured: bool,
    pub os_family: OsFamily,
}

impl Default for DetectionEnv {
    fn default() -> Self {
        Self {
            home_fold: HomeFoldContext::default(),
            runtime_protection: RuntimeProtectionConfig::default(),
            temp_dir: std::env::temp_dir(),
            current_profile: None,
            host_interpreter_name: String::new(),
            sudo_password_configured: false,
            os_family: OsFamily::current(),
        }
    }
}

impl DetectionEnv {
    /// Build a detection environment from the current OS process variables and paths.
    #[must_use]
    pub fn from_process() -> Self {
        let os_family = OsFamily::current();
        let cwd = homes::process_cwd();
        let env_home = std::env::var("HOME").unwrap_or_default();
        let env_userprofile = std::env::var("USERPROFILE").unwrap_or_default();
        let env_local_appdata = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let env_appdata = std::env::var("APPDATA").unwrap_or_default();
        let user_home = process_home();
        let hermes_home = homes::hermes_home();
        let user_homes = vec![user_home.clone(), realpath(&user_home, &cwd, os_family)];
        let hermes_homes = vec![hermes_home.clone(), realpath(&hermes_home, &cwd, os_family)];
        let sudo_password_configured = std::env::var("SUDO_PASSWORD").is_ok_and(|v| !v.is_empty());

        Self {
            home_fold: HomeFoldContext {
                user_homes,
                hermes_homes,
                env_home,
                env_local_appdata,
                env_appdata,
                env_userprofile,
                os_family,
            },
            runtime_protection: RuntimeProtectionConfig::from_process(),
            temp_dir: std::env::temp_dir(),
            current_profile: std::env::var("HERMES_PROFILE")
                .ok()
                .filter(|s| !s.is_empty()),
            host_interpreter_name: std::env::current_exe()
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
                .unwrap_or_default(),
            sudo_password_configured,
            os_family,
        }
    }
}

pub use applescript::{OSASCRIPT_OPAQUE_DESCRIPTION, OSASCRIPT_RISKY_DESCRIPTION};
pub use patterns::{
    CONTENT_RULE_DESCRIPTIONS, CREDENTIAL_UPLOAD_DESCRIPTION, DEV_TCP_REDIRECT_DESCRIPTION,
    DOWNLOAD_THEN_RUN_DESCRIPTION, FALLBACK_MATCH_SUFFIX, GATEWAY_LIFECYCLE_SPLICE_DESCRIPTION,
    INVISIBLE_UNICODE_DESCRIPTION, MALFORMED_EXEC_DESCRIPTION, PARSER_LIMIT_DESCRIPTION,
    PIPE_REMOTE_TO_SHELL_DESCRIPTION, PS_PIPE_ALIAS_DESCRIPTION, SCAN_INCOMPLETE_DESCRIPTION,
    SHELL_RC_FILES, SMART_MANUAL_ONLY_DESCRIPTIONS, SSH_REMOTE_POWER_DESCRIPTION,
    WMIC_SHADOW_DELETE_DESCRIPTION, approval_key_aliases, detect_content_rule_keys,
    detect_dangerous_command, detect_hardline_command, hardline_scan_incomplete,
    normalize_command_for_detection,
};
pub use remote_vcs::{
    GH_API_WRITE_DESCRIPTION, GH_PR_MERGE_DESCRIPTION, GH_RELEASE_DESCRIPTION,
    GH_RELEASE_EDIT_DESCRIPTION, GIT_PUSH_ALL_DESCRIPTION, GIT_PUSH_DEFAULT_BRANCH_DESCRIPTION,
    detect_remote_writes,
};
pub use sudo_stdin::{SUDO_STDIN_DESCRIPTION, check_sudo_stdin_guard};
