//! Reads the answer of Telegram: its result, or the reason of a refusal.

use serde_json::Value;

use super::{
    error::{Kind, TelegramError},
    wire::Answer,
};
use ferrmes_base::python::{is_true, repr, str_of, whole_number};

/// The names of the HTTP states, as Python has them.
fn phrase(status: u16) -> Option<&'static str> {
    Some(match status {
        100 => "Continue",
        101 => "Switching Protocols",
        102 => "Processing",
        103 => "Early Hints",
        300 => "Multiple Choices",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        305 => "Use Proxy",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        402 => "Payment Required",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        406 => "Not Acceptable",
        407 => "Proxy Authentication Required",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        411 => "Length Required",
        412 => "Precondition Failed",
        413 => "Content Too Large",
        414 => "URI Too Long",
        415 => "Unsupported Media Type",
        416 => "Range Not Satisfiable",
        417 => "Expectation Failed",
        418 => "I'm a Teapot",
        421 => "Misdirected Request",
        422 => "Unprocessable Content",
        423 => "Locked",
        424 => "Failed Dependency",
        425 => "Too Early",
        426 => "Upgrade Required",
        428 => "Precondition Required",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        451 => "Unavailable For Legal Reasons",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        505 => "HTTP Version Not Supported",
        506 => "Variant Also Negotiates",
        507 => "Insufficient Storage",
        508 => "Loop Detected",
        510 => "Not Extended",
        511 => "Network Authentication Required",
        _ => return None,
    })
}

/// Bytes as Python shows them, such as `b'a\n'`.
fn bytes_repr(bytes: &[u8]) -> String {
    let quote = if bytes.contains(&b'\'') && !bytes.contains(&b'"') {
        b'"'
    } else {
        b'\''
    };
    let mut text = format!("b{}", char::from(quote));
    for byte in bytes {
        match byte {
            b'\\' => text.push_str("\\\\"),
            b'\n' => text.push_str("\\n"),
            b'\r' => text.push_str("\\r"),
            b'\t' => text.push_str("\\t"),
            byte if *byte == quote => text.extend(['\\', char::from(quote)]),
            b' '..=b'~' => text.push(char::from(*byte)),
            _ => text.extend(format!("\\x{byte:02x}").chars()),
        }
    }
    text.push(char::from(quote));
    text
}

/// The answer as JSON. The bytes stay out of the log, because they can hold what people wrote.
fn read(answer: &Answer) -> Result<Value, TelegramError> {
    let text = String::from_utf8_lossy(&answer.body);
    serde_json::from_str(&text).map_err(|error| {
        tracing::error!(
            "Can not load invalid JSON data from Telegram ({} bytes): {error}",
            answer.body.len()
        );
        TelegramError::new(Kind::Telegram, "Invalid server response")
    })
}

/// The result of a request.
pub(crate) fn result(answer: &Answer) -> Result<Value, TelegramError> {
    let status = answer.status;
    if (200..300).contains(&status) {
        let mut body = read(answer)?;
        return body
            .get_mut("result")
            .map(Value::take)
            .ok_or_else(|| TelegramError::new(Kind::Telegram, "Invalid server response"));
    }
    let mut text = phrase(status).map_or_else(
        || format!("Unknown HTTPError ({status})"),
        |phrase| format!("{phrase} ({status})"),
    );
    if let Ok(body) = read(answer) {
        if let Some(told) = body.get("description").filter(|told| is_true(told)) {
            text = str_of(told);
        }
        if let Some(more) = body.get("parameters").filter(|more| is_true(more)) {
            let number = |name| more.get(name).and_then(whole_number).filter(|it| *it != 0);
            if let Some(chat) = number("migrate_to_chat_id") {
                return Err(TelegramError::chat_migrated(chat));
            }
            if let Some(seconds) = number("retry_after") {
                return Err(TelegramError::retry_after(seconds));
            }
            let more = repr(more);
            text = format!("{text}. The server response contained unknown parameters: {more}");
        }
    } else {
        let body = bytes_repr(&answer.body);
        text = format!("{text}. Parsing the server response {body} failed");
    }
    let kind = match status {
        403 => Kind::Forbidden,
        401 | 404 => Kind::InvalidToken,
        400 => Kind::BadRequest,
        409 => Kind::Conflict,
        _ => Kind::Network,
    };
    Err(TelegramError::new(kind, &text))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn refusal(status: u16, body: &str) -> (Kind, String) {
        let answer = Answer {
            status,
            body: body.to_owned().into(),
        };
        let error = result(&answer).unwrap_err();
        (error.kind, error.to_string())
    }

    #[test]
    fn a_good_answer_has_a_result() {
        let answer = Answer {
            status: 200,
            body: json!({"ok": true, "result": {"id": 1}}).to_string().into(),
        };
        assert_eq!(result(&answer).unwrap(), json!({"id": 1}));
        let kind = Kind::Telegram;
        let text = "Invalid server response".to_owned();
        assert_eq!(refusal(200, "<html>"), (kind, text));
    }

    #[test]
    fn a_refusal_has_the_words_of_telegram() {
        let told = |text: &str| json!({"ok": false, "description": text}).to_string();
        assert_eq!(
            refusal(400, &told("Bad Request: chat not found")),
            (Kind::BadRequest, "Chat not found".into())
        );
        assert_eq!(
            refusal(401, &told("Unauthorized")),
            (Kind::InvalidToken, "Unauthorized".into())
        );
        assert_eq!(
            refusal(404, "{}"),
            (Kind::InvalidToken, "Not Found (404)".into())
        );
        assert_eq!(
            refusal(502, "<it's>\n\u{fc}"),
            (
                Kind::Network,
                r#"Bad Gateway (502). Parsing the server response b"<it's>\n\xc3\xbc" failed"#
                    .into()
            )
        );
        assert_eq!(
            refusal(599, "{}"),
            (Kind::Network, "Unknown HTTPError (599)".into())
        );
    }

    #[test]
    fn telegram_wants_a_pause_or_has_a_new_number() {
        let with =
            |more: Value| json!({"ok": false, "description": "no", "parameters": more}).to_string();
        assert_eq!(
            refusal(429, &with(json!({"retry_after": 7}))),
            (
                Kind::RetryAfter(7),
                "Flood control exceeded. Retry in 7 seconds".into()
            )
        );
        assert_eq!(
            refusal(400, &with(json!({"migrate_to_chat_id": -1001}))),
            (
                Kind::ChatMigrated(-1001),
                "Group migrated to supergroup. New chat id: -1001".into()
            )
        );
        assert_eq!(
            refusal(400, &with(json!({"x": [1]}))).1,
            "no. The server response contained unknown parameters: {'x': [1]}"
        );
    }
}
