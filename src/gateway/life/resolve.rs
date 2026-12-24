//! Which gateway serves the home of a client, and how the client can reach it. It is a part of
//! `gateway/control_resolve.py` of Hermes.
//!
//! A client asks this on the control socket. The gateway answers only for its own home and for the profiles in it, and
//! it checks the path before it opens anything there. The answer has no login in it.

use std::path::PathBuf;

use serde_json::{Value, json};

use super::homes::as_path;
use crate::gateway::{
    commands::step::Step,
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Items, Tuple, is_word},
    },
};

const RUNTIME: &str = "hermes_cli.gateway_runtime";
const LOCK: &str = "hermes_cli.gateway_lock_repair:lock_decision";
const REQUESTED: &str = "gateway.control_resolve:_requested_home";
const IS_OURS: &str = "gateway.control_resolve:_in_scope";
const CONTAINED: &str = "gateway.control_resolve:_contained_home";
const VERDICT: &str = "gateway.control_resolve:_verdict";
const VERSION: &str = "gateway.control_resolve:_install_code_sha";
const RESOLVE: &str = "gateway.control_resolve:resolve_profile";
const HANDLE: &str = "gateway.control_resolve:resolve_profile_handler.<locals>.handle";
const WITHIN: &str = "gateway.control_resolve:_contained_home.<locals>.<lambda>";

pub(super) const RULES: &[Rule] = &[
    flow!(VERSION, |call| async {
        let version = "hermes_cli.version_info:installed_commit_sha";
        Live::name(call, version).call::<Value>("", ()).await
    }),
    flow!(CONTAINED, |call, own: HermesPath| async {
        let near = Live::name(call, LOCK);
        let requested = as_path(canonical(&near, near.given("home")).await?);
        let is_ours: Value = near.function(IS_OURS, (&requested, &own)).await?;
        if !is_true(&is_ours) {
            return Ok(None);
        }
        // Another program can have put a lock in the way of this home. Its home must be one of ours too.
        let within = near
            .callback(WITHIN, json!({"own": own}), &["target"])
            .await?;
        let find = near.other(&format!("{RUNTIME}:_overlay_owner_home"));
        let find = find.make_named("", [&requested], json!({"within": within}));
        let owner = match near.within("", [&requested], find).await {
            Err(error) if error.class_name() == "OverlayOutsideScope" => return Ok(None),
            owner => owner?,
        };
        Ok::<_, HermesError>(Some(as_path(canonical(&near, owner).await?)))
    }),
    inner!(WITHIN, |call| async {
        let target = Live::argument(call, "target");
        let home = as_path(canonical(&target, &target).await?);
        target
            .function::<Value>(IS_OURS, (home, target.given("own")))
            .await
    }),
    flow!(VERDICT, |call,
                    requested: Option<HermesPath>,
                    own: HermesPath| async {
        let payload = &Live::argument(call, "payload");
        verdict(payload, requested, &own).await
    }),
    flow!(RESOLVE, |call, home: Value| async {
        let near = &Live::name(call, RESOLVE);
        resolve(near, home).await
    }),
    flow!(
        "gateway.control_resolve:resolve_profile_handler",
        |call| async {
            let identify = Live::argument(call, "identify");
            let known = json!({"identify": identify});
            identify
                .callback(HANDLE, known, &["request", "own_home"])
                .await
        }
    ),
    inner!(HANDLE, |call| async {
        let request = Live::argument(call, "request");
        let home: Value = request.function(REQUESTED, [&request]).await?;
        let about =
            json!({"identify": request.given("identify"), "own_home": request.given("own_home")});
        request
            .other(RESOLVE)
            .call_named::<Value>("", [home], about)
            .await
    }),
];

/// The path of a home without links.
async fn canonical(near: &Live<'_>, home: impl serde::Serialize) -> Step<PathBuf> {
    let home: Value = near
        .function(&format!("{RUNTIME}:_canonical_home"), [home])
        .await?;
    let HermesPath { path } = near.function("pathlib:Path", [home]).await?;
    Ok(path)
}

type Verdict<'a> = Tuple<(Option<&'static str>, Live<'a>)>;

/// How this gateway serves the home: `self` for its own one, `host` for a profile in it.
async fn verdict<'a>(
    payload: &Live<'a>,
    requested: Option<HermesPath>,
    own: &HermesPath,
) -> Step<Verdict<'a>> {
    const NOT_OURS: &str = "profile_mismatch";
    let runtime = |name: &str| payload.other(&format!("{RUNTIME}:{name}"));
    let Some(requested) = requested else {
        let reason = json!({"reason_code": NOT_OURS});
        let discovery = runtime("GatewayDiscovery");
        let verdict = discovery
            .part_of_named("", ["inaccessible"], reason)
            .await?;
        return Ok(Tuple {
            items: (None, verdict),
        });
    };
    if requested == *own {
        let verdict = runtime("_endpoint")
            .part_of("", (payload, requested))
            .await?;
        return Ok(Tuple {
            items: (Some("self"), verdict),
        });
    }
    let about = json!({"control_home": own});
    let mut verdict = runtime("_endpoint")
        .part_of_named("", (payload, &requested), about)
        .await?;
    let state: Value = verdict.field("state").await?;
    let reason: Value = verdict.field("reason_code").await?;
    if is_word(&state, "inaccessible") && is_word(&reason, NOT_OURS) {
        let look = async {
            let parked = runtime("_parked_by_multiplexer")
                .make("", (payload, &requested))
                .await?;
            match parked {
                Some(parked) if parked.is_true().await? => Ok(parked),
                _ => {
                    runtime("_missing_owner_verdict")
                        .part_of("", [&requested])
                        .await
                }
            }
        };
        verdict = payload.other(LOCK).within("", [&requested], look).await?;
    }
    Ok(Tuple {
        items: (Some("host"), verdict),
    })
}

async fn resolve(near: &Live<'_>, home: Value) -> Step<Value> {
    let runtime = |name: &str| near.other(&format!("{RUNTIME}:{name}"));
    let own = as_path(canonical(near, near.given("own_home")).await?);
    let requested: Option<HermesPath> = near.function(CONTAINED, (home, &own)).await?;
    let payload: Value = near.given("identify").call("", ()).await?;
    let found = near
        .other(VERDICT)
        .part_of("", (payload, &requested, &own))
        .await?;
    let control: Value = found.value(0).await?;
    let Some(verdict) = found.item(1).await? else {
        return Err(HermesError::new(
            "builtins:TypeError",
            "there is no verdict",
        ));
    };
    let root = "hermes_constants:get_default_hermes_root";
    let root: HermesPath = near.function(root, ()).await?;
    let mut homes = vec![own, root];
    homes.extend(requested.filter(|_| is_true(&control)));
    let homes = near.other("builtins:set").part_of("", [homes]).await?;
    let is_open: Value = runtime("attachable").call("", [&verdict]).await?;
    let mut endpoint = Value::Null;
    if let Some(place) = verdict.child("endpoint").await? {
        let client = |name: &str| near.other(&format!("hermes_cli.gateway_client:{name}"));
        endpoint = runtime("endpoint_payload").call("", [&place]).await?;
        let Items(target): Items<Value> =
            client("gateway_ws_target").call("", (&place, "")).await?;
        endpoint["ws_url"] = target.into_iter().next().unwrap_or_default();
        endpoint["ws_protocol"] = client("GATEWAY_WS_PROTOCOL").field("").await?;
        endpoint["ticket_protocol_prefix"] = client("GATEWAY_WS_TICKET_PREFIX").field("").await?;
    }
    let message = if is_true(&is_open) {
        Value::Null
    } else {
        near.function(
            "hermes_cli.gateway_runtime_attach:failure_message",
            [&verdict],
        )
        .await?
    };
    let protocol = "gateway.control_resolve:RESOLVE_PROTOCOL";
    Ok(json!({
        "resolve_protocol": near.other(protocol).field::<Value>("").await?,
        "state": verdict.field::<Value>("state").await?,
        "reason_code": verdict.field::<Value>("reason_code").await?,
        "detail": verdict.field::<Value>("detail").await?,
        "attachable": is_open,
        "update_fenced": runtime("_update_fenced").call::<Value>("", [homes]).await?,
        "control": control, "message": message, "endpoint": endpoint,
        "install_code_sha": near.function::<Value>(VERSION, ()).await?,
    }))
}
