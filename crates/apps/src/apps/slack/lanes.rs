//! The order of the `/` commands in one chat, and who alone may see their answers.

use serde_json::{Value, json};

use super::{
    HERE,
    slash::{owner_in, owner_of},
};
use crate::{
    commands::{
        loose::Float,
        step::{Step, bound},
    },
    python::{is_true, str_of},
    rules::{
        Answer, Rule,
        live::Live,
        macros::{flow, inner},
        values::Tuple,
    },
};

const AFTER_ANOTHER: &str =
    "plugins.platforms.slack.adapter_slash_lane:SlashHandoffLanes.release.<locals>.<lambda>";
/// The module with the owner of the answers. A test of Hermes can replace a name in it.
const REPLY: &str = "plugins.platforms.slack.adapter_slash_reply:";
/// The context variable with the owner of the answers of this turn.
const CURRENT: &str = "plugins.platforms.slack.adapter_slash_reply:_slash_reply_context";

/// The scope in which the answers have the owner of a raw command.
const OF_RAW: &str = "plugins.platforms.slack.adapter_slash_reply:raw_owner_bound";

/// Seconds. For so long, an answer in a private chat can take the place of "Running /command…".
const TIME_TO_REPLACE: f64 = 120.0;

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.slack.adapter_slash_lane:SlashHandoffLanes.__init__",
        &[],
        |_call| Some(Answer::of(&Value::Null)?.changes("self.tails", json!({}))),
    ),
    inner!(
        "plugins.platforms.slack.adapter_slash_lane:SlashHandoffLanes.reserve",
        |call| async {
            let key = Live::argument(call, "key");
            let tails = Live::argument(call, "self").part("tails").await?;
            let ahead = tails.later("get", [&key]).await?;
            let events = key
                .other("asyncio:get_running_loop")
                .part_of("", ())
                .await?;
            let own = events.later("create_future", ()).await?;
            tails.put("", key, &own).await?;
            Step::Ok(Tuple {
                items: (json!(ahead), json!(own)),
            })
        }
    ),
    inner!(
        "plugins.platforms.slack.adapter_slash_lane:SlashHandoffLanes.release",
        |call| async {
            let me = Live::argument(call, "self");
            let (key, own) = (me.given("key"), me.given("handed_off"));
            // A command that somebody cancelled still waits for the one before it. Without this, the next one would come
            // to the gateway too early.
            if let Some(ahead) = Live::optional(call, "ahead")
                && !ahead.says("done", ()).await?
            {
                let known = json!({"self": me, "key": key, "handed_off": own});
                let open = me.callback(AFTER_ANOTHER, known, &["_f"]).await?;
                return ahead.run("add_done_callback", [open]).await;
            }
            me.run("_open", (key, own)).await
        }
    ),
    inner!(AFTER_ANOTHER, |call| async {
        let me = Live::argument(call, "self");
        me.run("_open", (me.given("key"), me.given("handed_off")))
            .await
    }),
    inner!(
        "plugins.platforms.slack.adapter_slash_lane:SlashHandoffLanes._open",
        |call| async {
            let Some(own) = Live::optional(call, "handed_off") else {
                return Ok(());
            };
            if own.says("done", ()).await? {
                return Ok(());
            }
            own.run("set_result", [Value::Null]).await?;
            let key = own.given("key");
            let tails = own.given("self").part("tails").await?;
            if let Some(last) = tails.later("get", [&key]).await?
                && last.same(&own).await?
            {
                tails.run("__delitem__", [key]).await?;
            }
            Step::Ok(())
        }
    ),
    inner!(
        "plugins.platforms.slack.adapter_slash_reply:slash_reply_owner",
        |call, chat_id: String, team_id: Value| async {
            let Some(owner) = Live::name(call, CURRENT).make("get", ()).await? else {
                return Ok(None);
            };
            if !owner.is_true().await? {
                return Ok(None);
            }
            let (channel, team) = (
                owner.value_of("channel_id").await?,
                owner.value_of("team_id").await?,
            );
            let is_other_team = is_true(&team_id) && str_of(&team) != str_of(&team_id);
            if channel != chat_id.as_str() || is_other_team {
                return Ok(None);
            }
            // In a channel the owner stays for all answers of the command. A second answer must not be for all to see.
            if chat_id.starts_with('D') {
                owner
                    .made_by(&format!("{REPLY}_first_dm_attempt"), [&owner])
                    .await
            } else {
                Step::Ok(Some(owner))
            }
        }
    ),
    inner!(
        "plugins.platforms.slack.adapter_slash_reply:_first_dm_attempt",
        |call| async {
            let owner = Live::argument(call, "ctx");
            if is_true(&owner.value_of("dm_attempted").await?) {
                return Ok(None);
            }
            let Float(now) = owner
                .function(&format!("{REPLY}time.monotonic"), ())
                .await?;
            let Float(start) = owner.call("__getitem__", ["ts"]).await?;
            if now - start > TIME_TO_REPLACE {
                return Ok(None);
            }
            owner.put("", "dm_attempted", true).await?;
            Step::Ok(Some(owner))
        }
    ),
    inner!(
        "plugins.platforms.slack.adapter_slash_reply:bind_reply_owner",
        |call| async {
            let owner = owner_of(&Live::argument(call, "event"), "raw_message").await?;
            Live::name(call, CURRENT).run("set", [owner]).await
        }
    ),
    inner!(
        "plugins.platforms.slack.adapter_slash_reply:reply_owner_bound",
        |call| async {
            let raw = Live::argument(call, "event").child("raw_message").await?;
            Live::name(call, OF_RAW).make("", [raw]).await
        }
    ),
    // One task runs the commands of several persons, so each one gets its own owner.
    inner!(OF_RAW, |call| async {
        let owner = owner_in(Live::optional(call, "raw").as_ref()).await?;
        bound(call, CURRENT, owner).await
    }),
    inner!(
        "plugins.platforms.slack.adapter_slash_reply:follow_up_owner_bound",
        |call| async {
            let claim = Live::name(
                call,
                "plugins.platforms.slack.adapter_slash_reply:claim_pending_turn",
            );
            let event = claim.make("", [claim.given("event")]).await?;
            let scope =
                claim.other("plugins.platforms.slack.adapter_slash_reply:reply_owner_bound");
            let work = async { call.give::<Value>(&event).await };
            scope.within("", [&event], work).await.map(drop)
        }
    ),
    flow!(
        "plugins.platforms.slack.adapter:SlackAdapter.handle_message",
        |call| async {
            let event = Live::argument(call, "event");
            let base = event.other("gateway.platforms.base:BasePlatformAdapter.handle_message");
            let work = base.run("", (event.given("self"), &event));
            let scope = event.other(&format!("{HERE}reply_owner_bound"));
            scope.within("", [&event], work).await
        }
    ),
    inner!(
        "plugins.platforms.slack.adapter:SlackAdapter.claim_follow_up_event",
        |call| async {
            let scope = Live::name(
                call,
                "plugins.platforms.slack.adapter:follow_up_owner_bound",
            );
            scope.make("", [scope.given("event")]).await
        }
    ),
    inner!(
        "plugins.platforms.slack.adapter:SlackAdapter.claim_admission_turn",
        |call| async {
            let scope = Live::name(call, "plugins.platforms.slack.adapter:raw_owner_bound");
            scope.make("", [scope.given("raw_message")]).await
        }
    ),
];
