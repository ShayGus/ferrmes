//! The names of the Teams SDK that Hermes uses. The rules of the chat app call them as before.

mod app;
mod models;

use ferrmes_objects::{Error, Names, Native};

use crate::web::Problem;

/// All names of this package.
pub const NAMES: &[Names] = &[app::NAMES, models::NAMES, ERRORS];

const REQUEST: &str = "httpx2:RequestError";
const TRANSPORT: &str = "httpx2:TransportError";
const NETWORK: &str = "httpx2:NetworkError";
const TIMEOUT: &str = "httpx2:TimeoutException";
const PROTOCOL: &str = "httpx2:ProtocolError";

/// The SDK uses `httpx2`, which has the errors of `httpx`.
const ERRORS: Names = &[
    ("httpx2:HTTPError", Native::Error(&["builtins:Exception"])),
    (
        "httpx2:HTTPStatusError",
        Native::Error(&["httpx2:HTTPError"]),
    ),
    (REQUEST, Native::Error(&["httpx2:HTTPError"])),
    (TRANSPORT, Native::Error(&[REQUEST])),
    ("httpx2:DecodingError", Native::Error(&[REQUEST])),
    ("httpx2:TooManyRedirects", Native::Error(&[REQUEST])),
    (NETWORK, Native::Error(&[TRANSPORT])),
    ("httpx2:ConnectError", Native::Error(&[NETWORK])),
    ("httpx2:ReadError", Native::Error(&[NETWORK])),
    ("httpx2:WriteError", Native::Error(&[NETWORK])),
    ("httpx2:CloseError", Native::Error(&[NETWORK])),
    ("httpx2:ProxyError", Native::Error(&[TRANSPORT])),
    ("httpx2:UnsupportedProtocol", Native::Error(&[TRANSPORT])),
    (TIMEOUT, Native::Error(&[TRANSPORT])),
    ("httpx2:ConnectTimeout", Native::Error(&[TIMEOUT])),
    ("httpx2:ReadTimeout", Native::Error(&[TIMEOUT])),
    ("httpx2:WriteTimeout", Native::Error(&[TIMEOUT])),
    ("httpx2:PoolTimeout", Native::Error(&[TIMEOUT])),
    (PROTOCOL, Native::Error(&[TRANSPORT])),
    ("httpx2:RemoteProtocolError", Native::Error(&[PROTOCOL])),
    ("httpx2:LocalProtocolError", Native::Error(&[PROTOCOL])),
    ("httpx2:InvalidURL", Native::Error(&["builtins:Exception"])),
];

/// The error that the SDK raises for a problem.
fn raised(problem: &Problem) -> Error {
    let text = problem.to_string();
    match problem {
        Problem::Answer { status, .. } => {
            Error::new("httpx2:HTTPStatusError", text).with("status_code", *status)
        }
        Problem::Login(_) | Problem::Request(_) => Error::new("builtins:ValueError", text),
        Problem::Web(error) => Error::new(&error.class().replacen("httpx:", "httpx2:", 1), text),
    }
}
