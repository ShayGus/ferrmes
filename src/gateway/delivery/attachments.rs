//! What still has to go to the chat when the live text is there: the files and the pictures of the answer, and the
//! answer itself when the next message of the person already waits. It is the second part of
//! `gateway/run_notifications.py` of Hermes.

use serde_json::{Value, json};

use super::{Result, caught, objects::shown, values::is_true};
use crate::gateway::rules::{Rule, live::Live, values::Tuple};

const PICTURES: [&str; 5] = [".jpg", ".jpeg", ".png", ".webp", ".gif"];
const VIDEOS: [&str; 6] = [".mp4", ".mov", ".avi", ".mkv", ".webm", ".3gp"];

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._deliver_media_from_response",
        &[],
        |call, response: String, footer_line: Value| async {
            let files = Files {
                this: Live::argument(call, "self"),
                event: Live::argument(call, "event"),
                adapter: Live::argument(call, "adapter"),
                metadata: Live::optional(call, "thread_metadata"),
                footer: footer_line,
            };
            let mut has_footer = false;
            if let Err(error) = caught(Box::pin(files.send(&response, &mut has_footer)).await)? {
                let error = error.text();
                tracing::warn!("Post-stream media extraction failed: {error}");
            }
            Ok(has_footer)
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._deliver_queued_first_response",
        &[],
        |call, text_already_delivered: Value, deliver_media: Value| async {
            let answer = Answer {
                this: Live::argument(call, "self"),
                source: Live::argument(call, "source"),
                adapter: Live::argument(call, "adapter"),
                metadata: Live::optional(call, "metadata"),
                reply_to: call.get("event_message_id"),
                inbound: call.get("inbound_message_id"),
                chat_key: call.get("session_key"),
                live: Live::optional(call, "stream_consumer"),
            };
            let text = Live::argument(call, "response");
            let has_text = is_true(&text_already_delivered);
            if !Box::pin(answer.send(&text, has_text)).await? {
                return Ok(false);
            }
            // The text of a failed turn goes out, but its files do not.
            if is_true(&deliver_media) {
                let event = json!({
                    "text": "", "source": answer.source, "message_id": answer.reply_to,
                });
                let event = text.other(EVENT).make_named("", (), event).await?;
                let named = json!({"thread_metadata": answer.metadata});
                let files = (text, event, &answer.adapter);
                answer
                    .this
                    .call_named::<Value>("_deliver_media_from_response", files, named)
                    .await?;
            }
            Ok(true)
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._queued_ledger_event",
        &[],
        |call, inbound_message_id: Value, session_key: Value| async {
            let this = Live::argument(call, "self");
            let event = json!({
                "text": "",
                "source": Live::argument(call, "source"),
                "ledger_message_id": inbound_message_id,
            });
            let event = this.other(EVENT).part_of_named("", (), event).await?;
            // The answer belongs to the turn that runs now, so it is private when that one is.
            let is_private: Value = if is_true(&session_key) {
                this.call("_running_turn_reply_is_private", [session_key])
                    .await?
            } else {
                false.into()
            };
            event.set("_reply_private", is_private).await?;
            Ok(event)
        }
    ),
    flow!(
        "gateway.run_notifications:GatewayNotificationsMixin._send_queued_final_text",
        &[],
        |call,
         text_content: Value,
         event_message_id: Value,
         session_key: Value,
         inbound_message_id: Value| async {
            let this = Live::argument(call, "self");
            let (adapter, source) = (
                Live::argument(call, "adapter"),
                Live::argument(call, "source"),
            );
            let metadata = Live::optional(call, "metadata");
            let result = if is_true(&session_key) && adapter.is_one_of(&[ADAPTER]).await? {
                // An answer that does not arrive stays in the list of owed answers.
                let event = (&source, inbound_message_id, &session_key);
                let event = this.make("_queued_ledger_event", event).await?;
                let mark = this.other("gateway.run_notifications:_mark_notify_metadata");
                let metadata = mark.make("", [metadata]).await?;
                let named = json!({"reply_to": event_message_id});
                let message = (event, session_key, text_content, metadata);
                let sent = adapter
                    .part_of_named("send_final_ledgered", message, named)
                    .await?;
                sent.item(0).await?
            } else {
                let chat: Value = source.field("chat_id").await?;
                let named = json!({"metadata": metadata});
                adapter
                    .make_named("send", (chat, text_content), named)
                    .await?
            };
            let is_sent = match &result {
                Some(result) => result.is_on("success").await?,
                None => false,
            };
            if !is_sent {
                let chat: Option<Value> = source.known_field("chat_id").await?;
                let chat = chat.map_or_else(|| "?".to_owned(), |chat| shown(&chat));
                let error: Option<Value> = match &result {
                    Some(result) => result.known_field("error").await?,
                    None => None,
                };
                let error = error.filter(is_true);
                let error = error.map_or_else(|| "no result".to_owned(), |error| shown(&error));
                tracing::warn!("Queued-lane final send to {chat} failed: {error}");
            }
            Ok(result)
        }
    ),
];

const EVENT: &str = "gateway.run_notifications:MessageEvent";
const ADAPTER: &str = "gateway.run_notifications:BasePlatformAdapter";

/// The files that the answer names with `MEDIA:` or as a picture. A path in the text alone is no file to send: the
/// person sees it as text.
struct Files<'a> {
    this: Live<'a>,
    event: Live<'a>,
    adapter: Live<'a>,
    metadata: Option<Live<'a>>,
    footer: Value,
}

impl<'a> Files<'a> {
    /// `has_footer` gets true when the last picture has the line about the model under it.
    async fn send(&self, response: &str, has_footer: &mut bool) -> Result<()> {
        let stack = self.this.other("contextlib:ExitStack");
        // It removes the copies of the files at the end.
        let copies = stack.open("", (), json!({})).await?;
        let sent = self.send_all(response, &copies.object()?, has_footer).await;
        copies.leave(sent).await
    }

    async fn send_all(
        &self,
        response: &str,
        copies: &Live<'a>,
        has_footer: &mut bool,
    ) -> Result<()> {
        let is_document = response.contains("[[as_document]]");
        let found = self.adapter.part_of("extract_media", [response]).await?;
        let text: Value = found.value(1).await?;
        let allowed = found.other("gateway.platforms.base:BasePlatformAdapter");
        let allowed = allowed
            .make("filter_media_delivery_paths", [found.item(0).await?])
            .await?;
        let copy = found.other("gateway.platforms.docker_media_paths:stage_docker_media");
        let files = copy.part_of("", (allowed, json!([]), copies)).await?;
        let files: Vec<Tuple<(String, Value)>> = files.value(0).await?;
        let pictures = self.adapter.part_of("extract_images", [text]).await?;
        let pictures: Vec<Value> = pictures.value(0).await?;
        let metadata = self.metadata().await?;
        let chat: Value = self.event.field("source.chat_id").await?;
        let (photos, others): (Vec<_>, Vec<_>) = files
            .into_iter()
            .map(
                |Tuple {
                     items: (path, is_voice),
                 }| (end_of(&path), path, is_voice),
            )
            .partition(|(end, _, is_voice)| {
                PICTURES.contains(&end.as_str()) && !is_true(is_voice) && !is_document
            });
        // All pictures go in one call, because some apps can put them in one message.
        if !photos.is_empty() || !pictures.is_empty() {
            let mut all: Vec<Value> = Vec::new();
            for (_, path, _) in &photos {
                let items = (format!("file://{}", quoted(path)), "");
                all.push(json!(Tuple { items }));
            }
            all.extend(pictures);
            let work = async {
                let add = copies.other("gateway.runtime_footer:caption_with_footer");
                let all = add.part_of("", (&self.adapter, all, &self.footer)).await?;
                let all = all.item(0).await?;
                let message = json!({"chat_id": chat, "images": all, "metadata": metadata});
                let result = self
                    .adapter
                    .make_named("send_multiple_images", (), message)
                    .await?;
                let has_landed = copies.other("gateway.runtime_footer:caption_landed");
                *has_footer = has_landed.says("", (result, all)).await?;
                Ok(())
            };
            if let Err(error) = caught(work.await)? {
                let name = shown(&self.adapter.field("name").await?);
                let error = error.text();
                tracing::warn!("[{name}] Post-stream image batch delivery failed: {error}");
            }
        }
        for (end, path, is_voice) in others {
            let work = self.send_file(&chat, &end, &path, &is_voice, metadata.as_ref());
            if let Err(error) = caught(work.await)? {
                let name = shown(&self.adapter.field("name").await?);
                let error = error.text();
                tracing::warn!("[{name}] Post-stream media delivery failed: {error}");
            }
        }
        Ok(())
    }

    /// Each send gets the same object, because some adapters note something in it.
    async fn metadata(&self) -> Result<Option<Live<'a>>> {
        if let Some(metadata) = &self.metadata {
            return metadata.made_by("builtins:dict", [metadata]).await;
        }
        let source = self.event.child("source").await?;
        let anchor = self
            .this
            .make("_reply_anchor_for_event", [&self.event])
            .await?;
        self.this
            .make("_thread_metadata_for_source", (source, anchor))
            .await
    }

    async fn send_file(
        &self,
        chat: &Value,
        end: &str,
        path: &str,
        is_voice: &Value,
        metadata: Option<&Live<'_>>,
    ) -> Result<()> {
        let is_audio = self
            .this
            .other("gateway.platforms.base:should_send_media_as_audio");
        let platform = self.event.child("source.platform").await?;
        let named = json!({"is_voice": is_voice});
        let is_audio: Value = is_audio.call_named("", (platform, end), named).await?;
        let mut message = json!({"chat_id": chat, "metadata": metadata});
        let (method, name) = if is_true(&is_audio) {
            message["is_voice"] = is_voice.clone();
            ("send_voice", "audio_path")
        } else if VIDEOS.contains(&end) {
            ("send_video", "video_path")
        } else {
            ("send_document", "file_path")
        };
        message[name] = path.into();
        self.adapter.make_named(method, (), message).await.map(drop)
    }
}

/// `Path(path).suffix.lower()`.
fn end_of(path: &str) -> String {
    let name = path.trim_end_matches('/').rsplit('/').next();
    let name = name.unwrap_or_default().trim_start_matches('.');
    let end = name.rfind('.').map(|dot| &name[dot..]);
    end.unwrap_or_default().to_lowercase()
}

/// `urllib.parse.quote(path)`.
fn quoted(path: &str) -> String {
    let letters = path.bytes().map(|byte| {
        if byte.is_ascii_alphanumeric() || b"_.-~/".contains(&byte) {
            char::from(byte).to_string()
        } else {
            format!("%{byte:02X}")
        }
    });
    letters.collect()
}

/// The answer of a turn when the next message of the person already waits.
struct Answer<'a> {
    this: Live<'a>,
    source: Live<'a>,
    adapter: Live<'a>,
    metadata: Option<Live<'a>>,
    /// The message that the answer replies to. Not all apps have one.
    reply_to: Option<Value>,
    /// The message that started the turn. The list of owed answers has its name.
    inbound: Option<Value>,
    chat_key: Option<Value>,
    /// The live text of the turn.
    live: Option<Live<'a>>,
}

impl Answer<'_> {
    fn has_key(&self) -> bool {
        self.chat_key.as_ref().is_some_and(is_true)
    }

    /// Sends the text, if the chat does not have it yet. Says whether the turn needs no other try. When it does, the
    /// normal way sends the whole answer with its files.
    async fn send(&self, response: &Live<'_>, has_text: bool) -> Result<bool> {
        if has_text {
            if self.has_key() && self.is_uncertain().await? {
                // The app did not say whether the live text arrived. The next turn hides this, so note it now.
                let event = (&self.source, &self.inbound, &self.chat_key);
                let event = self.this.make("_queued_ledger_event", event).await?;
                let note = (event, &self.chat_key, response, &self.adapter);
                let ledger = "_ledger_uncertain_streamed_final";
                self.this.call::<Value>(ledger, note).await?;
            }
            return Ok(true);
        }
        let strip = "gateway.run:_strip_response_attachments_for_direct_send";
        let text: Value = self.this.function(strip, (response, &self.adapter)).await?;
        if !is_true(&text) {
            return Ok(true);
        }
        if let Some(message) = self.last_message().await? {
            match caught(self.edit(message, &text).await)? {
                Ok(Some(is_done)) => return Ok(is_done),
                Ok(None) => {}
                Err(error) => {
                    let error = error.text();
                    tracing::debug!(
                        "Queued-lane reconcile edit failed ({error}); falling back to send."
                    );
                }
            }
        }
        let message = (
            &self.adapter,
            &self.source,
            text,
            &self.metadata,
            &self.reply_to,
            &self.chat_key,
            &self.inbound,
        );
        match self.this.make("_send_queued_final_text", message).await? {
            Some(sent) => sent.is_on("success").await,
            None => Ok(false),
        }
    }

    async fn is_uncertain(&self) -> Result<bool> {
        let Some(live) = &self.live else {
            return Ok(false);
        };
        let is_it: Option<Value> = live.known_field("delivery_uncertain").await?;
        Ok(is_it == Some(true.into()))
    }

    /// The message with the live text. A new message would show the same text again.
    async fn last_message(&self) -> Result<Option<Value>> {
        let Some(live) = &self.live else {
            return Ok(None);
        };
        let id: Option<Value> = live.known_field("message_id").await?;
        let id = id.filter(|id| is_true(id) && id != "__no_edit__");
        let is_split = id.is_some() && live.is_on("_turn_split_delivery").await?;
        Ok(id.filter(|_| !is_split))
    }

    /// Puts the whole answer in the message with the live text. `None` means that a new message must go out.
    async fn edit(&self, message: Value, text: &Value) -> Result<Option<bool>> {
        const MODULE: &str = "gateway.run_turn_final_reconcile";
        let edit = self.this.other(&format!("{MODULE}:edit_preview_to_final"));
        let is_current = match &self.live {
            Some(live) => live.child("_run_still_current").await?,
            None => None,
        };
        let chat: Value = self.source.field("chat_id").await?;
        let named = json!({"still_current": is_current});
        let place = (&self.adapter, chat, &message, text, &self.metadata);
        let Some(result) = edit.make_named("", place, named).await? else {
            return Ok(None);
        };
        let replaced = result.other(&format!("{MODULE}:TURN_REPLACED"));
        if result.same(&replaced).await? {
            // A `/new` or a `/stop` came while the app made us wait. Nobody wants this answer any more.
            return Ok(Some(true));
        }
        if result.is_on("success").await? {
            let message = shown(&message);
            tracing::info!(
                "Queued-lane final reconciled by editing message {message} in place (no duplicate send)."
            );
            return Ok(Some(true));
        }
        let is_declined = result.other("gateway.relay.egress:declined_send");
        if is_declined.says("", [&result]).await? {
            tracing::warn!(
                "Queued-lane reconcile edit DECLINED by the connector's egress guard; not falling back to a send (the \
                 destination is not approved)."
            );
            return Ok(Some(true));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::{end_of, quoted};

    #[test]
    fn finds_the_end_of_a_name() {
        for (path, end) in [
            ("/tmp/a.PNG", ".png"),
            ("/tmp/.png", ""),
            ("/tmp/a.", "."),
            ("/tmp/a.tar.gz", ".gz"),
            ("/tmp/a.b/c", ""),
        ] {
            assert_eq!(end_of(path), end, "{path}");
        }
    }

    #[test]
    fn writes_a_path_as_in_an_address() {
        assert_eq!(quoted("/tmp/a b/é~1.png"), "/tmp/a%20b/%C3%A9~1.png");
    }
}
