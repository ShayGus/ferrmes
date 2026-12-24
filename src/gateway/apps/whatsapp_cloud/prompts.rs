//! Questions with buttons. A button carries the number of its question, and `taps.rs` reads what a person chose.

use serde_json::{Value, json};

use super::outgoing::{is_sent, payload};
use crate::gateway::{
    apps::kit::text_of,
    commands::step::Step,
    python::{first_letters, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyText, Items, Tuple, is_true},
    },
};

/// A function of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!(
        "_send_interactive",
        |bot,
         chat_id: Value,
         interactive: Value,
         metadata: Value,
         state_id: Value,
         session_key: Value| async {
            let content = payload(&chat_id, "interactive", &interactive, &answered(&metadata));
            let named = json!({
                "fail_log": "[whatsapp_cloud] interactive send failed",
                "reject_log": "[whatsapp_cloud] interactive rejected (status=%d): %s",
            });
            let result = bot
                .part_of_named("_post_message_result", [content], named)
                .await?;
            if is_sent(&result).await? {
                keep(bot, &bot.given("state"), &state_id, &session_key).await?;
            }
            Ok(json!(result))
        }
    ),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:_reply_to_from",
        &[],
        |call, metadata: Value| answered(&metadata)
    ),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._truncate_button_label",
        &[],
        |call, text: AnyText, limit: usize| label(&text.0, limit)
    ),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._truncate_body",
        &[],
        |call, text: AnyText, limit: usize| body(&text.0, limit)
    ),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._reply_buttons",
        &[],
        |call, buttons: Items<Tuple<(String, String)>>| {
            let buttons = buttons.0.into_iter().map(|button| button.items);
            reply_buttons(&buttons.collect::<Vec<_>>())
        }
    ),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._button_interactive",
        &[],
        |call, body_text: String, buttons: Items<Tuple<(String, String)>>| {
            let buttons = buttons.0.into_iter().map(|button| button.items);
            with_buttons(&body_text, &buttons.collect::<Vec<_>>())
        }
    ),
    app!("send_clarify", |bot,
                          chat_id: Value,
                          question: AnyText,
                          choices: Option<Items<Value>>,
                          clarify_id: Value,
                          session_key: Value,
                          metadata: Value| async {
        let question = format!("❓ {}", strip(&question.0));
        let choices = choices.map_or_default(|choices| choices.0);
        if choices.is_empty() {
            let named = json!({"reply_to": answered(&metadata)});
            return bot
                .call_named::<Value>("send", (chat_id, question), named)
                .await;
        }
        let choices = choices
            .iter()
            .take(10)
            .map(|choice| strip(&str_of(choice)).to_owned());
        let choices: Vec<_> = choices.filter(|choice| !choice.is_empty()).collect();
        let content = question_with(bot, &question, &choices, &str_of(&clarify_id)).await?;
        let state = bot.part("_clarify_state").await?;
        let args = (chat_id, content, metadata, state, clarify_id, session_key);
        bot.call("_send_interactive", args).await
    }),
    app!("_EA_HEADER", |bot| async {
        let title = "plugins.platforms.whatsapp_cloud.adapter:ea_header_text";
        let title: String = bot.function(title, ()).await?;
        Ok(format!("⚠️ *{title}*\n\n"))
    }),
    app!("_approval_request_ids", |bot| async {
        // A test makes the bot without its fields.
        let new = bot.other("plugins.platforms.whatsapp_cloud.adapter:OrderedDict");
        let new = new.part_of("", ()).await?;
        let fields = bot.part("__dict__").await?;
        fields
            .part_of("setdefault", ("_exec_approval_request_ids", new))
            .await
            .map(|ids| json!(ids))
    }),
    app!("_send_exec_approval_prompt", |bot| async {
        let prompt = bot.given("prompt");
        let id = bot.other("plugins.platforms.whatsapp_cloud.adapter:uuid.uuid4");
        let id: String = id.part_of("", ()).await?.field("hex").await?;
        let id = first_letters(&id, 12);
        let known: Items<String> = prompt.field("choices").await?;
        let mut buttons = Vec::new();
        for choice in ["approve", "deny"] {
            // A command that is cut can only be refused.
            if choice == "deny" || known.0.iter().any(|known| known == "once") {
                let words = say(bot, &format!("{choice}_button")).await?;
                buttons.push((format!("appr:{id}:{choice}"), label(&words, 20)));
            }
        }
        let text: AnyText = prompt.field("text").await?;
        let content = with_buttons(&body(&text.0, 1024), &buttons);
        let chat: Value = prompt.field("chat_id").await?;
        let metadata: Value = prompt.field("metadata").await?;
        let session: Value = prompt.field("session_key").await?;
        let state = bot.part("_exec_approval_state").await?;
        let args = (chat, content, metadata, state, id, session);
        let result = bot.part_of("_send_interactive", args).await?;
        let request: Value = prompt.field("request_id").await?;
        if is_true(&request) && is_sent(&result).await? {
            let ids = bot.part_of("_approval_request_ids", ()).await?;
            keep(bot, &ids, &json!(id), &request).await?;
        }
        Ok(json!(result))
    }),
    app!(
        "send_slash_confirm",
        |bot,
         chat_id: Value,
         title: String,
         message: String,
         session_key: Value,
         confirm_id: Value,
         metadata: Value| async {
            let id = str_of(&confirm_id);
            let mut buttons = Vec::new();
            for choice in ["once", "always", "cancel"] {
                let words = say(bot, &format!("slash_confirm_{choice}")).await?;
                buttons.push((format!("sc:{choice}:{id}"), label(&words, 20)));
            }
            let text = body(&format!("*{title}*\n\n{message}"), 1024);
            let content = with_buttons(&text, &buttons);
            let state = bot.part("_slash_confirm_state").await?;
            let args = (chat_id, content, metadata, state, confirm_id, session_key);
            bot.call::<Value>("_send_interactive", args).await
        }
    ),
];

/// The message that a message answers.
fn answered(metadata: &Value) -> Value {
    metadata
        .get("reply_to_message_id")
        .cloned()
        .unwrap_or_default()
}

/// The oldest questions leave the list when nobody answers them.
const MOST_OPEN: usize = 1000;

pub(super) async fn keep(bot: &Live<'_>, list: &Live<'_>, key: &Value, value: &Value) -> Step<()> {
    let put = "plugins.platforms.whatsapp_cloud.adapter:bounded_put";
    bot.function(put, (list, key, value, MOST_OPEN)).await
}

/// A text of this chat app in the language of the person.
pub(super) async fn say(bot: &Live<'_>, name: &str) -> Step<String> {
    let translate = "plugins.platforms.whatsapp_cloud.adapter:t";
    let text = bot
        .function(translate, [format!("platform.whatsapp.{name}")])
        .await?;
    Ok(text_of(Some(&text)))
}

/// The text of a button. Meta allows 20 letters, and 24 in a list.
fn label(text: &str, most: usize) -> String {
    let text = strip(text);
    if text.chars().count() <= most {
        return text.to_owned();
    }
    format!("{}…", first_letters(text, most.saturating_sub(1).max(1)))
}

fn body(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    format!("{}...", first_letters(text, most.saturating_sub(3)))
}

fn reply_buttons(buttons: &[(String, String)]) -> Value {
    let buttons = buttons
        .iter()
        .map(|(id, title)| json!({"type": "reply", "reply": {"id": id, "title": title}}));
    buttons.collect()
}

/// A text with at most three buttons.
fn with_buttons(text: &str, buttons: &[(String, String)]) -> Value {
    json!({
        "type": "button", "body": {"text": text}, "action": {"buttons": reply_buttons(buttons)},
    })
}

/// A question with a button for each choice, or with a list for more than three. The text has the choices too, because
/// a button has no place for a long one.
async fn question_with(
    bot: &Live<'_>,
    question: &str,
    choices: &[String],
    id: &str,
) -> Step<Value> {
    let numbered = choices
        .iter()
        .zip(1..)
        .map(|(choice, number)| format!("{number}. {choice}"));
    let text = format!("{question}\n\n{}", numbered.collect::<Vec<_>>().join("\n"));
    let text = body(&text, 1024);
    if choices.len() <= 3 {
        let buttons = (0..choices.len()).map(|at| (format!("cl:{id}:{at}"), (at + 1).to_string()));
        return Ok(with_buttons(&text, &buttons.collect::<Vec<_>>()));
    }
    let rows = choices.iter().enumerate().map(|(at, choice)| {
        json!({
            "id": format!("cl:{id}:{at}"), "title": (at + 1).to_string(), "description": label(choice, 72),
        })
    });
    let mut rows: Vec<_> = rows.collect();
    rows.push(json!({
        "id": format!("cl:{id}:other"), "title": label(&say(bot, "clarify_other_title").await?, 24),
        "description": label(&say(bot, "clarify_other_description").await?, 72),
    }));
    let button = label(&say(bot, "clarify_list_button").await?, 20);
    let section = say(bot, "clarify_list_section").await?;
    Ok(json!({
        "type": "list", "body": {"text": text},
        "action": {"button": button, "sections": [{"title": section, "rows": rows}]},
    }))
}
