//! Telegram can send a `/restart` again to the new gateway. Without this look the gateway starts again and again.

use serde_json::Value;

use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    busy::NONE,
    python::parse,
    rules::{
        Rule,
        live::Live,
        values::{HermesPath, is_true, is_word},
    },
};

const FILE: &str = ".restart_last_processed.json";
/// An older file says nothing, because a gateway that crashed can leave it.
const OLDEST: f64 = 300.0;
/// Without the file only a gateway that a `/restart` started does not obey, and only so long after its start.
const JUST_NOW: f64 = 60.0;
const FROM_RESTART: &str = "_booted_from_restart";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[turn!(
    "gateway.run_busy:GatewayBusySessionMixin._is_stale_restart_redelivery",
    |call| async {
        let Some(event) = Live::optional(call, "event") else {
            return Ok(false);
        };
        is_old(&Live::argument(call, "self"), &event).await
    }
)];

async fn is_old(run: &Live<'_>, event: &Live<'_>) -> Done<bool> {
    let source = event.child("source").await?;
    let number: Value = event.field("platform_update_id").await?;
    let Some(source) = source.filter(|_| !number.is_null()) else {
        return Ok(false);
    };
    let app: Done<Value> = source.field("platform.value").await;
    if !except(app)?.is_ok_and(|app| is_word(&app, "telegram")) {
        return Ok(false);
    }
    let home: HermesPath = run.other("gateway.run:_hermes_home").field("").await?;
    let file = home.path.join(FILE);
    let now = async || run.function::<f64>("time:time", NONE).await;
    if !file.exists() {
        let start = run.known_field::<f64>("_startup_time").await?;
        let is_new = now().await? - start.unwrap_or_default() < JUST_NOW;
        return Ok(is_new && take_start(run).await?);
    }
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let Ok(note) = parse(text.trim_start_matches('\u{feff}')) else {
        return Ok(false);
    };
    let note = Dictionary::or_empty(Some(&note));
    // Each bot of Telegram counts its messages alone, and more than one bot can use the same profile.
    let bot = note.value("transport_profile");
    if !bot.is_null() {
        let own = "gateway.session_identity:transport_profile_of";
        let own: Value = run.function(own, [&source]).await?;
        if own != bot {
            return Ok(false);
        }
    }
    let last = note.value("update_id").as_i64();
    if note.value("platform") != "telegram" || last.is_none() || number.as_i64() > last {
        return Ok(false);
    }
    // A service can need more time for the restart than the file is good for.
    if take_start(run).await? {
        return Ok(true);
    }
    let asked = note.value("requested_at").as_f64();
    Ok(match asked {
        Some(asked) => now().await? - asked <= OLDEST,
        None => true,
    })
}

/// Whether a `/restart` started this gateway. It counts one time.
async fn take_start(run: &Live<'_>) -> Done<bool> {
    let is_restart = run.known_field::<Value>(FROM_RESTART).await?;
    let is_restart = is_restart.is_some_and(|value| is_true(&value));
    if is_restart {
        run.set(FROM_RESTART, false).await?;
    }
    Ok(is_restart)
}
