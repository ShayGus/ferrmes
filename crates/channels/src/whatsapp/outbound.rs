//! Serialization and timeout boundaries for all sends on one linked device.
use std::io;

use axum::http::StatusCode;
use serde_json::{Value, json};
use tokio::time::{sleep, timeout};

use super::{
    bridge::{Bridge, Error, Reply},
    format, media, s,
    settings::Mode,
    strings,
    transport::Payload,
};

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Null => Some(0.),
        Value::Bool(b) => Some(f64::from(*b)),
        Value::String(text) if text.trim().is_empty() => Some(0.),
        Value::String(text) => text.trim().parse().ok(),
        _ => value.as_f64(),
    }
    .filter(|n| n.is_finite())
}

fn field(value: &Value) -> Option<String> {
    match value {
        Value::Null | Value::Bool(false) => None,
        Value::String(s) => (!s.is_empty()).then(|| s.clone()),
        Value::Number(n) if n.as_f64() == Some(0.0) => None,
        _ => Some(value.to_string()),
    }
}

fn participants(request: &Value) -> Vec<String> {
    strings(&request["mentions"]).map(str::to_owned).collect()
}

impl Bridge {
    async fn dispatch(
        &self,
        chat: &str,
        payload: Payload,
        mentions: &[String],
        reply: &str,
        save: bool,
    ) -> Result<String, String> {
        let quoted = self.state().quote(reply);
        let limit = self.settings.delays.send_timeout;
        timeout(limit, async {
            let _turn = self.sending.lock().await;
            let track = !matches!(payload, Payload::Text { edit: Some(_), .. });
            let sent = self
                .transport
                .send(chat, payload, mentions, quoted.as_ref())
                .await?;
            let id = sent.id.clone();
            if track {
                self.state().track(sent, save);
            }
            Ok(id)
        })
        .await
        .unwrap_or_else(|_| {
            Err(format!(
                "sendMessage timed out after {}s",
                limit.as_secs_f64()
            ))
        })
    }

    pub(super) async fn text(&self, data: &Value, edit: bool) -> Reply {
        let chat = s(&data["chatId"]);
        let body = s(&data["message"]);
        if chat.is_empty() || body.is_empty() || edit && s(&data["messageId"]).is_empty() {
            return Err(Error::bad(if edit {
                "chatId, messageId, and message are required"
            } else {
                "chatId and message are required"
            }));
        }
        let text = match self.settings.mode {
            Mode::SelfChat => format!("{}{body}", self.settings.bridge_prefix),
            Mode::Bot => body.to_owned(),
        };
        let pieces = format::frames(&text, self.settings.max_units);
        let count = pieces.len();
        let mut ids = Vec::new();
        let mut mentions = participants(data);
        let mut reply = s(&data["replyTo"]);
        if edit {
            mentions.clear();
            reply = "";
        }
        for (index, part) in pieces.into_iter().enumerate() {
            let editing = edit && index == 0;
            let payload = Payload::Text {
                body: part,
                edit: editing.then(|| s(&data["messageId"]).to_owned()),
            };
            let id = self
                .dispatch(chat, payload, &mentions, reply, !edit)
                .await
                .map_err(Error::failed)?;
            if !editing && !id.is_empty() {
                ids.push(id);
            }
            mentions.clear();
            reply = "";
            if !editing && index + 1 < count {
                sleep(self.settings.delays.chunks).await;
            }
        }
        let mut result = json!({"success":true,"messageIds":ids});
        if !edit && let Some(id) = ids.last() {
            result["messageId"] = json!(id);
        }
        Ok(result)
    }

    pub(super) async fn media(&self, data: &Value) -> Reply {
        let chat = s(&data["chatId"]);
        let path = s(&data["filePath"]);
        if chat.is_empty() || path.is_empty() {
            return Err(Error::bad("chatId and filePath are required"));
        }
        let file = media::upload(data).await.map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                Error(StatusCode::NOT_FOUND, format!("File not found: {path}"))
            } else {
                Error::failed(error.to_string())
            }
        })?;
        let id = self
            .dispatch(chat, Payload::Media(file), &participants(data), "", true)
            .await
            .map_err(Error::failed)?;
        Ok(json!({"success":true,"messageId":id}))
    }

    pub(super) async fn location(&self, data: &Value) -> Reply {
        let chat = s(&data["chatId"]);
        if chat.is_empty() || data.get("latitude").is_none() || data.get("longitude").is_none() {
            return Err(Error::bad("chatId, latitude, and longitude are required"));
        }
        let (Some(latitude), Some(longitude)) =
            (number(&data["latitude"]), number(&data["longitude"]))
        else {
            return Err(Error::bad("latitude and longitude must be numbers"));
        };
        if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
            return Err(Error::bad("latitude/longitude out of range"));
        }
        let payload = Payload::Location {
            latitude,
            longitude,
            name: field(&data["name"]),
            address: field(&data["address"]),
        };
        let id = self
            .dispatch(chat, payload, &[], "", true)
            .await
            .map_err(Error::bad)?;
        Ok(json!({"success":true,"messageId":id}))
    }

    pub(super) async fn poll(&self, data: &Value) -> Reply {
        let chat = s(&data["chatId"]);
        let question = s(&data["question"]);
        if chat.is_empty() || question.is_empty() || !data["options"].is_array() {
            return Err(Error::bad("chatId, question, and options are required"));
        }
        let name = question.trim().to_owned();
        if name.is_empty() {
            return Err(Error::bad("question is required"));
        }
        let options: Vec<_> = data["options"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(field)
            .map(|option| option.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        if options.len() < 2 {
            return Err(Error::bad("at least two poll options are required"));
        }
        if options.len() > 12 {
            return Err(Error::bad("at most 12 poll options are supported"));
        }
        let count = number(&data["selectableCount"])
            .unwrap_or(1.)
            .trunc()
            .to_string()
            .parse::<u32>()
            .unwrap_or(1)
            .clamp(1, u32::try_from(options.len()).unwrap_or(12));
        let id = self
            .dispatch(
                chat,
                Payload::Poll {
                    name,
                    options,
                    count,
                },
                &[],
                "",
                true,
            )
            .await
            .map_err(Error::bad)?;
        Ok(json!({"success":true,"messageId":id}))
    }
}
