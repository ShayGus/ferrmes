//! Whether a chat sees the warnings of Hermes itself, such as "your credit is low". It is all of
//! `gateway/warning_notifications.py` of Hermes. And the warning that the sign-in of a profile ends soon: all of
//! `gateway/nous_grant_notice.py` of Hermes.

use std::path::Path;

use chrono::DateTime;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    Result, caught,
    objects::{in_thread, shown, translated},
    restart::{read_json, read_text},
    values::{dictionary, is_true},
};
use crate::gateway::{
    files::write_json,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{AnyText, Dict, HermesPath, Record, Set, Tuple},
    },
};

const CATEGORY: &str = "notification_category";
const DIAGNOSTIC: &str = "diagnostic";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.warning_notifications:is_warning_status",
        &[],
        |call, event_type: Value| async {
            if event_type == "warn" {
                return Ok(true);
            }
            let kind = "gateway.warning_notifications:DiagnosticText";
            Live::argument(call, "message").is_one_of(&[kind]).await
        }
    ),
    flow!(
        "gateway.warning_notifications:is_diagnostic_notice",
        &[],
        |call| async {
            let notice = Live::argument(call, "notice");
            let level: Option<Value> = notice.known_field("level").await?;
            if level.is_some_and(|level| level == "warn" || level == "error") {
                return Ok(true);
            }
            let AnyText(key) = notice.known_field("key").await?.unwrap_or_default();
            Ok(key.starts_with("credits."))
        }
    ),
    flow!(
        "gateway.warning_notifications:diagnostic_metadata",
        &[],
        |call| async {
            let event = Live::argument(call, "event");
            let about: Option<Value> = event.known_field("metadata").await?;
            let is_warning = is_diagnostic(about.as_ref()) && event.is_on("internal").await?;
            Ok(if is_warning {
                json!({CATEGORY: DIAGNOSTIC})
            } else {
                json!({})
            })
        }
    ),
    flow!(
        "gateway.warning_notifications:effective_user_config",
        &[],
        |call| async {
            let load = "hermes_cli.config_effective:load_user_config_effective";
            let load = Live::name(call, load);
            if let Ok(Some(settings)) = caught(load.make("", ()).await)?
                && settings.is_one_of(&["builtins:dict"]).await?
            {
                return Ok(Some(settings));
            }
            load.other("builtins:dict").make("", ()).await
        }
    ),
    flow!(
        "gateway.warning_notifications:diagnostic_turn_muted",
        &[],
        |call, display_metadata: Option<Value>| async {
            if !is_diagnostic(display_metadata.as_ref()) {
                return Ok(false);
            }
            let platform = Live::argument(call, "platform");
            let settings = Live::argument(call, "user_config");
            Ok(!shows_warnings(&platform, &settings).await?)
        }
    ),
    flow!(
        "gateway.warning_notifications:diagnostic_wake_muted",
        &[],
        |call| async {
            let event = Live::argument(call, "event");
            let known: Option<Value> = event.known_field("_notification_reply_muted").await?;
            if let Some(Value::Bool(is_muted)) = known {
                return Ok(is_muted);
            }
            if !event.is_on("internal").await? {
                return Ok(false);
            }
            let about: Option<Value> = event.known_field("metadata").await?;
            let platform: Value = event.field("source.platform").await?;
            let is_muted = event.other("gateway.warning_notifications:diagnostic_turn_muted");
            let settings = Live::argument(call, "user_config");
            is_muted.says("", (about, platform, settings)).await
        }
    ),
    flow!(
        "gateway.warning_notifications:render_notification",
        &[],
        |call, diagnostic: Value| async {
            present(&Live::argument(call, "render"), &diagnostic).await
        }
    ),
    flow!(
        "gateway.warning_notifications:present_notification",
        &[],
        |call, diagnostic: Value| async {
            present(&Live::argument(call, "present"), &diagnostic).await
        }
    ),
    flow!(
        "gateway.warning_notifications:warning_notifications_enabled",
        &[],
        |call, user_config: Value| async {
            let platform = Live::argument(call, "platform");
            let settings = if user_config.is_null() {
                let all = "gateway.warning_notifications:effective_user_config";
                json!(platform.made_by(all, ()).await?)
            } else if dictionary(&user_config).is_some() {
                json!(Live::argument(call, "user_config"))
            } else {
                json!({})
            };
            let app = match platform.known_field::<Value>("value").await? {
                Some(app) => app,
                None => platform.field("").await?,
            };
            let look = platform.other("gateway.warning_notifications:resolve_display_setting");
            let setting = (settings, app, "suppress_warning_notifications", false);
            Ok(!look.says("", setting).await?)
        }
    ),
    flow!("gateway.nous_grant_notice:_today", &[], |call| async {
        today(&Live::name(call, "gateway.nous_grant_notice:time")).await
    }),
    flow!("gateway.nous_grant_notice:_target", &[], |call| async {
        target(
            &Live::argument(call, "platform"),
            &Live::argument(call, "home"),
        )
        .await
    }),
    plain!(
        "gateway.nous_grant_notice:_delivered_today",
        &[],
        |_call, home: HermesPath, grant: String, day: String| told(&home.path, &grant, &day)
    ),
    plain!(
        "gateway.nous_grant_notice:mark_sent",
        &[],
        |_call, notice: Record<Notice>, delivered: Set<String>| {
            if let Err(error) = save(&notice.fields, delivered.items) {
                return Some(crate::gateway::rules::Answer::raises(error));
            }
        }
    ),
    flow!(
        "gateway.nous_grant_notice:_message",
        &[],
        |call, status: Dict| async {
            message(&Live::name(call, "gateway.nous_grant_notice:time"), &status).await
        }
    ),
    flow!(
        "gateway.nous_grant_notice:_expiring_status",
        &[],
        |call| async {
            let time = Live::name(call, "gateway.nous_grant_notice:time");
            Ok(ending(&time).await?.map(|status| status.0))
        }
    ),
    flow!("gateway.nous_grant_notice:due_notices", &[], |call| async {
        notices(&Live::argument(call, "runner")).await
    }),
    flow!(
        "gateway.nous_grant_notice:send_nous_grant_notices",
        &[],
        |call| async {
            let runner = Live::argument(call, "runner");
            let due = "gateway.nous_grant_notice:due_notices";
            let due: Vec<Record<Notice>> = in_thread(call, due, json!([runner])).await?;
            if due.is_empty() {
                return Ok(());
            }
            let targets = runner
                .part_of("_served_home_channel_transports", ())
                .await?;
            let targets = targets.items().await?;
            for Record { fields: notice, .. } in due {
                let sent = Box::pin(notice.send(&runner, &targets)).await;
                if caught(sent)?.is_err() {
                    let profile = notice.name();
                    tracing::warn!("Nous grant expiry notice failed for profile {profile}");
                }
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.nous_grant_notice:_deliver",
        &[],
        |call, notice: Record<Notice>| async {
            let targets = Live::argument(call, "targets").items().await?;
            let runner = Live::argument(call, "runner");
            notice.fields.send(&runner, &targets).await
        }
    ),
];

/// Whether Hermes marked the message as a warning of its own.
fn is_diagnostic(about: Option<&Value>) -> bool {
    let about = about.and_then(dictionary);
    about.is_some_and(|about| about.get(CATEGORY).is_some_and(|kind| kind == DIAGNOSTIC))
}

/// Whether the settings let this app show warnings.
async fn shows_warnings(platform: &Live<'_>, settings: impl Serialize) -> Result<bool> {
    let shows = platform.other("gateway.warning_notifications:warning_notifications_enabled");
    shows.says("", (platform, settings)).await
}

/// Shows a message, if the settings allow it. Says whether it did.
async fn present(show: &Live<'_>, is_warning: &Value) -> Result<bool> {
    let settings = show.given("user_config");
    if is_true(is_warning) && !shows_warnings(&show.given("platform"), settings).await? {
        return Ok(false);
    }
    show.call::<Value>("", ()).await?;
    Ok(true)
}

/// Where a profile notes which chats have the warning of this day.
const NOTE: &str = "nous_grant_notice.json";

/// The warning that the sign-in of a profile ends soon.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct Notice {
    /// `None` for the main profile.
    profile: Option<String>,
    home: HermesPath,
    grant_obtained_at: String,
    day: String,
    message: String,
    /// The chats that have the warning of this day.
    delivered: Set<String>,
}

async fn today(time: &Live<'_>) -> Result<String> {
    let now = "gateway.nous_grant_notice:datetime.now";
    let utc = time.other("gateway.nous_grant_notice:UTC");
    let now = time.made_by(now, [utc]).await?;
    match now {
        Some(now) => now.part_of("date", ()).await?.call("isoformat", ()).await,
        None => Err(HermesError::new("builtins:TypeError", "there is no time")),
    }
}

async fn target(platform: &Live<'_>, home: &Live<'_>) -> Result<String> {
    let app: Value = platform.field("value").await?;
    let chat: Value = home.field("chat_id").await?;
    let AnyText(topic) = home.field("thread_id").await?;
    Ok(format!("{}:{}:{topic}", shown(&app), shown(&chat)))
}

/// The chats that already have the warning of this day about this sign-in.
fn told(home: &Path, grant: &str, day: &str) -> Set<String> {
    let note = read_text(&home.join(NOTE)).and_then(|text| read_json(&text));
    let note = note.unwrap_or_default();
    let is_same = note["grant_obtained_at"] == grant && note["day"] == day;
    let chats = note["delivered"].as_array().filter(|_| is_same);
    Set {
        items: chats.into_iter().flatten().map(shown).collect(),
        is_frozen: true,
    }
}

fn save(notice: &Notice, mut chats: Vec<String>) -> Result<()> {
    chats.sort_unstable();
    let note = json!({
        "grant_obtained_at": notice.grant_obtained_at,
        "day": notice.day,
        "delivered": chats,
    });
    write_json(&notice.home.path.join(NOTE), &note).map_err(|error| HermesError::os(&error))
}

/// The seconds since 1970 of a time in the status of a sign-in.
async fn seconds(time: &Live<'_>, text: &Value) -> Result<Option<f64>> {
    let read = time.other("hermes_cli.auth:_parse_iso_timestamp");
    let seconds: Option<f64> = read.call("", [text]).await?;
    Ok(seconds.filter(|seconds| *seconds != 0.0))
}

async fn message(time: &Live<'_>, status: &Dict) -> Result<String> {
    let end = status.0.get("grant_expires_at");
    let end = end.ok_or_else(|| HermesError::new("builtins:KeyError", "grant_expires_at"))?;
    let end = match seconds(time, end).await? {
        Some(end) => end,
        None => time.call("time", ()).await?,
    };
    let now: f64 = time.call("time", ()).await?;
    #[expect(clippy::cast_possible_truncation, reason = "a time is a small number")]
    let (days, micros) = (((end - now) / 86400.0).ceil() as i64, (end * 1e6) as i64);
    let when = DateTime::from_timestamp_micros(micros).unwrap_or_default();
    let when = when.format("%Y-%m-%d %H:%M UTC").to_string();
    let values = json!({"when": when, "days": days.max(1)});
    translated(time, "gateway.nous_grant.expiring", values).await
}

/// The status of a sign-in that still works, but not for long.
async fn ending(time: &Live<'_>) -> Result<Option<Dict>> {
    let status = "hermes_cli.auth_nous:get_nous_auth_status_local";
    let status: Dict = time.function(status, ()).await?;
    let is_on = |name: &str| status.0.get(name).is_some_and(is_true);
    if !is_on("grant_expiring") || is_on("relogin_required") || !is_on("logged_in") {
        return Ok(None);
    }
    let end = status.0.get("grant_expires_at").unwrap_or(&Value::Null);
    let end = seconds(time, end).await?.unwrap_or_default();
    let now: f64 = time.call("time", ()).await?;
    Ok((end > now).then_some(status))
}

/// One warning for each profile with a sign-in that ends soon.
async fn notices(runner: &Live<'_>) -> Result<Vec<Record<Notice>>> {
    let main: Option<Value> = runner.known_field("_primary_profile_name").await?;
    let main = main.filter(is_true);
    let main = main.as_ref().map_or_else(|| "default".into(), shown);
    let time = runner.other("gateway.nous_grant_notice:time");
    let day = today(&time).await?;
    let homes = "gateway.run_auto_resume:_profile_homes";
    let homes = runner.made_by(homes, [runner]).await?;
    let homes: Vec<Tuple<(String, HermesPath)>> = runner.function("builtins:list", [homes]).await?;
    let mut notices = Vec::new();
    for Tuple {
        items: (name, home),
    } in homes
    {
        let look = async {
            let status = "gateway.nous_grant_notice:_expiring_status";
            let status: Option<Dict> = runner.function(status, ()).await?;
            let Some(status) = status else {
                return Ok(None);
            };
            // Without the time of the sign-in, the day of its end is its name.
            let known = |name| status.0.get(name).filter(|value| is_true(value));
            let grant = known("grant_obtained_at").map_or_else(
                || {
                    let end = known("grant_expires_at").map_or_default(shown);
                    format!("expires:{}", end.chars().take(10).collect::<String>())
                },
                shown,
            );
            Ok(Some(Notice {
                profile: Some(name.clone()).filter(|name| *name != main),
                message: message(&time, &status).await?,
                delivered: told(&home.path, &grant, &day),
                home: home.clone(),
                grant_obtained_at: grant,
                day: day.clone(),
            }))
        };
        let scope = runner.other("gateway.run:_profile_runtime_scope");
        if let Ok(notice) = caught(scope.within("", (&home, Value::Null), look).await)? {
            notices.extend(notice);
        } else {
            tracing::warn!("Nous grant expiry check failed for profile '{name}'");
        }
    }
    let record = |notice| Record {
        class: "gateway.nous_grant_notice:GrantNotice".to_owned(),
        fields: notice,
    };
    Ok(notices.into_iter().map(record).collect())
}

impl Notice {
    fn name(&self) -> &str {
        self.profile.as_deref().unwrap_or("default")
    }

    /// Sends the warning to the chats of the profile that do not have it yet.
    async fn send(&self, runner: &Live<'_>, targets: &[Live<'_>]) -> Result<()> {
        let mut chats = Vec::new();
        for chat in targets {
            if chat.value::<Option<String>>(0).await? == self.profile {
                chats.push(chat);
            }
        }
        if chats.is_empty() {
            tracing::warn!(
                "Nous Portal sign-in for profile {} is about to expire and it has no reachable home channel to warn: \
                 {}",
                self.name(),
                self.message
            );
            return Ok(());
        }
        let mut owed = Vec::new();
        for chat in chats {
            let (platform, home) = (chat.part_of("__getitem__", [1]), "__getitem__");
            let (platform, home) = (platform.await?, chat.part_of(home, [3]).await?);
            let target = target(&platform, &home).await?;
            if !self.delivered.items.contains(&target) {
                owed.push((platform, home, chat.item(4).await?, target));
            }
        }
        if owed.is_empty() {
            return Ok(());
        }
        let send = async {
            let mut new = Vec::new();
            for (platform, home, transport, target) in owed {
                if !shows_warnings(&platform, Value::Null).await? {
                    continue;
                }
                let failed = "Nous grant expiry notice failed for %s:%s: %s";
                let message = (platform, home, transport, &self.message, failed);
                if runner.says("_send_home_channel_message", message).await?
                    && !new.contains(&target)
                {
                    new.push(target);
                }
            }
            Ok(new)
        };
        let scope = runner.other("gateway.run:_async_profile_runtime_scope");
        let new = scope.within("", [&self.home], send).await?;
        if new.is_empty() {
            return Ok(());
        }
        let count = new.len();
        let notice = Record {
            class: "gateway.nous_grant_notice:GrantNotice".to_owned(),
            fields: self,
        };
        let told = Set {
            items: self.delivered.items.iter().cloned().chain(new).collect(),
            is_frozen: false,
        };
        let save = runner.other("gateway.nous_grant_notice:mark_sent");
        let _: Value = runner
            .function("asyncio:to_thread", (save, notice, told))
            .await?;
        tracing::info!(
            "Warned {count} home channel(s) that the Nous Portal sign-in for {} expires soon",
            self.name()
        );
        Ok(())
    }
}
