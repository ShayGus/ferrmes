//! The messages of a saved chat over HTTP: a page of them, or one whole message.

use serde_json::{Map, Value, json};

use super::{
    options::as_bool,
    reply::refused,
    sessions::{each, existing, store},
};
use crate::gateway::{
    profiles::http::{Halt, Made, finish, is_a, or_python, text_of},
    python::integer,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Member, Object},
    },
};

const PLACE: &str = ".request.match_info";
const QUERY: &str = ".request.query";
/// The most messages of a page.
const PAGE: i64 = 500;
/// The most signs of a tool answer in a list.
const PREVIEW: i64 = 65536;

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_session_messages",
        &[PLACE, QUERY],
        |call| Box::pin(async move { finish(page(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._handle_session_message",
        &[PLACE],
        |call| Box::pin(async move { finish(message(&call).await) }),
    ),
];

fn wrong_page(text: &str) -> Halt {
    let code = json!({"code": "invalid_pagination"});
    Halt::Done(Box::new(refused(400, text, code).into()))
}

/// The number of a text. A number that is too large for Rust is the largest one, and another text is `None`.
fn number(text: &str) -> Option<i64> {
    let is_digit = |sign: char| sign.is_ascii_digit() || sign == '_';
    let is_large = || text.len() > 18 && text.chars().all(is_digit);
    integer(text).or_else(|| is_large().then_some(i64::MAX))
}

/// The page that the client wants.
#[derive(Debug)]
struct Page<'a> {
    order: Option<&'a str>,
    start: i64,
    most: Option<i64>,
    preview: Option<i64>,
    is_whole: bool,
    before: Option<&'a str>,
}

impl<'a> Page<'a> {
    /// The error is a text for the client.
    /// `gateway.platforms.api_server_store:_parse_api_before_cursor` of Hermes.
    fn read(query: &'a Map<String, Value>) -> Result<Self, &'static str> {
        let get = |name| query.get(name).and_then(Value::as_str);
        let order = get("order");
        if order.is_some_and(|order| order != "oldest" && order != "latest") {
            return Err("order must be one of: oldest, latest");
        }
        let start = get("offset").map_or(Some(0), number);
        let most = get("limit").map_or(Some(None), |most| number(most).map(Some));
        let (Some(start @ 0..), Some(most @ (None | Some(0..)))) = (start, most) else {
            return Err("limit and offset must be non-negative integers");
        };
        let preview = get("tool_preview_chars").filter(|text| !text.is_empty());
        let preview = preview.map(|text| number(text).unwrap_or_default());
        if preview.is_some_and(|preview| !(1..=PREVIEW).contains(&preview)) {
            return Err("tool_preview_chars must be an integer between 1 and 65536");
        }
        let before = get("before_cursor");
        if before.is_some() && order == Some("oldest") {
            return Err("before_cursor is incompatible with order=oldest");
        }
        if before.is_some() && start > 0 {
            return Err("before_cursor is incompatible with offset");
        }
        let is_whole = as_bool(query.get("include_compacted").unwrap_or_default(), false);
        Ok(Self {
            order,
            start,
            most,
            preview,
            is_whole,
            before,
        })
    }

    /// Whether the newest messages come first in the search, which is so without a wish of the client.
    fn is_latest(&self) -> bool {
        let has_no_wish = self.order.is_none() && self.most.is_none();
        self.order == Some("latest") || self.before.is_some() || has_no_wish
    }
}

/// The chat that goes on after this one, and the storage. A long chat goes on in a new one.
async fn newest<'a>(call: &'a Call, id: &str) -> Result<(String, Live<'a>), Halt> {
    // The chat is there, so there is a storage too.
    let store = or_python(store(call).await?)?;
    let find = "aio.lineage.resolve_resume_target";
    let id = store.call(find, json!([id])).await?;
    Ok((id, store))
}

/// Messages as a client sees them.
fn shown(rows: &Value) -> Value {
    let show = Object::argument("self._message_response");
    let rows = json!([show, each("as_wire_row", rows)]);
    json!(Made::by("builtins:map", rows, json!({})))
}

/// The answer for a mistake in the place where the page starts.
async fn wrong_place(call: &Call, error: HermesError) -> Halt {
    if is_a(call, &error, Object::name("builtins:ValueError")).await {
        wrong_page(&text_of(call, &error).await)
    } else {
        error.into()
    }
}

/// `gateway.platforms.api_server_store:read_session_messages_response` of Hermes.
async fn page(call: &Call) -> Result<Answer, Halt> {
    let (id, _) = existing(call).await?;
    let (id, store) = newest(call, &id).await?;
    let query: Map<String, Value> = or_python(call.need(QUERY))?;
    let page = Page::read(&query).map_err(wrong_page)?;
    let view = if page.is_whole { "display" } else { "active" };
    let mut before = None;
    if let Some(text) = page.before {
        let read = Live::name(call, "persistence.conversation.messages:TranscriptCursor");
        let place = read.make("decode", json!([text])).await;
        let place = match place {
            Ok(place) => or_python(place)?,
            Err(error) => return Err(wrong_place(call, error).await),
        };
        if place.field::<Member<String>>("view").await?.value != view {
            return Err(wrong_page(
                "before_cursor view does not match include_compacted",
            ));
        }
        before = Some(place);
    }
    let most = page.most.unwrap_or(PAGE).min(PAGE);
    let view = Made::by(
        "persistence.conversation.messages:TranscriptView",
        [view],
        json!({}),
    );
    let read = Made::by(
        "persistence.conversation.messages:TranscriptRead",
        json!([]),
        json!({
            "view": view, "limit": most, "offset": page.start, "latest": page.is_latest(), "before_cursor": before,
            "include_lineage": true, "tool_preview_chars": page.preview,
        }),
    );
    let read = store.make("aio.messages.read_transcript_page", json!([id, read]));
    let found = match read.await {
        Ok(found) => or_python(found)?,
        Err(error) => return Err(wrong_place(call, error).await),
    };
    let rows = or_python(found.child("rows").await?)?;
    let order = if page.is_latest() { "latest" } else { "oldest" };
    let mut place = json!({
        "limit": most, "offset": page.start, "order": page.order.unwrap_or(order), "returned": rows.length().await?,
    });
    if page.is_latest() {
        place["has_more"] = found.field("has_more").await?;
        place["next_cursor"] = match found.child("next_cursor").await? {
            Some(next) => next.call("encode", json!([])).await?,
            None => Value::Null,
        };
    }
    let rows = Made::by("builtins:list", [shown(&json!(rows))], json!({}));
    let body = json!({"object": "list", "session_id": id, "data": rows, "pagination": place});
    Ok(json!(Made::by("aiohttp.web:json_response", [body], json!({}))).into())
}

/// `gateway.platforms.api_server_store:read_session_single_message_response` of Hermes.
async fn message(call: &Call) -> Result<Answer, Halt> {
    let not_there = || {
        let code = json!({"code": "message_not_found"});
        Halt::Done(Box::new(refused(404, "Message not found", code).into()))
    };
    let place: Map<String, Value> = or_python(call.need(PLACE))?;
    let number = place.get("message_id").and_then(Value::as_str);
    let number = number.and_then(number_of).ok_or_else(not_there)?;
    let (id, _) = existing(call).await?;
    let (id, store) = newest(call, &id).await?;
    let row = store.make_named(
        "aio.messages.read_display_message",
        json!([id, number]),
        json!({"include_lineage": true}),
    );
    let row = row.await?.ok_or_else(not_there)?;
    let row = Made::by("builtins:next", [shown(&json!([row]))], json!({}));
    let body = json!({"object": "hermes.message", "session_id": id, "data": row});
    Ok(json!(Made::by("aiohttp.web:json_response", [body], json!({}))).into())
}

fn number_of(text: &str) -> Option<i64> {
    number(text).filter(|number| *number >= 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(query: &Value) -> Result<(i64, Option<i64>, bool), &'static str> {
        let page = Page::read(query.as_object().unwrap())?;
        Ok((page.start, page.most, page.is_latest()))
    }

    #[test]
    fn a_client_without_a_wish_gets_the_newest_messages() {
        assert_eq!(read(&json!({})), Ok((0, None, true)));
        assert_eq!(read(&json!({"limit": "5"})), Ok((0, Some(5), false)));
        let many = json!({"limit": "99999999999999999999", "offset": " 1_0 "});
        assert_eq!(read(&many), Ok((10, Some(i64::MAX), false)));
        assert_eq!(
            read(&json!({"limit": "5", "before_cursor": "x"})),
            Ok((0, Some(5), true))
        );
    }

    #[test]
    fn a_wrong_page_has_a_reason() {
        let is_wrong = |query: Value| read(&query).unwrap_err();
        assert!(is_wrong(json!({"limit": "-1"})).starts_with("limit"));
        assert!(is_wrong(json!({"offset": "a"})).starts_with("limit"));
        assert!(is_wrong(json!({"order": ""})).starts_with("order"));
        assert!(is_wrong(json!({"tool_preview_chars": "0"})).starts_with("tool"));
        assert!(is_wrong(json!({"before_cursor": "x", "offset": "1"})).ends_with("offset"));
    }
}
