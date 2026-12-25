//! The production socket implementation is the only place that sends to `WhatsApp`.
pub(super) mod tls;

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};
use whatsapp_rust::{
    ClientUploadError,
    download::{DownloadLimits, Downloadable, MediaType},
    features::PollVoteCiphertext,
    prelude::{
        Client, EditOptions, Jid, MessageBuilderExt as _, MessageExt as _, MessageField, wa,
    },
    upload::{UploadOptions, UploadResponse},
    wacore::proto_helpers::build_quote_context_with_info,
};

use super::{Original, Poll};
use crate::whatsapp::{
    s,
    transport::{Input, Media, MediaKind, Payload, Stored, Transport, Vote},
};

pub(super) struct Socket(pub(super) Arc<Client>);

// Baileys reports one final upload failure after trying its media hosts.
// The native client returns the last HTTP error, including TLS failures.
fn upload_error(error: &ClientUploadError) -> String {
    match error {
        ClientUploadError::Http(_) | ClientUploadError::AllHostsFailed => {
            "Media upload failed on all hosts".into()
        }
        other => other.to_string(),
    }
}

fn parse_jid(value: &str) -> Result<Jid, String> {
    value.parse::<Jid>().map_err(|e| e.to_string())
}

fn context(quote: Option<&Stored>, target: &Jid, mentions: &[String]) -> Option<wa::ContextInfo> {
    let mut info = quote.and_then(|stored| {
        stored.original.as_ref().map(|source| {
            build_quote_context_with_info(
                &stored.id,
                &source.sender,
                &source.chat,
                target,
                &source.message,
            )
        })
    });
    if !mentions.is_empty() {
        mentions.clone_into(
            &mut info
                .get_or_insert_with(wa::ContextInfo::default)
                .mentioned_jid,
        );
    }
    info
}

fn location(
    latitude: f64,
    longitude: f64,
    name: Option<String>,
    address: Option<String>,
) -> wa::Message {
    let mut item = wa::message::LocationMessage::default();
    item.degrees_latitude = Some(latitude);
    item.degrees_longitude = Some(longitude);
    item.name = name;
    item.address = address;
    let mut message = wa::Message::default();
    message.location_message = MessageField::some(item);
    message
}

fn media_message(
    upload: UploadResponse,
    kind: MediaKind,
    mime: &str,
    caption: Option<String>,
) -> wa::Message {
    // These four distinct protocol types share the same upload fields.
    macro_rules! fill {
        ($item:ident) => {
            $item.url = Some(upload.url);
            $item.direct_path = Some(upload.direct_path);
            $item.media_key = Some(upload.media_key.to_vec());
            $item.file_enc_sha256 = Some(upload.file_enc_sha256.to_vec());
            $item.file_sha256 = Some(upload.file_sha256.to_vec());
            $item.file_length = Some(upload.file_length);
            $item.media_key_timestamp = Some(upload.media_key_timestamp);
            $item.mimetype = Some(mime.to_owned());
        };
    }
    let mut message = wa::Message::default();
    match kind {
        MediaKind::Image => {
            let mut item = wa::message::ImageMessage::default();
            fill!(item);
            item.caption = caption;
            message.image_message = MessageField::some(item);
        }
        MediaKind::Video { animated } => {
            let mut item = wa::message::VideoMessage::default();
            fill!(item);
            item.caption = caption;
            item.gif_playback = Some(animated);
            item.streaming_sidecar = upload.streaming_sidecar;
            message.video_message = MessageField::some(item);
        }
        MediaKind::Audio { voice } => {
            let mut item = wa::message::AudioMessage::default();
            fill!(item);
            item.ptt = Some(voice);
            item.streaming_sidecar = upload.streaming_sidecar;
            message.audio_message = MessageField::some(item);
        }
        MediaKind::Document { name } => {
            let mut item = wa::message::DocumentMessage::default();
            fill!(item);
            item.file_name = Some(name);
            item.caption = caption;
            message.document_message = MessageField::some(item);
        }
    }
    message
}

impl Socket {
    async fn media(&self, file: Media) -> Result<wa::Message, String> {
        let kind = match file.kind {
            MediaKind::Image => MediaType::Image,
            MediaKind::Audio { voice: true } => MediaType::Ptt,
            MediaKind::Audio { voice: false } => MediaType::Audio,
            MediaKind::Video { animated: true } => MediaType::Gif,
            MediaKind::Video { animated: false } => MediaType::Video,
            MediaKind::Document { .. } => MediaType::Document,
        };
        let upload = self
            .0
            .upload(file.bytes, kind, UploadOptions::default())
            .await
            .map_err(|error| upload_error(&error))?;
        Ok(media_message(upload, file.kind, file.mime, file.caption))
    }
}

#[async_trait]
impl Transport for Socket {
    async fn send(
        &self,
        chat: &str,
        payload: Payload,
        mentions: &[String],
        quote: Option<&Stored>,
    ) -> Result<Stored, String> {
        let target = parse_jid(chat)?;
        let sender = self.0.pn().ok_or("Not connected to WhatsApp")?;
        let mut poll = None;
        let result = match payload {
            Payload::Poll {
                name,
                options,
                count,
            } => {
                let created = self
                    .0
                    .polls()
                    .create(target, &name, &options, count)
                    .await
                    .map_err(|e| e.to_string())?;
                let (sent, creator, secret) = created.into_parts();
                poll = Some(Poll {
                    creator,
                    secret,
                    options,
                });
                sent
            }
            Payload::Text {
                body,
                edit: Some(id),
            } => self
                .0
                .edit_message_raw(target, id, wa::Message::text(body), EditOptions::default())
                .await
                .map_err(|e| e.to_string())?,
            payload => {
                let mut message = match payload {
                    Payload::Location {
                        latitude,
                        longitude,
                        name,
                        address,
                    } => location(latitude, longitude, name, address),
                    Payload::Media(file) => self.media(file).await?,
                    Payload::Text { body, .. } => wa::Message::text(body),
                    Payload::Poll { .. } => return Err("Unexpected poll".into()),
                };
                if let Some(info) = context(quote, &target, mentions) {
                    message.set_context_info(info);
                }
                self.0
                    .send_message(target, message)
                    .await
                    .map_err(|e| e.to_string())?
            }
        };
        Ok(Stored {
            id: result.message_id.to_string(),
            original: Some(Arc::new(Original {
                message: result.message,
                chat: result.to,
                sender,
                poll,
            })),
        })
    }

    async fn group(&self, chat: &str) -> Result<(String, Vec<String>), String> {
        let group = self
            .0
            .groups()
            .fetch_metadata(&parse_jid(chat)?)
            .await
            .map_err(|e| e.to_string())?;
        Ok((
            group.subject.unwrap_or_default(),
            group
                .participants
                .iter()
                .map(|p| p.jid.to_string())
                .collect(),
        ))
    }

    async fn typing(&self, chat: &str) -> Result<(), String> {
        self.0
            .chatstate()
            .send_composing(&parse_jid(chat)?)
            .await
            .map_err(|e| e.to_string())
    }

    async fn read(&self, key: &Value) -> Result<(), String> {
        let chat = parse_jid(s(&key["remoteJid"]))?;
        let sender = key["participant"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(parse_jid)
            .transpose()?;
        self.0
            .mark_as_read(&chat, sender.as_ref(), &[s(&key["id"])])
            .await
            .map_err(|e| e.to_string())
    }

    async fn download(&self, input: &Input) -> Result<Vec<u8>, String> {
        let message = input
            .original
            .as_ref()
            .ok_or("Missing media message")?
            .message
            .get_base_message();
        let media: &dyn Downloadable = if let Some(m) = message.image_message.as_option() {
            m
        } else if let Some(m) = message.audio_message.as_option() {
            m
        } else if let Some(m) = message.video_message.as_option() {
            m
        } else if let Some(m) = message.document_message.as_option() {
            m
        } else if let Some(m) = message.sticker_message.as_option() {
            m
        } else {
            return Err("Missing media message".into());
        };
        self.0
            .download(media, DownloadLimits::default())
            .await
            .map_err(|e| e.to_string())
    }

    async fn vote(&self, creation: &Stored, input: &Input) -> Result<Vote, String> {
        let poll = creation
            .original
            .as_ref()
            .and_then(|m| m.poll.as_ref())
            .ok_or("Missing poll")?;
        let update = input.original.as_ref().ok_or("Missing poll update")?;
        let data = update
            .message
            .get_base_message()
            .poll_update_message
            .as_option()
            .and_then(|m| m.vote.as_option())
            .ok_or("Missing poll vote")?;
        let ballot = PollVoteCiphertext {
            enc_payload: data.enc_payload.as_deref().ok_or("Missing vote")?,
            enc_iv: data.enc_iv.as_deref().ok_or("Missing vote metadata")?,
        };
        let options = self
            .0
            .polls()
            .aggregate_votes(
                &poll.options,
                &[(&update.sender, ballot)],
                poll.secret.as_bytes(),
                &creation.id,
                &poll.creator,
            )
            .await
            .map_err(|e| e.to_string())?;
        let mut vote = Vote::default();
        for option in options {
            if !option.voters.is_empty() {
                vote.selected.push(option.name.clone());
            }
            vote.aggregation
                .push(json!({"name":option.name,"voters":option.voters}));
        }
        Ok(vote)
    }
}
