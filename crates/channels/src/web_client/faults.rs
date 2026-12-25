//! The texts that `aiohttp` has for the faults of a connection.
//!
//! They go to the log and to the caller. The retry reads them too, so a text can decide what happens next.

use std::{
    error::Error,
    io::{self, ErrorKind},
    iter,
};

use reqwest::Url;

use super::names::Names;
use crate::python;

/// What the client knew about a request that failed.
pub(super) struct Attempt<'a> {
    pub(super) url: &'a Url,
    pub(super) proxy: Option<&'a Url>,
    pub(super) names: &'a Names,
}

impl Attempt<'_> {
    /// The text for a request without an answer.
    pub(super) fn describe(&self, error: &reqwest::Error) -> String {
        // Python gives no text to a `TimeoutError`.
        if error.is_timeout() {
            return String::new();
        }
        if error.is_redirect() {
            return format!("0, message='', url={}", python::str_repr(self.url.as_str()));
        }
        let causes = causes(error);
        let number = system_error(&causes);
        let reason = causes
            .last()
            .map_or_else(|| error.to_string(), ToString::to_string);
        if error.is_connect() {
            return self.describe_connection(number, &reason);
        }
        match number {
            Some(number) => os_error(number),
            None if reason == "connection closed before message completed" => {
                "Server disconnected".to_owned()
            }
            None => reason,
        }
    }

    fn describe_connection(&self, number: Option<i32>, reason: &str) -> String {
        if let Some(proxy) = self.proxy
            && reason == "tunnel error: proxy authorization required"
        {
            let mut proxy = proxy.clone();
            // Hermes shows the address without the password.
            proxy
                .set_username("")
                .and_then(|()| proxy.set_password(None))
                .ok();
            let proxy = proxy.as_str().trim_end_matches('/');
            let proxy = python::str_repr(proxy);
            return format!("407, message='Proxy Authentication Required', url={proxy}");
        }
        let url = self.proxy.unwrap_or(self.url);
        let reason = match number {
            Some(number) => refusal(number, url, self.names),
            // The text that Rust puts before the reason of the name server.
            None => reason
                .trim_start_matches("failed to lookup address information: ")
                .to_owned(),
        };
        let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
        let port = url.port_or_known_default().unwrap_or_default();
        format!("Cannot connect to host {host}:{port} ssl:default [{reason}]")
    }
}

/// The text for an answer that broke off after `received` bytes of its `length`.
pub(super) fn describe_answer(
    error: &reqwest::Error,
    received: usize,
    length: Option<u64>,
) -> String {
    if error.is_timeout() {
        return String::new();
    }
    if let Some(number) = system_error(&causes(error)) {
        return os_error(number);
    }
    let (kind, what) = match length {
        Some(length) => (
            "ContentLengthError",
            format!("content length header (received {received} of {length} bytes)"),
        ),
        None => ("TransferEncodingError", "transfer length header".to_owned()),
    };
    format!(
        "Response payload is not completed: <{kind}: 400, message='Not enough data to satisfy {what}.'>"
    )
}

fn causes(error: &reqwest::Error) -> Vec<&(dyn Error + 'static)> {
    iter::successors(error.source(), |cause| (*cause).source()).collect()
}

/// The number of the error of the operating system, if it is the cause.
fn system_error(causes: &[&(dyn Error + 'static)]) -> Option<i32> {
    causes
        .iter()
        .find_map(|cause| cause.downcast_ref::<io::Error>()?.raw_os_error())
}

/// `str(OSError)`.
fn os_error(number: i32) -> String {
    format!("[Errno {number}] {}", python::os_error_text(number))
}

/// The reason why no address of a host answers. `reqwest` has only the last error, so this is right when all addresses
/// have the same one.
fn refusal(number: i32, url: &Url, names: &Names) -> String {
    // The system gives these errors at once, and then Python says nothing about the address.
    let is_immediate = matches!(
        io::Error::from_raw_os_error(number).kind(),
        ErrorKind::NetworkUnreachable | ErrorKind::AddrNotAvailable | ErrorKind::PermissionDenied
    );
    let tried = names.last_tried(url);
    if is_immediate || tried.is_empty() {
        return python::os_error_text(number);
    }
    let failed = |address| format!("Connect call failed {}", python::address_repr(address));
    match tried.as_slice() {
        [address] => failed(*address),
        addresses => {
            let each: Vec<_> = addresses
                .iter()
                .map(|address| format!("[Errno {number}] {}", failed(*address)))
                .collect();
            format!("Multiple exceptions: {}", each.join(", "))
        }
    }
}
