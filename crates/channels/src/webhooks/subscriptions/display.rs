//! User-facing text from `hermes_cli/webhook.py` in Hermes Agent v1.0.8.
//! See test-kit/HERMES-LICENSE for the MIT notice.

use super::{
    super::value::{text, truth},
    FILE, known,
};
use serde_json::{Map, Value};
use std::{env, path::Path};

pub(super) fn display_home(home: &Path) -> String {
    if let Some(user) = env::home_dir()
        && let Ok(relative) = home.strip_prefix(user)
    {
        return if relative.as_os_str().is_empty() {
            "~/.".into()
        } else {
            format!("~/{}", relative.display())
        };
    }
    home.display().to_string()
}

fn profile(route: &Value) -> String {
    route
        .get("profile")
        .map_or_else(|| "default".to_owned(), text)
}

pub(super) fn url(base: &str, name: &str, route: &Value) -> String {
    let profile = profile(route);
    if profile == "default" {
        format!("{base}/webhooks/{name}")
    } else {
        format!("{base}/p/{profile}/webhooks/{name}")
    }
}

fn mask(secret: &str) -> String {
    let chars: Vec<_> = secret.chars().filter(|&ch| {
        !ch.is_control() && !matches!(ch, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}')
    }).collect();
    match chars.len() {
        0 => String::new(),
        1..12 => "***".into(),
        size => format!(
            "{}...{}",
            chars[..4].iter().collect::<String>(),
            chars[size - 4..].iter().collect::<String>()
        ),
    }
}

fn events(route: &Value) -> String {
    let names = route["events"]
        .as_array()
        .into_iter()
        .flatten()
        .map(text)
        .collect::<Vec<_>>()
        .join(", ");
    if names.is_empty() {
        "(all)".into()
    } else {
        names
    }
}

pub(super) fn saved(home: &Path, base: &str, name: &str, route: &Value, updated: bool) {
    let action = if updated { "Updated" } else { "Created" };
    println!("\n  {action} webhook subscription: {name}");
    println!("  URL:    {}", url(base, name, route));
    println!("  Profile: {}", profile(route));
    let secret = mask(route["secret"].as_str().unwrap_or_default());
    println!(
        "  Secret: {secret} (full value in {}/{FILE})",
        display_home(home)
    );
    println!("  Events: {}", events(route));
    let pin = route
        .get("signature")
        .map_or_else(|| "any supported scheme (unpinned)".to_owned(), text);
    println!("  Signature: {pin}");
    println!("  Deliver: {}", text(&route["deliver"]));
    let direct = truth(&route["deliver_only"]);
    if direct {
        println!("  Mode: direct delivery (no agent, zero LLM cost)");
    }
    if truth(&route["mirror_to_session"]) {
        println!("  Replies: each delivery is mirrored into the target chat's session");
    }
    if truth(&route["cron_job"]) {
        println!(
            "  Mode: cron-job trigger — fires job '{}' on each event",
            text(&route["cron_job"])
        );
    }
    if let Some(prompt) = route["prompt"].as_str().filter(|s| !s.is_empty()) {
        let mut chars = prompt.chars();
        let mut preview: String = chars.by_ref().take(80).collect();
        if chars.next().is_some() {
            preview.push_str("...");
        }
        let label = if direct { "Message" } else { "Prompt" };
        println!("  {label}: {preview}");
    }
    if truth(&route["script"]) {
        println!("  Script: {}", text(&route["script"]));
    }
    println!("\n  Configure your service to POST to the URL above.");
    println!("  Use the route's stored secret for HMAC-SHA256 signature validation.");
    println!("  The gateway must be running to receive events (ferrmes gateway run).\n");
}

fn quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&b))
    {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', "'\"'\"'"))
    }
}

fn repair(name: &str, route: &Value) -> String {
    let mut parts = vec![format!(
        "ferrmes webhook subscribe {name} --deliver telegram --deliver-chat-id <CHAT_ID>"
    )];
    for (key, flag) in [
        ("prompt", "--prompt"),
        ("description", "--description"),
        ("script", "--script"),
        ("cron_job", "--cron-job"),
    ] {
        if let Some(value) = route[key].as_str().filter(|value| !value.is_empty()) {
            parts.push(format!("{flag} {}", quote(value)));
        }
    }
    for key in ["events", "skills"] {
        if let Some(values) = route[key].as_array().filter(|values| !values.is_empty()) {
            let arg = values.iter().map(text).collect::<Vec<_>>().join(",");
            parts.push(format!("--{key} {}", quote(&arg)));
        }
    }
    if route["deliver_only"] == true {
        parts.push("--deliver-only".into());
    }
    if route["mirror_to_session"] == true {
        parts.push("--mirror-to-session".into());
    }
    parts.join(" ")
}

// Python's :g prints six significant digits, switching to scientific notation
// for exponents below -4 and at or above 6.
fn window(value: f64) -> String {
    let scientific = format!("{value:.5e}");
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let Ok(exponent) = exponent.parse::<i32>() else {
        return scientific;
    };
    if !(-4..6).contains(&exponent) {
        let short = mantissa.trim_end_matches('0').trim_end_matches('.');
        return format!("{short}e{exponent:+03}");
    }
    let places = usize::try_from(5 - exponent).unwrap_or_default();
    let number = format!("{value:.places$}");
    if places == 0 {
        number
    } else {
        number
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

pub(super) fn list(base: &str, subs: &Map<String, Value>, registered: &dyn Fn(&str) -> bool) {
    if subs.is_empty() {
        println!("  No dynamic webhook subscriptions.");
        println!("  Create one with: ferrmes webhook subscribe <name>");
        return;
    }
    println!("\n  {} webhook subscription(s):\n", subs.len());
    for (name, route) in subs {
        let mut deliver = route.get("deliver").map_or_else(|| "log".to_owned(), text);
        let invalid = route
            .get("deliver")
            .is_some_and(|target| !target.as_str().is_some_and(|s| known(s, registered)));
        if invalid {
            deliver.push_str(" (INVALID)");
        }
        if truth(&route["deliver_only"]) {
            deliver.push_str(" (direct — no agent)");
        }
        if truth(&route["cron_job"]) {
            deliver = format!("cron job '{}'", text(&route["cron_job"]));
        }
        println!("  ◆ {name}");
        if truth(&route["description"]) {
            println!("    {}", text(&route["description"]));
        }
        println!("    URL:     {}", url(base, name, route));
        println!("    Profile: {}", profile(route));
        println!("    Events:  {}", events(route));
        println!("    Deliver: {deliver}");
        if invalid {
            println!("    Fix:     {}", repair(name, route));
            println!(
                "             (subscribe replaces the whole route; adjust the platform and chat ID as needed)"
            );
        }
        if truth(&route["script"]) {
            println!("    Script:  {}", text(&route["script"]));
        }
        if let Some(batch) = route["batch"].as_object() {
            let seconds = window(
                batch
                    .get("window_seconds")
                    .and_then(Value::as_f64)
                    .unwrap_or(30.0),
            );
            let cap = batch
                .get("max_events")
                .filter(|v| !v.is_null())
                .map_or_else(|| "20".to_owned(), text);
            println!("    Batch:   one run per {seconds}s quiet window, up to {cap} events");
        }
        println!();
    }
}
