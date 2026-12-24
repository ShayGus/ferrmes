//! All functions of Hermes that Rust has.

use super::rules::Rule;
use ferrmes_access::access;
use ferrmes_apps::apps;
use ferrmes_automation::automation;
use ferrmes_background::cron;
use ferrmes_busy::busy;
use ferrmes_clients::clients;
use ferrmes_commands::commands;
use ferrmes_conversation as conversation;
use ferrmes_delivery::delivery;
use ferrmes_helpers::{helpers, redact, secrets, settings, start};
use ferrmes_life::life;
use ferrmes_pm as pm;
use ferrmes_profiles::profiles;
use ferrmes_relay::relay;
use ferrmes_turn::turn;
use ferrmes_web::web;

/// The functions of each part of the gateway. A part has one list for each of its files. These are the addresses of the
/// lists: with their values, the compiler would make the code of all functions again in this package.
static PIECES: &[&&[&[Rule]]] = &[
    &access::RULES,
    &apps::a2a::RULES,
    &apps::alone::RULES,
    &apps::bluebubbles::RULES,
    &apps::buzz::RULES,
    &apps::discord::RULES,
    &apps::email::RULES,
    &apps::google_chat::RULES,
    &apps::irc::RULES,
    &apps::line::RULES,
    &apps::matrix::RULES,
    &apps::mattermost::RULES,
    &apps::ntfy::RULES,
    &apps::photon::RULES,
    &apps::raft::RULES,
    &apps::signal::RULES,
    &apps::simplex::RULES,
    &apps::slack::RULES,
    &apps::sms::RULES,
    &apps::teams::RULES,
    &apps::telegram::RULES,
    &apps::whatsapp::RULES,
    &apps::whatsapp_cloud::RULES,
    &automation::RULES,
    &busy::RULES,
    &clients::RULES,
    &commands::RULES,
    &delivery::RULES,
    &life::RULES,
    &profiles::RULES,
    &relay::RULES,
    &relay::OF_ADAPTER,
    &turn::RULES,
    &web::RULES,
];

/// The helpers of Hermes outside of the gateway. The Python program does not ask Rust for them, because its agent has
/// them beside it. The store does, and also the test kit with `rules.py --helpers`.
static HELPERS: &[&&[&[Rule]]] = &[
    &cron::RULES,
    &conversation::RULES,
    &helpers::RULES,
    &pm::RULES,
    &redact::RULES,
    &profiles::PASSED_ON,
    &secrets::RULES,
    &settings::RULES,
    &start::RULES,
    &turn::OF_HELPERS,
];

/// The functions of the gateway. The Python program can ask for these.
pub(super) fn all() -> impl Iterator<Item = &'static Rule> {
    rules_of(PIECES)
}

/// The same with the helpers, for a gateway without Python.
pub(super) fn with_helpers() -> impl Iterator<Item = &'static Rule> {
    all().chain(rules_of(HELPERS))
}

/// The helpers with the part of [`live`](super::live) that their module belongs to, when nothing else gives it one.
pub(super) fn by_part() -> impl Iterator<Item = (&'static str, &'static Rule)> {
    static JOBS: &[&&[&[Rule]]] = &[&cron::RULES];
    static TALK: &[&&[&[Rule]]] = &[&conversation::RULES, &turn::OF_HELPERS];
    [("jobs", JOBS), ("talk", TALK), ("shared", HELPERS)]
        .into_iter()
        .flat_map(|(part, pieces)| rules_of(pieces).map(move |rule| (part, rule)))
}

fn rules_of(pieces: &'static [&&[&[Rule]]]) -> impl Iterator<Item = &'static Rule> {
    pieces
        .iter()
        .flat_map(|piece| piece.iter())
        .copied()
        .flatten()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{
        super::{
            program::SUMS,
            rules::{Rules, Which, often::OFTEN},
        },
        all,
    };

    /// The state of these is in Rust and Python cannot see it, so all their functions stay together in Rust.
    const WHOLE: &[&str] = &[
        "gateway.bot_loop_guard:BotLoopGuard.",
        "plugins.platforms.a2a.protocol:RateLimiter.",
        "plugins.platforms.a2a.protocol:TurnTracker.",
        "tui_gateway.git_probe:",
    ];

    #[test]
    fn python_knows_the_module_of_each_function() {
        let modules = SUMS.lines().filter_map(|line| line.split_once('\t'));
        let modules: HashSet<_> = modules.map(|(module, _)| module).collect();
        let unknown = all().filter(|rule| {
            let module = rule.name.split(':').next().unwrap_or_default();
            !modules.contains(module)
        });
        let unknown: Vec<_> = unknown.map(|rule| rule.name).collect();
        assert_eq!(
            unknown, [""; 0],
            "the Python gateway does not start with them"
        );
    }

    #[test]
    fn rust_has_the_functions_that_python_calls_often() {
        let table = Rules::new(all(), |_| {}).table(Which::All);
        for name in OFTEN {
            assert!(table.get(name).is_some(), "{name}");
            assert!(!WHOLE.iter().any(|all| name.starts_with(all)), "{name}");
        }
    }
}
