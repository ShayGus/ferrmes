//! Attachments are uploaded once. An ambiguous result must never trigger
//! another delivery or a replacement notice on a different route.

use super::{
    RelayChannel,
    outbound::{declined, recipient_metadata, send_result, unsupported},
    settings::text,
};
use crate::{
    Attachment, Channel, DeliveryIds, MessageKind, Recipient, SendError, SendResult, Sent,
    channel::{Media, media_notice, with_caption},
    python::truth,
};
use serde_json::{Value, json};

#[derive(Clone, Copy)]
enum Source<'a> {
    Url(&'a str),
    File(Media, &'a str, Option<&'a str>),
}

enum Outcome {
    Sent(SendResult),
    Unsupported,
    Failed(String),
}

impl RelayChannel {
    /// Send local media through a particular logical platform, even before
    /// that chat has sent its first inbound message.
    ///
    /// # Errors
    /// Returns the target platform refusal before opening the local file,
    /// or the upload and delivery outcome.
    pub async fn send_attachment_for_platform(
        &self,
        platform: &str,
        to: &Recipient,
        file: &Attachment,
        kind: MessageKind,
        caption: Option<&str>,
    ) -> SendResult {
        if !self.fronts_platform(platform) {
            return Err(unsupported(platform));
        }
        let media = match kind {
            MessageKind::Photo => Media::Image,
            MessageKind::Video => Media::Video,
            MessageKind::Audio | MessageKind::Voice => Media::Voice,
            _ => Media::Document,
        };
        let path = file
            .path
            .to_str()
            .ok_or_else(|| SendError::new("attachment file is unreadable"))?;
        let name = file.original_name.as_deref();
        let metadata = json!({"_relay_logical_platform":platform});
        self.local(to, media, path, caption, name, metadata).await
    }

    pub(super) async fn image_url(
        &self,
        to: &Recipient,
        url: &str,
        caption: Option<&str>,
    ) -> SendResult {
        match self
            .send_media(to, Source::Url(url), caption, json!({}))
            .await
        {
            Outcome::Sent(result) => result,
            _ => crate::send::link(self.send(to, &with_caption(caption, url)).await),
        }
    }

    pub(super) async fn file(
        &self,
        to: &Recipient,
        kind: Media,
        path: &str,
        caption: Option<&str>,
        name: Option<&str>,
    ) -> SendResult {
        self.local(to, kind, path, caption, name, json!({})).await
    }

    async fn local(
        &self,
        to: &Recipient,
        kind: Media,
        path: &str,
        caption: Option<&str>,
        name: Option<&str>,
        metadata: Value,
    ) -> SendResult {
        let source = Source::File(kind, path, name);
        let result = self.send_media(to, source, caption, metadata.clone()).await;
        let reason = match result {
            Outcome::Sent(sent) => return sent,
            Outcome::Unsupported => None,
            Outcome::Failed(reason) => Some(reason),
        };
        let shown = media_notice(self, kind, path, name, caption, async |body| {
            self.send_with_metadata(to, body, metadata).await
        })
        .await;
        let Some(reason) = reason else {
            return shown;
        };
        let mut error = SendError::new(format!("attachment not delivered: {reason}"));
        let delivered = shown.is_ok();
        let raw = match shown {
            Ok(notice) => {
                if notice.message_id.is_some() {
                    error.ids = Some(Box::new(DeliveryIds {
                        message_id: notice.message_id,
                        ..DeliveryIds::default()
                    }));
                }
                notice.raw_response
            }
            Err(notice) => notice.raw_response,
        };
        error.raw_response = Some(Box::new(
            json!({"failure_notice_sent":delivered,"fallback":raw}),
        ));
        Err(error)
    }

    async fn send_media(
        &self,
        to: &Recipient,
        source: Source<'_>,
        caption: Option<&str>,
        metadata: Value,
    ) -> Outcome {
        let mut metadata = recipient_metadata(to, metadata);
        let platform = metadata
            .as_object_mut()
            .and_then(|fields| fields.remove("_relay_logical_platform"))
            .filter(truth)
            .map(|p| text(&p));
        if let Some(p) = &platform
            && !self.fronts_platform(p)
        {
            return Outcome::Sent(Err(unsupported(p)));
        }
        let chat = &to.chat_id;
        let descriptor = if let Some(platform) = &platform {
            self.descriptor_for_platform(platform)
                .unwrap_or_else(|| self.descriptor())
        } else {
            self.descriptor_for_chat(chat)
        };
        if !descriptor.supports_op("send_media") {
            return Outcome::Unsupported;
        }
        let (kind, url, filename) = match source {
            Source::Url(url) => ("image", url.to_owned(), None),
            Source::File(kind, path, filename) => {
                let Some(media) = self.context.media() else {
                    return Outcome::Unsupported;
                };
                let url = match media.upload(&self.context.settings, path, filename).await {
                    Ok(url) => url,
                    Err(error) => {
                        return Outcome::Failed(format!("relay media upload failed: {error}"));
                    }
                };
                let kind = match kind {
                    Media::Image => "image",
                    Media::Voice => "voice",
                    Media::Video => "video",
                    Media::Document => "document",
                };
                (kind, url, filename)
            }
        };
        let route = self.context.route(chat);
        let reply = self.slack_reply(&route, to, &mut metadata);
        route.scope(chat, &mut metadata, platform.as_deref());
        let mut action = json!({"op":"send_media","chat_id":chat,"media_kind":kind,"source_url":url,"content":caption.unwrap_or_default(),"reply_to":reply,"metadata":metadata});
        if let Some(name) = filename.filter(|n| !n.is_empty()) {
            action["filename"] = json!(name);
        }
        let response = self.request(action, platform.or(route.platform)).await;
        if truth(&response["ambiguous"]) {
            tracing::warn!(target:"gateway.relay.adapter","relay send_media to {chat} unconfirmed (ack lost): {}",crate::python::json_str(&response["error"]));
            let raw = json!({"ambiguous":true,"error":response["error"]});
            return Outcome::Sent(Ok(Sent {
                raw_response: Some(Box::new(raw)),
                ..Sent::default()
            }));
        }
        if !truth(&response["success"]) && !declined(&response) {
            tracing::warn!(target:"gateway.relay.adapter","relay send_media declined for {chat}: {}",crate::python::json_str(&response["error"]));
            return match source {
                Source::Url(_) => Outcome::Unsupported,
                Source::File(..) => {
                    Outcome::Failed("connector did not deliver the attachment".into())
                }
            };
        }
        Outcome::Sent(send_result(response, None, true))
    }
}
