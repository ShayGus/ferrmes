use super::{Api, Media, TelegramChannel, markdown, network};
use crate::{Image, Recipient, SendError, SendResult, Sent};
use std::{path::Path, sync::Arc, time::Duration};

fn extension(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn kind(path: &str, voice: bool, document: bool) -> Media {
    match extension(path).as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "gif" if !document => Media::Photo,
        "mp4" | "mov" | "avi" | "mkv" | "webm" | "3gp" => Media::Video,
        "ogg" | "opus" if voice => Media::Voice,
        "mp3" | "m4a" => Media::Audio,
        _ => Media::Document,
    }
}

impl TelegramChannel {
    /// Send text and local attachments using a temporary bot connection.
    ///
    /// # Errors
    /// Returns an error for a nonnumeric topic, a missing token, a connection or
    /// text send failure, or when no deliverable content remains.
    pub async fn standalone_send(
        &self,
        to: &Recipient,
        text: &str,
        media: &[(String, bool)],
        force_document: bool,
    ) -> SendResult {
        if let Some(id) = to
            .thread_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.parse::<i64>().is_err())
        {
            return Err(SendError {
                is_retryable: true,
                ..SendError::new(format!(
                    "Telegram topic '{id}' is a name, not a thread id: a direct send cannot resolve named topics. Use telegram:<chat_id>:<numeric thread id>, or deliver through a cron job while the gateway is running."
                ))
            });
        }
        let mut settings = self.core.settings.clone();
        if settings.token.is_empty() {
            return Err(SendError::new("Telegram bot token not configured"));
        }
        if settings.network.discovery_timeout.is_some() && settings.network.fallback_ips.is_empty()
        {
            settings.network.fallback_ips = network::SEEDS.to_vec();
        }
        let api = Arc::new(
            Api::new(&settings, self.core.gateway.settings().proxies.as_ref())
                .await
                .map_err(|err| SendError::new(err.text))?,
        );
        let result = Box::pin(self.deliver(&api, to, text, media, force_document)).await;
        api.finish_background().await;
        api.close().await;
        result
    }

    async fn deliver(
        &self,
        api: &Arc<Api>,
        to: &Recipient,
        text: &str,
        media: &[(String, bool)],
        force_document: bool,
    ) -> SendResult {
        let text = if markdown::invisible(text) { "" } else { text };
        let html = markdown::standalone_html(text);
        let formatted = html.as_deref().map_or_else(
            || std::borrow::Cow::Owned(markdown::format(text)),
            std::borrow::Cow::Borrowed,
        );
        // The standalone sender checks stripped source characters first.
        // Markdown escapes can grow the formatted UTF-16 count or shorten it.
        let raw = crate::python::strip(text);
        let caption = matches!(media,[(path,false)] if matches!(extension(path).as_str(),"jpg"|"jpeg"|"png"|"webp"|"gif"|"mp4"|"mov"|"avi"|"mkv"|"webm"|"3gp"|"pdf"|"doc"|"docx"|"txt"|"md"|"csv"|"xlsx"|"zip"))
            && (1..=1024).contains(&raw.chars().count())
            && formatted.encode_utf16().count() <= 1024;
        let mut delivery = Delivery::default();
        let token = &self.core.settings.token;
        if !caption && !raw.is_empty() {
            let mut sent = self
                .core
                .output
                .standalone_text(api, to, text, &formatted, html.is_some(), media.is_empty())
                .await?;
            if sent
                .raw_response
                .as_ref()
                .is_some_and(|raw| raw["sent_as_file"] == true)
            {
                sent.raw_response = None;
                delivery.warnings.push(
                    "Message was longer than the Telegram split cap; sent it as a file".into(),
                );
            }
            delivery.sent = Some(sent);
        }
        let refused;
        let to = &mut to.clone();
        let media = if media.len() >= 2
            && media.iter().all(|(p, v)| {
                !*v && extension(p) != "gif"
                    && kind(p, false, force_document) == Media::Photo
                    && Path::new(p).exists()
            }) {
            let images = media
                .iter()
                .map(|(path, _)| Image {
                    url: format!("file://{}", path.replace('%', "%25")),
                    caption: String::new(),
                })
                .collect::<Vec<_>>();
            let album = self
                .core
                .images(api, to, &images, Duration::ZERO, false)
                .await;
            refused = delivery.album(&album, token);
            &refused[..]
        } else {
            media
        };
        for (path, voice) in media {
            if !Path::new(path).exists() {
                let warning = format!("Media file not found, skipping: {path}");
                tracing::warn!("{warning}");
                delivery.warnings.push(warning);
                if caption {
                    match self
                        .core
                        .output
                        .missing_caption(api, to, &formatted, html.is_some())
                        .await
                    {
                        Ok(sent) => delivery.sent = Some(sent),
                        Err(e) => tracing::warn!(
                            "Telegram caption-fallback send failed for missing media: {}",
                            super::api::sanitized(&e.text, token)
                        ),
                    }
                }
                continue;
            }
            let result = self
                .core
                .standalone_file(
                    api,
                    to,
                    path,
                    kind(path, *voice, force_document),
                    caption.then_some((formatted.as_ref(), html.is_some())),
                )
                .await;
            delivery.file(path, result, token);
        }
        delivery.finish()
    }
}

#[derive(Default)]
struct Delivery {
    sent: Option<Sent>,
    warnings: Vec<String>,
    ambiguous: bool,
}

impl Delivery {
    fn album(&mut self, result: &SendResult, token: &str) -> Vec<(String, bool)> {
        let raw = match result {
            Ok(s) => s.raw_response.as_deref(),
            Err(e) => e.raw_response.as_deref(),
        }
        .unwrap_or(&serde_json::Value::Null);
        let refused: Vec<_> = raw["refused"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| {
                let url = row[0].as_str()?.strip_prefix("file://")?;
                Some((
                    percent_encoding::percent_decode_str(url)
                        .decode_utf8_lossy()
                        .into_owned(),
                    false,
                ))
            })
            .collect();
        let failures = raw["failed"].as_array();
        for row in failures.into_iter().flatten() {
            self.warnings.push(super::api::sanitized(
                &format!(
                    "Failed to send Telegram photo {}: {}",
                    row[0].as_str().unwrap_or_default(),
                    row[1].as_str().unwrap_or_default()
                ),
                token,
            ));
        }
        if super::outbound::files::uncertain(result) {
            self.ambiguous = true;
            self.warnings.push("Telegram never confirmed a photo album; it may already be in the chat, so it was not resent".into());
        }
        if let Err(err) = result
            && refused.is_empty()
            && failures.is_none_or(Vec::is_empty)
        {
            self.warnings.push(super::api::sanitized(
                &format!("Failed to send Telegram photo album: {}", err.text),
                token,
            ));
        }
        if result.is_ok() || self.ambiguous {
            self.sent.get_or_insert_default();
        }
        refused
    }

    fn file(&mut self, path: &str, result: SendResult, token: &str) {
        let maybe = super::outbound::files::uncertain(&result);
        match result {
            Ok(sent) => {
                if let Some(previous) = self.sent.as_mut().filter(|s| s.message_id.is_some()) {
                    if let Some(id) = sent.message_id {
                        previous
                            .continuation_message_ids
                            .extend(previous.message_id.replace(id));
                    }
                    previous
                        .continuation_message_ids
                        .extend(sent.continuation_message_ids);
                } else {
                    self.sent = Some(sent);
                }
            }
            Err(err) => {
                let suffix = if maybe {
                    self.ambiguous = true;
                    self.sent.get_or_insert_default();
                    " (Telegram may still deliver it; do not resend)"
                } else {
                    ""
                };
                let warning = super::api::sanitized(
                    &format!("Failed to send media {path}: {}{suffix}", err.text),
                    token,
                );
                tracing::error!("{warning}");
                self.warnings.push(warning);
            }
        }
    }
    fn finish(self) -> SendResult {
        let Some(mut sent) = self.sent else {
            return Err(SendError {
                raw_response: (!self.warnings.is_empty())
                    .then(|| Box::new(serde_json::json!({"warnings":self.warnings}))),
                ..SendError::new(
                    "No deliverable text or media remained after processing MEDIA tags",
                )
            });
        };
        if !self.warnings.is_empty() {
            let raw = sent
                .raw_response
                .get_or_insert_with(|| Box::new(serde_json::json!({})));
            raw["warnings"] = serde_json::json!(self.warnings);
            if self.ambiguous {
                raw["ambiguous"] = true.into();
            }
        }
        Ok(sent)
    }
}

#[test]
fn hermes_standalone_delivery_retains_text_and_uncertain_uploads() {
    let mut delivery = Delivery {
        sent: Some(Sent::new("42")),
        ..Delivery::default()
    };
    delivery.album(&Err(SendError::new("failed secret")), "secret");
    delivery.file(
        "a",
        Err(SendError {
            raw_response: Some(Box::new(serde_json::json!({"delivery_uncertain":true}))),
            ..SendError::new("timeout")
        }),
        "secret",
    );
    delivery.file("b", Ok(Sent::new("43")), "secret");
    let sent = delivery.finish().unwrap();
    assert_eq!(sent.message_id.as_deref(), Some("43"));
    assert_eq!(sent.continuation_message_ids, ["42"]);
    let raw = sent.raw_response.unwrap();
    assert_eq!(raw["ambiguous"], true);
    assert_eq!(raw["warnings"].as_array().unwrap().len(), 2);
    assert!(!raw.to_string().contains("secret"));
}

#[test]
fn hermes_album_refusal_retries_only_unconfirmed_files() {
    let mut delivery = Delivery::default();
    let album = Ok(Sent {
        raw_response: Some(Box::new(serde_json::json!({
            "failed":[["bad.jpg","missing"]],
            "refused":[["file:///tmp/good.jpg",""]],
            "ambiguous":true
        }))),
        ..Sent::default()
    });
    let paths = delivery.album(&album, "");
    assert_eq!(paths, vec![("/tmp/good.jpg".to_owned(), false)]);
    let raw = delivery.finish().unwrap().raw_response.unwrap();
    assert_eq!(
        raw["warnings"][0],
        "Failed to send Telegram photo bad.jpg: missing"
    );
    assert_eq!(raw["ambiguous"], true);
    let mut failure = Delivery::default();
    failure.file("bad.jpg", Err(SendError::new("missing")), "");
    let error = failure.finish().unwrap_err();
    assert_eq!(
        error.text,
        "No deliverable text or media remained after processing MEDIA tags"
    );
    assert_eq!(
        error.raw_response.unwrap()["warnings"][0],
        "Failed to send media bad.jpg: missing"
    );
}

#[test]
fn hermes_standalone_formats_only_supported_html_outside_code() {
    assert_eq!(
        markdown::standalone_html("<b>hi</b> & <service>").as_deref(),
        Some("<b>hi</b> &amp; &lt;service&gt;")
    );
    assert_eq!(
        markdown::standalone_html("limit \x60\x60<b>\x60\x60 <body>"),
        None
    );
    for (file, expected) in [
        ("v.mp4", Media::Video),
        ("voice.ogg", Media::Voice),
        ("a.mp3", Media::Audio),
        ("a.gif", Media::Document),
    ] {
        assert!(kind(file, true, true) == expected);
    }
    assert!(kind("a.gif", false, false) == Media::Photo);
}
