//! The adapter of the relay. For the gateway it is one chat app, and behind it the connector has all of them. So most
//! functions first find the real chat app of a chat.

mod cards;
mod chats;
mod discord;
mod drafts;
mod life;
mod media;
mod prompts;
mod reactions;
mod scope;
mod sending;
mod slack;

use crate::gateway::rules::Rule;

pub(in crate::gateway) const RULES: &[&[Rule]] = &[
    cards::RULES,
    chats::RULES,
    discord::RULES,
    drafts::RULES,
    life::RULES,
    media::RULES,
    prompts::RULES,
    reactions::RULES,
    scope::RULES,
    sending::RULES,
    slack::RULES,
];

const FILE: &str = "gateway.relay.adapter";
const BASE: &str = "gateway.platforms.base:BasePlatformAdapter";

/// A method of the adapter.
macro_rules! bot {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::macros::flow!(
            concat!("gateway.relay.adapter:RelayAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &$crate::gateway::rules::live::Live::argument(call, "self");
                $work.await
            }
        )
    };
}

use bot;
