//! Rich messages: Telegram shows the Markdown of the agent itself, with tables, lists of tasks, formulas and
//! `<details>` (the rich part of `adapter.py`, and the sending in `rich_parts.py`).
//!
//! Only a text that needs one of these goes this way. A rich message that maybe is in the chat never goes out again
//! in the normal form.

use serde_json::{Map, Value, json};

use super::{
    Done,
    adapter::{Adapter, remember, settings},
    errors::{Problem, without_id},
    markdown::{rich_dollars, rich_signs, with_good_links},
    parts::{BETWEEN, fitting},
    rich::{with_line_breaks, with_plain_hashes},
    send::{Target, legacy, resume},
    sent::{Sent, failed, flooded, sent},
};
use crate::gateway::{
    access::app_text::DASHES,
    delivery::{caught, python_text::lines},
    pattern::{Pattern, group},
    python::is_space,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Dict, Tuple, is_true},
    },
};

static TASK: Pattern = Pattern::new(r"^\s*[-*]\s+\[[ xX]\]\s+", "m");
static DETAILS_LINE: Pattern =
    Pattern::new(r"^<details\b|^</details>|^<summary\b|^</summary>", "m");
static DETAILS: Pattern = Pattern::new(r"<details\b[^>]*>.*?</details>", "is");
static FORMULA: Pattern = Pattern::new(
    r"(\$\$.*?\$\$|\\\[.*?\\\]|\\\(.*?\\\)|\\(?:sum|frac|alpha|beta|gamma|delta|theta|lambda|mu|pi|sigma|int|prod|sqrt|lim|infty|begin\{(?:equation|align|matrix|cases)\}))",
    "is",
);
static ADDRESS: Pattern = Pattern::new(
    r"(?<![A-Z0-9.!#$%&'*+/=?^_`{|}~-])[A-Z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Z0-9](?:[A-Z0-9-]{0,61}[A-Z0-9])?(?:\.[A-Z0-9](?:[A-Z0-9-]{0,61}[A-Z0-9])?)+",
    "i",
);
static WAIT: Pattern = Pattern::new(r"retry\s+(?:in\s+)?(\d+)", "i");

/// Whether the normal form would lose a table, a list of tasks, `<details>` or a formula.
pub(super) fn needs_rich(text: &str) -> bool {
    lines(text)
        .iter()
        .any(|line| DASHES.fits_at(line, 0).is_some())
        || TASK.is_in(text)
        || DETAILS_LINE.is_in(text)
        || text.contains("$$")
}

/// Whether Telegram for computers would crash: a formula inside of `<details>`.
fn breaks_computers(text: &str) -> bool {
    text.contains('<')
        && DETAILS
            .all(text)
            .any(|block| group(&block, 0).is_some_and(|block| FORMULA.is_in(block)))
}

/// Whether the text has Chinese, Japanese or Korean letters. Telegram for computers draws them over each other.
fn has_wide_letters(text: &str) -> bool {
    text.chars().any(|letter| {
        matches!(
            letter,
            '\u{3040}'..='\u{30ff}'
                | '\u{3400}'..='\u{4dbf}'
                | '\u{4e00}'..='\u{9fff}'
                | '\u{ac00}'..='\u{d7af}'
                | '\u{f900}'..='\u{faff}'
                | '\u{20000}'..='\u{323af}'
        )
    })
}

/// The Markdown that goes to Telegram.
fn markdown(text: &str) -> String {
    let text = with_line_breaks(&with_plain_hashes(&rich_signs(text)));
    with_good_links(&rich_dollars(&text))
}

/// The rich message for a text. Telegram refuses some addresses for mail, so it must not look for them then.
fn message(text: &str, skips_detection: bool) -> Map<String, Value> {
    let mut message = Map::from_iter([("markdown".to_owned(), markdown(text).into())]);
    if skips_detection || ADDRESS.is_in(text) {
        message.insert("skip_entity_detection".to_owned(), true.into());
    }
    message
}

/// Whether the text has the size of one rich message.
pub(super) fn fits(text: &str, most: i64) -> bool {
    i64::try_from(markdown(text).chars().count()).is_ok_and(|size| size <= most)
}

fn is_blank(text: &str) -> bool {
    text.chars().all(is_space)
}

impl Adapter<'_> {
    fn rich_most(&self) -> i64 {
        self.setting("RICH_MESSAGE_MAX_CHARS").unwrap_or(32_768)
    }

    /// Whether the person wants rich messages, and Telegram did not refuse them until now.
    fn may_be_rich(&self) -> bool {
        self.is("_rich_messages_enabled", true) && !self.is("_rich_send_disabled", false)
    }

    /// Whether all apps show the text well as a rich message, and the bot can send one.
    async fn is_good(&self, text: &str, has_limit: bool) -> Done<bool> {
        let is_shown_well = !is_blank(text)
            && !breaks_computers(text)
            && (self.is("_allow_cjk_rich_messages", false) || !has_wide_letters(text))
            && (!has_limit || fits(text, self.rich_most()));
        Ok(is_shown_well && self.bot_has_rich().await?)
    }

    async fn all_good(&self, parts: &[String]) -> Done<bool> {
        for part in parts {
            if !self.is_good(part, false).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    async fn takes_rich(&self, text: &str) -> Done<bool> {
        Ok(self.may_be_rich()
            && !is_blank(text)
            && needs_rich(text)
            && self.is_good(text, true).await?)
    }

    /// The same for a new message. A message that changes later stays in the normal form.
    async fn sends_rich(&self, text: &str, target: &Target<'_>) -> Done<bool> {
        Ok(!target.place.is("expect_edits") && self.takes_rich(text).await?)
    }

    fn may_have_parts(&self, text: &str) -> bool {
        needs_rich(text) && self.may_be_rich()
    }

    /// The parts of a text that only its size keeps from being one rich message.
    async fn rich_parts(&self, text: &str) -> Done<Option<Vec<String>>> {
        if !self.may_have_parts(text) {
            return Ok(None);
        }
        let parts = fitting(text, self.rich_most());
        Ok(match parts {
            Some(parts) if self.all_good(&parts).await? => Some(parts),
            _ => None,
        })
    }

    fn rich_request(&self, target: &Target<'_>, text: &str) -> Map<String, Value> {
        let mut request = Map::from_iter([
            ("chat_id".to_owned(), target.chat.clone()),
            ("rich_message".to_owned(), message(text, false).into()),
        ]);
        if self.is("_disable_link_previews", false) {
            request.insert(
                "link_preview_options".to_owned(),
                json!({"is_disabled": true}),
            );
        }
        request
    }

    /// Asks Telegram with a method that the library does not know.
    async fn ask_rich(&self, method: &str, request: Map<String, Value>) -> Done<Option<Live<'_>>> {
        let named = Map::from_iter([("api_kwargs".to_owned(), request.into())]);
        self.ask_telegram("do_api_request", &[method], named).await
    }

    /// Whether Telegram refused the rich form, so that the normal form can go out. When it has no rich messages at
    /// all, no later message tries it.
    async fn is_refused(&self, problem: &Problem<'_>, what: &str, other: &str) -> Done<bool> {
        if !problem.may_go_as_text().await? {
            return Ok(false);
        }
        self.leave_rich(problem).await?;
        let (app, shown) = (self.name(), problem.safe_text().await);
        tracing::debug!("[{app}] {what} rejected ({shown}) — falling back to {other}");
        Ok(true)
    }

    async fn leave_rich(&self, problem: &Problem<'_>) -> Done<()> {
        if problem.is_without_rich().await? {
            self.it.set("_rich_send_disabled", true).await?;
        }
        Ok(())
    }

    /// The result for a rich message that maybe is in the chat.
    async fn unclear(&self, problem: &Problem<'_>, what: &str, wait: Value) -> Done<Sent> {
        let (app, shown) = (self.name(), problem.safe_text().await);
        tracing::warn!("[{app}] {what} transient failure (no legacy resend): {shown}");
        let mut result = problem.rich_result().await?;
        result.fields.retry_after = wait;
        Ok(result)
    }

    /// Sends one rich message. `None` means that the normal form must go out.
    pub(super) async fn send_rich(
        &self,
        target: &Target<'_>,
        text: &str,
        reply_to: &Value,
    ) -> Done<Option<Sent>> {
        let mode = self.reply_mode();
        let single = target
            .place
            .single(target.thread.as_deref(), reply_to, &mode)?;
        let Some((reply_to, topic)) = single else {
            return Ok(None);
        };
        let mut request = self.rich_request(target, text);
        request.extend(topic.into_iter().filter(|(_, value)| !value.is_null()));
        request.extend(self.sound(target.place));
        if let Some(reply_to) = reply_to {
            // Telegram does not know `reply_to_message_id` here, and says nothing about it.
            request.insert(
                "reply_parameters".to_owned(),
                json!({"message_id": reply_to}),
            );
        }
        let answer = match caught(self.ask_rich("sendRichMessage", request).await)? {
            Ok(answer) => answer,
            Err(error) => {
                let problem = Problem::new(&self.it, error).await?;
                if self
                    .is_refused(&problem, "sendRichMessage", "MarkdownV2")
                    .await?
                {
                    return Ok(None);
                }
                let mut wait = problem.field("retry_after").await?;
                if wait.is_null() {
                    let told = WAIT.first_from(&problem.text, 0);
                    let told = told
                        .as_ref()
                        .and_then(|told| group(told, 1)?.parse::<f64>().ok());
                    wait = told.map_or(Value::Null, Value::from);
                }
                return self
                    .unclear(&problem, "sendRichMessage", wait)
                    .await
                    .map(Some);
            }
        };
        let id = match answer {
            Some(answer) => rich_id(&answer).await?,
            None => Value::Null,
        };
        if id.is_null() {
            return Ok(Some(without_id(
                &self.name(),
                &target.text,
                "sendRichMessage",
            )));
        }
        let id = self.shown(&id).await?;
        self.remember(&target.text, &id, text).await?;
        Ok(Some(sent(id)))
    }

    /// Changes a message to a rich one. `None` means that the normal form must go out.
    async fn edit_rich(&self, target: &Target<'_>, id: &Value, text: &str) -> Done<Option<Sent>> {
        let number: i64 = self.it.function("builtins:int", [id]).await?;
        let mut request = self.rich_request(target, text);
        request.insert("message_id".to_owned(), number.into());
        let Err(error) = caught(self.ask_rich("editMessageText", request).await)? else {
            self.remember(&target.text, &self.shown(id).await?, text)
                .await?;
            return Ok(Some(sent(id.clone())));
        };
        let problem = Problem::new(&self.it, error).await?;
        if problem.is_not_modified() {
            self.leave_rich(&problem).await?;
            return Ok(Some(sent(id.clone())));
        }
        if self
            .is_refused(&problem, "rich editMessageText", "MarkdownV2 edit")
            .await?
        {
            return Ok(None);
        }
        self.unclear(&problem, "rich editMessageText", Value::Null)
            .await
            .map(Some)
    }

    /// Sends the parts after the ones in `done`. `None` means that nothing is in the chat and the normal form must
    /// go out.
    async fn send_parts(
        &self,
        target: &Target<'_>,
        parts: &[String],
        done: &mut Vec<Sent>,
        reply_to: &Value,
        total: usize,
        whole: Option<&str>,
    ) -> Done<Option<Sent>> {
        for (index, part) in parts.iter().enumerate() {
            let reply_to = if done.is_empty() {
                reply_to
            } else {
                &Value::Null
            };
            let Some(mut result) = self.send_rich(target, part, reply_to).await? else {
                return if done.is_empty() {
                    Ok(None)
                } else {
                    self.send_rest(target, &parts[index..], done, whole)
                        .await
                        .map(Some)
                };
            };
            if result.fields.success {
                done.push(result);
                continue;
            }
            let is_unclear = is_true(result.detail("delivery_uncertain"));
            if is_unclear && index + 1 < parts.len() {
                let rest = legacy(self, &parts[index + 1..].join(BETWEEN)).await?;
                result.add([("unattempted_chunks", json!(Tuple { items: rest }))]);
            }
            return Ok(Some(if done.is_empty() {
                result
            } else {
                stopped(result, done, total, &parts[index..])
            }));
        }
        tracing::info!("Telegram: delivered an oversized rich message in {total} parts");
        let first = done
            .first()
            .map_or(Value::Null, |first| first.fields.message_id.clone());
        Ok(Some(
            sent(first).with_raw(json!({"message_ids": ids(done)})),
        ))
    }

    /// Sends the parts that Telegram refused in the normal form, after the ones in `done`.
    async fn send_rest(
        &self,
        target: &Target<'_>,
        rest: &[String],
        done: &[Sent],
        whole: Option<&str>,
    ) -> Done<Sent> {
        let count = done.len();
        tracing::warn!(
            "Telegram: a rich part was refused after {count} part(s) landed; sending the rest as MarkdownV2"
        );
        let mut delivered = Vec::new();
        for id in ids(done) {
            delivered.push(self.shown(&id).await?);
        }
        let rest_count = rest.len();
        let rest = legacy(self, &rest.join(BETWEEN)).await?;
        if let Some(whole) = whole {
            // With this rest, the answer can have too many messages. Then it goes out as a file.
            let as_file: Value = self
                .it
                .other("gateway.platforms.helpers:hand_off_split")
                .call_named(
                    "",
                    (
                        &self.it,
                        target.given,
                        whole,
                        rest.len(),
                        Tuple { items: &delivered },
                    ),
                    json!({"metadata": target.place}),
                )
                .await?;
            if is_true(&as_file) {
                return serde_json::from_value(as_file).map_err(|_| for_python());
            }
        }
        let open = failed(Value::Null).with_raw(json!({
            "undelivered_chunks": Tuple { items: rest },
            "delivered_message_ids": Tuple { items: delivered },
        }));
        let result = Box::pin(resume(self, target, &open, &Value::Null)).await?;
        Ok(result.unwrap_or_else(|| {
            stopped(
                failed("rich_parts_unavailable"),
                done,
                count + rest_count,
                &[],
            )
        }))
    }

    /// Sends a text as one rich message or as many. `None` means that the normal form must go out.
    pub(super) async fn send_as_rich(
        &self,
        target: &Target<'_>,
        text: &str,
        reply_to: &Value,
    ) -> Done<Option<Sent>> {
        if self.sends_rich(text, target).await? {
            return self.send_rich(target, text, reply_to).await;
        }
        if target.place.is("expect_edits") {
            return Ok(None);
        }
        let Some(parts) = self.rich_parts(text).await? else {
            return Ok(None);
        };
        let reply_to = target
            .place
            .split_reply(self, reply_to.clone(), parts.len())?;
        let mut done = Vec::new();
        let total = parts.len();
        let result = self
            .send_parts(target, &parts, &mut done, &reply_to, total, Some(text))
            .await?;
        Ok(result.map(|result| {
            if result.fields.success || done.is_empty() {
                result
            } else {
                with_shown_start(result, text, &parts, done.len())
            }
        }))
    }

    /// Sends the parts that did not leave the last time.
    pub(super) async fn resume_rich(&self, target: &Target<'_>, result: &Sent) -> Done<Sent> {
        let rest: Vec<String> = result
            .details("undelivered_rich_parts")
            .into_iter()
            .map(|part| part.as_str().map(str::to_owned).ok_or_else(for_python))
            .collect::<Done<_>>()?;
        let mut done = Vec::new();
        for id in result.details("delivered_message_ids") {
            done.push(sent(self.shown(&id).await?));
        }
        let total = done.len() + rest.len();
        let work = async {
            if let Some(wait) = self.pause(target).await? {
                return Ok(stopped(flooded(&wait.into()), &done, total, &rest));
            }
            let sent = self
                .send_parts(target, &rest, &mut done, &Value::Null, total, None)
                .await?;
            Ok(sent.unwrap_or_else(|| failed("rich_parts_empty")))
        };
        self.it
            .within("_chat_send_lock", [target.given], work)
            .await
    }

    /// The last form of a message that grew while the agent wrote. The first part takes the place of the message,
    /// and each other part answers the one before it.
    pub(super) async fn edit_as_rich(
        &self,
        target: &Target<'_>,
        id: &Value,
        text: &str,
    ) -> Done<Option<Sent>> {
        if self.takes_rich(text).await? {
            return self.edit_rich(target, id, text).await;
        }
        let Some(parts) = self.rich_parts(text).await? else {
            return Ok(None);
        };
        let first = self.edit_rich(target, id, &parts[0]).await?;
        if !first.as_ref().is_some_and(|first| first.fields.success) {
            return Ok(first);
        }
        let mut done = vec![sent(self.shown(id).await?)];
        for part in &parts[1..] {
            let before = done
                .last()
                .map_or(Value::Null, |last| last.fields.message_id.clone());
            let Some(result) = self.send_rich(target, part, &before).await? else {
                let rest = &parts[done.len()..];
                let tail = self.send_rest(target, rest, &done, None).await?;
                if !tail.fields.success {
                    let shown = parts[..done.len()].join(BETWEEN);
                    let is_exact = *tail.detail("delivered_chunks") == done.len();
                    let mut tail = tail;
                    if is_exact && text.starts_with(&shown) {
                        tail.add([("delivered_prefix", shown.into())]);
                    }
                    return Ok(Some(tail));
                }
                let mut ids = Vec::new();
                for id in tail.details("message_ids") {
                    ids.push(self.shown(&id).await?);
                }
                let last = ids.last().cloned().unwrap_or_default();
                let raw = json!({"message_ids": ids});
                return Ok(Some(sent(last).with_more_ids(&ids[1..]).with_raw(raw)));
            };
            if result.fields.success && !result.fields.message_id.is_null() {
                done.push(result);
                continue;
            }
            let result = if result.fields.success {
                failed("rich_part_missing_message_id")
            } else {
                result
            };
            let mut result = stopped(result, &done, parts.len(), &[]);
            // A part without an answer counts as shown, and only the ones after it go out again.
            let is_unclear = is_true(result.detail("delivery_uncertain"));
            let shown = parts[..done.len() + usize::from(is_unclear)].join(BETWEEN);
            if text.starts_with(&shown) {
                result.add([("delivered_prefix", shown.into())]);
            }
            return Ok(Some(result));
        }
        let mut all = Vec::new();
        for id in done.iter().map(|sent| &sent.fields.message_id) {
            all.push(self.shown(id).await?);
        }
        let last = done
            .last()
            .map_or(Value::Null, |last| last.fields.message_id.clone());
        let raw = json!({"message_ids": all});
        Ok(Some(sent(last).with_more_ids(&all[1..]).with_raw(raw)))
    }

    fn drafts_rich(&self) -> bool {
        self.may_be_rich()
            && self.is("_rich_drafts_enabled", false)
            && !self.is("_rich_draft_disabled", false)
    }

    /// Shows a rich draft. `false` means that the normal draft must go out.
    pub(super) async fn draft_rich(
        &self,
        target: &Target<'_>,
        draft: &Value,
        text: &str,
    ) -> Done<bool> {
        let mut request = Map::from_iter([
            ("chat_id".to_owned(), target.chat.clone()),
            ("draft_id".to_owned(), draft.clone()),
            ("rich_message".to_owned(), message(text, false).into()),
        ]);
        request.extend(target.place.draft(&self.reply_mode())?);
        let error = match caught(self.ask_rich("sendRichMessageDraft", request).await)? {
            Ok(Some(answer)) => return answer.is_true().await,
            Ok(None) => return Ok(false),
            Err(error) => error,
        };
        let problem = Problem::new(&self.it, error).await?;
        if self.note_flood(target, &problem).await? {
            return Ok(false);
        }
        let app = self.name();
        let shown = problem.safe_text().await;
        if problem.is_without_rich().await? {
            self.it.set("_rich_draft_disabled", true).await?;
            tracing::debug!(
                "[{app}] sendRichMessageDraft unsupported ({shown}) — using legacy drafts"
            );
        } else {
            tracing::debug!(
                "[{app}] sendRichMessageDraft transient failure ({shown}) — legacy draft this frame"
            );
        }
        Ok(false)
    }

    pub(super) async fn wants_rich_draft(&self, text: &str) -> Done<bool> {
        Ok(self.drafts_rich() && self.is_good(text, true).await?)
    }
}

/// The number of the message in the answer to a rich message. It is an object of the library, or a dictionary.
async fn rich_id(answer: &Live<'_>) -> Done<Value> {
    let Ok(Dict(fields)) = answer.field::<Dict>("").await else {
        return Ok(answer.known_field("message_id").await?.unwrap_or_default());
    };
    let id = fields.get("message_id").filter(|id| !id.is_null());
    let id = id.or_else(|| fields.get("result")?.get("message_id"));
    Ok(id.cloned().unwrap_or_default())
}

/// The numbers of the messages.
fn ids(done: &[Sent]) -> Vec<Value> {
    let ids = done.iter().map(|sent| &sent.fields.message_id);
    ids.filter(|id| !id.is_null()).cloned().collect()
}

/// The result when some parts are in the chat and one failed. The sender must not send the shown parts again.
/// `rest` has the parts that a later send can take.
fn stopped(mut result: Sent, done: &[Sent], total: usize, rest: &[String]) -> Sent {
    let ids: Vec<String> = ids(done)
        .iter()
        .map(crate::gateway::python::str_of)
        .collect();
    let more = ids.get(1..).unwrap_or_default();
    result.add([
        ("partial_overflow", true.into()),
        ("delivered_chunks", done.len().into()),
        ("total_chunks", total.into()),
        ("last_message_id", ids.last().cloned().into()),
        ("continuation_message_ids", json!(Tuple { items: more })),
    ]);
    if !rest.is_empty() && result.fields.retryable && !is_true(result.detail("delivery_uncertain"))
    {
        result.add([
            ("undelivered_rich_parts", json!(Tuple { items: rest })),
            ("delivered_message_ids", json!(Tuple { items: &ids })),
        ]);
    }
    if let Some(last) = ids.last() {
        result.fields.message_id = last.as_str().into();
    }
    result.with_more_ids(more)
}

/// Says which start of the text is in the chat, so that only the text after it goes out again.
fn with_shown_start(mut result: Sent, text: &str, parts: &[String], done: usize) -> Sent {
    let shown = parts[..done].join(BETWEEN);
    let is_exact =
        is_true(result.detail("partial_overflow")) && *result.detail("delivered_chunks") == done;
    if is_exact && text.starts_with(&shown) {
        result.add([("delivered_prefix", shown.into())]);
    }
    result
}

/// How many rich messages a text needs, or `None` for the normal form.
pub(super) async fn count(
    adapter: &Adapter<'_>,
    target: &Target<'_>,
    text: &str,
) -> Done<Option<usize>> {
    if adapter.sends_rich(text, target).await? {
        return Ok(Some(1));
    }
    if target.place.is("expect_edits") {
        return Ok(None);
    }
    Ok(adapter.rich_parts(text).await?.map(|parts| parts.len()))
}

/// The names of the functions of the class.
macro_rules! method {
    ($name:literal) => {
        concat!("plugins.platforms.telegram.adapter:TelegramAdapter.", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    plain!(
        method!("_content_fits_rich_limits"),
        &["RICH_MESSAGE_MAX_CHARS"],
        |call, content: String| fits(&content, call.need("RICH_MESSAGE_MAX_CHARS")?)
    ),
    plain!(
        method!("_has_telegram_desktop_details_math_crash_shape"),
        &[],
        |call, content: Option<String>| content.is_some_and(|text| breaks_computers(&text))
    ),
    plain!(
        method!("_has_telegram_desktop_cjk_rich_garble_shape"),
        &[],
        |call, content: Option<String>| content.is_some_and(|text| has_wide_letters(&text))
    ),
    plain!(method!("_needs_rich_rendering"), &[], |call,
                                                   content: Option<
        String,
    >| content
        .is_some_and(|text| needs_rich(&text))),
    plain!(method!("_rich_delivery_enabled"), settings!(""), |call| {
        Adapter::of(call).is("_rich_messages_enabled", true)
    }),
    flow!(method!("_bot_supports_rich"), |call| async {
        Adapter::of(call).bot_has_rich().await
    }),
    flow!(
        method!("_rich_content_ok"),
        settings!(""),
        |call, content: Option<String>, check_size: bool| async {
            Adapter::of(call)
                .is_good(&content.unwrap_or_default(), check_size)
                .await
        }
    ),
    flow!(
        method!("_rich_eligible"),
        settings!(""),
        |call, content: Option<String>| async {
            Adapter::of(call)
                .takes_rich(&content.unwrap_or_default())
                .await
        }
    ),
    flow!(
        method!("_should_attempt_rich"),
        settings!(""),
        |call, content: Option<String>, metadata: Option<Dict>| async {
            let target = Target::nowhere(metadata.as_ref());
            Adapter::of(call)
                .sends_rich(&content.unwrap_or_default(), &target)
                .await
        }
    ),
    flow!(
        method!("prefers_fresh_final_streaming"),
        settings!(""),
        |call, content: Option<String>, metadata: Option<Dict>| async {
            let place = Target::nowhere(metadata.as_ref()).place;
            let topic = place
                .channel_topic()?
                .is_some_and(|topic| !topic.is_empty());
            let is_topic = place.is_own_topic() || topic;
            Ok(is_topic
                && Adapter::of(call)
                    .takes_rich(&content.unwrap_or_default())
                    .await?)
        }
    ),
    flow!(
        method!("_rich_transport_available"),
        settings!(""),
        |call| async {
            let adapter = Adapter::of(call);
            Ok(adapter.may_be_rich() && adapter.bot_has_rich().await?)
        }
    ),
    flow!(
        method!("streaming_overflow_limit"),
        settings!(""),
        |call| async {
            let adapter = Adapter::of(call);
            let can = adapter.may_be_rich() && adapter.bot_has_rich().await?;
            Ok(can.then(|| adapter.rich_most()))
        }
    ),
    plain!(
        method!("_rich_message_payload"),
        &[],
        |call, content: String, skip_entity_detection: bool| {
            message(&content, skip_entity_detection)
        }
    ),
    plain!(
        method!("_rich_payload_base"),
        settings!(""),
        |call, chat_id: Value, content: String| {
            let target = Target::new(&chat_id, None).ok()?;
            Adapter::of(call).rich_request(&target, &content)
        }
    ),
    flow!(
        method!("_rich_rejected"),
        settings!(""),
        |call, exc: HermesError, what: String, fallback: String| async {
            let adapter = Adapter::of(call);
            let problem = Problem::new(&adapter.it, exc).await?;
            adapter.is_refused(&problem, &what, &fallback).await
        }
    ),
    flow!(
        method!("_rich_transient_result"),
        settings!(""),
        |call, exc: HermesError, what: String, retry_after: Value| async {
            let adapter = Adapter::of(call);
            let problem = Problem::new(&adapter.it, exc).await?;
            adapter.unclear(&problem, &what, retry_after).await
        }
    ),
    plain!(
        method!("_send_retry_is_final"),
        &[],
        |call, result: Sent| { is_true(result.detail("delivery_uncertain")) }
    ),
    flow!(
        method!("_record_sent_text"),
        |call, chat_id: Value, message_id: Value, content: String| async {
            let near = Live::argument(call, "content");
            let chat: String = near.function("builtins:str", [&chat_id]).await?;
            let id: String = near.function("builtins:str", [&message_id]).await?;
            remember(&near, &chat, &id, &content).await
        }
    ),
    flow!(
        method!("_try_send_rich"),
        settings!(""),
        |call, chat_id: Value, content: String, reply_to: Value, metadata: Option<Dict>| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            Adapter::of(call)
                .send_rich(&target, &content, &reply_to)
                .await
        }
    ),
    flow!(
        method!("_try_edit_rich"),
        settings!(""),
        |call, chat_id: Value, message_id: Value, content: String, metadata: Option<Dict>| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            Adapter::of(call)
                .edit_rich(&target, &message_id, &content)
                .await
        }
    ),
    flow!(
        method!("_should_attempt_rich_draft"),
        settings!(""),
        |call, content: String| async { Adapter::of(call).wants_rich_draft(&content).await }
    ),
    flow!(
        method!("_try_send_rich_draft"),
        settings!(""),
        |call, chat_id: Value, draft_id: Value, content: String, metadata: Option<Dict>| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            Adapter::of(call)
                .draft_rich(&target, &draft_id, &content)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.rich_parts:rich_part_count",
        settings!(".adapter."),
        |call, content: String, metadata: Option<Dict>| async {
            let adapter = Adapter::given(call).with_own_rich()?;
            count(&adapter, &Target::nowhere(metadata.as_ref()), &content).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.rich_parts:send_rich_parts",
        settings!(".adapter."),
        |call, chat_id: Value, content: String, reply_to: Value, metadata: Option<Dict>| async {
            let adapter = Adapter::given(call).with_own_rich()?;
            let target = Target::new(&chat_id, metadata.as_ref())?;
            adapter.send_as_rich(&target, &content, &reply_to).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.rich_parts:resume_rich_parts",
        settings!(".adapter."),
        |call, chat_id: Value, result: Sent, metadata: Option<Dict>| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            Adapter::given(call).resume_rich(&target, &result).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.rich_parts:edit_rich_parts",
        settings!(".adapter."),
        |call, chat_id: Value, message_id: Value, content: String, metadata: Option<Dict>| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            Adapter::given(call)
                .edit_as_rich(&target, &message_id, &content)
                .await
        }
    ),
];
