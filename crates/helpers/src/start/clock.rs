//! The time zone of the person. It is `hermes_time`.

use serde_json::{Value, json};

use super::is_exception;
use crate::{
    helpers::{
        env::word,
        homes::active,
        paths::{sent, text},
    },
    pattern::{Pattern, group},
    python::strip,
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
    },
    step::{Step, is_a},
};

macro_rules! time {
    ($name:literal) => {
        concat!("hermes_time:", $name)
    };
}

const LOG: &str = time!("logger");
const LOCK: &str = time!("_cache_lock");
const CACHE: &str = time!("_tz_cache");

pub(super) const RULES: &[Rule] = &[
    plain!(time!("deadline_clock"), &[], |call| ticks()).alone(),
    // A text of Rust never has half of a surrogate pair, and a call that has one goes to Python.
    plain!(time!("_repair_surrogates"), &[], |call, text: String| text),
    flow!(time!("safe_strftime"), |call, fmt: String| async move {
        let (near, value) = (Live::name(call, LOG), Live::argument(call, "value"));
        match value.call::<Value>("strftime", [&fmt]).await {
            Err(error) if is_a(&near, &error, &["builtins:UnicodeEncodeError"]).await? => {
                static ZONE: Pattern = Pattern::new("%([%Z])", "");
                let zone: Option<String> = value.call("tzname", ()).await?;
                let zone = zone.unwrap_or_default().replace('%', "%%");
                let fmt = ZONE.replace(&fmt, |found| match group(found, 1) {
                    Some("Z") => zone.clone(),
                    _ => "%%".to_owned(),
                });
                repaired(&near, value.call("strftime", [fmt]).await?).await
            }
            text => repaired(&near, text?).await,
        }
    }),
    flow!(time!("_env_timezone"), |call| async {
        of_variable(&Live::name(call, LOG)).await
    })
    .alone(),
    flow!(time!("_timezone_cache_identity"), |call| async {
        identity(&Live::name(call, LOG)).await
    })
    .alone(),
    flow!(time!("_resolve_timezone_name"), |call| async {
        name_of_zone(&Live::name(call, LOG)).await
    })
    .alone(),
    flow!(time!("_timezone_entry"), |call| async {
        entry(&Live::name(call, LOG)).await
    })
    .alone(),
    flow!(time!("get_timezone"), |call| async {
        entry(&Live::name(call, LOG)).await?.item(1).await
    })
    .alone(),
    flow!(time!("get_timezone_name"), |call| async {
        entry(&Live::name(call, LOG))
            .await?
            .value::<String>(0)
            .await
    })
    .alone(),
    flow!(time!("reset_cache"), |call| async {
        let near = Live::name(call, LOG);
        let clear = near.other(CACHE).call::<Value>("clear", ());
        near.other(LOCK).hold("", clear).await.map(drop)
    }),
    flow!(time!("now"), |call| async {
        let near = Live::name(call, LOG);
        let zone = near.other(time!("get_timezone")).make("", ()).await?;
        let now = near.other(time!("datetime"));
        match zone {
            Some(zone) => now.part_of("now", [zone]).await,
            None => {
                now.part_of("now", ())
                    .await?
                    .part_of("astimezone", ())
                    .await
            }
        }
    }),
];

/// Seconds that go on while the computer sleeps, as far as the computer has such a clock.
fn ticks() -> f64 {
    #[cfg(target_os = "linux")]
    let clock = rustix::time::ClockId::Boottime;
    #[cfg(not(target_os = "linux"))]
    let clock = rustix::time::ClockId::Monotonic;
    let now = rustix::time::clock_gettime(clock);
    #[expect(clippy::cast_precision_loss, reason = "Python gives a float here too")]
    let (seconds, rest) = (now.tv_sec as f64, now.tv_nsec as f64);
    rest.mul_add(1e-9, seconds)
}

async fn repaired(near: &Live<'_>, text: Value) -> Step<Value> {
    if text.is_string() {
        return Ok(text);
    }
    near.other(time!("_repair_surrogates"))
        .call("", [text])
        .await
}

async fn of_variable(near: &Live<'_>) -> Step<String> {
    let is_multiplex: bool = near
        .other("agent.secret_scope:is_multiplex_active")
        .call("", ())
        .await?;
    if is_multiplex {
        return Ok(String::new());
    }
    word(near, "HERMES_TIMEZONE").await
}

async fn path_of_config(near: &Live<'_>) -> Step<std::path::PathBuf> {
    Ok(active(near).await?.join("config.yaml"))
}

async fn identity(near: &Live<'_>) -> Step<Value> {
    let zone = of_variable(near).await?;
    if zone.is_empty() {
        return Ok(json!({"$tuple": ["config", text(&path_of_config(near).await?)]}));
    }
    Ok(json!({"$tuple": ["environment", zone]}))
}

async fn name_of_zone(near: &Live<'_>) -> Step<String> {
    let zone = of_variable(near).await?;
    if !zone.is_empty() {
        return Ok(zone);
    }
    match of_settings(near).await {
        Err(error) if is_exception(near, &error).await? => Ok(String::new()),
        name => name,
    }
}

async fn of_settings(near: &Live<'_>) -> Step<String> {
    let path = sent(path_of_config(near).await?);
    let effective = near.other("hermes_cli.config_effective:load_user_config_effective");
    let settings = match effective.part_of("", [&path]).await {
        Err(error) if is_exception(near, &error).await? => {
            let is_there = near.other("hermes_cli.config_backend:config_exists");
            if !is_there.call::<bool>("", [&path]).await? {
                return Ok(String::new());
            }
            let read = near.other("hermes_cli.config_backend:read_config_doc");
            match read.make("", [&path]).await? {
                Some(settings) => settings,
                None => return Ok(String::new()),
            }
        }
        settings => settings?,
    };
    let zone: Value = settings.call("get", ["timezone"]).await?;
    Ok(strip(zone.as_str().unwrap_or_default()).to_owned())
}

/// The name of the time zone with its object. The object is `None` for the time of the computer.
async fn entry<'a>(near: &Live<'a>) -> Step<Live<'a>> {
    let identity = identity(near).await?;
    let (lock, cache) = (near.other(LOCK), near.other(CACHE));
    if let Some(entry) = lock.hold("", cache.make("get", [&identity])).await? {
        return Ok(entry);
    }
    let name = name_of_zone(near).await?;
    let mut zone = None;
    if !name.is_empty() {
        match near.other(time!("ZoneInfo")).part_of("", [&name]).await {
            Err(error) if is_exception(near, &error).await? => {
                let text = "Invalid timezone '%s': %s. Falling back to server local time.";
                near.other(LOG)
                    .call::<Value>("warning", (text, &name, error))
                    .await?;
            }
            found => zone = Some(found?),
        }
    }
    let row = json!({"$tuple": [name, zone]});
    lock.hold("", cache.part_of("setdefault", (identity, row)))
        .await
}
