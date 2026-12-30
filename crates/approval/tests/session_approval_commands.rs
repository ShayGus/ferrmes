//! Port of Hermes v1.0.8 `tests/gateway/test_session_approval_commands.py` plus gateway queue,
//! coalescing, card-deny-only, and text-deny-only semantics.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ferrmes_approval::{
    AnswerPolicy, Answerer, ApprovalConfig, ApprovalContext, ApprovalMode, ApprovalState,
    DetectionEnv, GatewayApprovalRequest, GatewayNotifyCb, GuardParams, PromptAuthority,
    SlashAccessPolicy, canonical_approval_choice, check_all_command_guards,
};

fn wait_until(cond: impl Fn() -> bool, label: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !cond() {
        assert!(Instant::now() < deadline, "timed out waiting for {label}");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end typed approval command scenario mirroring Hermes test_session_approval_commands.py"
)]
fn typed_approve_deny_and_request_id_resolve_same_waiter_and_late_replies_are_noop() {
    let state = Arc::new(ApprovalState::new(false));
    let config = Arc::new(ApprovalConfig {
        mode: ApprovalMode::Manual,
        timeout_seconds: 10,
        ..ApprovalConfig::default()
    });
    let delivered: Arc<Mutex<Vec<GatewayApprovalRequest>>> = Arc::new(Mutex::new(Vec::new()));
    {
        let d = Arc::clone(&delivered);
        state.register_gateway_notify(
            "local-sess",
            Arc::new(move |req| {
                d.lock().unwrap().push(req);
                Ok(())
            }),
        );
    }

    // 1. Typed `/approve` (FIFO), followed by late `approval.respond` by request_id.
    {
        let s = Arc::clone(&state);
        let c = Arc::clone(&config);
        let h = thread::spawn(move || {
            let ctx = ApprovalContext::gateway("local-sess", "cli");
            let env = DetectionEnv::default();
            let params = GuardParams {
                state: &s,
                config: &c,
                ctx: &ctx,
                env: &env,
                prompter: None,
                smart_reviewer: None,
                blocked_scripts_hermes_home: None,
            };
            check_all_command_guards("rm -rf approved_dir", "local", false, &params)
        });
        wait_until(
            || state.has_blocking_approval("local-sess"),
            "approved_dir pending",
        );
        let snap = state.get_pending_gateway_approval("local-sess").unwrap();
        assert!(state.ack_gateway_approval("local-sess", &snap.request_id));
        // Typed `/approve` uses alias "approve" -> canonical "once".
        assert_eq!(
            state.resolve_gateway_approval("local-sess", "approve", false, None, None),
            1
        );
        // Late `approval.respond` by prompt_id finds it already resolved (0).
        assert_eq!(
            state.resolve_gateway_approval(
                "local-sess",
                "once",
                false,
                None,
                Some(&snap.request_id)
            ),
            0
        );
        let res = h.join().unwrap();
        assert!(res.approved && res.user_approved);
    }

    // 2. Typed `/deny not this one`, followed by late `approval.respond` by request_id.
    {
        let s = Arc::clone(&state);
        let c = Arc::clone(&config);
        let h = thread::spawn(move || {
            let ctx = ApprovalContext::gateway("local-sess", "cli");
            let env = DetectionEnv::default();
            let params = GuardParams {
                state: &s,
                config: &c,
                ctx: &ctx,
                env: &env,
                prompter: None,
                smart_reviewer: None,
                blocked_scripts_hermes_home: None,
            };
            check_all_command_guards("rm -rf denied_dir", "local", false, &params)
        });
        wait_until(
            || state.has_blocking_approval("local-sess"),
            "denied_dir pending",
        );
        let snap = state.get_pending_gateway_approval("local-sess").unwrap();
        assert_eq!(
            state.resolve_gateway_approval("local-sess", "deny", false, Some("not this one"), None),
            1
        );
        assert_eq!(
            state.resolve_gateway_approval(
                "local-sess",
                "once",
                false,
                None,
                Some(&snap.request_id)
            ),
            0
        );
        let res = h.join().unwrap();
        assert!(!res.approved);
        assert_eq!(res.deny_reason.as_deref(), Some("not this one"));
        assert!(
            res.message
                .as_deref()
                .unwrap_or("")
                .contains(r#"Reason given by the user: "not this one"."#)
        );
    }

    // 3. `approval.respond` by request_id, followed by late typed `/approve` finding nothing pending.
    {
        let s = Arc::clone(&state);
        let c = Arc::clone(&config);
        let h = thread::spawn(move || {
            let ctx = ApprovalContext::gateway("local-sess", "cli");
            let env = DetectionEnv::default();
            let params = GuardParams {
                state: &s,
                config: &c,
                ctx: &ctx,
                env: &env,
                prompter: None,
                smart_reviewer: None,
                blocked_scripts_hermes_home: None,
            };
            check_all_command_guards("rm -rf responded_dir", "local", false, &params)
        });
        wait_until(
            || state.has_blocking_approval("local-sess"),
            "responded_dir pending",
        );
        let snap = state.get_pending_gateway_approval("local-sess").unwrap();
        assert_eq!(
            state.resolve_gateway_approval(
                "local-sess",
                "once",
                false,
                None,
                Some(&snap.request_id)
            ),
            1
        );
        assert_eq!(
            state.resolve_gateway_approval("local-sess", "once", false, None, None),
            0
        );
        let res = h.join().unwrap();
        assert!(res.approved && res.user_approved);
    }
}

#[test]
fn card_deny_only_and_text_deny_only_restrictions_enforced() {
    let state = Arc::new(ApprovalState::new(false));
    let config = Arc::new(ApprovalConfig {
        mode: ApprovalMode::Manual,
        timeout_seconds: 10,
        ..ApprovalConfig::default()
    });
    state.register_gateway_notify("card-sess", Arc::new(|_| Ok(())));

    let s = Arc::clone(&state);
    let c = Arc::clone(&config);
    let h = thread::spawn(move || {
        let ctx = ApprovalContext::gateway("card-sess", "telegram");
        let env = DetectionEnv::default();
        let params = GuardParams {
            state: &s,
            config: &c,
            ctx: &ctx,
            env: &env,
            prompter: None,
            smart_reviewer: None,
            blocked_scripts_hermes_home: None,
        };
        check_all_command_guards("rm -rf build_out", "local", false, &params)
    });

    wait_until(|| state.has_blocking_approval("card-sess"), "card pending");
    let snap = state.get_pending_gateway_approval("card-sess").unwrap();

    // Entry is born card_deny_only = true: card approve tap must be rejected (0).
    assert_eq!(
        state.resolve_gateway_approval_card("card-sess", "once", Some(&snap.request_id), None),
        0
    );
    // Missing request_id resolves nothing.
    assert_eq!(
        state.resolve_gateway_approval_card("card-sess", "deny", None, None),
        0
    );

    // Restrict text too: text approval returns None.
    state.restrict_gateway_approval_text_to_deny("card-sess", &snap.request_id);
    assert_eq!(
        state.approve_gateway_text_requests("card-sess", "once", &[&snap.request_id]),
        None
    );

    // Lift card restriction -> card approve now succeeds.
    state.restrict_gateway_approval_card_to_deny("card-sess", &snap.request_id, false);
    assert_eq!(
        state.resolve_gateway_approval_card("card-sess", "once", Some(&snap.request_id), None),
        1
    );
    assert!(h.join().unwrap().approved);
}

#[test]
fn coalescing_adopts_session_and_reprompts_on_once() {
    let state = Arc::new(ApprovalState::new(false));
    let config = Arc::new(ApprovalConfig {
        mode: ApprovalMode::Manual,
        timeout_seconds: 10,
        ..ApprovalConfig::default()
    });
    let notify_count = Arc::new(Mutex::new(0usize));
    {
        let nc = Arc::clone(&notify_count);
        state.register_gateway_notify(
            "coal-sess",
            Arc::new(move |_| {
                *nc.lock().unwrap() += 1;
                Ok(())
            }),
        );
    }

    let spawn_waiter = |cmd: &'static str| {
        let s = Arc::clone(&state);
        let c = Arc::clone(&config);
        thread::spawn(move || {
            let ctx = ApprovalContext::gateway("coal-sess", "telegram");
            let env = DetectionEnv::default();
            let params = GuardParams {
                state: &s,
                config: &c,
                ctx: &ctx,
                env: &env,
                prompter: None,
                smart_reviewer: None,
                blocked_scripts_hermes_home: None,
            };
            check_all_command_guards(cmd, "local", false, &params)
        })
    };

    // Two identical concurrent waits coalesce into ONE notification; answering "once" lets
    // the leader proceed and forces the follower to issue ONE fresh prompt.
    let h1 = spawn_waiter("rm -rf shared_tmp");
    wait_until(|| *notify_count.lock().unwrap() == 1, "leader notified");
    let h2 = spawn_waiter("rm -rf shared_tmp");
    thread::sleep(Duration::from_millis(40));
    assert_eq!(
        *notify_count.lock().unwrap(),
        1,
        "identical concurrent request must coalesce behind leader"
    );

    assert_eq!(
        state.resolve_gateway_approval("coal-sess", "once", false, None, None),
        1
    );
    // Follower re-prompts because "once" only covers the leader.
    wait_until(|| *notify_count.lock().unwrap() == 2, "follower reprompted");
    assert_eq!(
        state.resolve_gateway_approval("coal-sess", "session", false, None, None),
        1
    );

    assert!(h1.join().unwrap().approved);
    assert!(h2.join().unwrap().approved);
}

#[test]
fn canonical_approval_choice_maps_aliases_narrowly_and_refuses_unknown() {
    assert_eq!(canonical_approval_choice("approve"), "once");
    assert_eq!(canonical_approval_choice("  APPROVED "), "once");
    assert_eq!(canonical_approval_choice("allow"), "once");
    assert_eq!(canonical_approval_choice("SESSION"), "session");
    assert_eq!(canonical_approval_choice("always"), "always");
    assert_eq!(canonical_approval_choice("deny"), "deny");
    assert_eq!(canonical_approval_choice("bogus"), "bogus");

    // Unrecognized gateway answer fails closed (allow-list, not deny-list).
    let state = Arc::new(ApprovalState::new(false));
    let config = Arc::new(ApprovalConfig {
        mode: ApprovalMode::Manual,
        timeout_seconds: 10,
        ..ApprovalConfig::default()
    });
    state.register_gateway_notify("unrec", Arc::new(|_| Ok(())));
    let s = Arc::clone(&state);
    let c = Arc::clone(&config);
    let h = thread::spawn(move || {
        let ctx = ApprovalContext::gateway("unrec", "telegram");
        let env = DetectionEnv::default();
        let params = GuardParams {
            state: &s,
            config: &c,
            ctx: &ctx,
            env: &env,
            prompter: None,
            smart_reviewer: None,
            blocked_scripts_hermes_home: None,
        };
        check_all_command_guards("rm -rf x", "local", false, &params)
    });
    wait_until(|| state.has_blocking_approval("unrec"), "unrec pending");
    assert_eq!(
        state.resolve_gateway_approval("unrec", "maybe_later", false, None, None),
        1
    );
    let res = h.join().unwrap();
    assert!(!res.approved);
    assert_eq!(res.outcome.as_deref(), Some("unrecognized_answer"));
}

/// Hermes v1.0.8, `resolve_gateway_approval_card` and `may_answer`: the tap of a person counts only with the authority
/// of the request. A surface of the host has no person.
#[test]
fn a_card_takes_the_answer_only_of_who_may_give_it() {
    let nobody_special = SlashAccessPolicy::default();
    let person = |actor_id| Answerer {
        actor_id,
        policy: AnswerPolicy::Chat(&nobody_special),
        admitted: true,
    };
    let state = ApprovalState::new(false);
    let request = GatewayApprovalRequest {
        request_id: "request-1".to_owned(),
        command: "rm -rf build".to_owned(),
        pattern_key: "recursive delete".to_owned(),
        pattern_keys: vec!["recursive delete".to_owned()],
        description: "recursive delete".to_owned(),
        allow_permanent: true,
        allow_session: true,
        smart_denied: false,
        timeout_s: 10,
    };
    let authority = PromptAuthority {
        requester_id: "alice".to_owned(),
        chat_type: "group".to_owned(),
        approvers: vec!["bob".to_owned()],
        ..PromptAuthority::default()
    };
    let tap = |choice, answerer: Option<&Answerer<'_>>| {
        state.resolve_gateway_approval_card("group-chat", choice, Some("request-1"), answerer)
    };
    thread::scope(|scope| {
        let waiter = scope.spawn(|| {
            let shown: GatewayNotifyCb = Arc::new(|_| Ok(()));
            state.await_gateway_decision(
                &ApprovalContext::gateway("group-chat", "telegram"),
                &shown,
                request,
                "rm -rf build",
                &authority,
                10,
            )
        });
        wait_until(|| state.has_blocking_approval("group-chat"), "card pending");
        // Only the plain word `deny` passes a card that may only refuse, before it takes its normal form.
        assert_eq!(tap(" DENY ", None), 0);
        state.restrict_gateway_approval_card_to_deny("group-chat", "request-1", false);
        assert_eq!(tap("once", Some(&person("mallory"))), 0);
        assert_eq!(tap("once", Some(&person(""))), 0);
        assert_eq!(tap("once", Some(&person("bob"))), 1);
        let decision = waiter.join().unwrap();
        assert_eq!(decision.choice.as_deref(), Some("once"));
    });
}

/// Hermes v1.0.8, `_permanent_approved_by_home`: an "always" counts only in the profile where a person gave it.
#[test]
fn an_always_answer_stays_in_its_profile() {
    let state = ApprovalState::new(false);
    let work = Some("/home/testuser/.hermes/profiles/work");
    state.approve_permanent(None, "recursive delete");
    assert!(state.is_permanently_approved(None, "recursive delete"));
    assert!(!state.is_permanently_approved(work, "recursive delete"));

    state.approve_permanent(work, "git force push");
    assert!(state.is_permanently_approved(work, "git force push"));
    assert!(!state.is_permanently_approved(None, "git force push"));

    let config = ApprovalConfig {
        mode: ApprovalMode::Manual,
        command_allowlist: vec!["recursive delete".to_owned()],
        ..ApprovalConfig::default()
    };
    let decide = |ctx: &ApprovalContext, config: &ApprovalConfig| {
        let params = GuardParams {
            state: &state,
            config,
            ctx,
            env: &DetectionEnv::default(),
            prompter: None,
            smart_reviewer: None,
            blocked_scripts_hermes_home: None,
        };
        check_all_command_guards("rm -rf build", "local", false, &params).approved
    };
    let launch = ApprovalContext {
        is_cron: true,
        ..ApprovalContext::default()
    };
    let routed = ApprovalContext {
        profile_routed_home: work.map(str::to_owned),
        ..launch.clone()
    };
    let none_in_file = ApprovalConfig {
        command_allowlist: Vec::new(),
        ..config.clone()
    };
    assert!(decide(&launch, &config));
    assert!(!decide(&routed, &none_in_file));
}

/// Hermes v1.0.8, `clear_session`: the number of refusals in a row stays when the session ends.
#[test]
fn the_end_of_a_session_keeps_its_refusals() {
    let state = ApprovalState::new(false);
    state.record_denial("session");
    state.record_denial("session");
    state.approve_session("session", "recursive delete");
    state.clear_session("session");
    assert_eq!(state.denial_count("session"), 2);
    assert!(!state.is_approved("session", "recursive delete"));
}
