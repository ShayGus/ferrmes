//! The relay: the way to a connector on another computer. The connector holds the bots of the chat apps, and this
//! gateway gets their messages from it. It is `gateway/relay` of Hermes.

mod adapter;
mod admission;
mod auth;
mod authors;
mod backoff;
mod diagnostics;
mod egress;
mod link;
mod manifest;
mod media;
mod prompts;
mod provision;
mod reader;
mod replay;
mod settings;
mod small;
mod transport;
mod wire;

use super::rules::Rule;

pub(in crate::gateway) const RULES: &[&[Rule]] = &[
    admission::RULES,
    auth::RULES,
    authors::RULES,
    backoff::RULES,
    diagnostics::RULES,
    egress::RULES,
    link::RULES,
    manifest::RULES,
    media::RULES,
    prompts::RULES,
    provision::RULES,
    reader::RULES,
    replay::RULES,
    settings::RULES,
    small::RULES,
    transport::RULES,
    wire::RULES,
];

pub(in crate::gateway) use adapter::RULES as OF_ADAPTER;

/// A method of the line.
macro_rules! line {
    ($name:literal, |$line:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::macros::flow!(
            concat!("gateway.relay.ws_transport:WebSocketRelayTransport.", $name),
            |call $(, $param: $type)*| async move {
                let $line = &$crate::gateway::rules::live::Live::argument(call, "self");
                $work.await
            }
        )
    };
}

/// A function of `gateway/relay/__init__.py`.
macro_rules! here {
    ($name:literal, |$own:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::macros::flow!(
            concat!("gateway.relay:", $name),
            |call $(, $param: $type)*| async move {
                let $own = &$crate::gateway::rules::live::Live::name(call, "gateway.relay:logger");
                $work.await
            }
        )
    };
}

use here;
use line;
