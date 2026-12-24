//! `mautrix.errors`. The server names an error with a code, and each code has a class.

use ferrmes_objects::{Error, Names, Native, Val};
use serde_json::Value;

pub(crate) const CONNECTION: &str = "mautrix.errors.base:MatrixConnectionError";
pub(crate) const RESPONSE: &str = "mautrix.errors.base:MatrixResponseError";
pub(crate) const REQUEST: &str = "mautrix.errors.request:MatrixRequestError";
const UNKNOWN_REQUEST: &str = "mautrix.errors.request:MatrixUnknownRequestError";
pub(crate) const NOT_FOUND: &str = "mautrix.errors.request:MNotFound";
pub(crate) const NOT_JOINED: &str = "mautrix.errors.request:MNotJoined";
pub(crate) const DECRYPTION: &str = "mautrix.errors.crypto:DecryptionError";
pub(crate) const ENCRYPTION: &str = "mautrix.errors.crypto:EncryptionError";

macro_rules! errors {
    ($($code:literal $name:literal $base:literal;)*) => {
        /// The code of the server, and the class.
        const CODES: &[(&str, &str)] =
            &[$(($code, concat!("mautrix.errors.request:", $name))),*];

        const REQUESTS: Names = &[$((
            concat!("mautrix.errors.request:", $name),
            Native::Error(&[concat!("mautrix.errors.request:", $base)]),
        )),*];
    };
}

errors! {
    "" "MatrixUnknownRequestError" "MatrixRequestError";
    "" "MatrixStandardRequestError" "MatrixRequestError";
    "" "MatrixInvalidToken" "MatrixStandardRequestError";
    "" "MatrixBadRequest" "MatrixStandardRequestError";
    "" "MatrixBadContent" "MatrixBadRequest";
    "M_FORBIDDEN" "MForbidden" "MatrixStandardRequestError";
    "M_ALREADY_JOINED" "MAlreadyJoined" "MForbidden";
    "M_NOT_JOINED" "MNotJoined" "MForbidden";
    "M_INSUFFICIENT_POWER" "MInsufficientPower" "MForbidden";
    "M_USER_DEACTIVATED" "MUserDeactivated" "MForbidden";
    "M_UNKNOWN_ENDPOINT" "MUnknownEndpoint" "MatrixStandardRequestError";
    "M_UNKNOWN_TOKEN" "MUnknownToken" "MatrixInvalidToken";
    "M_MISSING_TOKEN" "MMissingToken" "MatrixInvalidToken";
    "M_BAD_JSON" "MBadJSON" "MatrixBadContent";
    "M_NOT_JSON" "MNotJSON" "MatrixBadContent";
    "M_NOT_FOUND" "MNotFound" "MatrixStandardRequestError";
    "M_LIMIT_EXCEEDED" "MLimitExceeded" "MatrixStandardRequestError";
    "M_UNKNOWN" "MUnknown" "MatrixStandardRequestError";
    "M_UNRECOGNIZED" "MUnrecognized" "MatrixStandardRequestError";
    "M_UNAUTHORIZED" "MUnauthorized" "MatrixStandardRequestError";
    "M_USER_IN_USE" "MUserInUse" "MatrixStandardRequestError";
    "M_INVALID_USERNAME" "MInvalidUsername" "MatrixStandardRequestError";
    "M_ROOM_IN_USE" "MRoomInUse" "MatrixStandardRequestError";
    "M_INVALID_ROOM_STATE" "MInvalidRoomState" "MatrixStandardRequestError";
    "M_UNSUPPORTED_ROOM_VERSION" "MUnsupportedRoomVersion" "MatrixStandardRequestError";
    "M_INCOMPATIBLE_ROOM_VERSION" "MIncompatibleRoomVersion" "MatrixStandardRequestError";
    "M_BAD_STATE" "MBadState" "MatrixStandardRequestError";
    "M_GUEST_ACCESS_FORBIDDEN" "MGuestAccessForbidden" "MatrixStandardRequestError";
    "M_CAPTCHA_NEEDED" "MCaptchaNeeded" "MatrixStandardRequestError";
    "M_CAPTCHA_INVALID" "MCaptchaInvalid" "MatrixStandardRequestError";
    "M_MISSING_PARAM" "MMissingParam" "MatrixBadRequest";
    "M_INVALID_PARAM" "MInvalidParam" "MatrixBadRequest";
    "M_TOO_LARGE" "MTooLarge" "MatrixBadRequest";
    "M_EXCLUSIVE" "MExclusive" "MatrixStandardRequestError";
}

pub(crate) const NAMES: &[Names] = &[
    &[
        (
            "mautrix.errors.base:MatrixError",
            Native::Error(&["builtins:Exception"]),
        ),
        (
            CONNECTION,
            Native::Error(&["mautrix.errors.base:MatrixError"]),
        ),
        (
            RESPONSE,
            Native::Error(&["mautrix.errors.base:MatrixError"]),
        ),
        (REQUEST, Native::Error(&["mautrix.errors.base:MatrixError"])),
        (
            "mautrix.errors.crypto:CryptoError",
            Native::Error(&["mautrix.errors.base:MatrixError"]),
        ),
        (
            DECRYPTION,
            Native::Error(&["mautrix.errors.crypto:CryptoError"]),
        ),
        (
            ENCRYPTION,
            Native::Error(&["mautrix.errors.crypto:CryptoError"]),
        ),
    ],
    REQUESTS,
];

/// The error for an answer of the server that is no 2xx. `answer` is its JSON, when it has the usual two fields.
pub(crate) fn refused(status: i128, text: &str, answer: Option<&Value>) -> Error {
    let code = answer.map(|answer| &answer["errcode"]);
    let message = answer.map(|answer| Val::from_json(answer["error"].clone()));
    let early = answer
        .and_then(|answer| answer["org.matrix.msc3848.unstable.errcode"].as_str())
        .and_then(|code| code.strip_prefix("ORG.MATRIX.MSC3848."))
        .filter(|code| ["ALREADY_JOINED", "NOT_JOINED", "INSUFFICIENT_POWER"].contains(code))
        .map(|code| format!("M_{code}"));
    let code = early.or_else(|| code.and_then(Value::as_str).map(str::to_owned));
    let class = CODES
        .iter()
        .find(|(known, _)| !known.is_empty() && Some(*known) == code.as_deref());
    match class {
        Some((code, class)) => {
            let message = message.unwrap_or_default();
            Error::new(class, message.clone())
                .with("http_status", status)
                .with("errcode", *code)
                .with("message", message)
        }
        None => Error::new(UNKNOWN_REQUEST, format!("{status}: {text}"))
            .with("http_status", status)
            .with("text", text)
            .with("errcode", code)
            .with("message", message.unwrap_or_default()),
    }
}

/// The answer has no such field.
pub(crate) fn missing(field: &str) -> Error {
    Error::new(RESPONSE, format!("`{field}` not in response."))
}

pub(crate) fn value(text: impl Into<Val>) -> Error {
    Error::new("builtins:ValueError", text)
}
