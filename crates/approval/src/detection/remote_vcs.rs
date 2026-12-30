//! Remote repository writes that require human approval in unattended contexts.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/remote_vcs.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

use indexmap::IndexSet;

use crate::detection::DetectionEnv;
use crate::detection::git_options::{GIT_ANCHORED_PUSH, GIT_PUSH_ARGS};
use crate::detection::parser_budget::with_parser_budget;
use crate::detection::patterns::{
    AsciiPrefilter, CMDPOS, LazyRe, SCAN_INCOMPLETE_DESCRIPTION, lower_preserving_flags,
};
use crate::detection::wrappers::hardline_detection_variants;

pub const GH_PR_MERGE_DESCRIPTION: &str = "gh pr merge (merges a pull request)";
pub const GH_API_WRITE_DESCRIPTION: &str =
    "gh api write (POST/PUT/PATCH/DELETE or GraphQL mutation)";
pub const GH_RELEASE_DESCRIPTION: &str = "gh release create/delete";
pub const GH_RELEASE_EDIT_DESCRIPTION: &str = "gh release edit (changes a published release)";
pub const GIT_PUSH_DEFAULT_BRANCH_DESCRIPTION: &str = "git push to main/master (default branch)";
pub const GIT_PUSH_ALL_DESCRIPTION: &str = "git push --all/--mirror (includes the default branch)";

static COMPILED: LazyLock<Vec<(LazyRe, &'static str)>> = LazyLock::new(|| {
    let cmdpos = CMDPOS.as_str();
    let gh = format!(r"{cmdpos}gh\b(?:\s++(?:-R|--repo)(?:\s++|=)[^\s;&|]++)*+\s++");
    let gh_opts = r"(?:\s++-[^\s;&|]++(?:\s++[^\s;&|-][^\s;&|]*+)?)*?\s++";
    let segment = r#"(?:[^;&|\n'"]|'[^']*'|"(?:[^"\\]|\\.)*")*?"#;
    let args = r##"(?:[^;&|\n'"#]|'[^']*'|"(?:[^"\\]|\\.)*")*?"##;
    let word_end = r"(?=[\s;&|)<>]|$)";
    let api_read_method = r#"(?:-X|--method)(?:\s++|=)?["']?(?:get|head)\b"#;
    let push_dry_run =
        format!(r"(?!{args}(?<!\s-o)(?<!--push-option)\s(?:--dry-run|-n){word_end})");
    let word = r##"(?:[^\s;&|<>()'"#]|'[^']*'|"(?:[^"\\]|\\.)*")++"##;
    let value_opt = r"(?:-o|--push-option|--repo|--receive-pack|--exec)";
    let redirect = format!(r"\s*+[0-9]*+(?:&>>?|>>?&?|<<?)\s*+{word}");
    let arg_word = format!(r"(?![0-9]*+[<>]){word}");
    let push_arg =
        format!(r"(?:{redirect}|\s++(?:{value_opt}\s++{word}|(?!{value_opt}\s){arg_word}))");
    let push_option =
        format!(r"(?:{redirect}|\s++(?:{value_opt}\s++{word}|(?!{value_opt}\s)(?=-){arg_word}))");
    let push_to_repo = format!(
        r"(?:(?:{push_option})*+\s++(?!-){arg_word}|(?:{push_arg})*?\s++--repo(?:=|\s++){word})"
    );
    let default_branch_refspec = format!(
        r#"\s++["']?\+?(?:[^\s:;&|<>'"]*+:)?(?:refs/heads/)?(?:main|master)["']?{word_end}"#
    );
    let git_anchored_push = GIT_ANCHORED_PUSH.as_str();
    let git_push_args = GIT_PUSH_ARGS.as_str();

    let raw: Vec<(String, &'static str)> = vec![
        (format!(r"{gh}pr{gh_opts}merge\b"), GH_PR_MERGE_DESCRIPTION),
        (
            format!(r"{gh}release{gh_opts}(?:create|delete)\b"),
            GH_RELEASE_DESCRIPTION,
        ),
        (
            format!(r"{gh}release{gh_opts}edit\b"),
            GH_RELEASE_EDIT_DESCRIPTION,
        ),
        (
            format!(
                r#"{gh}api\b{segment}\s["']?(?:-X|--method)(?:\s++|=)?["']?(?:post|put|patch|delete)\b"#
            ),
            GH_API_WRITE_DESCRIPTION,
        ),
        (
            format!(r"{gh}api\b[^;&|\n]*?\bgraphql\b[^\n]*?\bmutation\b"),
            GH_API_WRITE_DESCRIPTION,
        ),
        (
            format!(
                r#"{gh}api(?!{gh_opts}["']?graphql["']?{word_end})(?!{args}\s{api_read_method}){segment}\s(?:-[fF]|--field|--raw-field|--input)"#
            ),
            GH_API_WRITE_DESCRIPTION,
        ),
        (
            format!(
                r"{cmdpos}{git_anchored_push}{push_dry_run}{push_to_repo}(?:{push_arg})*?{default_branch_refspec}"
            ),
            GIT_PUSH_DEFAULT_BRANCH_DESCRIPTION,
        ),
        (
            format!(
                r#"{cmdpos}{git_anchored_push}{push_dry_run}{git_push_args}\s["']?--(?:all|mirror|branches)\b"#
            ),
            GIT_PUSH_ALL_DESCRIPTION,
        ),
    ];

    raw.into_iter()
        .map(|(pat, desc)| {
            let keywords: &'static [&'static str] = match desc {
                GH_PR_MERGE_DESCRIPTION => &["gh", "pr", "merge"],
                GH_RELEASE_DESCRIPTION => &["gh", "release"],
                GH_RELEASE_EDIT_DESCRIPTION => &["gh", "release", "edit"],
                GH_API_WRITE_DESCRIPTION => &["gh", "api"],
                GIT_PUSH_DEFAULT_BRANCH_DESCRIPTION | GIT_PUSH_ALL_DESCRIPTION => &["git", "push"],
                _ => &[],
            };
            (LazyRe::new(pat, AsciiPrefilter::All(keywords)), desc)
        })
        .collect()
});

/// Description of every remote repository write in `command`, in rule order.
#[must_use]
pub fn detect_remote_writes(command: &str, env: &DetectionEnv) -> Vec<&'static str> {
    let mut found: IndexSet<&'static str> = IndexSet::new();
    let res = with_parser_budget(command, || {
        hardline_detection_variants(command, env, None, &mut |variant| {
            let lowered = lower_preserving_flags(variant);
            for (rule, description) in COMPILED.iter() {
                if !found.contains(description) && rule.is_match(&lowered) {
                    found.insert(description);
                }
            }
            Ok(())
        })
    });
    if res.is_err() {
        found.insert(SCAN_INCOMPLETE_DESCRIPTION);
    }
    found.into_iter().collect()
}
