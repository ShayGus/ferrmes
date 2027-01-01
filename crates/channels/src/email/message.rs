//! Header-only preflight and full MIME parsing. Nothing in the preflight
//! walks a MIME tree or writes a file.

use std::path::Path;
use tracing::{debug, info};

use super::{
    Adapter, LOG, Thread, address, decode,
    identity::{self, Authentication},
    parts::Part,
};
use crate::{
    Attachment, CacheError, FileCache, MessageEvent, MessageKind, Platform, RawMessage,
    RepliedMessage, SessionSource,
    python::{str_repr, strip},
};

pub(super) struct Metadata {
    pub address: String,
    pub name: String,
    pub subject: String,
    pub id: String,
    pub reply: String,
    pub auth: Authentication,
}

pub(super) struct Mail {
    pub metadata: Metadata,
    pub body: String,
    pub files: Vec<Attachment>,
    pub kind: MessageKind,
}

fn automatic(part: &Part<'_>) -> bool {
    // Python builds a case-sensitive dict, with the last exact spelling
    // winning. From and Authentication-Results instead use the first.
    let mut automatic = [false; 4];
    for &(name, value) in &part.fields {
        match name {
            "Auto-Submitted" => {
                automatic[0] = !value.is_empty() && !value.eq_ignore_ascii_case(b"no");
            }
            "Precedence" => {
                automatic[1] = matches!(
                    value.to_ascii_lowercase().as_slice(),
                    b"bulk" | b"list" | b"junk"
                );
            }
            "X-Auto-Response-Suppress" => automatic[2] = !value.is_empty(),
            "List-Unsubscribe" => automatic[3] = !value.is_empty(),
            _ => {}
        }
    }
    automatic.into_iter().any(std::convert::identity)
}

fn metadata(part: &Part<'_>, pin: &str) -> Option<Metadata> {
    let sender = decode::ascii(part.field("From").unwrap_or_default());
    let Some(address) = address::of_sender(&sender) else {
        debug!(target: LOG,"[Email] Dropping message with no parseable From address: {}",str_repr(&sender));
        return None;
    };
    if identity::automated(&address) || automatic(part) {
        debug!(target: LOG,"[Email] Skipping automated sender: {address}");
        return None;
    }
    let from = decode::field(part.field("From").unwrap_or_default());
    let name = from
        .split_once('<')
        .map(|(name, _)| strip(name).trim_matches('"').to_owned())
        .unwrap_or(from);
    let subject = part
        .field("Subject")
        .map_or_else(|| "(no subject)".to_owned(), decode::field);
    let first = part.field("Authentication-Results").map(decode::ascii);
    let auth = identity::authenticate(&address, first.as_deref(), pin);
    let read = |name| decode::ascii(part.field(name).unwrap_or_default());
    Some(Metadata {
        address,
        name,
        subject,
        id: read("Message-ID"),
        reply: read("In-Reply-To"),
        auth,
    })
}

pub(super) fn preflight(raw: &[u8], pin: &str) -> Option<Metadata> {
    metadata(&Part::parse(raw, "text/plain"), pin)
}

fn store(
    cache: &FileCache,
    part: &Part<'_>,
) -> Result<Option<(Attachment, MessageKind)>, CacheError> {
    let bytes = part.payload();
    if bytes.is_empty() {
        return Ok(None);
    }
    let name = part.file_name();
    let ext = Path::new(&name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_lowercase();
    let (path, kind) = if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "gif" | "webp") {
        match cache.save_image(&bytes, &format!(".{ext}")) {
            Ok(path) => (path, MessageKind::Photo),
            Err(CacheError::NotAnImage { .. } | CacheError::TooLarge { .. }) => {
                debug!(target: LOG, "Skipping non-image attachment {name} (invalid magic bytes)");
                return Ok(None);
            }
            Err(error) => return Err(error),
        }
    } else {
        (cache.save_document(&bytes, &name)?, MessageKind::Document)
    };
    Ok(Some((Attachment::new(path, part.mime.clone()), kind)))
}

impl Mail {
    fn read_parts(
        &mut self,
        root: &Part<'_>,
        cache: &FileCache,
        skip: bool,
    ) -> Result<(), CacheError> {
        let Some(mut stack) = root.children() else {
            self.body = root.text();
            if root.mime == "text/html" {
                self.body = decode::html(&self.body);
            }
            return Ok(());
        };
        stack.reverse();
        let mut plain = None;
        let mut html = None;
        while let Some(part) = stack.pop() {
            if let Some(children) = part.children() {
                stack.extend(children.into_iter().rev());
                continue;
            }
            let how =
                String::from_utf8_lossy(part.field("Content-Disposition").unwrap_or_default());
            let attached = how.contains("attachment");
            if !attached {
                match part.mime.as_str() {
                    "text/plain" if plain.is_none() => plain = part.body_text(),
                    "text/html" if html.is_none() => html = part.body_text(),
                    _ => {}
                }
            }
            let inline =
                how.contains("inline") && !matches!(part.mime.as_str(), "text/plain" | "text/html");
            if !skip
                && (attached || inline)
                && let Some((file, kind)) = store(cache, &part)?
            {
                self.files.push(file);
                if self.kind != MessageKind::Document {
                    self.kind = kind;
                }
            }
        }
        self.body = plain.unwrap_or_default();
        if self.body.is_empty()
            && let Some(html) = html
        {
            self.body = decode::html(&html);
        }
        Ok(())
    }
}

impl Adapter {
    /// This function parses the full MIME tree and writes cached files. Run
    /// it off the executor only after preflight has accepted the sender.
    pub(super) fn parse(&self, raw: &[u8]) -> Result<Option<Mail>, CacheError> {
        let message = Part::parse(raw, "text/plain");
        let Some(metadata) = metadata(&message, &self.settings.pin) else {
            return Ok(None);
        };
        let mut mail = Mail {
            metadata,
            body: String::new(),
            files: Vec::new(),
            kind: MessageKind::Text,
        };
        mail.read_parts(&message, &self.cache, self.settings.skip_attachments)?;
        Ok(Some(mail))
    }

    pub(super) async fn dispatch(&self, mail: Mail) {
        let Mail {
            metadata,
            body,
            files,
            kind,
        } = mail;
        let Metadata {
            address,
            name,
            subject,
            id,
            reply,
            auth,
        } = metadata;
        if !self.accepts(&address, &auth).await {
            return;
        }
        let body = strip(&body);
        let text = if !subject.is_empty() && !subject.starts_with("Re:") {
            format!("[Subject: {subject}]\n\n{body}")
        } else if body.is_empty() {
            "(empty email)".to_owned()
        } else {
            body.to_owned()
        };
        let name = if name.is_empty() {
            address.clone()
        } else {
            name
        };
        let mut source = SessionSource::new(Platform::Email, &address);
        source.chat_name = Some(name.clone());
        source.user_id = Some(address.clone());
        source.user_name = Some(name);
        source.mark_bot(&self.settings.bots);
        source.message_id = (!id.is_empty()).then(|| id.clone());
        let mut event = MessageEvent::new(source, text, kind, RawMessage::None);
        event.attachments = files;
        if !reply.is_empty() {
            event.reply_to = Some(RepliedMessage {
                message_id: Some(reply),
                ..RepliedMessage::default()
            });
        }
        let hash = self.hash_for_log(&address).await;
        info!(target: LOG, "[Email] New message from {hash} ({} chars, {} attachments)", body.chars().count(), event.attachments.len());
        debug!(target: LOG, "[Email] Message from {address}, subject: {subject}");
        self.threads
            .write()
            .await
            .insert(address, Thread { subject, id });
        self.gateway.handle_message(event);
    }
}
