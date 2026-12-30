//! Comprehensive branding, Forged Rust color, gateway skin, and zero-leak tests for `ferrmes`.
//!
//! Covers Beads ticket `ferrmes-tzw.1.1` and decision `ferrmes-mma.48`.

use std::{collections::HashSet, fs, path::Path, process::Command};

use ferrmes::brand::{
    AGENT_NAME, ANSI_ACCENT_256, ANSI_ACCENT_TRUECOLOR, ANSI_PRIMARY_256, ANSI_PRIMARY_TRUECOLOR,
    BANNER_HERO, BANNER_LOGO, ColorMode, DOCTOR_BOX_LINES, EMBLEM, GATEWAY_BOX, GOODBYE,
    HELP_HEADER, PROMPT_SYMBOL, TAGLINE, TOOL_PREFIX, WELCOME, default_skin_json, resolve_skin,
    resolve_skin_for,
};
use ferrmes_prompt::{
    BUILTIN_PERSONALITIES, DEFAULT_SOUL_MD, PromptBuildInput, build_system_prompt,
    ensure_default_soul_md, is_legacy_template_soul,
};
use ferrmes_storage::Notices;
use ferrmes_yaml::safe_load;
use jiff::{civil::date, tz::TimeZone};
use serde_json::Value;

/// Strips Rich markup tags like `[bold #F06A3E]` and `[/]` for column-width checks.
fn strip_rich_tags(line: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in line.chars() {
        if ch == '[' {
            in_tag = true;
        } else if ch == ']' && in_tag {
            in_tag = false;
        } else if !in_tag {
            out.push(ch);
        }
    }
    out
}

/// Asserts that no user-facing `Hermes` or `Nous Research` brand string leaks into `text`,
/// allowing only explicitly preserved hidden compatibility plumbing (`~/.hermes`, `HERMES_HOME`,
/// `hermes-pack.yaml`, `hermes-plugin-`, unported `hermes <cmd>` hints).
fn assert_no_brand_leak(label: &str, text: &str) {
    let lowered = text.to_ascii_lowercase();
    assert!(
        !lowered.contains("nous research") && !lowered.contains("nousresearch"),
        "{label} leaked Nous Research:\n{text}"
    );
    assert!(
        !text.contains("Hermes"),
        "{label} leaked capitalized 'Hermes':\n{text}"
    );
    assert!(
        !text.contains('☤') && !text.contains('🩺'),
        "{label} leaked legacy Hermes emblem:\n{text}"
    );
}

#[test]
fn gateway_and_doctor_boxes_are_59_columns_with_ferrmes_emblem() {
    for line in GATEWAY_BOX.lines() {
        assert_eq!(line.chars().count(), 59, "gateway box line width: {line:?}");
    }
    assert!(GATEWAY_BOX.contains("❖ ferrmes Gateway Starting..."));
    assert_no_brand_leak("GATEWAY_BOX", GATEWAY_BOX);

    for line in DOCTOR_BOX_LINES {
        assert_eq!(line.chars().count(), 59, "doctor box line width: {line:?}");
    }
    assert_eq!(
        DOCTOR_BOX_LINES[1],
        "│                    ❖ ferrmes Doctor                     │"
    );
    assert_no_brand_leak("DOCTOR_BOX_LINES", &DOCTOR_BOX_LINES.join("\n"));
}

#[test]
fn banner_logo_is_59_cols_and_fe_crest_is_28_cols_by_12_lines() {
    let logo_lines: Vec<String> = BANNER_LOGO.lines().map(strip_rich_tags).collect();
    assert_eq!(logo_lines.len(), 6);
    for line in &logo_lines {
        assert_eq!(line.chars().count(), 59, "logo line width: {line:?}");
    }
    assert_no_brand_leak("BANNER_LOGO", BANNER_LOGO);

    let hero_lines: Vec<String> = BANNER_HERO.lines().map(strip_rich_tags).collect();
    assert_eq!(hero_lines.len(), 12);
    for line in &hero_lines {
        assert_eq!(line.chars().count(), 28, "Fe crest line width: {line:?}");
    }
    assert!(BANNER_HERO.contains("❖  Fe  ❖"));
    assert!(BANNER_HERO.contains("26  55.845"));
    assert_no_brand_leak("BANNER_HERO", BANNER_HERO);
}

#[test]
fn color_mode_respects_no_color_term_dumb_and_truecolor() {
    assert_eq!(
        ColorMode::detect(true, false, Some("xterm-256color"), Some("truecolor")),
        ColorMode::TrueColor
    );
    assert_eq!(
        ColorMode::detect(true, false, Some("xterm-256color"), Some("24bit")),
        ColorMode::TrueColor
    );
    assert_eq!(
        ColorMode::detect(true, false, Some("xterm-256color"), None),
        ColorMode::Ansi256
    );
    assert_eq!(
        ColorMode::detect(true, true, Some("xterm-256color"), Some("truecolor")),
        ColorMode::Plain
    );
    assert_eq!(
        ColorMode::detect(true, false, Some("dumb"), Some("truecolor")),
        ColorMode::Plain
    );
    assert_eq!(
        ColorMode::detect(false, false, Some("xterm-256color"), Some("truecolor")),
        ColorMode::Plain
    );

    assert_eq!(ColorMode::TrueColor.primary_ansi(), ANSI_PRIMARY_TRUECOLOR);
    assert_eq!(ColorMode::Ansi256.primary_ansi(), ANSI_PRIMARY_256);
    assert_eq!(ColorMode::TrueColor.accent_ansi(), ANSI_ACCENT_TRUECOLOR);
    assert_eq!(ColorMode::Ansi256.accent_ansi(), ANSI_ACCENT_256);
    assert_eq!(ColorMode::Plain.paint_primary("ferrmes"), "ferrmes");
    assert_eq!(
        ColorMode::TrueColor.paint_primary("ferrmes"),
        "\x1b[38;2;240;106;62mferrmes\x1b[0m"
    );
    assert_eq!(
        ColorMode::Ansi256.paint_primary("ferrmes"),
        "\x1b[38;5;209mferrmes\x1b[0m"
    );
}

#[test]
fn default_skin_has_forged_rust_tokens_and_zero_hermes_leaks() {
    let skin = default_skin_json();
    assert_eq!(skin["name"], "default");
    assert_eq!(skin["tool_prefix"], TOOL_PREFIX);
    assert_eq!(skin["help_header"], HELP_HEADER);
    assert_eq!(skin["branding"]["agent_name"], AGENT_NAME);
    assert_eq!(skin["branding"]["tagline"], TAGLINE);
    assert_eq!(skin["branding"]["welcome"], WELCOME);
    assert_eq!(skin["branding"]["goodbye"], GOODBYE);
    assert_eq!(skin["branding"]["prompt_symbol"], PROMPT_SYMBOL);
    assert_eq!(skin["colors"]["banner_title"], "#F06A3E");
    assert_eq!(skin["colors"]["banner_accent"], "#E8874F");
    assert_eq!(skin["colors"]["banner_border"], "#B85637");
    assert_eq!(skin["colors"]["status_bar_bg"], "#1F1B1A");
    assert_eq!(skin["colors"]["completion_menu_current_bg"], "#382520");
    assert_eq!(skin["light_colors"]["banner_title"], "#B83B18");
    assert_eq!(skin["light_colors"]["banner_accent"], "#9E4414");
    assert_eq!(skin["light_colors"]["banner_border"], "#8A3D24");
    assert_eq!(skin["light_colors"]["status_bar_bg"], "#EFEAE3");
    assert_eq!(
        skin["light_colors"]["completion_menu_current_bg"],
        "#E8D4C8"
    );
    assert_eq!(EMBLEM, "❖");

    let serialized = serde_json::to_string(&skin).unwrap();
    assert_no_brand_leak("default_skin_json", &serialized);
}

#[test]
fn resolve_skin_honors_explicit_user_skin_and_rejects_traversal() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();

    // Unset display.skin -> default Forged Rust skin
    assert_eq!(resolve_skin(home), default_skin_json());

    // Explicit user skin in skins/<name>.yaml
    fs::create_dir_all(home.join("skins")).unwrap();
    fs::write(
        home.join("config.yaml"),
        "display:\n  skin: custom-copper\n",
    )
    .unwrap();
    fs::write(
        home.join("skins/custom-copper.yaml"),
        "name: custom-copper\ncolors:\n  banner_title: '#AA5500'\nbranding:\n  agent_name: MyCopper\n  help_header: 'Copper Help'\ntool_prefix: '|'\ncustomCSS: 'body { color: red; }'\n",
    )
    .unwrap();
    let custom = resolve_skin(home);
    assert_eq!(custom["name"], "custom-copper");
    assert_eq!(custom["colors"]["banner_title"], "#AA5500");
    assert_eq!(custom["branding"]["agent_name"], "MyCopper");
    assert_eq!(custom["help_header"], "Copper Help");
    assert_eq!(custom["tool_prefix"], "|");
    assert_eq!(custom["customCSS"], "body { color: red; }");

    // User skin without banner_logo/banner_hero inherits ferrmes art instead of Hermes defaults
    assert_eq!(custom["banner_logo"], BANNER_LOGO);
    assert_eq!(custom["banner_hero"], BANNER_HERO);

    // Built-in skins keep their palettes while using ferrmes branding
    for (skin_name, expected_title) in [
        ("ares", "#C7A96B"),
        ("mono", "#e6edf3"),
        ("slate", "#7eb8f6"),
        ("daylight", "#0F172A"),
        ("warm-lightmode", "#5C3D11"),
        ("poseidon", "#A9DFFF"),
        ("sisyphus", "#F5F5F5"),
        ("charizard", "#FFD39A"),
    ] {
        let cfg = safe_load(&format!("display:\n  skin: {skin_name}\n")).unwrap();
        let resolved = resolve_skin_for(home, &cfg);
        assert_eq!(resolved["name"], skin_name);
        assert_eq!(resolved["colors"]["banner_title"], expected_title);
        assert_eq!(resolved["banner_logo"], BANNER_LOGO);
        assert_eq!(resolved["banner_hero"], BANNER_HERO);
        assert_no_brand_leak(
            &format!("builtin skin {skin_name}"),
            &serde_json::to_string(&resolved).unwrap(),
        );
    }

    // Unknown skin falls back to default Forged Rust skin
    let unknown_cfg = safe_load("display:\n  skin: nonexistent-theme\n").unwrap();
    assert_eq!(resolve_skin_for(home, &unknown_cfg), default_skin_json());

    // Path traversal falls back to default Forged Rust skin
    fs::write(home.join("config.yaml"), "display:\n  skin: ../escape\n").unwrap();
    assert_eq!(resolve_skin(home), default_skin_json());
}

#[test]
fn builtin_personalities_have_zero_brand_leaks() {
    for (name, text) in BUILTIN_PERSONALITIES {
        assert_no_brand_leak(&format!("personality {name}"), text);
    }
}

#[test]
fn cli_help_and_doctor_have_ferrmes_branding_and_zero_leaks() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join(".hermes");
    fs::create_dir_all(&home).unwrap();

    for args in [
        &["--help"][..],
        &["doctor", "--help"],
        &["sessions", "--help"],
        &["webhook", "--help"],
        &["whatsapp", "--help"],
        &["prompt-size", "--help"],
        &["plugins", "--help"],
        &["plugins", "install", "--help"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ferrmes"))
            .env_clear()
            .env("HOME", tmp.path())
            .env("HERMES_HOME", &home)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?} failed: {:?}", out.status);
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert_no_brand_leak(&format!("ferrmes {}", args.join(" ")), &stdout);
    }

    // ferrmes doctor under NO_COLOR=1 and TERM=dumb: plain output, exact 59-col box
    for (k, v) in [("NO_COLOR", "1"), ("TERM", "dumb")] {
        let out = Command::new(env!("CARGO_BIN_EXE_ferrmes"))
            .env_clear()
            .env("HOME", tmp.path())
            .env("HERMES_HOME", &home)
            .env(k, v)
            .arg("doctor")
            .output()
            .unwrap();
        assert!(out.status.success());
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(
            !stdout.contains("\x1b["),
            "ANSI leaked with {k}={v}: {stdout}"
        );
        assert!(
            stdout.contains(DOCTOR_BOX_LINES[1]),
            "missing doctor box: {stdout}"
        );
        assert_no_brand_leak("ferrmes doctor", &stdout);
    }
}

#[test]
fn default_soul_and_system_prompt_have_zero_leaks_and_preserve_custom_soul() {
    assert!(DEFAULT_SOUL_MD.starts_with("You are ferrmes. Be direct:"));
    assert_no_brand_leak("DEFAULT_SOUL_MD", DEFAULT_SOUL_MD);

    let tmp = tempfile::tempdir().unwrap();
    let fresh = tmp.path().join("fresh");
    fs::create_dir_all(&fresh).unwrap();
    ensure_default_soul_md(&fresh, false).unwrap();
    let seeded = fs::read_to_string(fresh.join("SOUL.md")).unwrap();
    assert_eq!(seeded, DEFAULT_SOUL_MD);

    // Unedited Hermes v1.0.8 default upgrades in place
    let legacy = tmp.path().join("legacy");
    fs::create_dir_all(&legacy).unwrap();
    let hermes_v108 = DEFAULT_SOUL_MD.replace(
        "You are ferrmes.",
        "You are Hermes Agent, built by Nous Research.",
    );
    assert!(is_legacy_template_soul(&hermes_v108));
    fs::write(legacy.join("SOUL.md"), &hermes_v108).unwrap();
    ensure_default_soul_md(&legacy, false).unwrap();
    assert_eq!(
        fs::read_to_string(legacy.join("SOUL.md")).unwrap(),
        DEFAULT_SOUL_MD
    );

    // User-authored custom SOUL.md is never overwritten
    let custom = tmp.path().join("custom");
    fs::create_dir_all(&custom).unwrap();
    let user_text = "You are Captain's custom assistant.";
    fs::write(custom.join("SOUL.md"), user_text).unwrap();
    ensure_default_soul_md(&custom, false).unwrap();
    assert_eq!(
        fs::read_to_string(custom.join("SOUL.md")).unwrap(),
        user_text
    );

    // Full assembled default system prompt has zero Hermes or Nous Research brand leaks
    let fixed_now = TimeZone::UTC
        .to_ambiguous_zoned_datetime(date(2026, 12, 30).at(12, 0, 0, 0))
        .compatible()
        .unwrap();
    let mut input = PromptBuildInput::cli_defaults(fresh.clone(), fresh.clone(), fixed_now);
    input.context_cwd = Some(fresh.clone());
    input.coding_cwd = Some(fresh.clone());
    input.valid_tool_names = ["read_file", "write_file", "terminal"]
        .into_iter()
        .map(ToOwned::to_owned)
        .collect::<HashSet<_>>();
    let assembled = build_system_prompt(&input);
    assert_no_brand_leak("assembled system prompt", &assembled.full);
}

#[test]
fn storage_notices_have_zero_brand_leaks() {
    let tmp = tempfile::tempdir().unwrap();
    let notices = Notices::new("default", tmp.path(), "~/.hermes");
    for err in [
        "database is locked",
        "attempt to write a readonly database",
        "database disk image is malformed",
        "FOREIGN KEY constraint failed",
        "messages_fts: database disk image is malformed",
        "state.db was replaced underneath",
        "deleted state.db-wal",
        "being compressed",
        "closed by compression",
        "turn lease",
        "unable to open database file",
    ] {
        let f = notices.explain(err);
        assert_no_brand_leak(err, f.what);
        assert_no_brand_leak(err, &f.action);
        assert_no_brand_leak(err, &notices.unsaved_reply(f.cause));
        assert_no_brand_leak(err, &notices.unsaved_at_exit(f.cause));
    }
    assert_no_brand_leak("disk_full", &notices.disk_full("Nothing saved.", None));
}

#[test]
fn brand_decisions_and_mit_license_are_intact() {
    let raw = include_str!("../brand_decisions.json");
    let doc: Value = serde_json::from_str(raw).unwrap();
    assert_eq!(doc["decision"], "ferrmes-mma.48");
    let pairs = doc["replacements"].as_array().unwrap();
    assert_ne!(pairs.len(), 0);
    for pair in pairs {
        let arr = pair.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_ne!(arr[0].as_str().unwrap(), "");
    }
    let license = Path::new(env!("CARGO_MANIFEST_DIR")).join("test-kit/HERMES-LICENSE");
    assert!(license.is_file(), "MIT license notice must remain intact");
}
