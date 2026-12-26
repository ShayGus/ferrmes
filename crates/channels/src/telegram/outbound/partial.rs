//! Telegram can accept the start of a split send before refusing a later
//! part. Only parts known to have stayed local are eligible for a retry.

use serde_json::{Value, json};

use super::{Api, LIMIT, Landed, Outbound, Recipient, SendError, SendResult, flood, markdown};

impl Landed {
    pub(super) fn partial(
        &self,
        mut error: SendError,
        remaining: &[String],
        rich: bool,
    ) -> SendError {
        let delivered = self.ids.len();
        let total = delivered + remaining.len();
        let mut raw = error
            .raw_response
            .take()
            .unwrap_or_else(|| Box::new(json!({})));
        let uncertain = raw["delivery_uncertain"] == true
            || !error.is_retryable && (rich || error.retry_after.is_none());
        let rich_edit = rich && self.editing;
        if !rich_edit && uncertain && remaining.len() > 1 {
            raw["unattempted_chunks"] = if rich {
                json!(markdown::chunks(
                    &markdown::format(&remaining[1..].join("\n\n")),
                    LIMIT
                ))
            } else {
                json!(remaining[1..])
            };
        }
        if delivered > 0 {
            raw["partial_overflow"] = json!(true);
            raw["delivered_chunks"] = json!(delivered);
            raw["total_chunks"] = json!(total);
            raw["last_message_id"] = json!(self.ids.last());
            raw["continuation_message_ids"] = json!(self.ids[1..]);
            if rich {
                error.ids = Some(Box::new(crate::DeliveryIds {
                    message_id: self.ids.last().cloned(),
                    continuation_message_ids: self.ids[1..].to_vec(),
                }));
            }
            if !rich_edit && !uncertain && !remaining.is_empty() {
                let key = if rich {
                    "undelivered_rich_parts"
                } else {
                    "undelivered_chunks"
                };
                raw[key] = json!(remaining);
                raw["delivered_message_ids"] = json!(self.ids);
            }
        }
        if raw.as_object().is_some_and(|map| !map.is_empty()) {
            error.raw_response = Some(raw);
        }
        error.after_parts(delivered, total)
    }
}

pub(super) fn prefix(
    mut error: SendError,
    content: &str,
    parts: &[String],
    count: usize,
    edit: bool,
) -> SendError {
    if count > 0
        && let Some(raw) = error.raw_response.as_deref_mut()
        && raw["delivered_chunks"] == count
    {
        let end = count + usize::from(edit && raw["delivery_uncertain"] == true);
        let prefix = parts[..end.min(parts.len())].join("\n\n");
        if content.starts_with(&prefix) {
            raw["delivered_prefix"] = json!(prefix);
        }
    }
    error
}

fn strings(raw: &Value, key: &str) -> Option<Vec<String>> {
    raw[key]
        .as_array()?
        .iter()
        .map(|v| v.as_str().map(str::to_owned))
        .collect()
}

impl Outbound {
    pub(super) async fn resume_legacy(
        &self,
        api: &Api,
        to: &Recipient,
        parts: &[String],
        landed: Landed,
    ) -> SendResult {
        let peer = self.traffic.chat(&to.chat_id);
        let _budget = peer.lock().await;
        if let Some(wait) = self.traffic.remaining(&to.chat_id).await {
            return Err(landed.partial(flood::refused(wait, false), parts, false));
        }
        self.legacy(api, to, parts, landed).await
    }

    pub(in crate::telegram) async fn resume(
        &self,
        api: &Api,
        to: &Recipient,
        error: &SendError,
    ) -> Option<SendResult> {
        let raw = error.raw_response.as_deref()?;
        let rich = raw["undelivered_rich_parts"].is_array();
        let parts = strings(raw, "undelivered_rich_parts")
            .or_else(|| strings(raw, "undelivered_chunks"))
            .or_else(|| strings(raw, "unattempted_chunks"))?;
        if parts.is_empty() {
            return None;
        }
        let mut landed = Landed {
            ids: strings(raw, "delivered_message_ids").unwrap_or_default(),
            ..Landed::default()
        };
        if !rich {
            return Some(self.resume_legacy(api, to, &parts, landed).await);
        }
        let peer = self.traffic.chat(&to.chat_id);
        let _budget = peer.lock().await;
        if let Some(wait) = self.traffic.remaining(&to.chat_id).await {
            return Some(Err(landed.partial(
                flood::refused(wait, false),
                &parts,
                rich,
            )));
        }

        match self
            .rich_parts_into(api, to, &parts, &mut landed, false)
            .await
        {
            Err(err) => Some(Err(err)),
            Ok(count) if count == parts.len() => Some(Ok(landed.rich_sent())),
            Ok(count) => {
                let body = parts[count..].join("\n\n");
                let chunks = markdown::chunks(&markdown::format(&body), LIMIT);
                Some(self.legacy(api, to, &chunks, landed).await)
            }
        }
    }
}

pub(super) fn edit_failure(
    mut error: SendError,
    sent: crate::Sent,
    initial: &str,
    remaining: &[String],
    prefix: &str,
) -> SendError {
    let delivered = 1 + sent.continuation_message_ids.len();
    let total = delivered + remaining.len();
    let mut raw = json!({
        "partial_overflow":true,
        "delivered_chunks":delivered,
        "total_chunks":total,
        "last_message_id":sent.message_id,
        "delivered_prefix":prefix,
        "continuation_message_ids":sent.continuation_message_ids,
    });
    if error.retry_after.is_some() {
        let body: Vec<_> = remaining
            .iter()
            .map(|text| markdown::edit_text(text))
            .collect();
        let ids: Vec<_> = std::iter::once(initial)
            .chain(sent.continuation_message_ids.iter().map(String::as_str))
            .collect();
        raw["undelivered_chunks"] = json!(body);
        raw["delivered_message_ids"] = json!(ids);
    }
    error.ids = Some(Box::new(crate::DeliveryIds {
        message_id: sent.message_id,
        continuation_message_ids: sent.continuation_message_ids,
    }));
    error.raw_response = Some(Box::new(raw));
    error.is_retryable = true;
    error.after_parts(delivered, total)
}

#[cfg(test)]
#[test]
fn hermes_lost_edit_receipt_protects_the_in_flight_part() {
    let parts = ["preview", "second", "uncertain", "last"].map(String::from);
    let landed = Landed {
        ids: vec!["9".into(), "10".into()],
        editing: true,
        ..Landed::default()
    };
    let error = SendError {
        raw_response: Some(Box::new(json!({"delivery_uncertain":true}))),
        ..SendError::new("deadline")
    };
    let error = prefix(
        landed.partial(error, &parts[2..], true),
        &parts.join("\n\n"),
        &parts,
        2,
        true,
    );
    let raw = error.raw_response.unwrap();
    assert_eq!(raw["delivered_prefix"], "preview\n\nsecond\n\nuncertain");
    assert!(raw.get("unattempted_chunks").is_none());
    assert_eq!(error.ids.unwrap().continuation_message_ids, ["10"]);
}
