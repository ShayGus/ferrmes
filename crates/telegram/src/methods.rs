//! The methods of the bot, with the names and the parameters of the Python library, because Hermes calls them so.

use std::{collections::HashMap, sync::LazyLock, time::Duration};

use serde_json::{Value, json};

use super::{
    bot::quoted_path,
    client::{Own, OwnLimits},
    form::{Field, Form, Upload},
};
use ferrmes_base::python::{is_true, number};

/// The methods and their parameters, from the library. `test-kit/telegram_types.py` writes this file.
const ALL: &str = include_str!("methods.tsv");

/// These emojis are normal reactions. Any other text is the number of an own emoji.
const REACTIONS: &str = "👍 👎 ❤ 🔥 🥰 👏 😁 🤔 🤯 😱 🤬 😢 🎉 🤩 🤮 💩 🙏 👌 🕊 🤡 🥱 🥴 😍 🐳 ❤️‍🔥 🌚 🌭 💯 🤣 ⚡ 🍌 🏆 💔 🤨 😐 🍓 🍾 💋 🖕 😈 😴 😭 🤓 👻 👨‍💻 \
     👀 🎃 🙈 😇 😨 🤝 ✍ 🤗 🫡 🎅 🎄 ☃ 💅 🤪 🗿 🆒 💘 🙉 🦄 😘 💊 🙊 😎 👾 🤷‍♂️ 🤷 🤷‍♀️ 😡";

static METHODS: LazyLock<HashMap<&'static str, Method>> = LazyLock::new(|| {
    let methods = ALL.lines().map(|line| {
        let mut parts = line.split('\t');
        let mut next = || parts.next().unwrap_or_default();
        let (name, endpoint, answer) = (next(), next(), next());
        let (mut fields, mut in_order) = (Vec::new(), None);
        for part in parts {
            if part == "|" {
                in_order = Some(fields.len());
                continue;
            }
            let name = part.strip_suffix(":file");
            fields.push((name.unwrap_or(part), name.is_some()));
        }
        let method = Method {
            endpoint,
            answer,
            in_order: in_order.unwrap_or(fields.len()),
            fields,
        };
        (name, method)
    });
    methods.collect()
});

struct Method {
    /// The name that Telegram has for it.
    endpoint: &'static str,
    /// The class of its answer.
    answer: &'static str,
    /// The parameters, and whether each one can be a file.
    fields: Vec<(&'static str, bool)>,
    /// How many parameters can come without their names.
    in_order: usize,
}

/// A call that the library does not take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// `TypeError`
    Type(String),
    /// `ValueError`
    Value(String),
}

fn wrong_value(text: &str) -> Wrong {
    Wrong::Value(text.to_owned())
}

/// A request to Telegram, and what comes back.
#[derive(Debug)]
pub struct Question {
    pub(crate) endpoint: String,
    pub(crate) form: Form,
    pub(crate) limits: OwnLimits,
    /// The class of the answer, or an empty text for a plain value.
    pub(crate) answer: &'static str,
}

/// Whether the bot of the library has this method.
pub fn is_known(name: &str) -> bool {
    METHODS.contains_key(name)
}

/// The arguments of a call, each with the name of its parameter.
#[derive(Debug, Default)]
struct Given(Vec<(String, Field)>);

impl Given {
    fn take(&mut self, name: &str) -> Option<Field> {
        let place = self.0.iter().position(|(own, _)| own == name)?;
        Some(self.0.remove(place).1).filter(|field| *field != Field::Plain(Value::Null))
    }

    fn take_plain(&mut self, name: &str) -> Option<Value> {
        match self.take(name)? {
            Field::Plain(value) => Some(value),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        let is_it =
            |(own, field): &(String, Field)| own == name && *field != Field::Plain(Value::Null);
        self.0.iter().any(is_it)
    }

    fn set(&mut self, name: &str, field: Field) {
        self.0.retain(|(own, _)| own != name);
        self.0.push((name.to_owned(), field));
    }

    fn limits(&mut self) -> OwnLimits {
        let mut limit = |name: &str| {
            let place = self.0.iter().position(|(own, _)| own == name);
            match place.map(|place| self.0.remove(place).1) {
                Some(Field::Plain(value)) => {
                    let value = number(&value);
                    Own::Is(value.and_then(|value| Duration::try_from_secs_f64(value).ok()))
                }
                _ => Own::Usual,
            }
        };
        OwnLimits {
            connect: limit("connect_timeout"),
            read: limit("read_timeout"),
            write: limit("write_timeout"),
            pool: limit("pool_timeout"),
        }
    }

    /// The message that this one answers. Hermes still uses the old names of the parameters.
    fn answered_message(&mut self) -> Result<(), Wrong> {
        let answered = self.take_plain("reply_to_message_id");
        let place = self
            .0
            .iter()
            .position(|(own, _)| own == "allow_sending_without_reply");
        let without = place.map(|place| self.0.remove(place).1);
        if self.has("reply_parameters") {
            for (name, is_there) in [
                ("allow_sending_without_reply", without.is_some()),
                ("reply_to_message_id", answered.is_some()),
            ] {
                if is_there {
                    let text = format!("`{name}` and `reply_parameters` are mutually exclusive.");
                    return Err(Wrong::Value(text));
                }
            }
        }
        if let Some(answered) = answered {
            let mut fields = json!({"message_id": answered});
            if let Some(Field::Plain(without)) = without
                && !without.is_null()
            {
                fields["allow_sending_without_reply"] = without;
            }
            self.set("reply_parameters", fields.into());
        }
        Ok(())
    }

    fn previews(&mut self) -> Result<(), Wrong> {
        let Some(is_off) = self.take_plain("disable_web_page_preview") else {
            return Ok(());
        };
        if is_true(&is_off) && self.has("link_preview_options") {
            return Err(wrong_value(
                "Parameters `disable_web_page_preview` and `link_preview_options` are mutually exclusive.",
            ));
        }
        self.set(
            "link_preview_options",
            json!({"is_disabled": is_off}).into(),
        );
        Ok(())
    }

    /// The text of an album stands at its first picture.
    fn album(&mut self) -> Result<(), Wrong> {
        const NAMES: [&str; 3] = ["caption", "parse_mode", "caption_entities"];
        let texts = NAMES.map(|name| (name, self.take(name)));
        let Some(Field::List(media)) = self
            .0
            .iter_mut()
            .find(|(name, _)| name == "media")
            .map(|(_, field)| field)
        else {
            return Ok(());
        };
        if texts[0].1.is_none() {
            return Ok(());
        }
        let has_text = |field: &Field| match field {
            Field::Fields(fields) => fields
                .iter()
                .any(|(name, _)| NAMES.contains(&name.as_str())),
            _ => false,
        };
        if media.iter().any(has_text) {
            return Err(wrong_value(
                "You can only supply either group caption or media with captions.",
            ));
        }
        if let Some(Field::Fields(first)) = media.first_mut() {
            let texts = texts.into_iter();
            first.extend(texts.filter_map(|(name, field)| Some((name.to_owned(), field?))));
        }
        Ok(())
    }
}

/// The command of a bot as Telegram reads it. Hermes can also give a pair.
fn command(command: Value) -> Value {
    match command {
        Value::Array(pair) if pair.len() == 2 => {
            json!({"command": pair[0], "description": pair[1]})
        }
        command => command,
    }
}

fn reaction(reaction: Value) -> Value {
    match reaction {
        Value::String(text) if REACTIONS.split(' ').any(|known| known == text) => {
            json!({"emoji": text, "type": "emoji"})
        }
        Value::String(text) => json!({"custom_emoji_id": text, "type": "custom_emoji"}),
        reaction => reaction,
    }
}

/// A list of one thing or of many.
fn each(field: Field, change: impl Fn(Value) -> Value) -> Field {
    match field {
        Field::Plain(Value::Array(all)) => Field::Plain(all.into_iter().map(change).collect()),
        Field::Plain(one) => Field::Plain(json!([change(one)])),
        field => field,
    }
}

/// Reads the file at a path. An address, or the number of a file that Telegram has, stays as it is. An own server on
/// this computer reads the file itself.
pub async fn file(field: Field, name: Option<&str>, is_local: bool) -> Result<Field, Wrong> {
    let text = match field {
        Field::File(file) => {
            return Ok(Field::File(match name {
                Some(name) => file.named(name),
                None => file,
            }));
        }
        Field::Plain(Value::String(text)) => text,
        field => return Ok(field),
    };
    if text.starts_with("file://") && !is_local {
        return Err(wrong_value(
            "Specified file input is a file URI, but local mode is not enabled.",
        ));
    }
    if !tokio::fs::metadata(&text)
        .await
        .is_ok_and(|it| it.is_file())
    {
        return Ok(Field::Plain(text.into()));
    }
    if is_local {
        let whole = std::path::absolute(&text).unwrap_or_else(|_| text.into());
        let path = quoted_path(&whole.to_string_lossy());
        return Ok(Field::Plain(format!("file://{path}").into()));
    }
    let content = tokio::fs::read(&text)
        .await
        .map_err(|error| Wrong::Value(error.to_string()))?;
    let own = std::path::Path::new(&text).file_name();
    let own = own.map(|own| own.to_string_lossy().into_owned());
    Ok(Field::File(Upload::new(
        name.or(own.as_deref()),
        content.into(),
    )))
}

/// Makes the request for a call of a method. `None` when the bot has no such method.
pub async fn question(
    name: &str,
    args: Vec<Field>,
    named: Vec<(String, Field)>,
    is_local: bool,
) -> Option<Result<Question, Wrong>> {
    let method = METHODS.get(name)?;
    Some(make(name, method, args, named, is_local).await)
}

async fn make(
    name: &str,
    method: &Method,
    args: Vec<Field>,
    named: Vec<(String, Field)>,
    is_local: bool,
) -> Result<Question, Wrong> {
    const LIMITS: [&str; 5] = [
        "read_timeout",
        "write_timeout",
        "connect_timeout",
        "pool_timeout",
        "api_kwargs",
    ];
    if args.len() > method.in_order {
        let (most, count) = (method.in_order + 1, args.len() + 1);
        return Err(Wrong::Type(format!(
            "Bot.{name}() takes {most} positional arguments but {count} were given"
        )));
    }
    let args = method.fields.iter().zip(args);
    let mut given = Given(
        args.map(|((name, _), field)| ((*name).to_owned(), field))
            .collect(),
    );
    for (own, field) in named {
        if given.0.iter().any(|(known, _)| *known == own) {
            let text = format!("Bot.{name}() got multiple values for argument '{own}'");
            return Err(Wrong::Type(text));
        }
        let is_known = method.fields.iter().any(|(known, _)| *known == own);
        if !is_known && !LIMITS.contains(&own.as_str()) {
            let text = format!("Bot.{name}() got an unexpected keyword argument '{own}'");
            return Err(Wrong::Type(text));
        }
        given.0.push((own, field));
    }
    let limits = given.limits();
    let more = given.take_plain("api_kwargs");
    let file_name = given.take_plain("filename");
    let file_name = file_name.as_ref().and_then(Value::as_str);
    given.answered_message()?;
    given.previews()?;
    if name == "send_media_group" {
        given.album()?;
    }
    if let Some(commands) = given.take("commands") {
        given.set("commands", each(commands, command));
    }
    if name == "set_message_reaction"
        && let Some(reactions) = given.take("reaction")
    {
        given.set("reaction", each(reactions, reaction));
    }
    if let Some(Value::Object(more)) = more {
        for (name, value) in more {
            given.set(&name, value.into());
        }
    }
    let mut form = Form::default();
    for (own, field) in given.0 {
        let can_be_file = method
            .fields
            .iter()
            .any(|(name, is_file)| *name == own && *is_file);
        let mut field = field;
        if can_be_file {
            // A small picture has no name of its own, and it needs another field that points to it.
            let is_part = matches!(own.as_str(), "thumbnail" | "cover");
            field = file(field, file_name.filter(|_| !is_part), is_local).await?;
            if is_part && matches!(field, Field::File(_)) {
                field = Field::Plain(form.as_json(field));
            }
        }
        form.add(&own, field)
            .map_err(|error| Wrong::Value(error.to_string()))?;
    }
    Ok(Question {
        endpoint: method.endpoint.to_owned(),
        form,
        limits,
        answer: method.answer,
    })
}

/// A request that the library does not know, such as a new one of Telegram.
pub fn raw(endpoint: &str, fields: Value) -> Result<Question, Wrong> {
    let mut form = Form::default();
    if let Value::Object(fields) = fields {
        for (name, value) in fields {
            form.add(&name, value.into())
                .map_err(|error| Wrong::Value(error.to_string()))?;
        }
    }
    Ok(Question {
        endpoint: camel_case(endpoint),
        form,
        limits: OwnLimits::default(),
        answer: "",
    })
}

/// `send_message` is `sendMessage` for Telegram.
fn camel_case(name: &str) -> String {
    let mut parts = name.split('_');
    let mut whole = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let mut letters = part.chars();
        whole.extend(letters.next().into_iter().flat_map(char::to_uppercase));
        whole += &letters.as_str().to_lowercase();
    }
    whole
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;

    use super::*;

    fn named<const N: usize>(fields: [(&str, Field); N]) -> Vec<(String, Field)> {
        fields.map(|(name, field)| (name.to_owned(), field)).into()
    }

    async fn ask(
        name: &str,
        args: Vec<Field>,
        fields: Vec<(String, Field)>,
    ) -> Result<Value, Wrong> {
        let question = question(name, args, fields, false).await.unwrap()?;
        Ok(json!([question.endpoint, question.form.as_value()]))
    }

    #[tokio::test]
    async fn the_old_names_of_parameters_have_a_new_form() {
        let fields = named([
            ("text", json!("hi").into()),
            ("reply_to_message_id", json!(5).into()),
            ("disable_web_page_preview", json!(true).into()),
            ("parse_mode", Value::Null.into()),
            ("api_kwargs", json!({"new": [1]}).into()),
        ]);
        let question = ask("send_message", vec![json!(7).into()], fields).await;
        let wanted = json!({
            "chat_id": "7", "text": "hi", "reply_parameters": r#"{"message_id": 5}"#,
            "link_preview_options": r#"{"is_disabled": true}"#, "new": "[1]",
        });
        assert_eq!(question, Ok(json!(["sendMessage", wanted])));
    }

    #[tokio::test]
    async fn a_wrong_call_does_not_go_out() {
        let both = named([
            ("reply_to_message_id", json!(5).into()),
            ("reply_parameters", json!({"message_id": 6}).into()),
        ]);
        let text = "`reply_to_message_id` and `reply_parameters` are mutually exclusive.";
        assert_eq!(
            ask("send_photo", Vec::new(), both).await,
            Err(wrong_value(text))
        );
        let new = named([("colour", json!(1).into())]);
        let text = "Bot.get_me() got an unexpected keyword argument 'colour'";
        assert_eq!(
            ask("get_me", Vec::new(), new).await,
            Err(Wrong::Type(text.to_owned()))
        );
        assert!(
            question("no_method", Vec::new(), Vec::new(), false)
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_path_is_a_file_and_an_address_is_not() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.png");
        std::fs::write(&path, b"PNG").unwrap();
        let path = json!(path);
        let picture = Upload::new(Some("a.png"), Bytes::from_static(b"PNG"));
        assert_eq!(
            file(path.clone().into(), None, false).await,
            Ok(Field::File(picture.clone()))
        );
        let other = file(path.clone().into(), Some("b.jpg"), false).await;
        assert_eq!(other, Ok(Field::File(picture.named("b.jpg"))));
        for text in ["https://example.org/a.png", "AgACAgIAAx"] {
            let field = Field::Plain(text.into());
            assert_eq!(file(field.clone(), None, false).await, Ok(field));
        }
        assert!(
            file(json!("file:///etc/passwd").into(), None, false)
                .await
                .is_err()
        );
        // The small picture points to its file.
        let fields = named([("video", path.clone().into()), ("thumbnail", path.into())]);
        let question = question("send_video", Vec::new(), fields, false)
            .await
            .unwrap()
            .unwrap();
        let fields = question.form.as_value();
        assert!(
            fields["thumbnail"]
                .as_str()
                .unwrap()
                .starts_with("attach://attached")
        );
        assert_eq!(fields.get("video"), None);
    }

    #[tokio::test]
    async fn reactions_and_commands_can_be_short() {
        let fields = named([("reaction", json!(["👀", "534"]).into())]);
        let question = ask("set_message_reaction", vec![json!(1).into()], fields)
            .await
            .unwrap();
        let reactions: Value =
            serde_json::from_str(question[1]["reaction"].as_str().unwrap()).unwrap();
        assert_eq!(
            reactions,
            json!([{"type": "emoji", "emoji": "👀"}, {"type": "custom_emoji", "custom_emoji_id": "534"}])
        );
        let commands = vec![json!([["new", "New chat"]]).into()];
        let question = ask("set_my_commands", commands, Vec::new()).await.unwrap();
        assert_eq!(
            question[1]["commands"],
            r#"[{"command": "new", "description": "New chat"}]"#
        );
        assert_eq!(camel_case("send_rich_message"), "sendRichMessage");
        assert_eq!(camel_case("sendRichMessage"), "sendRichMessage");
    }
}
