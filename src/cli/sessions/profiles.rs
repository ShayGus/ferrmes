//! `hermes sessions repair-profiles`.

use std::{
    io::{self, Write as _},
    os::unix::fs::PermissionsExt,
    path::Path,
};

use ferrmes_storage::profiles::{Applied, Finding, LegacyMain, RepairPlan};
use ferrmes_types::{Json, JsonObject};
use tokio::runtime::Handle;

use super::{Arguments, fail};
use crate::{
    cli::terminal::{Question, Terminal},
    gateway::{CommandHome, Profiles, replace_lifecycle_file},
};

const TITLES: [(&str, &str); 11] = [
    (
        "mislabelled",
        "profile_name disagrees with the row's own session key",
    ),
    ("wrong_store", "rows in another profile's store"),
    (
        "legacy_main",
        "legacy agent:main rows inside a named profile's store",
    ),
    (
        "stale_receipt",
        "local/API receipts an older repair left on agent:main",
    ),
    (
        "unclaimed_namespace",
        "rows keyed to a profile that does not exist",
    ),
    (
        "crossed_parent",
        "parent_session_id crossing profile namespaces",
    ),
    ("routing_stray", "routing rows outside the default store"),
    (
        "routing_unclaimed",
        "routing rows for a profile that does not exist",
    ),
    (
        "topic_profile_less",
        "Telegram topic bindings without their bot's profile",
    ),
    (
        "voice_profile_less",
        "voice-mode entries without their bot's profile",
    ),
    (
        "sessions_json_unclaimed",
        "sessions.json entries for a profile that does not exist",
    ),
];

pub(super) fn run(home: &CommandHome, arguments: &Arguments, terminal: &Terminal) -> u8 {
    let profiles = match Handle::current().block_on(Profiles::find(home)) {
        Ok(profiles) => profiles,
        Err(error) => {
            eprintln!("Error: {error}");
            return 1;
        }
    };
    let (applies, as_json) = (arguments.has("--apply"), arguments.has("--json"));
    if applies {
        // An open for writing changes the file, so this comes first.
        let running = profiles.with_gateway();
        if !running.is_empty() {
            let names: Vec<_> = running
                .iter()
                .map(|(name, pid)| format!("{name} (pid {pid})"))
                .collect();
            eprintln!(
                "A gateway is running for: {}. It holds the routing index in memory and would write it back over this \
                 repair. Stop it (`hermes gateway stop`), then re-run --apply.",
                names.join(", "),
            );
            return 1;
        }
    }
    let legacy_main = match arguments.text("--legacy-main") {
        Some("rekey") => LegacyMain::Rekey,
        Some("move") => LegacyMain::Move,
        _ => LegacyMain::Report,
    };
    let names: Vec<_> = profiles
        .all
        .iter()
        .map(|profile| profile.name.clone())
        .collect();
    let mut plan = match RepairPlan::scan(profiles.all, legacy_main, profiles.is_shared, !applies) {
        Ok(plan) => plan,
        Err(error) => return fail(&error),
    };
    let count = plan.repairable();
    if as_json && !applies {
        let stores = names.iter().map(|name| Json::from(name.as_str())).collect();
        print_json([
            ("stores", stores),
            ("findings", findings_to_json(&plan)),
            ("repairable", number(count)),
        ]);
        return 0;
    }
    if !as_json {
        println!(
            "Scanned {} profile store(s): {}",
            names.len(),
            names.join(", ")
        );
        if plan.findings().is_empty() {
            println!("✓ No crossed-profile state found.");
            return 0;
        }
        show(plan.findings());
    }
    if !applies {
        println!(
            "\n{count} of {} finding(s) can be repaired. Re-run with --apply to perform them.",
            plan.findings().len()
        );
        return 0;
    }
    if count == 0 {
        if as_json {
            let nothing = Json::from(&JsonObject::default());
            print_json([("findings", findings_to_json(&plan)), ("applied", nothing)]);
        } else {
            println!("\nNothing to repair.");
        }
        return 0;
    }
    if !arguments.has("--yes") && !as_json {
        let question = Question {
            text: &format!(
                "\nApply {count} repair(s)? A snapshot of every store is taken first. [y/N] "
            ),
            declined: "Aborted — nothing was changed.",
            unattended: Some("--yes"),
        };
        if let Err(code) = terminal.ask(question) {
            return code;
        }
    }
    let outcome = plan.apply(&write);
    for warning in &outcome.warnings {
        println!("{warning}");
    }
    if as_json {
        print_json([
            ("findings", findings_to_json(&plan)),
            ("applied", applied_to_json(&outcome)),
        ]);
    } else {
        show_applied(&outcome);
    }
    u8::from(!outcome.failures.is_empty())
}

fn write(path: &Path, text: &str, is_private: bool) -> io::Result<()> {
    replace_lifecycle_file(path, |file| {
        if is_private {
            let mut permissions = file.as_file().metadata()?.permissions();
            permissions.set_mode(0o600);
            file.as_file().set_permissions(permissions)?;
        }
        file.write_all(text.as_bytes())
    })
}

/// Shows the findings of each kind together.
fn show(findings: &[Finding]) {
    let mut kinds: Vec<&str> = Vec::new();
    for finding in findings {
        if !kinds.contains(&finding.kind) {
            kinds.push(finding.kind);
        }
    }
    for kind in kinds {
        let title = TITLES.iter().find(|(name, _)| *name == kind);
        let findings = findings.iter().filter(|finding| finding.kind == kind);
        let count = findings.clone().count();
        println!("\n{} ({count}):", title.map_or(kind, |(_, title)| title));
        for finding in findings {
            println!("  [{}] {}", finding.profile, finding.subject);
            println!("      {}", finding.detail);
            match &finding.action {
                Ok(action) => println!("      → {action}"),
                Err(reason) => println!("      ✗ not repaired — {reason}"),
            }
        }
    }
}

fn show_applied(applied: &Applied) {
    for (profile, snapshot) in &applied.snapshots {
        println!(
            "  snapshot [{profile}]: {}",
            snapshot.as_deref().unwrap_or("FAILED")
        );
    }
    let mut totals = applied.totals.clone();
    totals.retain(|(_, count)| *count > 0);
    totals.sort_unstable();
    let totals: Vec<_> = totals
        .iter()
        .map(|(name, count)| format!("{name}={count}"))
        .collect();
    let totals = if totals.is_empty() {
        "nothing".to_owned()
    } else {
        totals.join(", ")
    };
    println!("\nApplied: {totals}");
    for failure in &applied.failures {
        println!(
            "  ✗ {} {}: {}",
            failure.kind, failure.subject, failure.error
        );
    }
    println!("Re-run without --apply to confirm the stores are clean.");
}

fn findings_to_json(plan: &RepairPlan) -> Json {
    let to_json = |finding: &Finding| {
        let (action, reason) = match &finding.action {
            Ok(action) => (Some(action), None),
            Err(reason) => (None, Some(reason)),
        };
        object([
            ("kind", finding.kind.into()),
            ("store", finding.profile.as_str().into()),
            ("subject", finding.subject.as_str().into()),
            ("detail", finding.detail.as_str().into()),
            ("action", text_or_null(action)),
            ("reason", text_or_null(reason)),
        ])
    };
    plan.findings().iter().map(to_json).collect()
}

fn applied_to_json(applied: &Applied) -> Json {
    let snapshots = applied
        .snapshots
        .iter()
        .map(|(profile, id)| (profile.as_str(), text_or_null(id.as_ref())));
    let totals = applied
        .totals
        .iter()
        .map(|(name, count)| (*name, number(*count)));
    let failures = applied.failures.iter().map(|failure| {
        object([
            ("kind", failure.kind.into()),
            ("subject", failure.subject.as_str().into()),
            ("error", failure.error.as_str().into()),
        ])
    });
    object([
        ("snapshots", object(snapshots)),
        ("totals", object(totals)),
        ("failures", failures.collect()),
    ])
}

fn print_json<const N: usize>(members: [(&str, Json); N]) {
    println!("{}", object(members).to_pretty_ascii());
}

fn object<'a>(members: impl IntoIterator<Item = (&'a str, Json)>) -> Json {
    let mut object = JsonObject::default();
    for (name, value) in members {
        object.insert(name, value);
    }
    (&object).into()
}

fn text_or_null(text: Option<&String>) -> Json {
    text.map_or_else(
        || serde_json::Value::Null.into(),
        |text| text.as_str().into(),
    )
}

fn number(count: usize) -> Json {
    serde_json::Value::from(count).into()
}
