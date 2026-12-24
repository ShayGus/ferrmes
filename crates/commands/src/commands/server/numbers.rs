//! The numbers for the makers of Hermes: whether a person wants to give them, and what the app counts. Hermes keeps
//! them on this computer, and sends them only after a yes to that too.

use serde_json::{Map, Value, json};

use super::{
    super::step::{Step, except, is_a},
    Request,
};
use crate::rules::{Rule, live::Live, macros::inner};

/// A number that the app reports, with the function that keeps it. It gets the fields of the request with these names.
macro_rules! report {
    ($name:literal, $keep:literal, $fields:expr, $answer:expr) => {
        function!(
            concat!(
                "tui_gateway.methods_shared_metrics:_.shared_metrics.",
                $name
            ),
            |call| { keep(&Request::of(&call)?, $keep, $fields, $answer).await }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    inner!(
        "tui_gateway.methods_shared_metrics:_shared_metrics_consent",
        |call| async {
            Live::name(call, CONSENT)
                .make("", [Live::argument(call, "cfg")])
                .await
        }
    ),
    inner!(
        "tui_gateway.methods_shared_metrics:_shared_metrics_record_setup_completed",
        |call| async { setup_done(&Live::argument(call, "cfg")).await }
    ),
    function!(
        "tui_gateway.methods_shared_metrics:_.shared_metrics.status",
        |call| { status(&Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_shared_metrics:_.shared_metrics.set",
        |call| { set(&Request::of(&call)?).await }
    ),
    report!(
        "update_run",
        "shared_metrics_update:record_desktop_update",
        &[
            "outcome",
            "failed_stage",
            "duration_ms",
            "mechanism",
            "from_commit_date"
        ],
        Told::Ok
    ),
    report!(
        "desktop_feature_use",
        "shared_metrics_desktop:record_desktop_feature_use",
        &["area"],
        Told::Ok
    ),
    report!(
        "desktop_friction",
        "shared_metrics_desktop:record_desktop_friction",
        &["kind", "detail"],
        Told::Ok
    ),
    report!(
        "desktop_onboarding",
        "shared_metrics_desktop:record_desktop_onboarding",
        &["step", "event"],
        Told::Both
    ),
    report!(
        "desktop_dislike",
        "shared_metrics_desktop:record_desktop_dislike",
        &["signal", "target", "setting"],
        Told::Ok
    ),
    report!(
        "desktop_daily",
        "shared_metrics_desktop:record_desktop_daily",
        &["day", "modes", "actions", "bot_count"],
        Told::Recorded
    ),
    report!(
        "desktop_long_frames",
        "shared_metrics_desktop:record_desktop_long_frames",
        &["day", "frames", "visible_ms", "desktop_os"],
        Told::Recorded
    ),
    report!(
        "desktop_connections",
        "shared_metrics_desktop:record_desktop_connections",
        &["day", "inventory", "used_kinds", "used_count", "switches"],
        Told::Recorded
    ),
];

const CONSENT: &str = "hermes_cli.observability.shared_metrics_consent:consent_state";

/// What the app hears. It sends a number again until it is recorded.
#[derive(Clone, Copy)]
enum Told {
    Ok,
    Recorded,
    Both,
}

async fn keep(request: &Request<'_>, name: &str, fields: &[&str], told: Told) -> Step<Value> {
    let keep = request
        .any
        .other(&format!("hermes_cli.observability.{name}"));
    let named = fields.iter().map(|field| {
        (
            (*field).to_owned(),
            request.given(field).unwrap_or_default(),
        )
    });
    let named: Map<_, _> = named.collect();
    let recorded: Value = keep.call_named("", (), named.into()).await?;
    Ok(request.ok(match told {
        Told::Ok => json!({"ok": true}),
        Told::Recorded => json!({"recorded": recorded}),
        Told::Both => json!({"ok": true, "recorded": recorded}),
    }))
}

async fn consent<'a>(request: &Request<'a>, config: &Live<'_>) -> Step<Option<Live<'a>>> {
    request
        .server("_shared_metrics_consent")
        .make("", [config])
        .await
}

/// What the person said, without a value that nobody wrote.
async fn status(request: &Request<'_>) -> Step<Value> {
    let read = async {
        let config = request.server("_load_cfg").part_of("", ()).await?;
        consent(request, &config).await
    };
    Ok(match except(read.await)? {
        Ok(answer) => request.ok(answer),
        Err(error) => request.no(5095, error.text()),
    })
}

/// Writes both answers. A no to the numbers is also a no to sending them.
async fn set(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let is_yes = |name: &str| request.get(name) == &Value::Bool(true);
    let is_on = is_yes("enabled");
    let sends = is_on && is_yes("send");
    let write = async {
        if any
            .function("hermes_cli.config_backend:supports_file_tooling", ())
            .await?
        {
            let config = request.server("_load_cfg_raw").part_of("", ()).await?;
            let set = any.other("hermes_cli.observability.shared_metrics_consent:set_answer");
            set.call::<Value>("", (&config, is_on, sends)).await?;
            request
                .server("_save_cfg")
                .call::<Value>("", [&config])
                .await?;
            return Ok(config);
        }
        // Another program has the settings, and it can refuse the change as a whole.
        let version = any.other("hermes_cli.observability.shared_metrics_consent:OFFER_VERSION");
        let changes = json!({
            "telemetry.shared_metrics.enabled": is_on, "telemetry.shared_metrics.send": sends,
            "telemetry.shared_metrics.offer_version": version,
        });
        request
            .server("_write_config_changes")
            .call::<Value>("", [changes])
            .await?;
        request.server("_load_cfg_raw").part_of("", ()).await
    };
    let config = match except(write.await)? {
        Ok(config) => config,
        Err(error) => {
            let is_refused =
                is_a(any, &error, &["hermes_cli.config_backend:ConfigWriteError"]).await?;
            return Ok(request.no(if is_refused { 4002 } else { 5096 }, error.text()));
        }
    };
    let tell = any.other("hermes_cli.setup:_record_send_consent_change");
    tell.call_named::<Value>("", (), json!({"enabled": sends}))
        .await?;
    if !is_on {
        let forget = "hermes_cli.observability.shared_metrics_desktop:purge_onboarding_latches";
        any.function::<Value>(forget, ()).await?;
        let home: Value = any.function("hermes_constants:get_hermes_home", ()).await?;
        let forget = "hermes_cli.observability.shared_metrics_process:purge_pending_receipts";
        any.function::<Value>(forget, [home]).await?;
    }
    if is_yes("first_run") {
        let done = request.server("_shared_metrics_record_setup_completed");
        done.call::<Value>("", [&config]).await?;
    }
    Ok(request.ok(consent(request, &config).await?))
}

/// The app has no end of its setup. The first answer comes right after it.
async fn setup_done(config: &Live<'_>) -> Step<()> {
    let config_value: Value = config.field("").await?;
    let provider = config_value
        .pointer("/model/provider")
        .and_then(Value::as_str);
    let provider = provider.filter(|provider| !provider.is_empty());
    let named = json!({"surface": "desktop", "provider": provider});
    let tell = "hermes_cli.observability.shared_metrics_events:record_setup_completed";
    config
        .other(tell)
        .call_named::<Value>("", (), named)
        .await
        .map(drop)
}
