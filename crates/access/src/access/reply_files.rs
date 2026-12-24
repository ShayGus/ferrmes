//! A very long answer goes out as one file, because an app blocks a bot that sends hundreds of messages. It is the
//! part of `gateway/platforms/helpers.py` of Hermes about files, with the time that a file needs for its way.

use std::{
    fs::{self, Permissions},
    io,
    os::unix::fs::PermissionsExt,
    path::Path,
};

use rustix::rand::{GetRandomFlags, getrandom};
use serde_json::{Map, Value, json};
use tempfile::{Builder, TempDir};

use super::{
    adapters::{flag, text},
    app_work::method_of_class,
    ask::{Done, is_a, must},
    dictionary::{Dictionary, field},
};
use crate::{
    commands::step::bound,
    python::whole_number,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Bytes, HermesPath, Object, Truth, Tuple, is_true, members},
    },
};

const MODULE: &str = "gateway.platforms.helpers:_REPLY_FILE_OFF";
/// The slowest connection that still gets enough time, in bytes for each second.
const SLOWEST: f64 = 131_072.0;
const LONGEST: f64 = 3600.0;
const FILE_SIZE: i64 = 8 * 1024 * 1024;

/// A function of the module.
macro_rules! file {
    ($name:literal, |$near:ident, $call:ident| $work:expr) => {
        function!(concat!("gateway.platforms.helpers:", $name), &[], |$call| {
            let $near = Live::name(&$call, MODULE);
            $work.map(|done| json!(done))
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    file!("platform_http_client", |near, call| {
        let mut options: Map<String, Value> = call.get("kwargs")?;
        async {
            let hooks = options.remove("event_hooks").filter(is_true);
            let mut hooks = Dictionary::or_empty(hooks.as_ref());
            // The check of the address comes before the hooks of the caller.
            let mut checks = vec![json!(
                near.other("gateway.platforms.base:ssrf_redirect_guard")
            )];
            let given = hooks.named("response").and_then(members);
            checks.extend(given.into_iter().flatten().cloned());
            hooks.set("response".into(), checks.into());
            options.insert("event_hooks".to_owned(), json!(hooks));
            options.entry("timeout").or_insert_with(|| json!(30.0));
            options.entry("follow_redirects").or_insert(true.into());
            if !options.contains_key("limits") {
                let limits = "gateway.platforms._http_client_limits:platform_httpx_limits";
                let limits = near.made_by(limits, ()).await?;
                options.insert("limits".to_owned(), json!(limits));
            } else if options["limits"].is_null() {
                options.remove("limits");
            }
            let make = near.other("utils.url_safety:create_ssrf_safe_async_client");
            make.make_named("", (), options.into()).await
        }
        .await
    }),
    file!("media_upload_seconds", |near, call| {
        async {
            // Python can make the items while somebody reads them, so they are read one time only.
            let sources = near.other("builtins:tuple");
            let sources = sources.part_of("", [Object::argument("sources")]).await?;
            let shown: Value = sources.field("").await?;
            let mut size = 0;
            for (index, source) in members(&shown).into_iter().flatten().enumerate() {
                size += match path_of(source) {
                    Some(path) => fs::metadata(path.path).map_or(0, |file| file.len()),
                    None => open_size(&sources, index).await?,
                };
            }
            #[expect(clippy::cast_precision_loss, reason = "no file is so large")]
            let size = size as f64;
            Ok(size / SLOWEST)
        }
        .await
    }),
    Rule::plain(
        "gateway.platforms.helpers:scaled_upload_deadline",
        &[],
        |call| {
            let upload: f64 = call.get("upload_seconds")?;
            if upload <= 0.0 {
                return Answer::of(&Object::argument("deadline"));
            }
            let least: f64 = call.get("deadline")?;
            Some((least + 1.5 * upload).min(LONGEST).max(least).into())
        },
    ),
    Rule::plain("gateway.platforms.helpers:reply_file_parts", &[], |call| {
        let text: String = call.get("text")?;
        let parts = parts(text.as_bytes(), call.get("limit_bytes")?);
        let parts: Vec<_> = parts.iter().map(|part| Bytes(part.to_vec())).collect();
        Answer::of(&parts)
    }),
    file!("reply_document_sender", |near, _call| {
        sender(&near.given("adapter")).await
    }),
    file!("reply_message_cap", |near, _call| {
        most_messages(&near.given("adapter")).await
    }),
    file!("_over_reply_cap", |near, call| {
        let reply = Reply::of(&near, &call)?;
        reply.is_too_long().await
    }),
    file!("send_reply_as_file", |near, call| {
        let reply = Reply::with(&near, &call, "text")?;
        reply.send().await
    }),
    file!("_file_result", |near, call| {
        let reply = Reply::of(&near, &call)?;
        reply.as_file().await
    }),
    file!("try_reply_file", |near, call| {
        let reply = Reply::of(&near, &call)?;
        async {
            let Truth(is_part) = near.other(MODULE).call("get", ()).await?;
            let items = if is_part || !reply.is_too_long().await? {
                (false, None)
            } else {
                (true, reply.as_file().await?)
            };
            Ok(Tuple { items })
        }
        .await
    }),
    file!("send_long_reply_as_file", |near, call| {
        let args = json!([
            near.given("adapter"),
            call.get::<Value>("chat_id")?,
            call.get::<Value>("content")?,
        ]);
        let named = json!({
            "reply_to": call.get::<Value>("reply_to")?, "metadata": near.given("metadata"),
        });
        async {
            let send = near.other("gateway.platforms.helpers:try_reply_file");
            let result = must(send.make_named("", args, named).await?)?;
            result.item(1).await
        }
        .await
    }),
    file!("hand_off_split", |near, call| {
        let reply = Reply::of(&near, &call)?;
        let sent: Value = call.get("landed")?;
        let sent = members(&sent)?.clone();
        reply.in_place_of(&sent).await
    }),
    file!("reply_file_off", |_near, call| {
        bound(&call, MODULE, Object::argument("on")).await
    }),
];

fn path_of(source: &Value) -> Option<HermesPath> {
    if let Some(path) = source.as_str() {
        return Some(HermesPath { path: path.into() });
    }
    serde_json::from_value(source.clone()).ok()
}

/// The size of a file that Python has open. An id or an address has none.
/// It is `gateway.platforms.helpers:_on_disk_size` of Hermes, with the part for paths in the rule.
async fn open_size(sources: &Live<'_>, index: usize) -> Done<u64> {
    let Some(file) = sources.item(index).await? else {
        return Ok(0);
    };
    let size = async {
        let number: Value = file.call("fileno", ()).await?;
        let state = must(sources.made_by("os:fstat", (number,)).await?)?;
        state.field("st_size").await
    };
    match size.await {
        Ok(size) => Ok(size),
        Err(error) => {
            let expected = [
                "builtins:AttributeError",
                "builtins:OSError",
                "builtins:ValueError",
            ];
            if is_a(sources, &error, &expected).await? {
                Ok(0)
            } else {
                Err(error)
            }
        }
    }
}

/// The text in parts of at most `most` bytes. A part ends at the end of a line if the line ends in its second half,
/// and never in the middle of a letter.
fn parts(mut rest: &[u8], most: usize) -> Vec<&[u8]> {
    let mut parts = Vec::new();
    while rest.len() > most {
        let line_end = rest[..most].iter().rposition(|byte| *byte == b'\n');
        let mut cut = line_end.map_or(0, |end| end + 1);
        if cut < most / 2 {
            cut = most;
            while cut > 0 && rest[cut] & 0xc0 == 0x80 {
                cut -= 1;
            }
        }
        // A part with nothing in it would never come to the end.
        let (part, after) = rest.split_at(cut.max(1));
        parts.push(part);
        rest = after;
    }
    if !rest.is_empty() || parts.is_empty() {
        parts.push(rest);
    }
    parts
}

/// The way of an adapter to send a file. `None` is an adapter that can only say that it cannot do it.
async fn sender<'a>(adapter: &Live<'a>) -> Done<Option<Live<'a>>> {
    let own = "send_reply_document";
    if method_of_class(adapter, own).await?.is_some() {
        return adapter.child(own).await;
    }
    let normal = adapter.other("gateway.platforms.base:BasePlatformAdapter.send_document");
    let class = must(adapter.made_by("builtins:type", (adapter,)).await?)?;
    match class.child("send_document").await? {
        Some(send) if !send.same(&normal).await? => adapter.child("send_document").await,
        _ => Ok(None),
    }
}

/// The most messages for one answer. `None` is an app without such a limit, or one that cannot send a file.
async fn most_messages(adapter: &Live<'_>) -> Done<Option<i64>> {
    let most: Option<Value> = adapter.known_field("MAX_SPLIT_MESSAGES").await?;
    let most = most.and_then(|most| most.as_i64()).filter(|most| *most > 1);
    Ok(match most {
        Some(most) if sender(adapter).await?.is_some() => Some(most),
        _ => None,
    })
}

/// An answer for a chat.
struct Reply<'a> {
    near: Live<'a>,
    adapter: Live<'a>,
    chat: Value,
    text: String,
    /// The message that it answers.
    to: Value,
    data: Value,
}

impl<'a> Reply<'a> {
    fn of(near: &Live<'a>, call: &Call) -> Option<Self> {
        Self::with(near, call, "content")
    }

    fn with(near: &Live<'a>, call: &Call, text: &str) -> Option<Self> {
        Some(Self {
            near: near.other(MODULE),
            adapter: near.given("adapter"),
            chat: call.get("chat_id").unwrap_or_default(),
            text: call.get::<Option<String>>(text)?.unwrap_or_default(),
            to: call.get("reply_to").unwrap_or_default(),
            data: json!(near.given("metadata")),
        })
    }

    /// Whether the text needs more messages than the app allows for one answer.
    async fn is_too_long(&self) -> Done<bool> {
        let most = most_messages(&self.adapter).await?;
        let count = method_of_class(&self.adapter, "reply_message_count").await?;
        let (Some(most), Some(_)) = (most, count) else {
            return Ok(false);
        };
        if self.text.is_empty() || self.fits(most).await? {
            return Ok(false);
        }
        let args = (&self.text, &self.data);
        let count: i64 = self.adapter.call("reply_message_count", args).await?;
        Ok(count > most)
    }

    /// Whether the text is so short that nobody has to count: the signs of an app make a text at most eight times as
    /// long.
    async fn fits(&self, messages: i64) -> Done<bool> {
        let size: Option<Value> = self.adapter.known_field("MAX_MESSAGE_LENGTH").await?;
        let size = size.as_ref().and_then(whole_number).unwrap_or_default();
        let letters = i64::try_from(self.text.chars().count()).unwrap_or(i64::MAX);
        Ok(letters.saturating_mul(8) <= messages * size)
    }

    /// Sends the text as a file, or as numbered files when it is too large for one. It gives the ids of the messages.
    /// `None` is a file that did not arrive for sure. Then the caller sends the text as messages.
    async fn send(&self) -> Done<Option<Vec<String>>> {
        let Some(send) = sender(&self.adapter).await? else {
            return Ok(None);
        };
        let most: Option<Value> = self.adapter.known_field("REPLY_FILE_MAX_BYTES").await?;
        let most = most.as_ref().and_then(whole_number).unwrap_or(FILE_SIZE);
        let parts = parts(self.text.as_bytes(), usize::try_from(most).unwrap_or(1));
        let name = random_name().map_err(|error| HermesError::os(&error))?;
        let folder: String = self.near.function("tempfile:gettempdir", ()).await?;
        let folder = private_folder(folder.as_ref()).map_err(|error| HermesError::os(&error))?;
        let mut ids = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let is_first = index == 0;
            let name = if parts.len() == 1 {
                format!("reply-{name}.md")
            } else {
                format!("reply-{name}-{}.md", index + 1)
            };
            let path = folder.path().join(&name);
            fs::write(&path, part).map_err(|error| HermesError::os(&error))?;
            let mut named = json!({"file_name": &name, "metadata": self.data});
            named["caption"] = if is_first {
                let text = "agent.i18n:t";
                self.near
                    .function(text, ("platform.shared.response_as_file",))
                    .await?
            } else {
                Value::Null
            };
            named["reply_to"] = if is_first {
                self.to.clone()
            } else {
                Value::Null
            };
            let result = must(send.make_named("", (&self.chat, path), named).await?)?;
            let raw: Option<Value> = result.known_field("raw_response").await?;
            let is_unsure = field(&raw.unwrap_or_default(), "ambiguous").is_some_and(is_true);
            if is_unsure || !flag(&result, "success").await? {
                let error: Option<Value> = result.known_field("error").await?;
                let error = text(&self.near, &error.unwrap_or_default()).await?;
                tracing::warn!("Long reply file {name} was not confirmed delivered: {error}");
                return Ok(None);
            }
            let id: Option<Value> = result.known_field("message_id").await?;
            if let Some(id) = id.filter(is_true) {
                ids.push(text(&self.near, &id).await?);
            }
        }
        Ok(Some(ids))
    }

    /// The result of the file as the result of the answer.
    async fn as_file(&self) -> Done<Option<Live<'a>>> {
        let send = self
            .near
            .other("gateway.platforms.helpers:send_reply_as_file");
        let args = (&self.adapter, &self.chat, &self.text);
        let named = json!({"reply_to": self.to, "metadata": self.data});
        let ids: Option<Vec<String>> = send.call_named("", args, named).await?;
        let Some(ids) = ids else {
            tracing::warn!("Long reply could not be sent as a file; sending it as messages");
            return Ok(None);
        };
        let result = self.near.other("gateway.platforms.base:SendResult");
        let named = json!({
            "success": true, "message_id": ids.first(),
            "raw_response": {"message_ids": ids, "sent_as_file": true},
        });
        result.make_named("", (), named).await
    }

    /// The same for an answer that has some messages in the chat already. They go away when the file is there.
    async fn in_place_of(&self, sent: &[Value]) -> Done<Option<Live<'a>>> {
        let Some(most) = most_messages(&self.adapter).await? else {
            return Ok(None);
        };
        let Truth(is_part) = self.near.call("get", ()).await?;
        let done = i64::try_from(sent.len()).unwrap_or(i64::MAX);
        if is_part || self.text.is_empty() || self.fits(most - done).await? {
            return Ok(None);
        }
        let messages = self.near.given("messages");
        let can_call = self
            .near
            .function("builtins:callable", (&messages,))
            .await?;
        let rest: i64 = if can_call {
            messages.call("", ()).await?
        } else {
            messages.field("").await?
        };
        if done.saturating_add(rest) <= most {
            return Ok(None);
        }
        let result = self.as_file().await?;
        if result.is_some() {
            for id in sent {
                let id = text(&self.near, id).await?;
                let args = (&self.chat, &id);
                let Truth(is_gone) = self.adapter.call("delete_message", args).await?;
                if !is_gone {
                    tracing::warn!("Long reply: could not delete earlier part {id}");
                }
            }
        }
        Ok(result)
    }
}

/// A folder that only the user of the gateway can open, because an answer can be private.
fn private_folder(place: &Path) -> io::Result<TempDir> {
    Builder::new()
        .prefix("hermes-reply-")
        .permissions(Permissions::from_mode(0o700))
        .tempdir_in(place)
}

/// Four random bytes as text.
fn random_name() -> io::Result<String> {
    let mut bytes = [0; 4];
    getrandom(&mut bytes, GetRandomFlags::empty())?;
    Ok(base16ct::lower::encode_string(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_else_can_open_the_folder_of_an_answer() {
        let place = TempDir::new().unwrap();
        let folder = private_folder(place.path()).unwrap();
        let mode = fs::metadata(folder.path()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
}
