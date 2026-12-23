//! One turn of a chat: from the message of a person to the agent, and back to the chat.

/// A function of Hermes for one turn. Its large arguments stay in Python, because a chat can be long.
macro_rules! turn {
    ($name:expr, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::macros::flow!($name, |$call $(, $param: $type)*| $work)
            .keeps($crate::gateway::turn::KEPT)
    };
}

/// A function that Rust gives to a function of Python, and that Python does not wait for as `async`.
macro_rules! inner {
    ($name:expr, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::Rule::flow($name, &[], |call| {
            Box::pin(async move {
                let $call = &call;
                $(let $param: $type = $call.get(stringify!($param))?;)*
                $crate::gateway::rules::macros::answer($work.await)
            })
        })
        .keeps($crate::gateway::turn::KEPT)
    };
}

mod display;
mod end;
mod followup;
mod guard;
mod handle;
mod mcp;
mod open;
mod proxy;
mod route;
mod run;
mod tools;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[
    display::RULES,
    end::RULES,
    followup::RULES,
    guard::RULES,
    handle::RULES,
    mcp::RULES,
    open::RULES,
    proxy::RULES,
    route::RULES,
    run::RULES,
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
