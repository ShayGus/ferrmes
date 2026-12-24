//! One turn of a chat: from the message of a person to the agent, and back to the chat.

/// A function of Hermes for one turn. Its large arguments stay in Python, because a chat can be long.
macro_rules! turn {
    ($name:expr, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::rules::macros::flow!($name, |$call $(, $param: $type)*| $work)
            .keeps($crate::turn::KEPT)
    };
}

/// A function that Rust gives to a function of Python, and that Python does not wait for as `async`.
macro_rules! inner {
    ($name:expr, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::rules::Rule::flow($name, &[], |call| {
            Box::pin(async move {
                let $call = &call;
                $(let $param: $type = $call.get(stringify!($param).trim_start_matches("r#"))?;)*
                $crate::rules::macros::answer($work.await)
            })
        })
        .keeps($crate::turn::KEPT)
    };
}

mod agents;
mod asks;
mod display;
mod end;
mod followup;
mod gateway;
mod guard;
mod handle;
mod main;
mod mcp;
mod metrics;
mod open;
mod plugins;
mod policy;
mod pool;
mod program;
mod proxy;
mod restart;
mod reviewer;
mod route;
mod run;
mod runner;
mod save;
mod scopes;
mod served;
mod shorten;
pub mod tools;

use super::rules::Rule;

pub use main::media::wave_length;

/// The functions around a delivery that count it. They are in a module that the gateway shares with the agent.
pub static OF_HELPERS: &[&[Rule]] = &[metrics::RULES];

pub static RULES: &[&[Rule]] = &[
    agents::bounds::RULES,
    agents::chosen::RULES,
    agents::count::RULES,
    agents::evict::RULES,
    agents::pins::RULES,
    agents::pressure::RULES,
    agents::signature::RULES,
    agents::slot::RULES,
    agents::stop::RULES,
    asks::RULES,
    display::RULES,
    end::RULES,
    followup::RULES,
    gateway::RULES,
    guard::RULES,
    handle::RULES,
    main::adapters::RULES,
    main::chats::RULES,
    main::chores::RULES,
    main::empty::RULES,
    main::errors::RULES,
    main::host::RULES,
    main::media::RULES,
    main::model::RULES,
    main::notices::RULES,
    main::pools::RULES,
    main::profiles::RULES,
    main::replay::RULES,
    main::resume::RULES,
    main::settings::RULES,
    main::skills::RULES,
    main::status::RULES,
    main::watchdog::RULES,
    mcp::RULES,
    open::RULES,
    plugins::admit::RULES,
    plugins::keyless::RULES,
    plugins::may::RULES,
    plugins::schedule::RULES,
    plugins::wait::RULES,
    policy::RULES,
    pool::RULES,
    program::RULES,
    reviewer::RULES,
    proxy::RULES,
    restart::abort::RULES,
    restart::again::RULES,
    restart::evidence::RULES,
    restart::helpers::RULES,
    route::RULES,
    run::RULES,
    runner::failure::RULES,
    runner::history::RULES,
    runner::questions::RULES,
    runner::stream::RULES,
    runner::sync::RULES,
    runner::wire::RULES,
    runner::work::RULES,
    save::errors::RULES,
    save::hand_over::RULES,
    save::reset::RULES,
    save::rows::RULES,
    save::shape::RULES,
    save::thoughts::RULES,
    scopes::RULES,
    served::close::RULES,
    served::end::RULES,
    served::homes::RULES,
    served::open::RULES,
    served::recover::RULES,
    served::stop::RULES,
    shorten::adopt::RULES,
    shorten::attempt::RULES,
    shorten::codex::RULES,
    shorten::late::RULES,
    shorten::overflow::RULES,
    shorten::plan::RULES,
    shorten::settings::RULES,
    shorten::streak::RULES,
    shorten::wait::RULES,
];

/// These arguments stay in Python. The work reads only the parts that it needs.
const KEPT: &[&str] = &[
    "AIAgent",
    "adapter",
    "agent",
    "agent_messages",
    "agent_result",
    "context",
    "disp",
    "event",
    "history",
    "messages",
    "pending_event",
    "prepared",
    "result",
    "runner",
    "session_entry",
    "source",
    "turn_ctx",
    "turn_kwargs",
    "turn_params",
    "turn_sidecar_notes",
    "user_config",
    "worker",
];
