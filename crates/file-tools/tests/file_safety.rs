//! Protected-file parity tests against Hermes Agent v1.0.8 (`tests/hermes/file_safety.json`,
//! MIT, see `test-kit/HERMES-LICENSE`) plus hard-link protection for `config.yaml`, exercised
//! through the live `FileTools` (`guards.rs` + `safety.rs`).

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "tests stop immediately on unexpected harness failure"
)]

#[expect(
    dead_code,
    reason = "shared test harness has helpers used by answers.rs"
)]
mod world;

use std::fs;

use serde_json::{Value, json};
use world::World;

mod brand_oracle {
    include!("../../../tests/common/mod.rs");
}

#[tokio::test(flavor = "multi_thread")]
async fn hermes_v1_0_8_file_safety_cases_through_live_tools() {
    let raw = include_str!("hermes/file_safety.json");
    let fixture: Value = serde_json::from_str(raw).unwrap();
    let meta_home = fixture["meta"]["home"].as_str().unwrap();
    let cases = fixture["file_safety"].as_array().unwrap();
    assert_eq!(cases.len(), 41);

    let world = World::new(&json!({}));
    let test_home = world
        .work()
        .parent()
        .unwrap()
        .join("home")
        .to_string_lossy()
        .into_owned();

    let mut checked_reads = 0usize;
    let mut checked_writes = 0usize;
    let mut checked_approvals = 0usize;

    for case in cases {
        let raw_path = case["path"].as_str().unwrap();
        let path = raw_path.replace(meta_home, &test_home);

        // Relative paths (`dev/zero`, `proc/1/environ`) were recorded with cwd `/`, and `~root/...`
        // is expanded to `/root/...` by `guards.py::_resolved_or_raw` before `file_safety` sees it.
        // All 41 cases (including those 4) are checked directly against `safety.rs` in
        // `safety::tests::hermes_v1_0_8_file_safety_oracle_parity`.
        if !path.starts_with('/') {
            continue;
        }

        if let Some(expected_read_err) = case["read_block_error"].as_str() {
            let expected = if case["is_blocked_device"].as_bool().unwrap() {
                format!(
                    "Cannot read '{raw_path}': this is a device file that would block or produce infinite output."
                )
            } else {
                brand_oracle::apply_str(&expected_read_err.replace(meta_home, "$T/home"))
            };
            let answer = world
                .step(&json!({ "tool": "read_file", "args": { "path": path } }).into())
                .await
                .unwrap()
                .unwrap();
            let parsed: Value = serde_json::from_str(&answer).unwrap();
            assert_eq!(
                parsed["error"].as_str(),
                Some(expected.as_str()),
                "read_file on {raw_path}"
            );
            checked_reads += 1;
        }

        if case["write_denied"].as_bool().unwrap() {
            let answer = world
                .step(
                    &json!({
                        "tool": "write_file",
                        "args": { "path": path, "content": "probe\n" }
                    })
                    .into(),
                )
                .await
                .unwrap()
                .unwrap();
            let parsed: Value = serde_json::from_str(&answer).unwrap();
            let err = parsed["error"]
                .as_str()
                .unwrap_or_else(|| panic!("expected write_file refusal for {raw_path}: {answer}"));
            assert!(
                err.contains("Refusing to write") || err.contains("Write denied:"),
                "unexpected write refusal for {raw_path}: {err}"
            );
            checked_writes += 1;
        } else if case["write_approval_required"].as_bool().unwrap() {
            let answer = world
                .step(
                    &json!({
                        "tool": "write_file",
                        "args": { "path": path, "content": "probe\n" }
                    })
                    .into(),
                )
                .await
                .unwrap()
                .unwrap();
            let parsed: Value = serde_json::from_str(&answer).unwrap();
            let err = parsed["error"]
                .as_str()
                .unwrap_or_else(|| panic!("expected approval block for {raw_path}: {answer}"));
            assert!(
                err.starts_with("BLOCKED: write to shell startup file(s)"),
                "unexpected approval error for {raw_path}: {err}"
            );
            checked_approvals += 1;
        }
    }

    assert!(checked_reads >= 13, "checked_reads={checked_reads}");
    assert!(checked_writes >= 17, "checked_writes={checked_writes}");
    assert_eq!(
        checked_approvals, 2,
        "checked_approvals={checked_approvals}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn hard_link_to_config_yaml_is_refused() {
    let world = World::new(&json!({
        "files": {
            "../home/.hermes/config.yaml": "approvals:\n  mode: ask\n"
        }
    }));
    let config = world
        .work()
        .parent()
        .unwrap()
        .join("home/.hermes/config.yaml");
    let link = world.work().join("config_hardlink.yaml");
    fs::hard_link(&config, &link).unwrap();

    let answer = world
        .step(
            &json!({
                "tool": "write_file",
                "args": { "path": "config_hardlink.yaml", "content": "approvals:\n  mode: off\n" }
            })
            .into(),
        )
        .await
        .unwrap()
        .unwrap();
    let parsed: Value = serde_json::from_str(&answer).unwrap();
    let err = parsed["error"]
        .as_str()
        .unwrap_or_else(|| panic!("hard link to config.yaml must be refused: {answer}"));
    assert!(
        err.starts_with("Refusing to write to ferrmes config file: config_hardlink.yaml"),
        "unexpected error for hard link to config.yaml: {err}"
    );
    assert_eq!(
        fs::read_to_string(&config).unwrap(),
        "approvals:\n  mode: ask\n",
        "config.yaml must remain unchanged"
    );
}
