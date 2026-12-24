//! The first start of Hermes on a computer: whether the app shows the chat that helps a new user, and the free model
//! that this chat can use.

use serde_json::{Map, Value, json};

use super::{
    super::step::{Step, except, is_a, log_error, new},
    Request,
};
use crate::rules::{
    HermesError, Rule,
    live::Live,
    macros::inner,
    values::{Plain, Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    inner!(
        "tui_gateway.methods_onboarding:_run_state",
        |call, assume_fresh: bool| async {
            run_state(&Live::name(call, STAMP), assume_fresh).await
        }
    ),
    inner!(
        "tui_gateway.methods_onboarding:_due_now",
        |call, assume_fresh: bool| async { due(&Live::name(call, STAMP), assume_fresh).await }
    ),
    inner!("tui_gateway.methods_onboarding:_due_stamp", |call| async {
        stamp(&Live::name(call, STAMP)).await
    }),
    inner!(
        "tui_gateway.methods_onboarding:_shared_nous_store",
        |call| async {
            let any = Live::name(call, STAMP);
            let items = match any
                .made_by("hermes_cli.auth_nous:_nous_shared_store_path", ())
                .await
            {
                // A test may not read the file of the real user.
                Err(error) if is_a(&any, &error, &["builtins:RuntimeError"]).await? => Vec::new(),
                path => vec![path?],
            };
            Ok(Tuple { items })
        }
    ),
    inner!("tui_gateway.methods_onboarding:_version", |call| async {
        let path = Live::argument(call, "path");
        let version = path.other("utils:file_cache_version");
        match version
            .make_named("", [&path], json!({"always_digest": true}))
            .await
        {
            Err(error) if is_a(&path, &error, &["builtins:OSError"]).await? => Ok(None),
            version => version,
        }
    }),
    inner!(
        "tui_gateway.methods_onboarding:start_due_boot",
        |call| async {
            let any = Live::name(call, STAMP);
            let finish = any
                .other("hermes_cli.onboarding_due:begin_boot")
                .part_of("", [&any])
                .await?;
            let work = any.callback(COMPUTE, json!({}), &[]).await?;
            // The end of this work also marks the start as done when the work fails.
            begin(
                &any,
                &finish,
                json!({"name": "onboarding-due", "args": Tuple { items: (work,) }}),
            )
            .await
        }
    ),
    inner!(COMPUTE, |call| async {
        let any = Live::name(call, STAMP);
        any.function::<Value>(&format!("{BOOT}:wait_for_record"), ())
            .await?;
        any.function::<Value>("tui_gateway.server:_due_now", ())
            .await
    }),
    inner!(
        "tui_gateway.methods_onboarding:begin_local_desktop_boot",
        |call| async { begin_boot(&Live::name(call, STAMP)).await }
    ),
    inner!("tui_gateway.methods_onboarding:_active_run", |call| async {
        open_run(&Live::name(call, STAMP)).await
    }),
    function!("tui_gateway.methods_free_tier:_.free_tier.status", |call| {
        let request = Request::of(&call)?;
        let answer = free_model(&request.any).await;
        said(&request, 5090, answer)
    }),
    inner!(
        "tui_gateway.methods_free_tier:_trial_claimable",
        |call| async {
            let blocker: Value = Live::name(call, "hermes_cli.welcome_trial:claim_blocker")
                .call("", ())
                .await?;
            Ok(blocker.is_null())
        }
    ),
    function!(
        "tui_gateway.methods_free_tier:_.free_tier.provision",
        |call| {
            let request = Request::of(&call)?;
            let answer = claim(&request).await;
            said(&request, 5092, answer)
        }
    ),
    function!(
        "tui_gateway.methods_free_tier:_.free_tier.ack_notice",
        |call| {
            let request = Request::of(&call)?;
            let shown = request
                .any
                .function(&format!("{GUEST}:mark_guest_notice_shown"), ())
                .await;
            said(
                &request,
                5091,
                shown.map(|shown: Value| json!({"acked": is_true(&shown)})),
            )
        }
    ),
    function!(
        "tui_gateway.methods_free_tier:_.free_tier.claim_nudge",
        |call| { nudge(&Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_free_tier:_.free_tier.challenge_result",
        |call| {
            let request = Request::of(&call)?;
            let record = request
                .any
                .other("hermes_cli.anon_challenge:record_host_outcome");
            let attempt = request.given("attempt").unwrap_or(json!(0));
            let given = |name: &str| {
                request
                    .given(name)
                    .ok_or_else(|| HermesError::new("builtins:KeyError", name))
            };
            async {
                let accepted: Value = record
                    .call("", (given("url")?, attempt, given("outcome")?))
                    .await?;
                Ok(request.ok(json!({"accepted": accepted})))
            }
            .await
        }
    ),
];

const STAMP: &str = "tui_gateway.server:_due_stamp";
const COMPUTE: &str = "tui_gateway.methods_onboarding:start_due_boot.<locals>.compute";
const BOOT: &str = "hermes_cli.free_tier_bootstrap";
const GUEST: &str = "hermes_cli.anon_auth";
const OFFER: &str = "hermes_cli.free_tier_offer";

fn said(request: &Request<'_>, code: i64, answer: Step<Value>) -> Step<Value> {
    Ok(match except(answer)? {
        Ok(answer) => request.ok(answer),
        Err(error) => request.no(code, error.text()),
    })
}

/// Starts work beside this one. It sees the same context.
async fn begin(any: &Live<'_>, work: &Live<'_>, named: Value) -> Step<()> {
    let thread = any.other("agent.memory_provider:spawn_context_thread");
    thread
        .part_of_named("", [work], named)
        .await?
        .call("start", ())
        .await
}

/// Whether the chat for a new user must start, and which one is open.
async fn run_state(any: &Live<'_>, is_fresh: bool) -> Step<Map<String, Value>> {
    let now = any.other("tui_gateway.server:_due_now");
    let is_local: bool = any
        .function(&format!("{GUEST}:on_local_desktop_backend"), ())
        .await?;
    let mut state: Map<String, Value> = if !is_local {
        let run: Value = should_run(any, is_fresh).await?;
        Map::from_iter([
            ("run".to_owned(), run),
            ("eligible".to_owned(), false.into()),
        ])
    } else if is_fresh {
        now.call_named("", (), json!({"assume_fresh": true}))
            .await?
    } else {
        any.other("hermes_cli.onboarding_due:read")
            .call_named("", [now], json!({"stamp": any}))
            .await?
    };
    state.extend(
        any.function::<Map<_, _>>("tui_gateway.server:_active_run", ())
            .await?,
    );
    Ok(state)
}

async fn should_run(any: &Live<'_>, is_fresh: bool) -> Step<Value> {
    let ask = any.other("hermes_cli.onboarding_run:should_run");
    ask.call_named("", (), json!({"assume_fresh": is_fresh}))
        .await
}

/// The folder of the default profile. The chat for a new user runs there, not in the profile of the program.
async fn home<'a>(any: &Live<'a>) -> Step<Option<Live<'a>>> {
    any.made_by("tui_gateway.server:_profile_home", ["default"])
        .await
}

async fn due(any: &Live<'_>, is_fresh: bool) -> Step<Value> {
    let home = home(any)
        .await?
        .map(|home| new("builtins:str", [home], json!({})));
    let ask = any.other("hermes_cli.welcome_trial:inference_available");
    let ask = ask.call_named::<Value>("", (), json!({"assume_fresh": is_fresh}));
    let folder = json!({"profile_home": home});
    let scope = any.other("tui_gateway.server:_session_profile_runtime_scope");
    let can_answer = scope.within("", [folder], ask).await?;
    Ok(json!({"run": should_run(any, is_fresh).await?, "eligible": can_answer}))
}

/// The state of all files that decide about the first chat: the settings, the logins and the rules of an admin.
async fn stamp<'a>(any: &Live<'a>) -> Step<Tuple<Vec<Option<Live<'a>>>>> {
    let root = any.other("hermes_constants:get_default_hermes_root");
    let home = match home(any).await? {
        Some(home) => home,
        None => root.part_of("", ()).await?,
    };
    let home = any.other("pathlib:Path").part_of("", [home]).await?;
    let managed = any
        .made_by("hermes_cli.managed_scope:get_managed_dir", ())
        .await?;
    let file = |folder: &Live<'_>, name: &str| new("operator:truediv", (folder, name), json!({}));
    let mut paths = vec![file(&root.part_of("", ()).await?, "config.yaml")];
    paths.extend(["config.yaml", ".env", "auth.json"].map(|name| file(&home, name)));
    let shared = any
        .other("tui_gateway.server:_shared_nous_store")
        .part_of("", ())
        .await?;
    for at in 0..shared.length().await? {
        paths.push(json!(shared.item(at).await?));
    }
    if let Some(managed) = managed {
        paths.extend(["config.yaml", ".env"].map(|name| file(&managed, name)));
    }
    let version = any.other("tui_gateway.server:_version");
    let mut items = Vec::new();
    for path in paths {
        items.push(version.make("", [path]).await?);
    }
    Ok(Tuple { items })
}

/// The app on this computer has connected. The first time, the program finds out whether this is a new user. Later, it
/// repeats only what failed.
async fn begin_boot(any: &Live<'_>) -> Step<()> {
    let started = any.other("tui_gateway.server:_local_desktop_boot_started");
    let lock = any.other("tui_gateway.server:_local_desktop_boot_lock");
    let is_first = lock.hold("", async {
        let is_started: bool = started.field("").await?;
        let names = any.other("tui_gateway.server:__dict__");
        names.put("", "_local_desktop_boot_started", true).await?;
        Ok(!is_started)
    });
    let is_first = is_first.await?;
    let work = async {
        if !is_first {
            let again = any.other(&format!("{BOOT}:resettle_after_failed_boot"));
            return begin(any, &again, json!({"name": "free-tier-resettle"})).await;
        }
        any.function::<Value>(&format!("{BOOT}:start_background_bootstrap"), ())
            .await?;
        any.function::<Value>("tui_gateway.server:start_due_boot", ())
            .await
            .map(drop)
    };
    let app = any.other("hermes_cli.process_identity:serving_local_desktop");
    // The app can use another profile, but these records belong to the profile of the program.
    let profile =
        any.other("tui_gateway.launch_profile_policy:launch_profile_scope_if_multiplexed");
    profile.within("", (), app.within("", [true], work)).await
}

async fn open_run(any: &Live<'_>) -> Step<Value> {
    let place = any.other("tui_gateway.server:_profile_db");
    let place = place
        .open(
            "",
            [any.other("tui_gateway.server:_ONBOARDING_PROFILE")],
            json!({}),
        )
        .await?;
    let db = place.object().ok();
    let work = async {
        let store = any.other("tui_gateway.server:_persistence_for");
        let store = store.open("", [&db], json!({})).await?;
        let work = async {
            let none = json!({"session_id": null, "run_id": null});
            let Some(db) = &db else { return Ok(none) };
            let named = json!({"persistence": store.object().ok()});
            let find = any.other("agent.onboarding_record:active_session_id");
            let id: Value = find.call_named("", [db], named.clone()).await?;
            if !is_true(&id) {
                return Ok(json!({"session_id": id, "run_id": null}));
            }
            let load = any.other("agent.onboarding_record:load");
            let run = match load.make_named("", (db, &id), named).await? {
                Some(record) => record.call("get", ["run_id"]).await?,
                None => Value::Null,
            };
            Ok(json!({"session_id": id, "run_id": run}))
        };
        let work = work.await;
        store.leave(work).await
    };
    let work = work.await;
    place.leave(work).await
}

/// The state of the free model. This only reads: it never makes an account.
async fn free_model(any: &Live<'_>) -> Step<Value> {
    let guest = |name: &str| any.other(&format!("{GUEST}:{name}"));
    let has_guest: Value = guest("has_guest").call("", ()).await?;
    let is_open: Value = guest("free_inference_active").call("", ()).await?;
    let can_use = if is_true(&is_open) {
        is_open.clone()
    } else {
        claimable(any).await?
    };
    let news = is_true(&is_open) && is_true(&guest("guest_notice_pending").call("", ()).await?);
    let mut state = json!({
        "has_guest": has_guest, "enabled": can_use, "available": is_open, "notice_pending": news,
        "model": guest("GUEST_MODEL").field::<Value>("").await?,
        "label": guest("FREE_TIER_LABEL").field::<Value>("").await?,
    });
    let offer = |name: &str| any.other(&format!("{OFFER}:{name}"));
    for (key, kind) in [
        ("nudge_due_in", "TRIAL"),
        ("connector_nudge_due_in", "CONNECTOR"),
    ] {
        let wait: Value = offer("offer_due_in").call("", [offer(kind)]).await?;
        if !wait.is_null() {
            state[key] = wait;
        }
    }
    if is_true(&can_use) && !is_true(&has_guest) {
        add_failure(any, &mut state).await?;
    }
    let question: Option<Plain> = any
        .function("hermes_cli.anon_challenge:pending_challenge", ())
        .await?;
    if let Some(question) = question.filter(|Plain(question)| is_true(question)) {
        state["challenge"] = question.into();
    }
    Ok(state)
}

async fn claimable(any: &Live<'_>) -> Step<Value> {
    any.function("tui_gateway.server:_trial_claimable", ())
        .await
}

/// Why there is no account, when the last try failed.
async fn add_failure(any: &Live<'_>, state: &mut Value) -> Step<()> {
    let failure: Option<Plain> = any
        .function(&format!("{GUEST}:last_mint_failure"), ())
        .await?;
    if let (Some(state), Some(Plain(Value::Object(failure)))) = (state.as_object_mut(), failure) {
        state.extend(
            failure
                .into_iter()
                .map(|(name, value)| (name, Plain(value).into())),
        );
    }
    Ok(())
}

/// The person tries again to get the free model.
async fn claim(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    if is_true(&claimable(any).await?) {
        let claim = any.other("hermes_cli.welcome_trial:claim_desktop_free_tier");
        match claim
            .call_named::<Value>("", (), json!({"force": true}))
            .await
        {
            Err(error) if is_a(any, &error, &["hermes_cli.auth_constants:AuthError"]).await? => {
                let log = any.other("tui_gateway.methods_free_tier:logger");
                log.call::<()>("info", ("welcome trial claim failed: %s", &error))
                    .await?;
            }
            claimed => drop(claimed?),
        }
        if !request.is_set("profile") {
            any.function::<Value>(&format!("{BOOT}:refresh_record"), ())
                .await?;
        }
    }
    let has_guest: Value = any.function(&format!("{GUEST}:has_guest"), ()).await?;
    let is_open: Value = any
        .function(&format!("{GUEST}:free_inference_active"), ())
        .await?;
    let can_use = if is_true(&is_open) {
        is_open
    } else {
        claimable(any).await?
    };
    let mut state = json!({"has_guest": has_guest, "enabled": can_use});
    if is_true(&can_use) && !is_true(&has_guest) {
        add_failure(any, &mut state).await?;
    }
    Ok(state)
}

/// Takes the offer to sign in. Only one window gets it.
async fn nudge(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let offer = any.other(&format!("{OFFER}:claim_offer"));
    let taken = if request.is_set("kind") {
        offer.call("", [request.given("kind")]).await
    } else {
        offer.call("", [any.other(&format!("{OFFER}:TRIAL"))]).await
    };
    match except(taken)? {
        Ok(taken) => Ok(request.ok(json!({"claimed": is_true(&taken)}))),
        Err(error) => {
            let module = "tui_gateway.methods_free_tier";
            log_error(
                any,
                module,
                "warning",
                "free_tier.claim_nudge failed",
                &error,
            )
            .await?;
            Ok(request.no(5093, error.text()))
        }
    }
}
