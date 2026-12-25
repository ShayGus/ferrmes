use std::time::Duration;

use async_trait::async_trait;
use percent_encoding::percent_decode_str;
use tokio::time::sleep;
use tracing::{error, info, warn};

use crate::{
    ChatKind, ConnectError, Connected, MessageEvent, Notices, Platform, Proxies, Recipient,
    SendError, SendResult, Sent, url::url_for_log,
};

/// The place of the log lines that Hermes writes for each channel.
pub(crate) const LOG: &str = "gateway.platforms.base";

/// The gateway, as a channel sees it.
pub trait Gateway: Send + Sync {
    /// Takes a message that came in. It returns at once and works later, because the chat app waits for its answer.
    fn handle_message(&self, event: MessageEvent);

    /// Says that the next text of the user can be the answer to this question.
    fn await_typed_answer(&self, question_id: &str);

    /// The settings of now. The owner can change them while a channel is connected.
    fn settings(&self) -> ChannelSettings;
}

/// What `config.yaml` says for a channel.
#[derive(Clone)]
pub struct ChannelSettings {
    pub notices: &'static Notices,
    /// If a chat gets the warnings of ferrmes, for example about a file that did not arrive.
    pub shows_warnings: bool,
    /// The proxies of the computer, if `gateway.trust_env` allows them.
    pub proxies: Option<Proxies>,
}

/// The connection to one chat app.
///
/// A chat app does not need to have everything. Each method that is here with a body does what Hermes does for a chat
/// app without that thing.
#[async_trait]
pub trait Channel: Send + Sync {
    fn platform(&self) -> Platform;

    fn gateway(&self) -> &dyn Gateway;

    /// Starts to receive messages. After a lost connection, `is_reconnect` says that no waiting message may get lost.
    async fn connect(&self, is_reconnect: bool) -> Result<Connected, ConnectError>;

    async fn disconnect(&self);

    /// Sends a text. It can have Markdown and any length.
    async fn send(&self, to: &Recipient, text: &str) -> SendResult;

    async fn chat_info(&self, chat_id: &str) -> ChatInfo;

    /// Changes a message of ferrmes. `is_last` says that the text is complete.
    async fn edit_message(
        &self,
        _chat_id: &str,
        _message_id: &str,
        _text: &str,
        _is_last: bool,
    ) -> SendResult {
        Err(SendError::not_supported())
    }

    /// Says if the message is gone.
    async fn delete_message(&self, _chat_id: &str, _message_id: &str) -> bool {
        false
    }

    /// Shows that an answer comes.
    async fn send_typing(&self, _to: &Recipient) {}

    async fn stop_typing(&self, _to: &Recipient) {}

    /// Sends an image that has a web address.
    async fn send_image(&self, to: &Recipient, url: &str, caption: Option<&str>) -> SendResult {
        self.send(to, &with_caption(caption, url)).await
    }

    /// Sends an image that moves.
    async fn send_animation(&self, to: &Recipient, url: &str, caption: Option<&str>) -> SendResult {
        self.send_image(to, url, caption).await
    }

    async fn send_image_file(
        &self,
        to: &Recipient,
        path: &str,
        caption: Option<&str>,
    ) -> SendResult {
        cannot_send(self, to, Media::Image, path, None, caption).await
    }

    async fn send_voice(&self, to: &Recipient, path: &str, caption: Option<&str>) -> SendResult {
        cannot_send(self, to, Media::Voice, path, None, caption).await
    }

    async fn send_video(&self, to: &Recipient, path: &str, caption: Option<&str>) -> SendResult {
        cannot_send(self, to, Media::Video, path, None, caption).await
    }

    /// Sends a file. The user sees `file_name`.
    async fn send_document(
        &self,
        to: &Recipient,
        path: &str,
        file_name: Option<&str>,
        caption: Option<&str>,
    ) -> SendResult {
        cannot_send(self, to, Media::Document, path, file_name, caption).await
    }

    /// Sends the images one after another, with a pause before each. It is a success if one of them arrives.
    async fn send_images(&self, to: &Recipient, images: &[Image], pause: Duration) -> SendResult {
        if images.is_empty() {
            return Err(SendError::new("no images to send"));
        }
        let name = self.platform().log_name();
        let mut has_arrived = false;
        for Image { url, caption } in images {
            if !pause.is_zero() {
                sleep(pause).await;
            }
            info!(
                target: LOG,
                "[{name}] Sending image: {} (alt={} chars)",
                url_for_log(url, 80),
                caption.chars().count(),
            );
            let caption = Some(caption.as_str());
            let sent = if let Some(path) = url.strip_prefix("file://") {
                let path = percent_decode_str(path).decode_utf8_lossy();
                self.send_image_file(to, &path, caption).await
            } else if is_animation(url) {
                self.send_animation(to, url, caption).await
            } else {
                self.send_image(to, url, caption).await
            };
            match sent {
                Ok(_) => has_arrived = true,
                Err(error) => error!(target: LOG, "[{name}] Failed to send image: {error}"),
            }
        }
        if has_arrived {
            Ok(Sent::default())
        } else {
            Err(SendError::new("all images failed to send"))
        }
    }

    /// If the chat app can show buttons under a question about a command.
    fn has_approval_buttons(&self) -> bool {
        false
    }

    /// Asks with buttons if a command may run.
    async fn send_command_approval(
        &self,
        _to: &Recipient,
        _request: &CommandApproval,
    ) -> SendResult {
        Err(SendError::not_supported())
    }

    /// Asks with buttons if a slash command may run.
    async fn send_slash_confirm(&self, _to: &Recipient, _request: &SlashConfirm) -> SendResult {
        Err(SendError::not_supported())
    }

    /// Asks the question of an agent. Without buttons, the choices are a list with numbers.
    async fn send_question(&self, to: &Recipient, question: &Question) -> SendResult {
        let notices = self.gateway().settings().notices;
        let mut lines = vec![notices.question(&question.text)];
        if !question.choices.is_empty() {
            let hint = if question.takes_many {
                &notices.many_choices
            } else {
                &notices.one_choice
            };
            let choices = question.choices.iter().zip(1..);
            lines.push(String::new());
            lines.extend(choices.map(|(choice, number)| notices.choice(number, choice)));
            lines.extend([String::new(), hint.clone()]);
            self.gateway().await_typed_answer(&question.id);
        }
        self.send(to, &lines.join("\n")).await
    }
}

/// An image with a web address, or with `file://` and a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub url: String,
    pub caption: String,
}

/// A question if a command may run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandApproval {
    pub request_id: Option<String>,
    pub session_key: String,
    pub command: String,
    /// Why ferrmes asks.
    pub reason: String,
    pub answers: Vec<ApprovalAnswer>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalAnswer {
    Once,
    Session,
    Always,
    Deny,
}

/// A question if a slash command may run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlashConfirm {
    pub id: String,
    pub session_key: String,
    pub title: String,
    pub text: String,
}

/// A question that an agent asks during its work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub id: String,
    pub session_key: String,
    pub text: String,
    /// The answers to choose from. Without them, the user writes a text.
    pub choices: Vec<String>,
    /// If the user can choose more than one.
    pub takes_many: bool,
}

/// What a chat app says about a chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatInfo {
    pub name: String,
    pub kind: ChatKind,
}

#[derive(Clone, Copy)]
enum Media {
    Image,
    Voice,
    Video,
    Document,
}

/// Sends a text in place of a file that the chat app cannot take. The text never has the path, because it says how the
/// folders of this computer are named.
async fn cannot_send<C: Channel + ?Sized>(
    channel: &C,
    to: &Recipient,
    media: Media,
    path: &str,
    file_name: Option<&str>,
    caption: Option<&str>,
) -> SendResult {
    let settings = channel.gateway().settings();
    let notices = settings.notices;
    let (method, kind, shown_kind) = match media {
        Media::Image => ("send_image_file", "image", &notices.image),
        Media::Voice => ("send_voice", "audio", &notices.audio),
        Media::Video => ("send_video", "video", &notices.video),
        Media::Document => ("send_document", "file", &notices.file),
    };
    let name = channel.platform().log_name();
    warn!(target: LOG, "[{name}] {method} fallback: native {kind} send unavailable for {path}");
    let notice = notices.media_failed(shown_kind, file_name);
    if settings.shows_warnings {
        return channel.send(to, &with_caption(caption, &notice)).await;
    }
    if let Some(caption) = caption.filter(|caption| !caption.is_empty()) {
        // The file is lost, also when its caption arrives.
        if let Err(error) = channel.send(to, caption).await
            && error.is_final
        {
            return Err(error);
        }
    }
    Err(SendError::new(notice))
}

fn with_caption(caption: Option<&str>, text: &str) -> String {
    match caption {
        Some(caption) if !caption.is_empty() => format!("{caption}\n{text}"),
        _ => text.to_owned(),
    }
}

fn is_animation(url: &str) -> bool {
    let path = url.split('?').next().unwrap_or_default();
    path.to_lowercase().ends_with(".gif")
}

#[cfg(test)]
mod tests {
    use tokio::time::Instant;

    use super::*;
    use crate::testing::ScriptedChannel;

    #[tokio::test(start_paused = true)]
    async fn many_images_go_out_one_after_another() {
        let channel = ScriptedChannel::new([Ok(Sent::default()), Ok(Sent::default())]);
        let image = |url: &str, caption: &str| Image {
            url: url.to_owned(),
            caption: caption.to_owned(),
        };
        let images = [
            image("https://a/gif.png?a.gif", ""),
            image("https://a/2.GIF?x=1", "two"),
        ];
        let start = Instant::now();
        let to = Recipient::chat("chat");
        channel
            .send_images(&to, &images, Duration::from_secs(3))
            .await
            .unwrap();
        assert_eq!(start.elapsed().as_secs(), 6);
        let sent = channel.sent.into_inner().unwrap().into_iter();
        let sent: Vec<_> = sent.map(|(_, text)| text).collect();
        assert_eq!(
            sent,
            [
                "https://a/gif.png?a.gif",
                "animation: two\nhttps://a/2.GIF?x=1"
            ]
        );
    }
}
