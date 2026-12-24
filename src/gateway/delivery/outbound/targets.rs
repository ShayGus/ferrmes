//! Reads the place of a message, such as `telegram:-100123:7`, and finds the number of a chat by its name.

use serde_json::{Value, json};

use super::{Result, caught, entry, found_entry, is_known, is_true};
use crate::gateway::{
    pattern::Pattern,
    python::strip,
    rules::{Rule, live::Live, values::Tuple},
};

/// A phone number with its country.
static PHONE: Pattern = Pattern::new(r"\s*\+\d{7,15}\s*", "");
/// `str.isdigit()` also takes small and round digits.
static DIGITS: Pattern = Pattern::new(
    r"[\d\x{b2}\x{b3}\x{b9}\x{1369}-\x{1371}\x{19da}\x{2070}\x{2074}-\x{2079}\x{2080}-\x{2089}\x{2460}-\x{2468}\x{2474}-\x{247c}\x{2488}-\x{2490}\x{24ea}\x{24f5}-\x{24fd}\x{24ff}\x{2776}-\x{277e}\x{2780}-\x{2788}\x{278a}-\x{2792}\x{10a40}-\x{10a43}\x{10e60}-\x{10e68}\x{11052}-\x{1105a}\x{1f100}-\x{1f10a}]+",
    "",
);

/// The chat, the topic in it, and why there is no chat.
type Place = Tuple<(Value, Value, Option<String>)>;

/// The functions that read a place with a pattern of the chat app.
const WHOLE: &str = "gateway.platforms.send_targets:regex_stripped_parser.<locals>.<lambda>";
const GROUPS: &str = "gateway.platforms.send_targets:regex_groups_parser.<locals>.<lambda>";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.send_targets:regex_stripped_parser",
        &[],
        |call| async {
            let any = Live::argument(call, "regex");
            any.callback(WHOLE, json!({"regex": any}), &["ref"]).await
        }
    ),
    inner!(WHOLE, &[], |call| async {
        let (regex, text) = (Live::argument(call, "regex"), Live::argument(call, "ref"));
        if regex.make("fullmatch", [&text]).await?.is_none() {
            return Ok(None);
        }
        let text: Value = text.call("strip", ()).await?;
        let items = (text, Value::Null);
        Ok(Some(Tuple { items }))
    }),
    flow!(
        "gateway.platforms.send_targets:regex_groups_parser",
        &[],
        |call, thread_group: Value| async {
            let any = Live::argument(call, "regex");
            let known = json!({"regex": any, "thread_group": thread_group});
            any.callback(GROUPS, known, &["ref"]).await
        }
    ),
    inner!(GROUPS, &[], |call, thread_group: Value| async {
        let (regex, text) = (Live::argument(call, "regex"), Live::argument(call, "ref"));
        let Some(found) = regex.make("fullmatch", [text]).await? else {
            return Ok(None);
        };
        let chat: Value = found.call("group", [1]).await?;
        let topic = if is_true(&thread_group) {
            found.call("group", [2]).await?
        } else {
            Value::Null
        };
        let items = (chat, topic);
        Ok(Some(Tuple { items }))
    }),
    // The topics of ntfy and the numbers of WeCom can have any form.
    plain!(
        "gateway.platforms.send_targets:parse_nonempty",
        &[],
        |call| {
            let text: String = call.get("ref")?;
            let text = strip(&text);
            (!text.is_empty()).then(|| Tuple {
                items: (text.to_owned(), None::<Value>),
            })
        }
    ),
    flow!(
        "gateway.outbound.targets:_target_syntax_fn",
        &[],
        |call, platform_name: String| async {
            let any = Live::argument(call, "platform_name");
            match found_entry(&any, &platform_name).await? {
                Some(entry) => entry.child("target_ref_syntax_fn").await,
                None => Ok(None),
            }
        }
    ),
    flow!(
        "gateway.outbound.targets:_parse_target_ref",
        &[],
        |call, platform_name: String, target_ref: String| async {
            let any = Live::argument(call, "platform_name");
            let place = parse(&any, &platform_name, &target_ref).await?;
            let is_clear = place.is_some();
            let (chat, topic) = place.unwrap_or_default();
            Ok(Tuple {
                items: (chat, topic, is_clear),
            })
        }
    ),
    flow!(
        "gateway.outbound.targets:unknown_platform_error",
        &[],
        |call, platform_name: String| async {
            let any = Live::argument(call, "platform_name");
            unknown(&any, &platform_name).await
        }
    ),
    flow!(
        "gateway.outbound.targets:validated_target",
        &[],
        |call, platform_name: String, target_ref: String, chat_id: Value, thread_id: Value| async {
            let target = Target {
                any: Live::argument(call, "platform_name"),
                entry: Live::optional(call, "entry"),
                app: platform_name,
                text: target_ref,
            };
            target.check(chat_id, thread_id).await
        }
    ),
    flow!(
        "gateway.outbound.targets:entry_parsed_target",
        &[],
        |call, platform_name: String, target_ref: String| async {
            let target = Target {
                any: Live::argument(call, "platform_name"),
                entry: Live::optional(call, "entry"),
                app: platform_name,
                text: target_ref,
            };
            target.by_plugin().await
        }
    ),
    flow!(
        "gateway.outbound.targets:resolve_send_target",
        &[],
        |call, platform_name: String, target_ref: String, pass_unresolved_references: bool| async {
            let any = Live::argument(call, "platform_name");
            let target = Target {
                entry: entry(&any, &platform_name).await?,
                any,
                app: platform_name,
                text: target_ref,
            };
            target.find(pass_unresolved_references).await
        }
    ),
];

async fn unknown(any: &Live<'_>, app: &str) -> Result<String> {
    let hint = "hermes_cli.left_core_migration:platform_install_hint";
    let hint: String = any.function(hint, [app]).await?;
    Ok(format!(
        "Unknown or unregistered plugin platform: {app}{hint}"
    ))
}

/// The chat and the topic, if the text says them itself. Else the list of chats can know the text as a name.
async fn parse(any: &Live<'_>, app: &str, text: &str) -> Result<Option<(Value, Value)>> {
    let read = any.other("gateway.outbound.targets:_target_syntax_fn");
    if let Some(read) = read.make("", [app]).await?
        && let Some(place) = read.make("", [text]).await?
    {
        let none = any.other("gateway.platforms.send_targets:NOT_EXPLICIT");
        if place.same(&none).await? {
            return Ok(None);
        }
        let part = async |index| -> Result<Value> {
            let part: Option<Value> = place.value(index).await?;
            Ok(part.unwrap_or_default())
        };
        return Ok(Some((part(0).await?, part(1).await?)));
    }
    let has_phones = ["photon", "signal", "sms", "whatsapp"].contains(&app);
    if has_phones && PHONE.fits(text).is_some() {
        return Ok(Some((strip(text).into(), Value::Null)));
    }
    let is_clear = DIGITS.fits(text.trim_start_matches('-')).is_some()
        || (app == "matrix" && text.starts_with(['!', '@']))
        || (app == "xmpp" && text.contains('@'));
    Ok(is_clear.then(|| (text.into(), Value::Null)))
}

fn no_place(text: String) -> Place {
    Tuple {
        items: (Value::Null, Value::Null, Some(text)),
    }
}

/// A place that a person or a job wrote.
struct Target<'a> {
    any: Live<'a>,
    /// What the plugin of the app says about it.
    entry: Option<Live<'a>>,
    app: String,
    text: String,
}

impl<'a> Target<'a> {
    async fn hook(&self, name: &str) -> Result<Option<Live<'a>>> {
        match &self.entry {
            Some(entry) => entry.child(name).await,
            None => Ok(None),
        }
    }

    /// The plugin has the last word about each number of a chat.
    async fn check(&self, chat: Value, topic: Value) -> Result<Place> {
        let Self { app, text, .. } = self;
        let place = |(chat, topic)| Tuple {
            items: (chat, topic, None),
        };
        let Some(check) = self.hook("validate_target_ref_fn").await? else {
            return Ok(place((chat, topic)));
        };
        let Ok(verdict) = caught(check.call::<Value>("", [&chat]).await)? else {
            tracing::debug!("Plugin target validator failed for {app}");
            let text = format!("Target validator failed for platform '{app}'");
            return Ok(no_place(text));
        };
        if verdict == Value::Bool(true) {
            return Ok(place((chat, topic)));
        }
        let reason = verdict.as_str().filter(|reason| !reason.is_empty());
        let reason = reason.map_or_else(String::new, |reason| format!(": {reason}"));
        Ok(no_place(format!(
            "Invalid target '{text}' on {app}{reason}"
        )))
    }

    /// The place that the plugin reads from the text, or `None` if the plugin does not know the text.
    async fn by_plugin(&self) -> Result<Option<Place>> {
        let Self { app, text, .. } = self;
        let Some(read) = self.hook("parse_target_ref_fn").await? else {
            return Ok(None);
        };
        let Ok(place) = caught(read.call::<Value>("", [text]).await)? else {
            tracing::debug!("Plugin target parser failed for {app}");
            let text = format!("Target parser failed for platform '{app}'");
            return Ok(Some(no_place(text)));
        };
        if place.is_null() {
            return Ok(None);
        }
        let place = place.get("$tuple").and_then(Value::as_array);
        match place.map(Vec::as_slice) {
            Some([chat @ Value::String(name), topic])
                if !name.is_empty() && (topic.is_null() || topic.is_string()) =>
            {
                self.check(chat.clone(), topic.clone()).await.map(Some)
            }
            _ => Ok(Some(no_place(format!(
                "Target parser for platform '{app}' returned an invalid result"
            )))),
        }
    }

    /// `is_raw_fine` hands a text that nobody knows to the adapter as it is.
    async fn find(&self, is_raw_fine: bool) -> Result<Place> {
        let Self { any, app, text, .. } = self;
        let claimed = any.other("gateway.outbound.targets:entry_parsed_target");
        let claimed: Option<Place> = claimed.call("", (&self.entry, app, text)).await?;
        if let Some(place) = claimed {
            return Ok(place);
        }
        if let Some((chat, topic)) = parse(any, app, text).await?
            && !chat.is_null()
        {
            return self.check(chat, topic).await;
        }
        let known = "gateway.channel_directory:resolve_channel_name";
        let known = caught(any.function::<Option<String>>(known, (app, text)).await)?;
        let is_broken = known.is_err();
        if let Some(known) = known.ok().flatten().filter(|known| !known.is_empty()) {
            let (chat, topic) = parse(any, app, &known).await?.unwrap_or_default();
            let chat = if is_true(&chat) { chat } else { known.into() };
            return self.check(chat, topic).await;
        }
        let is_own = is_known(any, app).await?;
        let source: Option<Value> = match &self.entry {
            Some(entry) => Some(entry.field("source").await?),
            None if !is_own => return Ok(no_place(unknown(any, app).await?)),
            None => None,
        };
        let is_plugin = !is_own && source == Some(json!("plugin"));
        if is_raw_fine && (!is_plugin || self.hook("parse_target_ref_fn").await?.is_none()) {
            let place = self.check(text.as_str().into(), Value::Null).await?;
            if place.items.2.is_none() {
                tracing::debug!(
                    "Handing unresolved target '{text}' to the {app} adapter unchanged (the adapter validates it)"
                );
            }
            return Ok(place);
        }
        let hint = if is_plugin {
            "The plugin parser did not recognize it and no channel-directory entry matched."
        } else if is_broken {
            "Try using a numeric channel ID instead."
        } else {
            "Run `hermes send --list` to see available targets."
        };
        Ok(no_place(format!(
            "Could not resolve '{text}' on {app}. {hint}"
        )))
    }
}
