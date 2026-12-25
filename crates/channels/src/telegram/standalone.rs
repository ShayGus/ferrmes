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
    if document {
        return Media::Document;
    }
    match extension(path).as_str() {
        "jpg" | "jpeg" | "png" | "webp" => Media::Photo,
        "gif" => Media::Animation,
        "mp4" | "mov" | "avi" | "mkv" | "webm" | "3gp" => Media::Video,
        "ogg" | "opus" if voice => Media::Voice,
        "mp3" | "m4a" => Media::Audio,
        _ => Media::Document,
    }
}

impl TelegramChannel {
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
        let result = self.deliver(&api, to, text, media, force_document).await;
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
        let caption = matches!(media,[(path,false)] if matches!(extension(path).as_str(),"jpg"|"jpeg"|"png"|"webp"|"gif"|"mp4"|"mov"|"avi"|"mkv"|"webm"|"3gp"|"pdf"|"doc"|"docx"|"txt"|"md"|"csv"|"xlsx"|"zip"))
            && markdown::format(text).encode_utf16().count() <= 1024
            && !text.trim().is_empty();
        let mut last = None;
        let mut warnings = Vec::new();
        if !caption && !text.trim().is_empty() {
            last = Some(self.core.output.send(api, to, text).await?);
        }
        if media.len() >= 2
            && media.iter().all(|(p, v)| {
                !*v && kind(p, false, force_document) == Media::Photo && Path::new(p).exists()
            })
        {
            let images = media
                .iter()
                .map(|(path, _)| Image {
                    url: format!("file://{path}"),
                    caption: String::new(),
                })
                .collect::<Vec<_>>();
            let album = self
                .core
                .images(api, to, &images, Duration::ZERO, true)
                .await?;
            return Ok(last.unwrap_or(album));
        }
        for (path, voice) in media {
            if !Path::new(path).exists() {
                warnings.push(format!("Media file not found, skipping: {path}"));
                if caption {
                    last = Some(self.core.output.send(api, to, text).await?);
                }
                continue;
            }
            match self
                .core
                .file(
                    api,
                    to,
                    path,
                    kind(path, *voice, force_document),
                    None,
                    caption.then_some(text.trim()),
                )
                .await
            {
                Ok(sent) => last = Some(sent),
                Err(err) => warnings.push(format!(
                    "Failed to send Telegram media {path}: {}",
                    err.text
                )),
            }
        }
        let mut sent: Sent = last.ok_or_else(|| {
            SendError::new(warnings.first().map_or(
                "No deliverable text or media remained after processing MEDIA tags",
                String::as_str,
            ))
        })?;
        if !warnings.is_empty() {
            sent.raw_response = Some(Box::new(serde_json::json!({"warnings":warnings})));
        }
        Ok(sent)
    }
}
