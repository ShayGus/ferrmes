//! Texts for Discord and their limits.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Value, json};

use super::{HERE, id, say};
use crate::gateway::{
    commands::{function, loose::dict, step::Step},
    pattern::Pattern,
    python::{first_letters, is_true, str_of, strip},
    rules::{Rule, live::Live, values::Tuple},
};

/// The signs that an address in a link keeps.
const IN_ADDRESS: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'_')
    .remove(b'.')
    .remove(b'-')
    .remove(b'~')
    .remove(b':')
    .remove(b'/')
    .remove(b'?')
    .remove(b'#')
    .remove(b'[')
    .remove(b']')
    .remove(b'@')
    .remove(b'!')
    .remove(b'$')
    .remove(b'&')
    .remove(b'\'')
    .remove(b'*')
    .remove(b'+')
    .remove(b',')
    .remove(b';')
    .remove(b'=')
    .remove(b'%');

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.discord.adapter:_image_ext_from_content_type",
        &[],
        |call| Some(ending_of_a_picture(&call.get::<String>("content_type")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter:_format_discord_markdown_link",
        &[],
        |call| Some(link(&call.get::<String>("label")?, &call.get::<String>("url")?).into()),
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.format_tool_preview",
        |call| {
            let preview = Live::argument(&call, "preview");
            async {
                let text: String = preview.field("text").await?;
                let address: Option<String> = preview.field("url").await?;
                Step::Ok(match address.filter(|address| !address.is_empty()) {
                    Some(address) => link(&text, &address),
                    None => text,
                })
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.format_message",
        |call| {
            let text: Value = call.get("content")?;
            let me = Live::argument(&call, "self");
            if is_true(&text) {
                // Discord shows no tables.
                me.function(&format!("{HERE}convert_table_to_bullets"), [text])
                    .await
            } else {
                Ok(text)
            }
        }
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter:_metadata_marks_nonconversational",
        &[],
        |call| {
            let metadata: Value = call.get("metadata")?;
            let names = ["non_conversational", "non_conversational_history"];
            let is_marked = |name: &&str| {
                dict(&metadata)
                    .and_then(|metadata| metadata.get(*name))
                    .is_some_and(is_true)
            };
            Some(names.iter().any(is_marked).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter:_prompt_target_id",
        &[],
        |call| {
            let metadata: Value = call.get("metadata")?;
            let thread = dict(&metadata)
                .and_then(|metadata| metadata.get("thread_id"))
                .filter(|thread| is_true(thread));
            Some(
                thread
                    .cloned()
                    .map_or_else(|| call.get("chat_id"), Some)?
                    .into(),
            )
        },
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter:_looks_like_nonconversational_history_message",
        &[],
        |call| Some(is_status(&call.get::<Option<String>>("content")?.unwrap_or_default()).into()),
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter:DiscordAdapter._is_down_notice_content",
        &[],
        |call| {
            Some(
                says_that_the_bot_is_away(
                    &call.get::<Option<String>>("content")?.unwrap_or_default(),
                )
                .into(),
            )
        },
    ),
    function!(
        "plugins.platforms.discord.adapter:_truncate_discord_component_text",
        |call| {
            let (text, most): (Value, i64) = (call.get("text")?, call.get("limit")?);
            let cut = Live::name(
                &call,
                "plugins.platforms.discord.adapter:_prefix_within_utf16_limit",
            );
            cut.call::<Value>("", (id(Some(&text)), most.max(0))).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:_default_voice_ack_phrases",
        |call| {
            let any = Live::name(&call, "plugins.platforms.discord.adapter:t");
            async {
                let mut phrases = Vec::new();
                for number in 1..6 {
                    phrases.push(
                        say(
                            &any,
                            &format!("platform.discord.voice.ack_{number}"),
                            json!({}),
                        )
                        .await?,
                    );
                }
                Step::Ok(phrases)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:_derive_forum_thread_name",
        |call| {
            let text: String = call.get("message")?;
            title_of_a_post(
                &Live::name(&call, "plugins.platforms.discord.adapter:t"),
                &text,
            )
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter:_needs_server_members_intent",
        &[],
        |call| {
            let people: Option<Value> = call.get("allowed_user_ids")?;
            let roles: Value = call.get("allowed_role_ids")?;
            let people = people
                .as_ref()
                .and_then(crate::gateway::rules::values::members);
            let is_name = |entry: &Value| {
                let entry = str_of(entry);
                entry != "*" && (entry.is_empty() || !entry.chars().all(char::is_numeric))
            };
            let has_roles = crate::gateway::rules::values::is_true(&roles);
            Some((people.is_some_and(|people| people.iter().any(is_name)) || has_roles).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter:_format_privileged_intents_guidance",
        &[],
        |call| Some(advice_about_rights(call.get("needs_members")?).into()),
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._classify_connect_exception",
        |call| {
            let shown: Option<String> = call.get("shown")?;
            let (me, error) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "error"),
            );
            async {
            let shown = match shown.filter(|shown| !shown.is_empty()) {
                Some(shown) => shown,
                None => error.function("builtins:str", [&error]).await?,
            };
            if is_kind(&error, "LoginFailure").await? {
                let text = format!(
                    "Discord bot token rejected: {shown}. The token is invalid or was revoked — regenerate it in the \
                     Discord Developer Portal and update DISCORD_BOT_TOKEN."
                );
                return Ok(json!({"$tuple": ["discord_auth_error", text, false]}));
            }
            if is_kind(&error, "PrivilegedIntentsRequired").await? {
                let lists = super::fields(&me, &["_allowed_user_ids", "_allowed_role_ids"]).await?;
                let needs = me.other(&format!("{HERE}_needs_server_members_intent"));
                let named = json!({"needs_members": needs.call::<bool>("", lists).await?});
                let text: String =
                    me.other(&format!("{HERE}_format_privileged_intents_guidance")).call_named("", (), named).await?;
                return Ok(json!({"$tuple": ["discord_intents_required", text, false]}));
            }
            let text = format!("Discord startup failed: {shown}");
            Step::Ok(json!({"$tuple": ["discord_connect_error", text, true]}))
        }
        .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:_native_slash_commands",
        |call| { commands(&Live::name(&call, "plugins.platforms.discord.adapter:t")).await }
    ),
    function!("plugins.platforms.discord.adapter:_t_discord", |call| {
        let (key, most): (String, usize) = (call.get("key")?, call.get("limit")?);
        let any = Live::name(&call, "plugins.platforms.discord.adapter:t");
        async {
            let text = any
                .call_named::<String>("", [key], any.given("kwargs").field("").await?)
                .await?;
            any.function::<Value>(
                &format!("{HERE}_truncate_discord_component_text"),
                (text, most),
            )
            .await
        }
        .await
    }),
];

/// The start of a text that fits in a part of a card. Discord counts an emoji as two letters.
pub(super) fn label(text: &str, most: usize) -> String {
    let mut size = 0;
    let fits = |letter: &char| {
        size += letter.len_utf16();
        size <= most
    };
    text.chars().take_while(fits).collect()
}

pub(super) fn ending_of_a_picture(kind: &str) -> &'static str {
    match kind {
        kind if kind.contains("jpeg") || kind.contains("jpg") => "jpg",
        kind if kind.contains("gif") => "gif",
        kind if kind.contains("webp") => "webp",
        _ => "png",
    }
}

/// The first letters of an address, for a log line.
pub(super) fn start_of(address: &str) -> &str {
    first_letters(address, 80)
}

/// A link in Markdown. A label that is an address breaks the link, so the label loses `https://`. The signs `<` and
/// `>` stop the preview of the page.
fn link(label: &str, address: &str) -> String {
    let start = ["https://", "http://"].into_iter().find(|start| {
        label
            .get(..start.len())
            .is_some_and(|part| part.eq_ignore_ascii_case(start))
    });
    let label = &label[start.map_or(0, str::len)..];
    let mut shown = String::new();
    for letter in label.chars() {
        if ['\\', '[', ']'].contains(&letter) {
            shown.push('\\');
        }
        shown.push(letter);
    }
    let target = utf8_percent_encode(address, IN_ADDRESS);
    format!("[{shown}](<{target}>)")
}

/// Notices of the gateway from versions that do not mark them. New notices have a mark.
static STATUS: [Pattern; 6] = [
    Pattern::new(r"^\s*💾\s*Self-improvement review:\s+\S[\s\S]*$", "i"),
    Pattern::new(
        r#"^\s*💾\s+Skill\s+['\"].+?['\"]\s+(?:created|updated|improved|patched)\.?\s*$"#,
        "i",
    ),
    Pattern::new(r"^\s*⏳\s+Working\s+—\s+\d+\s+min(?:\s|$)", "i"),
    Pattern::new(
        r"^\s*\[Background process\s+\S+\s+(?:finished with exit code|is still running~)[\s\S]*\]\s*$",
        "i",
    ),
    Pattern::new(
        r"^\s*(?:✅|❌)\s+Hermes update\s+(?:finished|failed|timed out)[\s\S]*$",
        "i",
    ),
    Pattern::new(
        r"^\s*♻️?\s+Gateway\s+(?:restarted successfully|online\b)[\s\S]*$",
        "i",
    ),
];

/// Whether a message of the bot is only a notice about its own state.
pub(super) fn is_status(text: &str) -> bool {
    STATUS
        .iter()
        .any(|pattern| pattern.fits_at(text, 0).is_some())
}

static AWAY: Pattern = Pattern::new(
    r"\b(?:hermes|the agent|agent|the gateway|gateway|bmo)\s+(?:is|was|appears to be|is currently|was currently)\s+(?:down|offline|unavailable|not running)\b",
    "",
);

fn says_that_the_bot_is_away(text: &str) -> bool {
    AWAY.is_in(&text.to_lowercase())
}

/// The title of a new thread in a forum: the first line of its text.
pub(super) async fn title_of_a_post(any: &Live<'_>, text: &str) -> Step<String> {
    let line = strip(text).split('\n').next().unwrap_or_default();
    let line = strip(strip(line).trim_start_matches('#'));
    if line.is_empty() {
        let title = say(any, "platform.discord.forum.default_title", json!({})).await?;
        return Ok(first_letters(&title, 100).to_owned());
    }
    Ok(first_letters(line, 100).to_owned())
}

fn advice_about_rights(needs_members: bool) -> String {
    let mut lines = vec![
        "Discord rejected the connection because privileged Gateway Intents are not enabled for this bot in the \
         Developer Portal.",
        "Hermes is requesting:",
        "  - Message Content Intent (required to read message text)",
    ];
    if needs_members {
        lines.push("  - Server Members Intent (required for username allowlists and/or DISCORD_ALLOWED_ROLES)");
    }
    lines.push(
        "Fix: https://discord.com/developers/applications → your application → Bot → Privileged Gateway Intents → \
         enable the intent(s) listed above → Save Changes, then restart the gateway.",
    );
    lines.push("Docs: https://hermes-agent.nousresearch.com/docs/user-guide/messaging/discord");
    lines.join("\n")
}

/// Whether an error is of this class. The name counts too, because the tests of Hermes have a `discord` without classes.
async fn is_kind(error: &Live<'_>, class: &str) -> Step<bool> {
    if error.field::<String>("__class__.__name__").await? == class {
        return Ok(true);
    }
    let test = async {
        let class = error
            .other("sys:modules")
            .part_of("__getitem__", ["discord"])
            .await?
            .part(class)
            .await?;
        Step::Ok(
            class.is_one_of(&["builtins:type"]).await?
                && error
                    .function("builtins:isinstance", (error, class))
                    .await?,
        )
    };
    Ok(crate::gateway::commands::step::except(test.await)?.unwrap_or_default())
}

/// The values that a person can choose for a parameter, each with its label.
type Choices = Tuple<Vec<Tuple<(String, Value)>>>;

/// The commands of the bot with their texts in the language of the owner. Discord refuses all commands when one text is
/// too long.
async fn commands(any: &Live<'_>) -> Step<Value> {
    let most: usize = any
        .other(&format!("{HERE}_DISCORD_APP_COMMAND_TEXT_LIMIT"))
        .field("")
        .await?;
    let cut = any.other(&format!("{HERE}_t_discord"));
    let text = async |key: &str| cut.call::<String>("", (key, most)).await;
    let known = any.other(&format!("{HERE}_NATIVE_SLASH_COMMAND_SPECS"));
    let mut commands = Vec::new();
    for index in 0..known.length().await? {
        let Some(row) = known.item(index).await? else {
            continue;
        };
        let name: Value = row.value(0).await?;
        let about = text(&row.value::<String>(1).await?).await?;
        let mut parameters = Vec::new();
        if let Some(rows) = row.item(2).await? {
            for index in 0..rows.length().await? {
                let Some(row) = rows.item(index).await? else {
                    continue;
                };
                let about = text(&row.value::<String>(3).await?).await?;
                let choices: Option<Choices> = row.value(4).await?;
                let mut shown = Vec::new();
                for Tuple {
                    items: (label, value),
                } in choices.map_or_default(|choices| choices.items)
                {
                    // A label without a point is a name of the program, such as `high`.
                    let label = if label.contains('.') {
                        text(&label).await?
                    } else {
                        label
                    };
                    shown.push(json!({"$tuple": [label, value]}));
                }
                let shown = if shown.is_empty() {
                    Value::Null
                } else {
                    json!({"$tuple": shown})
                };
                let (name, kind, default) =
                    (row.item(0).await?, row.item(1).await?, row.item(2).await?);
                parameters.push(json!({"$tuple": [name, kind, default, about, shown]}));
            }
        }
        let parameters = json!({"$tuple": parameters});
        commands.push(
            json!({"$tuple": [name, about, parameters, row.item(3).await?, row.item(4).await?]}),
        );
    }
    Ok(json!({"$tuple": commands}))
}

#[cfg(test)]
mod tests {
    use super::{is_status, link, says_that_the_bot_is_away};

    #[test]
    fn a_link_shows_no_address_as_its_label() {
        assert_eq!(
            link("https://a.b/[x]", "https://a.b/(x) y"),
            r"[a.b/\[x\]](<https://a.b/%28x%29%20y>)"
        );
    }

    #[test]
    fn a_notice_of_the_gateway_is_no_message() {
        assert!(is_status("⏳ Working — 3 min"));
        assert!(is_status("♻️ Gateway online — ready"));
        assert!(!is_status("Working — 3 min"));
        assert!(says_that_the_bot_is_away("Hermes is currently down."));
        assert!(!says_that_the_bot_is_away("hermes was downloaded"));
    }
}
