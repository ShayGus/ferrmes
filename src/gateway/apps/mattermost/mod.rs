//! Mattermost. It is `plugins/platforms/mattermost` of Hermes.

mod files;
mod incoming;
mod listen;
mod outgoing;
mod server;
mod standalone;

use serde_json::{Value, json};

use crate::gateway::rules::values::NEW;
use crate::gateway::{apps::kit::text_of, commands::step::Step, rules::live::Live};

/// A function of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::macros::flow!(
            concat!("plugins.platforms.mattermost.adapter:MattermostAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &$crate::gateway::rules::live::Live::argument(call, "self");
                $work.await
            }
        )
    };
}

use app;

use crate::gateway::rules::Rule;

pub(in crate::gateway) const RULES: &[&[Rule]] = &[
    files::RULES,
    incoming::RULES,
    listen::RULES,
    outgoing::RULES,
    server::RULES,
    standalone::RULES,
];

/// A name that the file of Hermes sees.
fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("plugins.platforms.mattermost.adapter:{name}"))
}

/// A limit of the time for one request.
fn seconds(count: u16) -> Value {
    json!({(NEW.as_str()): "aiohttp:ClientTimeout", "args": [], "named": {"total": count}})
}

/// The address and the token of the server, from the settings of the app or of the profile.
async fn server_of(config: &Live<'_>) -> Step<(String, String)> {
    let extra: Option<Value> = config.known_field("extra").await?;
    let url = extra.as_ref().and_then(|extra| extra.get("url")).cloned();
    let token: Option<Value> = config.known_field("token").await?;
    let secret = own(config, "_get_scoped_secret");
    let mut place = Vec::with_capacity(2);
    for (value, name) in [(url, "MATTERMOST_URL"), (token, "MATTERMOST_TOKEN")] {
        let text = text_of(value.as_ref());
        place.push(if text.is_empty() {
            secret.call("", (name, "")).await?
        } else {
            text
        });
    }
    let token = place.pop().unwrap_or_default();
    Ok((place.pop().unwrap_or_default(), token))
}
