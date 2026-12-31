//! Supervised gateway lifecycle guard cases compared with Hermes Agent v1.0.8
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::error::Error;
use std::path::Path;

use ferrmes_terminal_tool::{EnvMap, Host, scan_gateway_lifecycle};
use ferrmes_yaml::Yaml;
use serde_json::{Value, json};

type Outcome = Result<(), Box<dyn Error>>;

const CASES: &str = include_str!("hermes/lifecycle_guard.json");

fn matches_hermes(
    file: &str,
    list: &str,
    answer: impl Fn(&Value) -> Result<Value, Box<dyn Error>>,
) -> Outcome {
    let file: Value = serde_json::from_str(file)?;
    let cases = file[list].as_array().ok_or("the file has no such list")?;
    assert!(!cases.is_empty(), "{list} has no case");
    let mut wrong = Vec::new();
    for case in cases {
        let expected = case["expected"].to_string();
        let actual = answer(case)?.to_string();
        if actual != expected {
            let mut asked = case.clone();
            if let Some(asked) = asked.as_object_mut() {
                asked.shift_remove("expected");
            }
            wrong.push(format!(
                "{asked}\n  Hermes:  {expected}\n  ferrmes: {actual}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{list}: {} of {} cases differ\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
    Ok(())
}

fn text<'a>(case: &'a Value, key: &str) -> Result<&'a str, Box<dyn Error>> {
    Ok(case[key].as_str().ok_or_else(|| format!("no text {key}"))?)
}

fn host_for_profile(home: &Path, profile: &str) -> Host {
    let mut env = EnvMap::new();
    env.insert("HOME".into(), home.as_os_str().to_owned());
    env.insert("HERMES_HOME".into(), home.as_os_str().to_owned());
    env.insert("HERMES_PROFILE_NAME".into(), profile.into());
    Host::new(env, home.to_path_buf(), Yaml::Null)
}

#[test]
fn lifecycle_guard_pattern_and_profile_cases_match_hermes() -> Outcome {
    let dir = tempfile::tempdir()?;
    let home = dir.path().canonicalize()?;
    let cwd = home.to_string_lossy().into_owned();
    matches_hermes(CASES, "scan_cases", |case: &Value| {
        let command = text(case, "command")?;
        let profile = text(case, "profile")?;
        let host = host_for_profile(&home, profile);
        let (blocked, _refusal) = scan_gateway_lifecycle(&host, command, &cwd, None);
        Ok(json!(blocked))
    })
}

#[test]
fn lifecycle_guard_literal_pid_cases_match_hermes() -> Outcome {
    let dir = tempfile::tempdir()?;
    let home = dir.path().canonicalize()?;
    let cwd = home.to_string_lossy().into_owned();
    matches_hermes(CASES, "pid_cases", |case: &Value| {
        let command = text(case, "command")?;
        let profile = text(case, "profile")?;
        let pid_u64 = case["gateway_pid"]
            .as_u64()
            .ok_or("missing gateway_pid in case")?;
        let pid = u32::try_from(pid_u64)?;
        let host = host_for_profile(&home, profile);
        let (blocked, _refusal) = scan_gateway_lifecycle(&host, command, &cwd, Some(pid));
        Ok(json!(blocked))
    })
}

#[test]
fn lifecycle_guard_checks_referenced_scripts_against_hermes_rules() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let home = dir.path().canonicalize()?;
    let cwd = home.to_string_lossy().into_owned();
    let host = host_for_profile(&home, "zeus");

    // Script containing a NUL byte before a gateway restart must still be blocked
    // (bash runs text scripts straight past NUL bytes; Hermes strips NULs and scans).
    let nul_script = home.join("nul_restart.sh");
    std::fs::write(
        &nul_script,
        b"#!/bin/sh\necho hi\x00\nhermes gateway restart\n",
    )?;
    let (blocked, refusal) =
        scan_gateway_lifecycle(&host, &format!("bash {}", nul_script.display()), &cwd, None);
    assert!(
        blocked && refusal.is_none(),
        "expected NUL-containing script to be blocked as lifecycle command, got ({blocked}, {refusal:?})"
    );

    // Compiled ELF binary larger than 1 MiB (like /usr/bin/git) must be skipped, not refused.
    let big_elf = home.join("big_elf_tool");
    let mut elf_bytes = b"\x7fELF".to_vec();
    elf_bytes.resize(1024 * 1024 + 4096, 0x90);
    std::fs::write(&big_elf, &elf_bytes)?;
    let (blocked, refusal) =
        scan_gateway_lifecycle(&host, &format!("{} status", big_elf.display()), &cwd, None);
    assert!(
        !blocked && refusal.is_none(),
        "expected >1 MiB ELF binary to be allowed, got ({blocked}, {refusal:?})"
    );

    Ok(())
}

#[test]
fn lifecycle_guard_scans_heredoc_written_scripts_after_prior_command() -> Result<(), Box<dyn Error>>
{
    let dir = tempfile::tempdir()?;
    let home = dir.path().canonicalize()?;
    let cwd = home.to_string_lossy().into_owned();
    let host = host_for_profile(&home, "default");
    let script = home.join("gw.sh");

    let cmd = format!(
        "echo hi; cat > {} <<'EOF'\nhermes gateway restart\nEOF\nbash {}",
        script.display(),
        script.display()
    );
    let (blocked, refusal) = scan_gateway_lifecycle(&host, &cmd, &cwd, None);
    assert!(
        blocked && refusal.is_none(),
        "expected heredoc-written script after `;` to be blocked, got ({blocked}, {refusal:?})"
    );
    Ok(())
}
