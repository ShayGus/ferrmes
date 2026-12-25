//! Interim edits may collapse into a single preview. Final edits must either
//! deliver the complete answer or report exactly how many chunks landed.

use super::{
    Api, Error, Form, Kind, LIMIT, Landed, MARKDOWN, Outbound, Recipient, Route, SendError,
    SendResult, Sent, flood, markdown, sleep,
};
use crate::{TextUnit, split, telegram::api::normalized};

fn edit_error(error: Error) -> SendError {
    if let Kind::Flood(wait) = error.kind {
        return flood::refused(wait, true);
    }
    SendError {
        is_retryable: error.has(&[
            "connecterror",
            "connect error",
            "connection error",
            "networkerror",
            "network error",
            "timed out",
            "readtimeout",
            "writetimeout",
            "server disconnected",
            "temporarily unavailable",
            "temporary failure",
            "httpx",
        ]),
        ..SendError::new(error.text)
    }
}

fn preview(text: &str) -> String {
    split(text, LIMIT, TextUnit::Utf16)
        .into_iter()
        .next()
        .unwrap_or_default()
}

impl Outbound {
    pub async fn edit(
        &self,
        api: &Api,
        to: &Recipient,
        id: &str,
        text: &str,
        finalize: bool,
    ) -> SendResult {
        let chat = &to.chat_id;
        let peer = self.traffic.chat(chat);
        let mut budget = peer.lock().await;
        let over = text.encode_utf16().count() > LIMIT;
        if !finalize && !over && budget.busy() {
            return Ok(Sent {
                raw_response: Some(Box::new(serde_json::json!({"skipped":true}))),
                ..Sent::new(id)
            });
        }
        budget.reserve();
        if finalize || !over {
            budget.previews.remove(id);
        }
        if finalize
            && let Some(parts) = self.rich_parts(text)
            && let Some(answer) = self.edit_rich(api, to, id, &parts).await
        {
            return answer;
        }
        if finalize && over {
            return self.overflow(api, to, id, text).await;
        }
        let shortened;
        let content = if over {
            shortened = preview(text);
            if budget.previews.get(id) == Some(&shortened) {
                return Ok(Sent::new(id));
            }
            shortened.as_str()
        } else {
            text
        };
        let mut retried = false;
        loop {
            match self.replace(api, chat, id, content, finalize, false).await {
                Ok(()) => {
                    if finalize {
                        self.record(chat, id, &markdown::quotable(content, false))
                            .await;
                    }
                    if over {
                        budget.previews.insert(id.to_owned(), content.to_owned());
                    }
                    return Ok(Sent::new(id));
                }
                Err(error) if error.has(&["not modified"]) => return Ok(Sent::new(id)),
                Err(error) if error.has(&["message_too_long", "too long"]) => {
                    if finalize {
                        return self.overflow(api, to, id, content).await;
                    }
                    let short = preview(content);
                    if budget.previews.get(id) != Some(&short) {
                        self.edit_once(api, chat, id, &short, false)
                            .await
                            .map_err(edit_error)?;
                        budget.previews.insert(id.to_owned(), short);
                    }
                    return Ok(Sent::new(id));
                }
                Err(Error {
                    kind: Kind::Flood(wait),
                    ..
                }) if !retried && wait <= flood::INLINE => {
                    sleep(wait).await;
                    retried = true;
                }
                Err(error) => return Err(edit_error(error)),
            }
        }
    }

    async fn edit_once(
        &self,
        api: &Api,
        chat: &str,
        id: &str,
        text: &str,
        styled: bool,
    ) -> Result<(), Error> {
        let mut form = Form::new();
        form.set("text", text);
        form.set("chat_id", normalized(chat));
        form.set("message_id", id);
        self.options.previews(&mut form);
        if styled {
            form.set("parse_mode", MARKDOWN);
        }
        api.call("editMessageText", &form).await?;
        Ok(())
    }

    async fn replace(
        &self,
        api: &Api,
        chat: &str,
        id: &str,
        text: &str,
        finalize: bool,
        overflow: bool,
    ) -> Result<(), Error> {
        let formatted = if overflow {
            markdown::edit_text(text)
        } else {
            markdown::format(text)
        };
        match self.edit_once(api, chat, id, &formatted, true).await {
            Ok(()) => Ok(()),
            Err(err) if err.has(&["not modified"]) => Ok(()),
            Err(err) if matches!(err.kind, Kind::Flood(_)) => Err(err),
            Err(_) => {
                let plain;
                let fallback = if finalize {
                    plain = markdown::plain(text);
                    plain.as_str()
                } else {
                    text
                };
                self.edit_once(api, chat, id, fallback, false).await
            }
        }
    }

    async fn edit_rich(
        &self,
        api: &Api,
        to: &Recipient,
        id: &str,
        parts: &[String],
    ) -> Option<SendResult> {
        let (head, tail) = parts.split_first()?;
        let mut form = self.rich_form(&to.chat_id, head);
        form.set("message_id", id);
        match api.call("editMessageText", &form).await {
            Ok(_) => self.record(&to.chat_id, id, head).await,
            Err(error) if error.has(&["not modified"]) => (),
            Err(error) if self.rejected_rich(&error) => return None,
            Err(error) => return Some(Err(error.delivery(&to.chat_id))),
        }
        let mut sent = Sent::new(id);
        let mut target = to.clone();
        for (index, part) in tail.iter().enumerate() {
            target.reply_to = sent.message_id.clone();
            let mut landed = Landed::default();
            let one = std::slice::from_ref(part);
            match self.rich_parts_into(api, &target, one, &mut landed).await {
                Ok(0) => {
                    let legacy =
                        markdown::chunks(&markdown::format(&tail[index..].join("\n\n")), LIMIT);
                    let result = self.legacy(api, &target, &legacy, landed).await;
                    match result {
                        Ok(mut rest) => {
                            sent.continuation_message_ids.extend(rest.message_id.take());
                            sent.continuation_message_ids
                                .append(&mut rest.continuation_message_ids);
                            sent.message_id = sent.continuation_message_ids.last().cloned();
                            return Some(Ok(sent));
                        }
                        Err(err) => return Some(Err(err.after_parts(index + 1, parts.len()))),
                    }
                }
                Ok(_) => {
                    sent.message_id = landed.ids.last().cloned();
                    sent.continuation_message_ids.append(&mut landed.ids);
                }
                Err(err) => return Some(Err(err.after_parts(index + 1, parts.len()))),
            }
        }
        Some(Ok(sent))
    }

    async fn overflow(&self, api: &Api, to: &Recipient, id: &str, text: &str) -> SendResult {
        let chat = &to.chat_id;
        let (chunks, budget) = markdown::split_edit(text, LIMIT);
        let head = chunks.first().map_or(text, String::as_str);
        if let Err(error) = self.replace(api, chat, id, head, true, true).await
            && !error.has(&["not modified"])
        {
            return Err(SendError::new(error.text));
        }
        self.record(chat, id, &markdown::quotable(head, false))
            .await;
        let mut sent = Sent::new(id);
        let mut route = Route::media(to, &self.options)?;
        for (i, chunk) in chunks.iter().enumerate().skip(1) {
            route.anchor = sent
                .message_id
                .as_deref()
                .and_then(|value| value.parse().ok());
            match self.continuation(api, to, route, chunk).await {
                Ok(next) => {
                    self.record(chat, &next, &markdown::quotable(chunk, false))
                        .await;
                    sent.continuation_message_ids.push(next.clone());
                    sent.message_id = Some(next);
                }
                Err(error) => {
                    let prefix = markdown::delivered_prefix(text, budget, i);
                    return Err(super::partial::edit_failure(
                        error,
                        sent,
                        id,
                        &chunks[i..],
                        &prefix,
                    ));
                }
            }
        }
        Ok(sent)
    }

    async fn continuation(
        &self,
        api: &Api,
        to: &Recipient,
        mut route: Route,
        chunk: &str,
    ) -> Result<String, SendError> {
        let mut styled = true;
        let mut retried = false;
        loop {
            let text = if styled {
                markdown::edit_text(chunk)
            } else {
                markdown::plain(chunk)
            };
            match self.post(api, to, &text, route, styled).await {
                Ok(id) => return Ok(id),
                Err(Error {
                    kind: Kind::Flood(wait),
                    ..
                }) => return Err(flood::refused(wait, false)),
                Err(error) if route.anchor.is_some() && error.missing_anchor() => {
                    route.anchor = None;
                }
                Err(error)
                    if route.topic.is_some()
                        && error.topic_gone(&to.chat_id)
                        && super::super::api::is_private(&to.chat_id)
                        && !to
                            .telegram
                            .as_ref()
                            .is_some_and(|route| route.dm_topic_created_for_send) =>
                {
                    if retried {
                        self.prune(to, true);
                        route.clear_topic(&to.chat_id);
                    }
                    retried = true;
                }
                Err(_) if !styled => return Err(SendError::new("overflow_continuation_failed")),
                Err(_) => (),
            }
            styled = false;
        }
    }
}
