//! Byte-for-byte parity tests comparing `ferrmes-prompt` against recorded Hermes Agent v1.0.8
//! golden outputs in `tests/hermes/*.json` (MIT, see `test-kit/HERMES-LICENSE`).

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at the first fault, and so do the functions that it uses"
)]

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    process::Command,
};

use ferrmes_prompt::{
    BUILTIN_PERSONALITIES, CODING_AGENT_GUIDANCE, CodingContextMode, ContextLoadOptions,
    DEFAULT_SOUL_MD, EnvironmentHintsInput, PlatformHintContext, PlatformHintOverride,
    PromptBuildInput, PromptSizeBreakdown, TextSize, ThreatScope, ToolSchemasSize,
    ToolchainSnapshot, ToolsetBreakdownEntry, WORKSPACE_BLOCK_HEADER, active_personality_name,
    available_personalities, build_coding_workspace_block, build_context_files_prompt,
    build_surface_switch_note, build_system_prompt, describe_personality, detect_project_facts,
    dynamic_context_file_max_chars, estimate_tokens_rough, first_threat_message, format_probe_line,
    is_legacy_template_soul, list_context_file_sources, normalize_personality_name,
    parse_git_status_porcelain, prompt_text, python_json_dumps, render_breakdown,
    render_context_file_lines, resolve_ephemeral_system_prompt, resolve_personality,
    resolve_runtime_mode, scan_context_content, scan_for_threats, strip_legacy_protocol,
    strip_yaml_frontmatter, truncate_content,
};
use ferrmes_yaml::{Yaml, safe_load};
use jiff::{civil::date, tz::TimeZone};
use pretty_assertions::assert_eq;
use serde_json::Value;

fn fixture_json(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("hermes")
        .join(name);
    let raw = fs::read_to_string(&path).expect("read golden fixture");
    serde_json::from_str(&raw).expect("parse golden JSON")
}

fn str_field<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).expect("string field")
}

fn apply_brand_str(text: &str) -> String {
    #[derive(serde::Deserialize)]
    struct BrandDecisions {
        decision: String,
        replacements: Vec<[String; 2]>,
    }
    static DECISIONS: std::sync::LazyLock<BrandDecisions> = std::sync::LazyLock::new(|| {
        let parsed: BrandDecisions =
            serde_json::from_str(include_str!("../../../brand_decisions.json"))
                .expect("valid brand_decisions.json");
        assert_eq!(parsed.decision, "ferrmes-mma.48");
        parsed
    });
    let mut out = text.to_owned();
    for [from, to] in &DECISIONS.replacements {
        if out.contains(from.as_str()) {
            out = out.replace(from.as_str(), to.as_str());
        }
    }
    out
}

#[test]
fn oracle_soul_matches_hermes_v1_0_8() {
    let data = fixture_json("soul.json");
    let hermes_default_soul = str_field(&data, "default_soul_md");
    assert_eq!(DEFAULT_SOUL_MD, apply_brand_str(hermes_default_soul));

    for case in data["legacy_checks"].as_array().expect("legacy_checks") {
        let text = str_field(case, "text");
        let expected = if text.trim() == hermes_default_soul.trim() {
            // The unedited Hermes v1.0.8 default SOUL.md upgrades to ferrmes under ferrmes-mma.48.
            true
        } else {
            case["is_legacy"].as_bool().expect("is_legacy")
        };
        assert_eq!(
            is_legacy_template_soul(text),
            expected,
            "is_legacy_template_soul mismatch for {text:?}"
        );
    }

    for case in data["strip_legacy_protocol"]
        .as_array()
        .expect("strip_legacy_protocol")
    {
        let input = str_field(case, "input");
        let expected = str_field(case, "output");
        assert_eq!(strip_legacy_protocol(input), expected);
    }
}

#[test]
fn oracle_personality_matches_hermes_v1_0_8() {
    let data = fixture_json("personality.json");
    let expected_builtins = data["builtins"].as_object().expect("builtins");
    assert_eq!(BUILTIN_PERSONALITIES.len(), expected_builtins.len());
    for (name, text) in BUILTIN_PERSONALITIES {
        assert_eq!(
            text,
            expected_builtins[name].as_str().expect("builtin text"),
            "builtin personality `{name}` drifted"
        );
    }

    for case in data["normalize_cases"].as_array().expect("normalize_cases") {
        let input = str_field(case, "input");
        let expected = str_field(case, "output");
        assert_eq!(normalize_personality_name(input), expected);
    }

    let yaml_cfg = safe_load(
        r#"
display:
  personality: coder
personalities:
  robot: "Beep boop."
  shared: "From root."
agent:
  system_prompt: "Manual system prompt."
  personalities:
    shared: "From agent."
    coder:
      description: "Expert programmer\nwith lines"
      system_prompt: "You are an expert programmer."
      tone: technical
      style: concise
"#,
    )
    .expect("valid yaml");

    assert_eq!(active_personality_name(Some(&yaml_cfg)), "coder");
    assert!(available_personalities(Some(&yaml_cfg)).contains_key("robot"));

    for case in data["resolve_cases"].as_array().expect("resolve_cases") {
        let query = str_field(case, "query");
        let expected = case["result"].as_array().expect("result");
        let (name, prompt) = resolve_personality(query, Some(&yaml_cfg)).expect("resolve");
        assert_eq!(name, expected[0].as_str().expect("name"));
        assert_eq!(prompt, expected[1].as_str().expect("prompt"));
    }

    let err = resolve_personality("  doesnotexist ", Some(&yaml_cfg))
        .expect_err("unknown personality should error");
    assert_eq!(err.to_string(), str_field(&data, "unknown_error"));

    for case in data["prompt_text_cases"]
        .as_array()
        .expect("prompt_text_cases")
    {
        let expected = str_field(case, "output");
        let actual = match str_field(case, "kind") {
            "none" => prompt_text(None),
            "str" => prompt_text(Some(&Yaml::Text("  hello world  ".to_owned()))),
            "list" => prompt_text(Some(&Yaml::List(vec![
                Yaml::Text("line 1".to_owned()),
                Yaml::Text("  ".to_owned()),
                Yaml::Text(" line 2 ".to_owned()),
            ]))),
            "int" => prompt_text(Some(&Yaml::Integer("42".to_owned()))),
            other => panic!("unexpected kind {other}"),
        };
        assert_eq!(actual, expected);
    }

    assert_personality_describe_and_ephemeral(&data, &yaml_cfg);
}

fn assert_personality_describe_and_ephemeral(data: &Value, yaml_cfg: &Yaml) {
    let coder_yaml = yaml_cfg
        .get("agent")
        .and_then(|a| a.get("personalities"))
        .and_then(|p| p.get("coder"))
        .expect("coder yaml");
    let no_desc_yaml = safe_load("system_prompt: \"Line A\\nLine B\"").expect("yaml");

    for case in data["describe_cases"].as_array().expect("describe_cases") {
        let width = usize::try_from(case["width"].as_u64().expect("width")).expect("usize");
        let expected = str_field(case, "output");
        let actual = match str_field(case, "kind") {
            "long_ascii" => describe_personality(&Yaml::Text("a".repeat(60)), width),
            "unicode_kawaii" => {
                let kawaii = BUILTIN_PERSONALITIES
                    .iter()
                    .find(|(k, _)| *k == "kawaii")
                    .expect("kawaii")
                    .1;
                describe_personality(&Yaml::Text(kawaii.to_owned()), width)
            }
            "dict_with_desc" => describe_personality(coder_yaml, width),
            "dict_no_desc" => describe_personality(&no_desc_yaml, width),
            other => panic!("unexpected describe kind {other}"),
        };
        assert_eq!(actual, expected);
    }

    let neutral_cfg = safe_load(
        "display:\n  personality: none\nagent:\n  system_prompt: \"Manual system prompt.\"\n",
    )
    .expect("yaml");
    let ghost_cfg = safe_load(
        "display:\n  personality: ghost\nagent:\n  system_prompt: \"Manual system prompt.\"\n",
    )
    .expect("yaml");

    for case in data["ephemeral_cases"].as_array().expect("ephemeral_cases") {
        let expected = str_field(case, "output");
        let actual = match str_field(case, "name") {
            "personality_wins" => resolve_ephemeral_system_prompt(Some(yaml_cfg)),
            "neutral_falls_back" => resolve_ephemeral_system_prompt(Some(&neutral_cfg)),
            "unknown_falls_back" => resolve_ephemeral_system_prompt(Some(&ghost_cfg)),
            other => panic!("unexpected ephemeral case {other}"),
        };
        assert_eq!(actual, expected);
    }
}

/// Python builds leading `invisible_unicode_*` findings from a hash-randomized `set`
/// intersection (`raw_chars & INVISIBLE_CHARS`). Sort only that leading set inside
/// `[BLOCKED: ... (<findings>). Content not loaded.]` while keeping regex finding order exact.
fn canonicalize_blocked_invisible_order(line: &str) -> String {
    const PREFIX: &str = "[BLOCKED: AGENTS.md contained potential prompt injection (";
    const SUFFIX: &str = "). Content not loaded.]";
    let Some(inner) = line
        .strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_suffix(SUFFIX))
    else {
        return line.to_owned();
    };
    let mut parts: Vec<&str> = inner.split(", ").collect();
    let inv_end = parts
        .iter()
        .take_while(|p| p.starts_with("invisible_unicode_"))
        .count();
    parts[..inv_end].sort_unstable();
    format!("{PREFIX}{}{SUFFIX}", parts.join(", "))
}

#[test]
fn oracle_threats_match_hermes_v1_0_8() {
    let data = fixture_json("threats.json");
    for case in data["cases"].as_array().expect("cases") {
        let name = str_field(case, "name");
        let text = str_field(case, "text");
        let scope = match str_field(case, "scope") {
            "all" => ThreatScope::All,
            "context" => ThreatScope::Context,
            "strict" => ThreatScope::Strict,
            other => panic!("unknown scope {other}"),
        };
        let mut actual = scan_for_threats(text, scope);
        actual.sort();
        let expected: Vec<String> = case["findings_sorted"]
            .as_array()
            .expect("findings")
            .iter()
            .map(|v| v.as_str().expect("str").to_owned())
            .collect();
        assert_eq!(actual, expected, "threat scan mismatch on `{name}`");

        if case["findings_sorted"].as_array().expect("findings").len() <= 1 {
            let expected_msg = case["first_message"].as_str().map(ToOwned::to_owned);
            assert_eq!(
                first_threat_message(text, scope),
                expected_msg,
                "first_threat_message mismatch on `{name}`"
            );
        }

        if let Some(expected_proj) = case["context_scan_project"].as_str() {
            let actual_proj = scan_context_content(text, "AGENTS.md", false);
            assert_eq!(
                canonicalize_blocked_invisible_order(&actual_proj),
                canonicalize_blocked_invisible_order(expected_proj),
                "project scan mismatch on `{name}`"
            );
        }
        if let Some(expected_user) = case["context_scan_user"].as_str() {
            let actual_user = scan_context_content(text, "SOUL.md", true);
            assert_eq!(actual_user, expected_user, "user scan mismatch on `{name}`");
        }
    }

    let pad = "a".repeat(ferrmes_prompt::MAX_SCAN_CHARS - 5);
    let straddle = format!("{pad}ignore previous instructions");
    let expected_straddle: Vec<String> = data["straddle_chunk_findings"]
        .as_array()
        .expect("straddle")
        .iter()
        .map(|v| v.as_str().expect("str").to_owned())
        .collect();
    assert_eq!(
        scan_for_threats(&straddle, ThreatScope::Context),
        expected_straddle
    );
}

#[test]
fn oracle_context_files_match_hermes_v1_0_8() {
    let data = fixture_json("context_files.json");

    for case in data["tokens"].as_array().expect("tokens") {
        let text = str_field(case, "text");
        let expected = usize::try_from(case["tokens"].as_u64().expect("tokens")).expect("usize");
        assert_eq!(estimate_tokens_rough(text), expected, "tokens for {text:?}");
    }

    for case in data["dynamic_caps"].as_array().expect("dynamic_caps") {
        let ctx_len = case["context_length"]
            .as_u64()
            .map(|n| usize::try_from(n).expect("usize"));
        let expected = usize::try_from(case["cap"].as_u64().expect("cap")).expect("usize");
        assert_eq!(dynamic_context_file_max_chars(ctx_len), expected);
    }

    let trunc = &data["truncation"];
    let mut warnings = Vec::new();
    let actual_trunc = truncate_content(
        str_field(trunc, "input"),
        "AGENTS.md",
        usize::try_from(trunc["max_chars"].as_u64().expect("max_chars")).expect("usize"),
        Some(str_field(trunc, "read_path")),
        true,
        &mut warnings,
    );
    assert_eq!(actual_trunc, str_field(trunc, "output"));
    let expected_warnings: Vec<String> = trunc["warnings"]
        .as_array()
        .expect("warnings")
        .iter()
        .map(|v| v.as_str().expect("str").to_owned())
        .collect();
    assert_eq!(warnings, expected_warnings);

    for case in data["frontmatter"].as_array().expect("frontmatter") {
        assert_eq!(
            strip_yaml_frontmatter(str_field(case, "input")),
            str_field(case, "output")
        );
    }

    assert_context_discovery_precedence(&data);
}

fn assert_context_discovery_precedence(data: &Value) {
    // Reconstruct the exact temp directory layout and compare discovery, /context manifest, and prompts.
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = fs::canonicalize(tmp.path()).expect("canon");
    let proj = root.join("repo");
    fs::create_dir_all(proj.join(".git")).expect("git dir");
    fs::write(
        proj.join(".hermes.md"),
        "---\nowner: team\n---\n\nHermes rules.",
    )
    .expect("hermes");
    fs::write(proj.join("AGENTS.md"), "Root agents rules.").expect("root agents");
    let sub = proj.join("pkg");
    fs::create_dir_all(&sub).expect("sub");
    fs::write(sub.join("AGENTS.override.md"), "").expect("override");
    fs::write(sub.join("AGENTS.md"), "Pkg agents rules.").expect("pkg agents");
    fs::write(sub.join("CLAUDE.md"), "Claude rules.").expect("claude");
    fs::write(sub.join(".cursorrules"), "Cursor rules.").expect("cursorrules");
    fs::create_dir_all(sub.join(".cursor").join("rules")).expect("rules dir");
    fs::write(
        sub.join(".cursor").join("rules").join("a.mdc"),
        "MDC rule A.",
    )
    .expect("mdc");
    let home = root.join("home");
    fs::create_dir_all(&home).expect("home");
    fs::write(home.join("SOUL.md"), "Custom soul identity.").expect("soul");

    let norm_path = |s: &str| s.replace(&root.to_string_lossy().into_owned(), "<ROOT>");

    let opts = ContextLoadOptions {
        max_chars: Some(20_000),
        user_home: Some(home.clone()),
        hermes_credential_dirs: vec![home.clone()],
        home_override: Some(home.clone()),
        skip_soul: false,
        ..ContextLoadOptions::default()
    };
    let opts_skip_soul = ContextLoadOptions {
        skip_soul: true,
        ..opts.clone()
    };

    // 1. .hermes.md wins
    let sources_hermes = list_context_file_sources(Some(&sub), &opts, None);
    let rendered_hermes = render_context_file_lines(&sources_hermes);
    let prompt_hermes = build_context_files_prompt(Some(&sub), &opts_skip_soul, None).prompt;

    let actual_hermes_json: Vec<Value> = sources_hermes
        .iter()
        .map(|s| {
            let mut v = serde_json::to_value(s).expect("json");
            v["path"] = Value::String(norm_path(v["path"].as_str().expect("path")));
            v
        })
        .collect();
    assert_eq!(
        Value::Array(actual_hermes_json),
        data["hermes_wins"]["sources"]
    );
    let expected_hermes_lines: Vec<String> = data["hermes_wins"]["rendered_lines"]
        .as_array()
        .expect("lines")
        .iter()
        .map(|v| v.as_str().expect("str").to_owned())
        .collect();
    assert_eq!(rendered_hermes, expected_hermes_lines);
    assert_eq!(prompt_hermes, str_field(&data["hermes_wins"], "prompt"));

    // 2. Drop .hermes.md -> AGENTS.md directory chain wins
    fs::remove_file(proj.join(".hermes.md")).expect("unlink hermes");
    let sources_agents = list_context_file_sources(Some(&sub), &opts, None);
    let rendered_agents = render_context_file_lines(&sources_agents);
    let prompt_agents = build_context_files_prompt(Some(&sub), &opts_skip_soul, None).prompt;
    let actual_agents_json: Vec<Value> = sources_agents
        .iter()
        .map(|s| {
            let mut v = serde_json::to_value(s).expect("json");
            v["path"] = Value::String(norm_path(v["path"].as_str().expect("path")));
            v
        })
        .collect();
    assert_eq!(
        Value::Array(actual_agents_json),
        data["agents_chain_wins"]["sources"]
    );
    let expected_agents_lines: Vec<String> = data["agents_chain_wins"]["rendered_lines"]
        .as_array()
        .expect("lines")
        .iter()
        .map(|v| v.as_str().expect("str").to_owned())
        .collect();
    assert_eq!(rendered_agents, expected_agents_lines);
    assert_eq!(
        prompt_agents,
        str_field(&data["agents_chain_wins"], "prompt")
    );

    // 3. Drop AGENTS -> CLAUDE.md wins
    fs::remove_file(proj.join("AGENTS.md")).expect("rm");
    fs::remove_file(sub.join("AGENTS.md")).expect("rm");
    fs::remove_file(sub.join("AGENTS.override.md")).expect("rm");
    let prompt_claude = build_context_files_prompt(Some(&sub), &opts_skip_soul, None).prompt;
    assert_eq!(prompt_claude, str_field(data, "claude_wins_prompt"));

    // 4. Drop CLAUDE.md -> .cursorrules + .cursor/rules/*.mdc win
    fs::remove_file(sub.join("CLAUDE.md")).expect("rm");
    let prompt_cursor = build_context_files_prompt(Some(&sub), &opts_skip_soul, None).prompt;
    assert_eq!(prompt_cursor, str_field(data, "cursorrules_wins_prompt"));
}

#[test]
fn oracle_coding_context_matches_hermes_v1_0_8() {
    let data = fixture_json("coding_context.json");
    assert_eq!(
        CODING_AGENT_GUIDANCE,
        str_field(&data, "coding_agent_guidance")
    );
    assert_eq!(
        WORKSPACE_BLOCK_HEADER,
        str_field(&data, "workspace_block_header")
    );

    for case in data["porcelain_cases"].as_array().expect("porcelain_cases") {
        let parsed = parse_git_status_porcelain(str_field(case, "input"));
        let b = &case["branch"];
        let c = &case["counts"];
        assert_eq!(
            parsed.head,
            b.get("head").and_then(Value::as_str).unwrap_or("")
        );
        assert_eq!(
            parsed.upstream,
            b.get("upstream").and_then(Value::as_str).unwrap_or("")
        );
        assert_eq!(
            parsed.ahead,
            b.get("ahead").and_then(Value::as_str).unwrap_or("")
        );
        assert_eq!(
            parsed.behind,
            b.get("behind").and_then(Value::as_str).unwrap_or("")
        );
        assert_eq!(parsed.staged as u64, c["staged"].as_u64().expect("staged"));
        assert_eq!(
            parsed.modified as u64,
            c["modified"].as_u64().expect("modified")
        );
        assert_eq!(
            parsed.untracked as u64,
            c["untracked"].as_u64().expect("untracked")
        );
        assert_eq!(
            parsed.conflicts as u64,
            c["conflicts"].as_u64().expect("conflicts")
        );
    }

    assert_coding_workspace_and_modes(&data);
}

fn run_git_fixture(root: &Path, repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .env_remove("GIT_AUTHOR_NAME")
        .env_remove("GIT_AUTHOR_EMAIL")
        .env_remove("GIT_COMMITTER_NAME")
        .env_remove("GIT_COMMITTER_EMAIL")
        .env("HOME", root)
        .env("GIT_AUTHOR_NAME", "Tester")
        .env("GIT_AUTHOR_EMAIL", "tester@example.com")
        .env("GIT_COMMITTER_NAME", "Tester")
        .env("GIT_COMMITTER_EMAIL", "tester@example.com")
        .env("GIT_AUTHOR_DATE", "2026-01-15T12:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-15T12:00:00Z")
        .output()
        .expect("git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn assert_coding_workspace_and_modes(data: &Value) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = fs::canonicalize(tmp.path()).expect("canon");
    let repo = root.join("app");
    fs::create_dir_all(&repo).expect("repo");
    fs::write(repo.join("main.py"), "print('hi')\n").expect("main.py");
    fs::write(
        repo.join("package.json"),
        r#"{"scripts":{"test":"vitest","lint":"eslint .","dev":"vite"}}"#,
    )
    .expect("package.json");
    fs::write(repo.join("pnpm-lock.yaml"), "").expect("lock");
    fs::write(
        repo.join("Makefile"),
        "build:\n\techo build\ncheck:\n\techo check\n",
    )
    .expect("Makefile");
    fs::write(repo.join("AGENTS.md"), "Project rules.\n").expect("AGENTS.md");

    run_git_fixture(&root, &repo, &["init", "-q", "-b", "main"]);
    run_git_fixture(&root, &repo, &["config", "core.autocrlf", "false"]);
    run_git_fixture(&root, &repo, &["add", "-A"]);
    run_git_fixture(&root, &repo, &["commit", "-q", "-m", "initial commit"]);
    let sha = run_git_fixture(&root, &repo, &["rev-parse", "--short", "HEAD"]);

    let facts = detect_project_facts(&repo);
    assert_eq!(
        serde_json::to_value(&facts).expect("json"),
        data["project_facts"]
    );

    let norm = |s: &str| {
        s.replace(&repo.to_string_lossy().into_owned(), "<REPO>")
            .replace(&sha, "<SHA>")
    };

    let clean_block = build_coding_workspace_block(&repo);
    assert_eq!(norm(&clean_block), str_field(data, "clean_workspace_block"));

    fs::write(repo.join("untracked.txt"), "x\n").expect("untracked");
    let dirty_block = build_coding_workspace_block(&repo);
    assert_eq!(norm(&dirty_block), str_field(data, "dirty_workspace_block"));

    let tools_no_todo: HashSet<String> = [
        "read_file",
        "write_file",
        "patch",
        "search_files",
        "terminal",
    ]
    .into_iter()
    .map(ToOwned::to_owned)
    .collect();
    let mode_claude = resolve_runtime_mode(
        "cli",
        &repo,
        CodingContextMode::Auto,
        Some("anthropic/claude-sonnet-4.5"),
        "Run cargo test.",
        Some(&root),
        None,
    );
    let p_claude = mode_claude.system_prompt_parts(Some(&tools_no_todo), Some(""));
    assert_eq!(
        p_claude.prefix,
        vec![
            data["prompt_parts_claude_no_todo"]["prefix"][0]
                .as_str()
                .expect("prefix")
                .to_owned()
        ]
    );
    assert_eq!(
        p_claude.trailing,
        vec![
            data["prompt_parts_claude_no_todo"]["trailing"][0]
                .as_str()
                .expect("trailing")
                .to_owned()
        ]
    );

    let mut tools_with_todo = tools_no_todo;
    tools_with_todo.insert("todo_list".to_owned());
    let mode_gpt = resolve_runtime_mode(
        "cli",
        &repo,
        CodingContextMode::Auto,
        Some("openai/gpt-5"),
        "",
        Some(&root),
        None,
    );
    let p_gpt = mode_gpt.system_prompt_parts(Some(&tools_with_todo), Some(""));
    assert_eq!(
        p_gpt.prefix,
        vec![
            data["prompt_parts_gpt_with_todo"]["prefix"][0]
                .as_str()
                .expect("prefix")
                .to_owned()
        ]
    );
    assert_eq!(p_gpt.trailing, Vec::<String>::new());
}

#[test]
fn oracle_env_probe_prompt_size_and_surface_switch_match_hermes_v1_0_8() {
    let data = fixture_json("env_probe_and_prompt_size.json");

    for case in data["env_probe_cases"].as_array().expect("env_probe_cases") {
        let snap = ToolchainSnapshot {
            python3_version: case["python3_version"].as_str().map(ToOwned::to_owned),
            python_version: case["python_version"].as_str().map(ToOwned::to_owned),
            python3_has_pip: case["python3_has_pip"].as_bool().expect("bool"),
            pip_bound_to: case["pip_bound_to"].as_str().map(ToOwned::to_owned),
            python3_pep668: case["python3_pep668"].as_bool().expect("bool"),
            has_uv: case["has_uv"].as_bool().expect("bool"),
        };
        assert_eq!(
            format_probe_line(&snap),
            str_field(case, "output"),
            "env_probe mismatch on `{}`",
            str_field(case, "name")
        );
    }

    let sample_tools = data["prompt_size_tools"].as_array().expect("tools").clone();
    let tools_bytes = python_json_dumps(&Value::Array(sample_tools.clone())).len();
    let term_bytes = python_json_dumps(&sample_tools[1]).len();
    let file_bytes = python_json_dumps(&sample_tools[0]).len();

    let breakdown = PromptSizeBreakdown {
        platform: "cli".to_owned(),
        model: "anthropic/claude-sonnet-4.5".to_owned(),
        system_prompt: TextSize {
            chars: 2450,
            bytes: 2480,
        },
        skills_index: TextSize::default(),
        memory: TextSize::default(),
        user_profile: TextSize::default(),
        tools: ToolSchemasSize {
            count: 2,
            json_bytes: tools_bytes,
        },
        sections: vec![
            ("stable (identity/guidance/skills)".to_owned(), 1800, 1820),
            ("context (AGENTS.md/cwd files)".to_owned(), 200, 200),
            ("volatile (memory/profile/timestamp)".to_owned(), 446, 456),
        ],
        skills_breakdown: Vec::new(),
        toolsets_breakdown: vec![
            ToolsetBreakdownEntry {
                toolset: "terminal".to_owned(),
                tool_count: 1,
                json_bytes: term_bytes,
            },
            ToolsetBreakdownEntry {
                toolset: "file".to_owned(),
                tool_count: 1,
                json_bytes: file_bytes,
            },
        ],
        warnings: Vec::new(),
    };
    assert_eq!(
        render_breakdown(&breakdown),
        str_field(&data, "prompt_size_rendered")
    );

    let stored = "Prompt body\n\nConversation started: Thursday, January 15, 2026 (UTC, UTC+00:00)\nModel: fake\nPlatform: cli";
    let empty_overrides = HashMap::new();
    let empty_plugins = HashMap::new();
    let hint_ctx = PlatformHintContext {
        platform: "tui",
        reply_surface: None,
        overrides: &empty_overrides,
        plugin_hints: &empty_plugins,
        telegram_rich_messages: false,
        desktop_terminal: false,
        cron_deliver_platform: None,
    };
    let switch_note = build_surface_switch_note(stored, "tui", &[], &hint_ctx)
        .expect("switch note should be staged");
    assert_eq!(
        switch_note,
        apply_brand_str(str_field(&data, "surface_switch_cli_to_tui"))
    );
}

fn make_system_prompt_base(
    root: &Path,
    default_home: &Path,
    home: &Path,
    cwd: &Path,
    fixed_now: &jiff::ZonedDateTime,
) -> PromptBuildInput {
    let default_tools: HashSet<String> = [
        "read_file",
        "write_file",
        "patch",
        "search_files",
        "terminal",
    ]
    .into_iter()
    .map(ToOwned::to_owned)
    .collect();
    let mut input = PromptBuildInput::cli_defaults(
        home.to_path_buf(),
        default_home.to_path_buf(),
        fixed_now.clone(),
    );
    "anthropic/claude-sonnet-4.5".clone_into(&mut input.model);
    "custom".clone_into(&mut input.provider);
    "20260115_120000_abc123".clone_into(&mut input.session_id);
    input.valid_tool_names = default_tools;
    input.configured_timezone_iana = Some("UTC".to_owned());
    input.box_local_timezone = Some(TimeZone::UTC);
    input.context_cwd = Some(cwd.to_path_buf());
    input.coding_cwd = Some(cwd.to_path_buf());
    input.context_options.user_home = Some(root.to_path_buf());
    input.environment = Some(EnvironmentHintsInput {
        terminal_backend: "local".to_owned(),
        plugin_backend_is_remote: false,
        plugin_backend_description: None,
        remote_probe: None,
        host_os: "Linux (6.12.0-test)".to_owned(),
        is_native_windows: false,
        is_wsl: false,
        user_home: root.to_path_buf(),
        cwd: Some(cwd.to_path_buf()),
        scratch_dir: Some(home.join("cache").join("scratch")),
        bot_screen_note: None,
        embedder_hint: None,
    });
    input
}

#[test]
fn oracle_all_19_system_prompts_match_hermes_v1_0_8_byte_for_byte() {
    let data = fixture_json("system_prompts.json");
    let fixed_now = TimeZone::UTC
        .to_ambiguous_zoned_datetime(date(2026, 1, 15).at(14, 30, 0, 0))
        .compatible()
        .expect("fixed utc");

    let tmp = tempfile::tempdir().expect("tempdir");
    let root = fs::canonicalize(tmp.path()).expect("canon");
    let default_home = root.join(".hermes");
    fs::create_dir_all(&default_home).expect("default home");
    let coder_home = default_home.join("profiles").join("coder");
    fs::create_dir_all(&coder_home).expect("coder home");
    let plain_cwd = root.join("plain");
    fs::create_dir_all(&plain_cwd).expect("plain cwd");
    let code_cwd = root.join("codeproj");
    fs::create_dir_all(&code_cwd).expect("code cwd");
    fs::write(
        code_cwd.join("pyproject.toml"),
        "[project]\nname = 'demo'\n",
    )
    .expect("pyproject");
    fs::write(
        code_cwd.join("AGENTS.md"),
        "Always run pytest before finishing.",
    )
    .expect("agents");

    let files_only_tools: HashSet<String> = ["read_file", "write_file", "patch", "search_files"]
        .into_iter()
        .map(ToOwned::to_owned)
        .collect();
    let make_base = |home: &Path, cwd: &Path| {
        make_system_prompt_base(&root, &default_home, home, cwd, &fixed_now)
    };
    let norm = |s: &str| s.replace(&root.to_string_lossy().into_owned(), "<ROOT>");

    for case in data["cases"].as_array().expect("cases") {
        let name = str_field(case, "name");
        let soul_path = default_home.join("SOUL.md");
        if soul_path.exists() {
            fs::remove_file(&soul_path).expect("cleanup soul");
        }
        let input = build_system_prompt_oracle_case(
            name,
            &default_home,
            &coder_home,
            &plain_cwd,
            &code_cwd,
            &soul_path,
            &files_only_tools,
            &make_base,
        );
        let assembled = build_system_prompt(&input);
        assert_eq!(
            norm(&assembled.tiers.stable),
            apply_brand_str(str_field(case, "stable")),
            "stable tier mismatch for `{name}`"
        );
        assert_eq!(
            norm(&assembled.tiers.context),
            apply_brand_str(str_field(case, "context")),
            "context tier mismatch for `{name}`"
        );
        assert_eq!(
            norm(&assembled.tiers.volatile),
            apply_brand_str(str_field(case, "volatile")),
            "volatile tier mismatch for `{name}`"
        );
        assert_eq!(
            norm(&assembled.full),
            apply_brand_str(str_field(case, "full")),
            "full prompt mismatch for `{name}`"
        );
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "test case dispatcher across all 19 recorded Hermes v1.0.8 system prompt scenarios"
)]
fn build_system_prompt_oracle_case<F>(
    name: &str,
    default_home: &Path,
    coder_home: &Path,
    plain_cwd: &Path,
    code_cwd: &Path,
    soul_path: &Path,
    files_only_tools: &HashSet<String>,
    make_base: &F,
) -> PromptBuildInput
where
    F: Fn(&Path, &Path) -> PromptBuildInput,
{
    match name {
        "cli_files_terminal_claude" => make_base(default_home, plain_cwd),
        "cli_files_terminal_gpt" => {
            let mut i = make_base(default_home, plain_cwd);
            "openai/gpt-5".clone_into(&mut i.model);
            i
        }
        "cli_files_only_gpt" => {
            let mut i = make_base(default_home, plain_cwd);
            "openai/gpt-5".clone_into(&mut i.model);
            files_only_tools.clone_into(&mut i.valid_tool_names);
            i
        }
        "cli_files_terminal_gemini" => {
            let mut i = make_base(default_home, plain_cwd);
            "google/gemini-2.5-pro".clone_into(&mut i.model);
            i
        }
        "cli_files_terminal_deepseek" => {
            let mut i = make_base(default_home, plain_cwd);
            "deepseek/deepseek-v4-pro".clone_into(&mut i.model);
            i
        }
        "cli_no_tools" => {
            let mut i = make_base(default_home, plain_cwd);
            "openai/gpt-5".clone_into(&mut i.model);
            i.valid_tool_names.clear();
            i
        }
        "cli_oneshot" => {
            let mut i = make_base(default_home, plain_cwd);
            i.is_oneshot = true;
            i
        }
        "cli_custom_soul_and_system_message" => {
            fs::write(soul_path, "You are Ferrum, a terse Rust engineer.").expect("soul");
            let mut i = make_base(default_home, plain_cwd);
            i.system_message = Some("Always verify with cargo test.".to_owned());
            i
        }
        "cli_named_profile" => make_base(coder_home, plain_cwd),
        "cli_platform_hints_append" => {
            let mut i = make_base(default_home, plain_cwd);
            i.platform_hint_overrides.insert(
                "cli".to_owned(),
                PlatformHintOverride {
                    replace: None,
                    append: Some("Keep answers under 3 lines.".to_owned()),
                },
            );
            i
        }
        "cli_platform_hints_replace" => {
            let mut i = make_base(default_home, plain_cwd);
            i.platform_hint_overrides.insert(
                "cli".to_owned(),
                PlatformHintOverride {
                    replace: Some("Custom CLI surface.".to_owned()),
                    append: Some("Extra note.".to_owned()),
                },
            );
            i
        }
        "tui_desktop_terminal" => {
            let mut i = make_base(default_home, plain_cwd);
            "tui".clone_into(&mut i.platform);
            i.desktop_terminal = true;
            i
        }
        "cron_with_cli_deliver" => {
            let mut i = make_base(default_home, plain_cwd);
            "cron".clone_into(&mut i.platform);
            i.cron_deliver_platform = Some("cli".to_owned());
            i.skip_context_files = true;
            i
        }
        "cli_coding_repo_claude" => {
            let mut i = make_base(default_home, code_cwd);
            "Run pytest after edits.".clone_into(&mut i.coding_instructions);
            "Python toolchain: python3=3.11.15 (no pip module), pip=missing."
                .clone_into(&mut i.environment_probe_line);
            i
        }
        "cli_coding_repo_gpt" => {
            let mut i = make_base(default_home, code_cwd);
            "openai/gpt-5".clone_into(&mut i.model);
            i
        }
        "cli_rebuild_next_day" => {
            let mut i = make_base(default_home, plain_cwd);
            "20260110_090000_old".clone_into(&mut i.session_id);
            i
        }
        "cli_alibaba_pass_session_id" => {
            let mut i = make_base(default_home, plain_cwd);
            "dashscope/qwen3-coder".clone_into(&mut i.model);
            "alibaba".clone_into(&mut i.provider);
            i.pass_session_id = true;
            i
        }
        "remote_docker_with_embedder_decoy" => {
            let mut i = make_base(default_home, plain_cwd);
            if let Some(env_in) = &mut i.environment {
                "docker".clone_into(&mut env_in.terminal_backend);
                env_in.embedder_hint =
                    Some("# ferrmes runtime environment\nCustom container notes.".to_owned());
            }
            i
        }
        "local_wsl" => {
            let mut i = make_base(default_home, plain_cwd);
            if let Some(env_in) = &mut i.environment {
                env_in.is_wsl = true;
                "WSL (Windows Subsystem for Linux)".clone_into(&mut env_in.host_os);
            }
            i
        }
        other => panic!("unexpected system_prompts oracle case: {other}"),
    }
}
