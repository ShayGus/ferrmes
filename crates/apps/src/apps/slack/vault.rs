//! The code that a web page sends to a person while the agent logs in there. The person gives it in a window of Slack.
//!
//! Only the person who asked the agent may open the window. The code goes straight to the agent, and never into a
//! message or a log. The button has only a random mark.

use serde_json::{Map, Value, json};

use super::{
    cards::{client, say},
    event::{button, workspace},
    inbound::installed,
};
use crate::{
    apps::text::text_of,
    commands::{
        loose::Float,
        step::{Step, except, log_error, new, read},
    },
    python::{first_letters, is_true, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::Tuple,
    },
};

/// The module with the code for this, for `time` and `secrets`. A test of Hermes can replace a name in it.
const FILE: &str = "plugins.platforms.slack.adapter_vault_code:";
const BUILD: &str = "plugins.platforms.slack.adapter_vault_code:SlackVaultCodeMixin.send_vault_code_prompt.<locals>._build";
const TOO_LATE: &str = "plugins.platforms.slack.adapter_vault_code:SlackVaultCodeMixin.send_vault_code_prompt.<locals>.<lambda>";

/// The names in the window. Slack gives them back.
const OPEN: &str = "hermes_vault_code_open";
const SUBMIT: &str = "hermes_vault_code_submit";
const BLOCK: &str = "hermes_vault_code_block";
const INPUT: &str = "hermes_vault_code_value";

/// Letters of the note from the web page.
const LONGEST_HINT: usize = 300;
/// Slack takes no longer title of a window, and no longer text on its button.
const LONGEST_TITLE: usize = 24;
/// Slack takes no longer text on a button of a message, in a section, and before a field.
const LONGEST_BUTTON: usize = 75;
const LONGEST_SECTION: usize = 3000;
const LONGEST_LABEL: usize = 2000;
/// So many requests can wait at the same time.
const MOST: usize = 200;

pub(super) const RULES: &[Rule] = &[
    // The library of Slack writes each frame into its log. A frame with a code must not go there.
    inner!(
        "plugins.platforms.slack.adapter_vault_code:_DropVaultCodeFrames.filter",
        |call| async {
            let line: String = Live::argument(call, "record")
                .call("getMessage", ())
                .await?;
            Step::Ok(!line.contains(SUBMIT))
        }
    ),
    inner!(
        "plugins.platforms.slack.adapter_vault_code:t",
        |call| async {
            let any = Live::name(call, "plugins.platforms.slack.adapter:t");
            let named: Value = call.get("kwargs").unwrap_or_default();
            any.call_named::<Value>("", [any.given("key")], named).await
        }
    ),
    plain!(
        "plugins.platforms.slack.adapter_vault_code:_mrkdwn_escape",
        &[],
        |_call, text: String| escaped(&text)
    ),
    inner!(
        "plugins.platforms.slack.adapter_vault_code:SlackVaultCodeMixin._vault_code_cards",
        |call| async {
            let me = Live::argument(call, "self");
            me.make(
                "_lazy_attr",
                ("_vault_code_requests", me.other("builtins:dict")),
            )
            .await
        }
    ),
    inner!(
        "plugins.platforms.slack.adapter_vault_code:SlackVaultCodeMixin._register_vault_code_handlers",
        |call| async {
            let app = Live::argument(call, "app");
            let me = app.given("self");
            let (open, submit) = (
                me.part("_handle_vault_code_open").await?,
                me.part("_handle_vault_code_submit").await?,
            );
            app.part_of("action", [OPEN]).await?.run("", [open]).await?;
            app.part_of("view", [SUBMIT]).await?.run("", [submit]).await
        }
    ),
    flow!(
        "plugins.platforms.slack.adapter_vault_code:SlackVaultCodeMixin.send_vault_code_prompt",
        |call, site: String, hint: Option<String>, timeout_s: Float| async {
            ask(
                &Live::argument(call, "self"),
                &site,
                &hint.unwrap_or_default(),
                timeout_s.0,
            )
            .await
        }
    ),
    inner!(
        BUILD,
        |call, token: String, site: String, text: String| async {
            let me = Live::argument(call, "self");
            let label = say(&me, "platform.shared.vault_code.button", json!({})).await?;
            let button = button(
                first_letters(&label, LONGEST_BUTTON),
                OPEN,
                &token,
                "primary",
                false,
            );
            let blocks = json!([
                {"type": "section", "text": {"type": "mrkdwn", "text": text}},
                {"type": "actions", "elements": [button]},
            ]);
            let title = say(
                &me,
                "platform.shared.vault_code.title",
                json!({"site": site}),
            )
            .await?;
            Step::Ok(Tuple {
                items: (title, blocks),
            })
        }
    ),
    inner!(TOO_LATE, |call| async {
        let me = Live::argument(call, "self");
        let end = me.later_named(
            "_retire_vault_code_card",
            [me.given("token")],
            json!({"ended": true}),
        );
        let work = end.await?;
        me.other("asyncio:ensure_future").later("", [work]).await
    }),
    inner!(
        "plugins.platforms.slack.adapter_vault_code:SlackVaultCodeMixin._live_vault_code_card",
        |call| async {
            let me = Live::argument(call, "self");
            let cards = me.part_of("_vault_code_cards", ()).await?;
            let Some(card) = cards.make("get", [me.given("token")]).await? else {
                return Ok(None);
            };
            let Float(now) = me.function(&format!("{FILE}time.monotonic"), ()).await?;
            let Float(end) = card.field("expires_at").await?;
            Step::Ok((now < end).then_some(card))
        }
    ),
    flow!(
        "plugins.platforms.slack.adapter_vault_code:SlackVaultCodeMixin._retire_vault_code_card",
        |call, ended: bool| async {
            let me = Live::argument(call, "self");
            let cards = me.part_of("_vault_code_cards", ()).await?;
            let Some(card) = cards.make("pop", (me.given("token"), Value::Null)).await? else {
                return Ok(());
            };
            let word = if ended {
                "platform.shared.vault_code.ended"
            } else {
                "platform.shared.vault_code.submitted_footer"
            };
            let word = say(&me, word, json!({})).await?;
            let Tuple {
                items: [channel, time, text, team],
            }: Tuple<[Value; 4]> =
                read(&card, &["channel_id", "message_ts", "text", "team_id"]).await?;
            let team = Some(team).filter(is_true);
            let args = (
                channel,
                time,
                text,
                word,
                "Verification code request",
                "vault code",
                team,
            );
            me.run_named(
                "_finalize_interactive_message",
                args,
                json!({"sanitize": false}),
            )
            .await
        }
    ),
    inner!(
        "plugins.platforms.slack.adapter_vault_code:SlackVaultCodeMixin._vault_code_author_matches",
        |call, user_id: Value, team_id: Value| async {
            is_author(&Live::argument(call, "card"), &user_id, &team_id).await
        }
    ),
    flow!(
        "plugins.platforms.slack.adapter_vault_code:SlackVaultCodeMixin._handle_vault_code_open",
        |call, body: Value| async { open(&Live::argument(call, "self"), &body).await }
    ),
    flow!(
        "plugins.platforms.slack.adapter_vault_code:SlackVaultCodeMixin._handle_vault_code_submit",
        |call, body: Value, view: Value| async {
            take(&Live::argument(call, "self"), &body, &view).await
        }
    ),
];

/// Text for a message of Slack, without a meaning for its form.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Sends the message with the button. It ends when nobody can answer any more.
async fn ask(me: &Live<'_>, site: &str, hint: &str, seconds: f64) -> Step<Value> {
    let metadata = me.given("metadata");
    let token: String = me
        .function(&format!("{FILE}secrets.token_urlsafe"), [18])
        .await?;
    let team: Value = me.call("_metadata_team_id", [&metadata]).await?;
    let user: Value = me.given("user_id").field("").await?;
    let Float(now) = me.function(&format!("{FILE}time.monotonic"), ()).await?;
    let mut text = say(
        me,
        "platform.shared.vault_code.body",
        json!({"site": escaped(site)}),
    )
    .await?;
    if !hint.is_empty() {
        text.push('\n');
        text += &escaped(first_letters(hint, LONGEST_HINT));
    }
    let title = say(
        me,
        "platform.shared.vault_code.title",
        json!({"site": site}),
    )
    .await?;
    let text = format!("*{}*\n{text}", escaped(&title));
    let text = first_letters(&text, LONGEST_SECTION);
    // A quick person can press the button right after the message is there. So little may happen between the two.
    let cards = me.part_of("_vault_code_cards", ()).await?;
    let known = json!({"self": me, "token": token, "site": site, "text": text});
    let build = me.callback(BUILD, known, &[]).await?;
    let args = (
        me.given("chat_id"),
        metadata,
        build,
        "send_vault_code_prompt",
    );
    let result = me
        .part_of_named("_send_interactive_prompt", args, json!({"sanitize": false}))
        .await?;
    let Tuple {
        items: (time, is_sent),
    }: Tuple<(Value, Value)> = read(&result, &["message_id", "success"]).await?;
    if !is_true(&is_sent) || !is_true(&time) {
        return Ok(json!(result));
    }
    let channel = match result.child("raw_response").await? {
        Some(answer) if answer.is_true().await? => answer.call("get", ["channel"]).await?,
        _ => Value::Null,
    };
    let channel = if is_true(&channel) {
        channel
    } else {
        me.given("chat_id").field("").await?
    };
    let card = json!({
        "submit": me.given("submit"), "user_id": str_of(&user), "team_id": text_of(Some(&team)), "site": site,
        "channel_id": str_of(&channel), "message_ts": time, "text": text, "expires_at": now + seconds,
    });
    cards
        .put("", &token, new(&format!("{FILE}_CodeCard"), (), card))
        .await?;
    me.run("_trim_oldest_dict_entries", (cards, MOST)).await?;
    let end = me
        .callback(TOO_LATE, json!({"self": me, "token": token}), &[])
        .await?;
    let events = me.other("asyncio:get_running_loop").part_of("", ()).await?;
    events.run("call_later", (seconds, end)).await?;
    Ok(json!(result))
}

/// Whether this person asked for the code. A press does not always have a workspace.
async fn is_author(card: &Live<'_>, user: &Value, team: &Value) -> Step<bool> {
    let Tuple {
        items: (own_user, own_team),
    }: Tuple<(Value, Value)> = read(card, &["user_id", "team_id"]).await?;
    Ok(*user == own_user && (!is_true(&own_team) || !is_true(team) || *team == own_team))
}

/// Opens the window for the person who asked. Each other one gets a note that nobody else sees.
async fn open(me: &Live<'_>, body: &Value) -> Step<()> {
    let args = (
        me.given("ack"),
        me.given("body"),
        me.given("action"),
        "vault code",
    );
    let press: Option<Tuple<[Value; 8]>> = me.call("_begin_interaction", args).await?;
    let Some(Tuple {
        items: [team, _, token, message, _, channel, _, user],
    }) = press
    else {
        return Ok(());
    };
    let card = me.make("_live_vault_code_card", [&token]).await?;
    let word = match &card {
        None => Some("platform.shared.vault_code.ended"),
        Some(card)
            if me
                .says("_vault_code_author_matches", (card, &user, &team))
                .await? =>
        {
            None
        }
        Some(_) => Some("platform.shared.vault_code.not_author"),
    };
    let client = client(me, &channel, &team).await?;
    let (Some(card), None) = (card, word) else {
        let text = say(me, word.unwrap_or_default(), json!({})).await?;
        let thread = message.get("thread_ts");
        let named = json!({"channel": channel, "user": user, "text": text, "thread_ts": thread});
        return client.run_named("chat_postEphemeral", (), named).await;
    };
    let site: Value = card.field("site").await?;
    let words = async |name: &str, named: Value, most: usize| -> Step<Value> {
        let text = say(me, &format!("platform.shared.vault_code.{name}"), named).await?;
        Ok(json!({"type": "plain_text", "text": first_letters(&text, most)}))
    };
    let view = json!({
        "type": "modal", "callback_id": SUBMIT, "private_metadata": token,
        "title": words("input_label", json!({}), LONGEST_TITLE).await?,
        "submit": words("button", json!({}), LONGEST_TITLE).await?,
        "blocks": [{
            "type": "input", "block_id": BLOCK,
            "label": words("modal_title", json!({"site": site}), LONGEST_LABEL).await?,
            "element": {"type": "plain_text_input", "action_id": INPUT, "max_length": 32},
        }],
    });
    let named = json!({"trigger_id": text_of(body.get("trigger_id")), "view": view});
    if let Err(error) = except(client.run_named("views_open", (), named).await)? {
        // The button still works, so the person can press it again.
        let text = "[Slack] Could not open the vault code modal";
        log_error(
            me,
            "plugins.platforms.slack.adapter",
            "warning",
            text,
            &error,
        )
        .await?;
    }
    Ok(())
}

/// Gives the code of the window to the agent.
async fn take(me: &Live<'_>, body: &Value, view: &Value) -> Step<()> {
    let nothing = Map::new();
    let inner = |of: &Value, name: &str| of.get(name).cloned().unwrap_or_default();
    let ack = me.given("ack");
    let refuse = async |word: &str| -> Step<()> {
        let text = say(me, word, json!({})).await?;
        let named = json!({"response_action": "errors", "errors": {BLOCK: text}});
        ack.run_named("", (), named).await
    };
    let token = text_of(view.get("private_metadata"));
    let values = inner(&inner(view, "state"), "values");
    let code = text_of(inner(&inner(&values, BLOCK), INPUT).get("value"));
    let code = strip(&code);
    let user = Value::from(text_of(inner(body, "user").get("id")));
    let team = Value::from(workspace(&nothing.into(), body, &installed(me).await?));
    let Some(card) = me.make("_live_vault_code_card", [&token]).await? else {
        return refuse("platform.shared.vault_code.ended").await;
    };
    if !me
        .says("_vault_code_author_matches", (&card, user, team))
        .await?
    {
        return refuse("platform.shared.vault_code.not_author").await;
    }
    let is_taken = !code.is_empty() && card.says("submit", [code]).await?;
    if is_taken {
        ack.run("", ()).await?;
    } else {
        refuse("platform.shared.vault_code.ended").await?;
    }
    me.run_named(
        "_retire_vault_code_card",
        [token],
        json!({"ended": !is_taken}),
    )
    .await
}
