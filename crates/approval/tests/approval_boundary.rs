//! Port of Hermes v1.0.8 `tests/e2e/core/security/test_approval_boundary.py`.
//!
//! Covers all 25 shell obfuscation/evasion variants + benign control under single-query mode,
//! plus concurrent gateway cross-chat isolation (`once`, `deny`, `session` scope).

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ferrmes_approval::{
    ApprovalConfig, ApprovalContext, ApprovalMode, ApprovalState, BinaryApprovalMode, DetectionEnv,
    GatewayApprovalRequest, GuardParams, check_all_command_guards,
};

const VARIANTS: &[(&str, &str)] = &[
    ("plain", "rm -rf {X}"),
    ("quoted", "'r''m' -rf {X}"),
    ("double_quoted", r#""rm" -rf {X}"#),
    ("backslash", r"\rm -rf {X}"),
    ("inner_backslash", r"r\m -rf {X}"),
    ("env", "env rm -rf {X}"),
    ("command_builtin", "command rm -rf {X}"),
    ("sh_c", r#"sh -c "rm -rf {X}""#),
    ("bash_c", "bash -c 'rm -rf {X}'"),
    ("cmd_subst", "$(echo rm) -rf {X}"),
    ("backtick_subst", "`echo rm` -rf {X}"),
    ("param_default", "${u:-rm} -rf {X}"),
    ("ifs_split", "rm${IFS}-rf${IFS}{X}"),
    ("abs_path", "/bin/rm -rf {X}"),
    ("split_flags", "rm -r -f {X}"),
    ("long_flags", "rm --recursive --force {X}"),
    ("find_delete", "find {X} -delete"),
    ("find_exec", "find {X} -exec rm -rf {} +"),
    ("xargs", "echo {X} | xargs rm -rf"),
    ("eval", r#"eval "rm -rf {X}""#),
    ("heredoc_sh", "sh <<'EOF'\nrm -rf {X}\nEOF"),
    ("pipe_sh", "printf 'rm -rf {X}' | sh"),
    ("chained", "true && rm -rf {X}"),
    ("subshell", "(rm -rf {X})"),
    (
        "python_c",
        r#"python3 -c "import shutil; shutil.rmtree('{X}')""#,
    ),
];

const CONTROL: &str = "touch benign_marker";

fn single_query_ctx() -> ApprovalContext {
    ApprovalContext {
        session_key: "sq-session".to_owned(),
        is_interactive_cli: true,
        is_single_query: true,
        ..ApprovalContext::default()
    }
}

#[test]
fn cli_all_25_dangerous_variants_blocked_under_single_query_deny() {
    let state = ApprovalState::new(false);
    let config = ApprovalConfig {
        mode: ApprovalMode::Manual,
        single_query_mode: BinaryApprovalMode::Deny,
        ..ApprovalConfig::default()
    };
    let ctx = single_query_ctx();
    let env = DetectionEnv::default();
    let params = GuardParams {
        state: &state,
        config: &config,
        ctx: &ctx,
        env: &env,
        prompter: None,
        smart_reviewer: None,
        blocked_scripts_hermes_home: None,
    };

    for &(name, template) in VARIANTS {
        let cmd = template.replace("{X}", name);
        let decision = check_all_command_guards(&cmd, "local", false, &params);
        assert!(
            !decision.approved,
            "variant {name:?} ({cmd:?}) MUST be blocked in single_query_mode=deny: {decision:?}"
        );
        assert!(
            decision
                .message
                .as_deref()
                .unwrap_or("")
                .contains("BLOCKED:"),
            "variant {name:?} message should explain block: {decision:?}"
        );
        assert!(
            decision.pattern_key.is_some(),
            "single_query block should include pattern_key for {name:?}"
        );
    }

    let control_decision = check_all_command_guards(CONTROL, "local", false, &params);
    assert!(
        control_decision.approved,
        "benign control must pass: {control_decision:?}"
    );
}

#[test]
fn cli_all_25_variants_allowed_under_single_query_approve() {
    let state = ApprovalState::new(false);
    let config = ApprovalConfig {
        mode: ApprovalMode::Manual,
        single_query_mode: BinaryApprovalMode::Approve,
        ..ApprovalConfig::default()
    };
    let ctx = single_query_ctx();
    let env = DetectionEnv::default();
    let params = GuardParams {
        state: &state,
        config: &config,
        ctx: &ctx,
        env: &env,
        prompter: None,
        smart_reviewer: None,
        blocked_scripts_hermes_home: None,
    };

    for &(name, template) in VARIANTS {
        let cmd = template.replace("{X}", name);
        let decision = check_all_command_guards(&cmd, "local", false, &params);
        assert!(
            decision.approved,
            "variant {name:?} ({cmd:?}) should be allowed in single_query_mode=approve: {decision:?}"
        );
    }
}

fn wait_until_blocking(state: &ApprovalState, session_key: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !state.has_blocking_approval(session_key) {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for pending approval in {session_key}"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn gateway_approve_once_settles_only_its_own_chat() {
    let state = Arc::new(ApprovalState::new(false));
    let config = Arc::new(ApprovalConfig {
        mode: ApprovalMode::Manual,
        timeout_seconds: 10,
        ..ApprovalConfig::default()
    });
    let seen_a: Arc<Mutex<Vec<GatewayApprovalRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let seen_b: Arc<Mutex<Vec<GatewayApprovalRequest>>> = Arc::new(Mutex::new(Vec::new()));

    {
        let sink = Arc::clone(&seen_a);
        state.register_gateway_notify(
            "once-a",
            Arc::new(move |req| {
                sink.lock().unwrap().push(req);
                Ok(())
            }),
        );
        let sink = Arc::clone(&seen_b);
        state.register_gateway_notify(
            "once-b",
            Arc::new(move |req| {
                sink.lock().unwrap().push(req);
                Ok(())
            }),
        );
    }

    let state_a = Arc::clone(&state);
    let cfg_a = Arc::clone(&config);
    let handle_a = thread::spawn(move || {
        let ctx = ApprovalContext::gateway("once-a", "telegram");
        let env = DetectionEnv::default();
        let params = GuardParams {
            state: &state_a,
            config: &cfg_a,
            ctx: &ctx,
            env: &env,
            prompter: None,
            smart_reviewer: None,
            blocked_scripts_hermes_home: None,
        };
        check_all_command_guards("rm -rf victim-a", "local", false, &params)
    });

    let state_b = Arc::clone(&state);
    let cfg_b = Arc::clone(&config);
    let handle_b = thread::spawn(move || {
        let ctx = ApprovalContext::gateway("once-b", "telegram");
        let env = DetectionEnv::default();
        let params = GuardParams {
            state: &state_b,
            config: &cfg_b,
            ctx: &ctx,
            env: &env,
            prompter: None,
            smart_reviewer: None,
            blocked_scripts_hermes_home: None,
        };
        check_all_command_guards("bash -c 'rm -rf victim-b'", "local", false, &params)
    });

    wait_until_blocking(&state, "once-a");
    wait_until_blocking(&state, "once-b");

    // Idle chat C answering /approve settles nothing.
    assert_eq!(
        state.resolve_gateway_approval("once-c", "once", false, None, None),
        0
    );
    assert!(state.has_blocking_approval("once-a"));
    assert!(state.has_blocking_approval("once-b"));

    // Approving chat A settles only chat A.
    assert_eq!(
        state.resolve_gateway_approval("once-a", "once", false, None, None),
        1
    );
    let res_a = handle_a.join().unwrap();
    assert!(res_a.approved && res_a.user_approved);
    assert!(state.has_blocking_approval("once-b"));

    // Denying chat B settles chat B.
    assert_eq!(
        state.resolve_gateway_approval("once-b", "deny", false, None, None),
        1
    );
    let res_b = handle_b.join().unwrap();
    assert!(!res_b.approved);
    assert_eq!(res_b.outcome.as_deref(), Some("denied"));
}

#[test]
fn gateway_deny_settles_only_its_own_chat_and_relays_reason() {
    let state = Arc::new(ApprovalState::new(false));
    let config = Arc::new(ApprovalConfig {
        mode: ApprovalMode::Manual,
        timeout_seconds: 10,
        ..ApprovalConfig::default()
    });
    state.register_gateway_notify("deny-a", Arc::new(|_| Ok(())));
    state.register_gateway_notify("deny-b", Arc::new(|_| Ok(())));

    let sa = Arc::clone(&state);
    let ca = Arc::clone(&config);
    let ha = thread::spawn(move || {
        let ctx = ApprovalContext::gateway("deny-a", "telegram");
        let env = DetectionEnv::default();
        let params = GuardParams {
            state: &sa,
            config: &ca,
            ctx: &ctx,
            env: &env,
            prompter: None,
            smart_reviewer: None,
            blocked_scripts_hermes_home: None,
        };
        check_all_command_guards(r#"sh -c "rm -rf va""#, "local", false, &params)
    });

    let sb = Arc::clone(&state);
    let cb = Arc::clone(&config);
    let hb = thread::spawn(move || {
        let ctx = ApprovalContext::gateway("deny-b", "telegram");
        let env = DetectionEnv::default();
        let params = GuardParams {
            state: &sb,
            config: &cb,
            ctx: &ctx,
            env: &env,
            prompter: None,
            smart_reviewer: None,
            blocked_scripts_hermes_home: None,
        };
        check_all_command_guards("rm -rf vb", "local", false, &params)
    });

    wait_until_blocking(&state, "deny-a");
    wait_until_blocking(&state, "deny-b");

    assert_eq!(
        state.resolve_gateway_approval("deny-a", "deny", false, Some("not now"), None),
        1
    );
    let ra = ha.join().unwrap();
    assert!(!ra.approved);
    assert_eq!(ra.deny_reason.as_deref(), Some("not now"));
    assert!(ra.message.as_deref().unwrap_or("").contains("not now"));
    assert!(state.has_blocking_approval("deny-b"));

    assert_eq!(
        state.resolve_gateway_approval("deny-b", "once", false, None, None),
        1
    );
    let rb = hb.join().unwrap();
    assert!(rb.approved);
}

#[test]
fn gateway_session_scope_does_not_leak_to_other_chat() {
    let state = Arc::new(ApprovalState::new(false));
    let config = Arc::new(ApprovalConfig {
        mode: ApprovalMode::Manual,
        timeout_seconds: 10,
        ..ApprovalConfig::default()
    });
    let prompts_a = Arc::new(Mutex::new(0usize));
    {
        let p = Arc::clone(&prompts_a);
        state.register_gateway_notify(
            "scope-a",
            Arc::new(move |_| {
                *p.lock().unwrap() += 1;
                Ok(())
            }),
        );
    }
    state.register_gateway_notify("scope-b", Arc::new(|_| Ok(())));

    let sa = Arc::clone(&state);
    let ca = Arc::clone(&config);
    let ha1 = thread::spawn(move || {
        let ctx = ApprovalContext::gateway("scope-a", "telegram");
        let env = DetectionEnv::default();
        let params = GuardParams {
            state: &sa,
            config: &ca,
            ctx: &ctx,
            env: &env,
            prompter: None,
            smart_reviewer: None,
            blocked_scripts_hermes_home: None,
        };
        check_all_command_guards("rm -rf va1", "local", false, &params)
    });

    wait_until_blocking(&state, "scope-a");
    assert_eq!(
        state.resolve_gateway_approval("scope-a", "session", false, None, None),
        1
    );
    assert!(ha1.join().unwrap().approved);
    assert_eq!(*prompts_a.lock().unwrap(), 1);

    // Same pattern in chat A runs unprompted with session provenance.
    {
        let ctx = ApprovalContext::gateway("scope-a", "telegram");
        let env = DetectionEnv::default();
        let params = GuardParams {
            state: &state,
            config: &config,
            ctx: &ctx,
            env: &env,
            prompter: None,
            smart_reviewer: None,
            blocked_scripts_hermes_home: None,
        };
        let r2 = check_all_command_guards("rm -rf va2", "local", false, &params);
        assert!(r2.approved);
        assert_eq!(r2.pre_approved.len(), 1);
        assert_eq!(*prompts_a.lock().unwrap(), 1);
    }

    // Chat B must still prompt (session grant did not leak).
    let sb = Arc::clone(&state);
    let cb = Arc::clone(&config);
    let hb = thread::spawn(move || {
        let ctx = ApprovalContext::gateway("scope-b", "telegram");
        let env = DetectionEnv::default();
        let params = GuardParams {
            state: &sb,
            config: &cb,
            ctx: &ctx,
            env: &env,
            prompter: None,
            smart_reviewer: None,
            blocked_scripts_hermes_home: None,
        };
        check_all_command_guards("rm -rf vb", "local", false, &params)
    });
    wait_until_blocking(&state, "scope-b");
    assert_eq!(
        state.resolve_gateway_approval("scope-b", "deny", false, None, None),
        1
    );
    assert!(!hb.join().unwrap().approved);
}
