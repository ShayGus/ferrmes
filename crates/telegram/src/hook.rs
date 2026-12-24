//! Checks a request that says it comes from Telegram. Without the check, everybody who can reach the address could send
//! false messages to the bot.

use serde_json::Value;
use subtle::ConstantTimeEq;

/// What the sender of the request gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct No {
    pub status: u16,
    pub reason: &'static str,
}

const FORBIDDEN: u16 = 403;

/// The update in a request, if the request is good. `kind` and `secret` are headers of the request: its content type,
/// and the secret that Telegram sends with each message.
pub fn update(
    wanted: Option<&str>,
    kind: Option<&str>,
    secret: Option<&[u8]>,
    body: &[u8],
) -> Result<Value, No> {
    let no = |status, reason| Err(No { status, reason });
    if kind != Some("application/json") {
        return no(FORBIDDEN, "Forbidden");
    }
    if let Some(wanted) = wanted {
        let Some(secret) = secret.filter(|secret| !secret.is_empty()) else {
            return no(FORBIDDEN, "Request did not include the secret token");
        };
        if !bool::from(secret.ct_eq(wanted.as_bytes())) {
            return no(FORBIDDEN, "Request had the wrong secret token");
        }
    }
    let Ok(update) = serde_json::from_slice::<Value>(body) else {
        return no(500, "Internal Server Error");
    };
    if !update["update_id"].is_i64() {
        return no(400, "Update could not be processed");
    }
    Ok(update)
}

/// Whether a path is the one for Telegram. One more `/` at the end is good too.
pub fn is_path(wanted: &str, path: &str) -> bool {
    let wanted = wanted.strip_prefix('/').unwrap_or(wanted);
    let path = path.strip_prefix('/').unwrap_or(path);
    path == wanted || path.strip_suffix('/') == Some(wanted)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const JSON: Option<&str> = Some("application/json");
    const UPDATE: &[u8] = br#"{"update_id": 5}"#;

    #[test]
    fn only_a_request_with_the_secret_is_good() {
        let ask = |kind, secret: Option<&[u8]>, body| update(Some("s3cret"), kind, secret, body);
        assert_eq!(
            ask(JSON, Some(b"s3cret"), UPDATE),
            Ok(json!({"update_id": 5}))
        );
        for (secret, reason) in [
            (None, "Request did not include the secret token"),
            (Some(&b""[..]), "Request did not include the secret token"),
            (Some(b"S3cret"), "Request had the wrong secret token"),
            (Some(b"s3cret "), "Request had the wrong secret token"),
        ] {
            let no = No {
                status: 403,
                reason,
            };
            assert_eq!(ask(JSON, secret, UPDATE), Err(no));
        }
    }

    #[test]
    fn only_an_update_in_json_is_good() {
        let status = |kind, body| {
            update(None, kind, None, body)
                .map_err(|no| no.status)
                .map(drop)
        };
        assert_eq!(status(JSON, UPDATE), Ok(()));
        assert_eq!(status(None, UPDATE), Err(403));
        assert_eq!(
            status(Some("application/json; charset=utf-8"), UPDATE),
            Err(403)
        );
        assert_eq!(status(JSON, b"{"), Err(500));
        assert_eq!(status(JSON, b"[]"), Err(400));
        assert_eq!(status(JSON, br#"{"message": {}}"#), Err(400));
    }

    #[test]
    fn the_path_is_exact() {
        assert!(is_path("/telegram", "/telegram"));
        assert!(is_path("telegram", "/telegram/"));
        for path in [
            "/",
            "/telegram//",
            "/telegram/x",
            "/Telegram",
            "/x/telegram",
        ] {
            assert!(!is_path("/telegram", path), "{path}");
        }
    }
}
