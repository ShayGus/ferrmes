//! The sign "the bot is typing". Discord shows it for some seconds, so the bot sends it again until its answer comes.

use serde::de::IgnoredAny;
use serde_json::json;

use super::{
    HERE,
    tasks::{inner, start_method},
};
use crate::{
    commands::step::{Step, except},
    python::str_of,
    rules::{Rule, live::Live, macros::flow},
};

const LOOP: &str =
    "plugins.platforms.discord.adapter:DiscordAdapter.send_typing.<locals>._typing_loop";
/// The sign ends after 10 seconds at Discord. A few seconds without it do not look wrong, and they save requests.
const PAUSE: f64 = 12.0;

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter.send_typing",
        |call| async {
            let me = Live::argument(call, "self");
            let place = me.given("chat_id");
            let is_known = [&place];
            if me.child("_client").await?.is_none()
                || me
                    .call::<bool>("_typing_tasks.__contains__", is_known)
                    .await?
            {
                return Ok(());
            }
            let known = json!({"self": me, "chat_id": place});
            let show = inner(&me, LOOP, known, &[]).await?;
            let task = start_method(&show, "", ()).await?;
            me.put("_typing_tasks", place, task).await
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter.send_typing.<locals>._typing_loop",
        |call| async {
            let me = Live::argument(call, "self");
            let place = me.given("chat_id");
            let shown = show(&me, &place).await;
            me.later("_typing_tasks.pop", (place, None::<()>)).await?;
            match shown {
                Err(error) if error.class_name() == "CancelledError" => Ok(()),
                shown => shown,
            }
        }
    ),
];

async fn show(me: &Live<'_>, place: &Live<'_>) -> Step<()> {
    let sleep = me.other(&format!("{HERE}asyncio.sleep"));
    let chat = str_of(&place.field("").await?);
    loop {
        let sent = async {
            let route = me
                .other(&format!("{HERE}discord.http.Route"))
                .part_of_named(
                    "",
                    ("POST", "/channels/{channel_id}/typing"),
                    json!({"channel_id": place}),
                )
                .await?;
            me.call::<IgnoredAny>("_client.http.request", [route]).await
        };
        let Err(error) = except(sent.await)? else {
            sleep.call::<IgnoredAny>("", [PAUSE]).await?;
            continue;
        };
        let after: Option<f64> = me.call("_extract_discord_retry_after", [&error]).await?;
        let Some(after) = after else {
            let problem = error.text();
            tracing::debug!("Discord typing indicator failed for {chat}: {problem}");
            return Ok(());
        };
        tracing::warn!("Typing indicator rate-limited for {chat}; retrying in {after:.1}s");
        sleep.call::<IgnoredAny>("", [after]).await?;
    }
}
