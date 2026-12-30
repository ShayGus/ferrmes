//! `hermes config set|unset` approval-policy invocation pattern.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/config_set.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

const HERMES_TOP_LEVEL_VALUE_FLAGS: &str = concat!(
    r"(?:--profile|-p|--config|--model|-m|--provider|--reasoning|--toolsets|-t",
    r"|--resume|-r|--skills|-s|--oneshot|-z|--usage-file|--in|--cpu-profile)"
);
const HERMES_PROFILE_OPTION: &str = r"(?:(?:-p|--profile)[ \t]+[^\s]++|--profile=[^\s]++)";
const SHELL_WORD: &str = r#"(?:[^\s'"]++|'[^']*+'|"[^"]*+")*+"#;

pub(crate) static HERMES_CONFIG_SET_APPROVAL_POLICY: LazyLock<String> = LazyLock::new(|| {
    format!(
        concat!(
            r"(?>(?:\w++={word}[ \t]+)*)",
            r"(?:(?:(?:[a-z]:)?[^\s:]*?/)?(?:ai\.)?hermes(?:\.exe)?\b",
            r"|(?:(?:[a-z]:)?[^\s:]*?/)?python[0-9.]*(?:\.exe)?\b[ \t]+(?:-[^\s]+[ \t]+)*?-m[ \t]*hermes_cli\.main\b)",
            r"(?>(?:[ \t]+(?:{top_flags}[ \t]+[^\s]++|--?[\w-]++(?:=[^\s]++)?))*)",
            r"[ \t]+config(?>(?:[ \t]+{prof})*)",
            r"[ \t]+(?:set|unset)\b[ \t]*",
            r"(?>(?:(?:{prof}|--?[\w-]++)[ \t]+)*)",
            r#"["\']?(?:approvals(?:\.[\w.-]++)*|command_allowlist)\b"#,
        ),
        word = SHELL_WORD,
        top_flags = HERMES_TOP_LEVEL_VALUE_FLAGS,
        prof = HERMES_PROFILE_OPTION,
    )
});
