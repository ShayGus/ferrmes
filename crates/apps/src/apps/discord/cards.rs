//! Questions of the agent in Discord: a text with buttons or with a list to choose from.

use serde::Serialize;
use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{HERE, id, result, say, words::label};
use crate::{
    access::app_text::numbered,
    commands::{
        function,
        loose::{Items, dict},
        step::{Step, except, new},
    },
    pattern::Pattern,
    python::{is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._self_contained_prompt_content",
        |call| {
            let (head, body, end): (String, Value, String) =
                (call.get("header")?, call.get("body")?, call.get("tail")?);
            let is_code: bool = call.get("code_block")?;
            content(
                &Live::argument(&call, "self"),
                &head,
                &id(Some(&body)),
                is_code,
                &end,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._approval_mention_content",
        |call| { people_to_call(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._send_prompt",
        |call| {
            let me = Live::argument(&call, "self");
            let problem: Option<String> = call.get("fail_log")?;
            let build = async |channel: Option<Live<'_>>| {
                let built = me.given("build").part_of("", [channel]).await?;
                let named: Value = built.value(0).await?;
                Ok(Card {
                    named,
                    view: built.item(1).await?,
                })
            };
            post(&me, build, problem.as_deref()).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._EA_HEADER",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let title = say(&me, "gateway.exec_approval.header", json!({})).await?;
                let question = say(&me, "platform.discord.approval.question", json!({})).await?;
                let command = say(
                    &me,
                    "platform.discord.approval.requested_command_label",
                    json!({}),
                )
                .await?;
                Step::Ok(format!("⚠️ **{title}**\n\n{question}\n\n**{command}**\n"))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._EA_REASON_LABEL",
        |call| {
            let label = say(
                &Live::argument(&call, "self"),
                "gateway.exec_approval.reason_label",
                json!({}),
            )
            .await;
            label.map(|label| format!("**{label}:** "))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._EA_SMART_DENY_LINE",
        |call| {
            let line = say(
                &Live::argument(&call, "self"),
                "gateway.exec_approval.smart_deny_line",
                json!({}),
            )
            .await;
            line.map(|line| match line.split_once(':') {
                Some((label, rest)) => format!("\n\n**{label}:**{rest}"),
                None => format!("\n\n**{line}**"),
            })
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._exec_approval_cmd_budget",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                // The mentions are in the same message, so they take room from the command.
                let people: Option<String> = me.call("_approval_mention_content", ()).await?;
                let people = people.map_or(0, |people| people.chars().count()) + 1;
                let usual = me
                    .other("gateway.platforms.base:BasePlatformAdapter._exec_approval_cmd_budget");
                let most: usize = usual
                    .call("", (&me, me.given("description"), me.given("smart_denied")))
                    .await?;
                Step::Ok(most.saturating_sub(people))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._send_exec_approval_prompt",
        |call| {
            ask_for_a_command(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "prompt"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.send_slash_confirm",
        |call| {
            let (title, text): (String, Value) = (call.get("title")?, call.get("message")?);
            let me = Live::argument(&call, "self");
            let build = async |_: Option<Live<'_>>| {
                let title = if title.is_empty() {
                    say(&me, "platform.discord.approval.confirm_title", json!({})).await?
                } else {
                    title.clone()
                };
                let text =
                    content(&me, &format!("**{title}**"), &id(Some(&text)), false, "").await?;
                let about = json!({"session_key": me.given("session_key"), "confirm_id": me.given("confirm_id")});
                let view = buttons(&me, "SlashConfirmView", about).await?;
                let embed = head(&title, "orange", Value::Null);
                Ok(Card::new(
                    json!({"content": text, "embed": embed, "view": view}),
                    Some(view),
                ))
            };
            post(&me, build, None).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.send_clarify",
        |call| {
            let (question, choices): (Value, Option<Items<Value>>) =
                (call.get("question")?, call.get("choices")?);
            let choices = choices.map_or_default(Items::into_vec);
            let me = Live::argument(&call, "self");
            let build = async |_: Option<Live<'_>>| {
                clarify(&me, strip(&id(Some(&question))), &choices).await
            };
            post(&me, build, Some("send_clarify")).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.send_update_prompt",
        |call| {
            let (question, default): (Value, Value) = (call.get("prompt")?, call.get("default")?);
            let me = Live::argument(&call, "self");
            let build = async |_: Option<Live<'_>>| {
                let mut question = str_of(&question);
                if is_true(&default) {
                    question += &say(
                        &me,
                        "platform.discord.prompt.default_hint",
                        json!({"default": default}),
                    )
                    .await?;
                }
                let title = say(&me, "platform.discord.prompt.update_title", json!({})).await?;
                let embed = head(&format!("☤ {title}"), "gold", question.as_str().into());
                let view = buttons(
                    &me,
                    "UpdatePromptView",
                    json!({"session_key": me.given("session_key")}),
                )
                .await?;
                let text = content(&me, &format!("☤ **{title}**"), &question, false, "").await?;
                Ok(Card::new(
                    json!({"content": text, "embed": embed, "view": view}),
                    Some(view),
                ))
            };
            async {
                let done = post_live(&me, build, None).await?;
                let is_notice = format!("{HERE}_metadata_marks_nonconversational");
                if done.field("success").await?
                    && me.function(&is_notice, [me.given("metadata")]).await?
                {
                    let number: Value = done.field("message_id").await?;
                    me.call::<IgnoredAny>("_nonconversational_messages.mark_many", [[number]])
                        .await?;
                }
                Step::Ok(json!(done))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.send_model_picker",
        |call| {
            let (model, provider): (Value, Value) =
                (call.get("current_model")?, call.get("current_provider")?);
            let me = Live::argument(&call, "self");
            let build = async |_: Option<Live<'_>>| models(&me, &model, &provider).await;
            post(&me, build, Some("send_model_picker")).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.send_choice_picker",
        |call| {
            let title: Option<String> = call.get("title")?;
            let me = Live::argument(&call, "self");
            let build = async |_: Option<Live<'_>>| {
                let title = title.as_deref().unwrap_or_default();
                let mut lines = crate::delivery::python_text::lines(title).into_iter();
                let first = match lines.next() {
                    Some(first) => first.to_owned(),
                    None => {
                        say(
                            &me,
                            "platform.discord.picker.choice_default_title",
                            json!({}),
                        )
                        .await?
                    }
                };
                let rest = lines.collect::<Vec<_>>().join("\n");
                let rest = Some(rest).filter(|rest| !rest.is_empty());
                let embed = head(&format!("⚙ {first}"), "blue", json!(rest));
                let about = json!({
                    "choices": me.given("choices"), "on_choice_selected": me.given("on_choice_selected"),
                });
                let view = buttons(&me, "ChoicePickerView", about).await?;
                Ok(Card::new(json!({"embed": embed, "view": view}), Some(view)))
            };
            post(&me, build, Some("send_choice_picker")).await
        }
    ),
];

/// The arguments for a message with buttons, and its buttons.
pub(super) struct Card<'a> {
    named: Value,
    view: Option<Live<'a>>,
}

impl<'a> Card<'a> {
    pub(super) fn new(named: Value, view: Option<Live<'a>>) -> Self {
        Self { named, view }
    }
}

/// The title of a card. Some programs of Discord do not show it, so the text of the message has everything too.
pub(super) fn head(title: &str, color: &str, text: Value) -> Value {
    const MOST: usize = 256;
    let color = new(&format!("{HERE}discord.Color.{color}"), (), json!({}));
    let mut named = json!({"title": label(title, MOST), "color": color});
    if !text.is_null() {
        named["description"] = text;
    }
    new(&format!("{HERE}discord.Embed"), (), named)
}

/// The buttons of a card, and who may press them.
async fn buttons<'a>(me: &Live<'a>, class: &str, mut about: Value) -> Step<Live<'a>> {
    about["allowed_user_ids"] = json!(me.given("self._allowed_user_ids"));
    about["allowed_role_ids"] = json!(me.given("self._allowed_role_ids"));
    me.other(&format!("{HERE}{class}"))
        .part_of_named("", (), about)
        .await
}

/// A text with everything that the card has. A long part in the middle gets shorter.
async fn content(me: &Live<'_>, head: &str, body: &str, is_code: bool, end: &str) -> Step<String> {
    let (start, end) = if is_code {
        (format!("{head}\n```bash\n"), format!("\n```{end}"))
    } else {
        (format!("{head}\n\n"), end.to_owned())
    };
    let mark = format!(
        "\n{}",
        say(me, "platform.discord.prompt.truncated_marker", json!({})).await?
    );
    let most: usize = me.field("MAX_MESSAGE_LENGTH").await?;
    let count = |text: &str| text.chars().count();
    let room = most.saturating_sub(count(&start) + count(&end));
    if count(body) <= room {
        return Ok(format!("{start}{body}{end}"));
    }
    let kept = crate::python::first_letters(body, room.saturating_sub(count(&mark)));
    Ok(format!("{start}{kept}{mark}{end}"))
}

/// The people that Discord calls when the agent asks for permission. The owner has to switch it on.
async fn people_to_call(me: &Live<'_>) -> Step<Option<String>> {
    let args = ("approval_mentions", "DISCORD_APPROVAL_MENTIONS", "false");
    if !me
        .call_named::<bool>("_extra_or_env_flag", args, json!({"truthy": true}))
        .await?
    {
        return Ok(None);
    }
    let people: crate::rules::values::Set<Value> = me.field("_allowed_user_ids").await?;
    let is_number = |person: &String| !person.is_empty() && person.chars().all(char::is_numeric);
    let mut people: Vec<String> = people.items.iter().map(str_of).filter(is_number).collect();
    people.sort_unstable();
    let people: Vec<String> = people.iter().map(|person| format!("<@{person}>")).collect();
    Ok(Some(people.join(" ")).filter(|people| !people.is_empty()))
}

/// Sends a card and gives the answer as an object of Hermes.
async fn post_live<'a>(
    me: &Live<'a>,
    build: impl AsyncFnOnce(Option<Live<'a>>) -> Step<Card<'a>>,
    problem: Option<&str>,
) -> Step<Live<'a>> {
    let done = post(me, build, problem).await?;
    me.other("copy:copy").part_of("", [done]).await
}

/// Sends a card. The buttons keep the message, so that they can change it when someone presses one.
pub(super) async fn post<'a>(
    me: &Live<'a>,
    build: impl AsyncFnOnce(Option<Live<'a>>) -> Step<Card<'a>>,
    problem: Option<&str>,
) -> Step<Value> {
    post_to(
        me,
        [me.given("chat_id"), me.given("metadata")],
        build,
        problem,
    )
    .await
}

/// The same for a chat that is no argument of the function.
async fn post_to<'a>(
    me: &Live<'a>,
    chat: impl Serialize,
    build: impl AsyncFnOnce(Option<Live<'a>>) -> Step<Card<'a>>,
    problem: Option<&str>,
) -> Step<Value> {
    if me.child("_client").await?.is_none()
        || !me
            .other(&format!("{HERE}DISCORD_AVAILABLE"))
            .is_true()
            .await?
    {
        return Ok(result(json!({"success": false, "error": "Not connected"})));
    }
    let work = async {
        let place: Value = me
            .function(&format!("{HERE}_prompt_target_id"), chat)
            .await?;
        let channel = me.make("_resolve_channel", [place]).await?;
        let send = match &channel {
            Some(channel) => Some(channel.part("send").await?),
            None => None,
        };
        let Card { named, view } = build(channel).await?;
        if let Some(view) = &view {
            let extra: Option<Value> = me.known_field("config.extra").await?;
            view.set("live_auth", me.part("_component_live_auth").await?)
                .await?;
            view.set(
                "answer_extra",
                extra.filter(is_true).unwrap_or_else(|| json!({})),
            )
            .await?;
            view.set("current_gates", me.part("_current_gate_sets").await?)
                .await?;
        }
        let Some(send) = send else {
            let text = "'NoneType' object has no attribute 'send'";
            return Err(HermesError::new("builtins:AttributeError", text));
        };
        let message = send.part_of_named("", (), named).await?;
        if let Some(view) = &view {
            view.set("_message", &message).await?;
        }
        let number: Value = message.field("id").await?;
        Step::Ok(result(
            json!({"success": true, "message_id": str_of(&number)}),
        ))
    };
    match except(work.await)? {
        Ok(done) => Ok(done),
        Err(error) => {
            let error = error.text();
            if let Some(problem) = problem {
                let name: String = me.field("name").await?;
                tracing::warn!("[{name}] {problem} failed: {error}");
            }
            Ok(result(json!({"success": false, "error": error})))
        }
    }
}

/// Asks whether the agent may run a command.
async fn ask_for_a_command(me: &Live<'_>, prompt: &Live<'_>) -> Step<Value> {
    let extra = me.given("self.config.extra");
    let gate = me
        .other(&format!("{HERE}_resolve_exec_approval_admin_gate"))
        .part_of("", [&extra])
        .await?;
    let choices: Items<String> = prompt.field("choices").await?;
    let choices = choices.into_vec();
    let has = |choice: &str| choices.iter().any(|known| known == choice);
    let about = json!({
        "session_key": prompt.part("session_key").await?,
        "require_admin": gate.item(0).await?,
        "admin_user_ids": gate.item(1).await?,
        "allow_permanent": has("always"),
        "allow_session": has("session"),
        "smart_denied": prompt.part("smart_denied").await?,
        "request_id": prompt.child("request_id").await?,
        "allow_once": has("once"),
        "approval_extra": extra,
    });
    let view = buttons(me, "ExecApprovalView", about).await?;
    // The command can get its answer in another place while Discord still sends the card. So the bot listens first.
    if let Some(request) = view.child("request_id").await?
        && request.is_true().await?
    {
        let args = (prompt.part("session_key").await?, &view);
        if !me
            .call::<bool>("_observe_exec_approval_settle", args)
            .await?
        {
            view.set("pending_retire", "gone").await?;
        }
    }
    let build = async |_: Option<Live<'_>>| {
        let mut text: String = prompt.field("text").await?;
        let people: Option<String> = me.call("_approval_mention_content", ()).await?;
        let people = people.filter(|people| !people.is_empty());
        let title = say(me, "gateway.exec_approval.header", json!({})).await?;
        let mut named =
            json!({"embed": head(&format!("⚠️ {title}"), "orange", Value::Null), "view": view});
        if let Some(people) = people {
            text = format!("{people}\n{text}");
            if me
                .other(&format!("{HERE}discord"))
                .child("AllowedMentions")
                .await?
                .is_some()
            {
                let who = json!({"users": true, "roles": false, "everyone": false, "replied_user": false});
                named["allowed_mentions"] = new(&format!("{HERE}discord.AllowedMentions"), (), who);
            }
        }
        named["content"] = text.into();
        Ok(Card::new(named, Some(view.clone())))
    };
    let place = [
        Some(prompt.part("chat_id").await?),
        prompt.child("metadata").await?,
    ];
    let done = me
        .other("copy:copy")
        .part_of("", [post_to(me, place, build, None).await?])
        .await?;
    if done.field("success").await?
        && let Some(reason) = view.child("pending_retire").await?
        && reason.is_true().await?
    {
        view.call::<IgnoredAny>("retire", [reason]).await?;
    }
    Ok(json!(done))
}

/// The text of one answer. An agent can send a dictionary in place of a text.
fn choice(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => strip(text).to_owned(),
        Value::Array(parts) => {
            strip(&parts.iter().map(choice).collect::<Vec<_>>().join(" ")).to_owned()
        }
        other => match (dict(other), other.get("$tuple").and_then(Value::as_array)) {
            (_, Some(parts)) => {
                strip(&parts.iter().map(choice).collect::<Vec<_>>().join(" ")).to_owned()
            }
            (Some(fields), None) => {
                let texts = ["label", "description", "text", "title"]
                    .into_iter()
                    .filter_map(|name| fields.get(name));
                let mut texts = texts
                    .filter_map(Value::as_str)
                    .map(strip)
                    .filter(|text| !text.is_empty());
                texts.next().unwrap_or_default().to_owned()
            }
            (None, None) => strip(&str_of(other)).to_owned(),
        },
    }
}

/// The text without the signs of Markdown.
fn without_signs(text: &str) -> String {
    static SIGN: Pattern = Pattern::new(r"[\\*_~`|<>\[\]]", "");
    SIGN.replace(text, |found| format!("\\{}", &found[0]))
}

/// A question with a button for each answer. Without answers the person writes one.
async fn clarify<'a>(me: &Live<'a>, question: &str, choices: &[Value]) -> Step<Card<'a>> {
    // Discord shows 25 buttons, and one is for another answer.
    const MOST: usize = 24;
    let title = say(me, "platform.discord.prompt.clarify_title", json!({})).await?;
    let embed = head(&format!("❓ {title}"), "orange", Value::Null);
    let choices: Vec<String> = choices
        .iter()
        .map(choice)
        .filter(|text| !text.is_empty())
        .take(MOST)
        .collect();
    let (hint, view) = if choices.is_empty() {
        (
            say(me, "platform.discord.prompt.clarify_hint_text", json!({})).await?,
            None,
        )
    } else {
        let mut hint = say(
            me,
            "platform.discord.prompt.clarify_hint_buttons",
            json!({}),
        )
        .await?;
        // A telephone cuts the text of a button after about 40 letters. Then the message has the whole answers.
        if let Some(list) = numbered(&choices, 40, 1000, without_signs).await? {
            hint = format!("{list}\n\n{hint}");
        }
        let about = json!({"choices": choices, "clarify_id": me.given("clarify_id")});
        (hint, Some(buttons(me, "ClarifyChoiceView", about).await?))
    };
    let text = content(
        me,
        &format!("❓ **{title}**"),
        question,
        false,
        &format!("\n\n{hint}"),
    )
    .await?;
    let mut named = json!({"content": text, "embed": embed});
    if let Some(view) = &view {
        named["view"] = json!(view);
    }
    Ok(Card::new(named, view))
}

/// The card to choose a provider and then a model.
async fn models<'a>(me: &Live<'a>, model: &Value, provider: &Value) -> Step<Card<'a>> {
    let label_of = me
        .function::<Value>("hermes_cli.providers:get_label", [provider])
        .await;
    let label = except(label_of)?.unwrap_or_else(|_| provider.clone());
    let title = say(me, "platform.discord.picker.title", json!({})).await?;
    let model = if is_true(model) {
        model.clone()
    } else {
        say(me, "platform.discord.picker.unknown_model", json!({}))
            .await?
            .into()
    };
    let named = json!({"model": model, "provider": label});
    let text = say(me, "platform.discord.picker.select_provider", named).await?;
    let mut about = json!({});
    for name in [
        "providers",
        "current_model",
        "current_provider",
        "session_key",
        "on_model_selected",
    ] {
        about[name] = json!(me.given(name));
    }
    let view = buttons(me, "ModelPickerView", about).await?;
    Ok(Card::new(
        json!({"embed": head(&title, "blue", text.into()), "view": view}),
        Some(view),
    ))
}
