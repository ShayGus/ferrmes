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
            Some(number) => python::os_error(number),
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
    let causes = causes(error);
    if let Some(number) = system_error(&causes) {
        return python::os_error(number);
    }
    // The connection did its work, so the bytes cannot be unpacked.
    if !causes.iter().any(|cause| cause.is::<hyper::Error>()) {
        return "400, message:\n  Can not decode content-encoding".to_owned();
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use reqwest::header::HeaderValue;
    use tokio::{
        io::{AsyncReadExt as _, AsyncWriteExt as _},
        net::TcpListener,
    };

    use super::*;
    use crate::web_client::WebClient;

    #[test]
    fn a_connection_that_fails_at_once_has_no_address_in_its_text() {
        let url = "http://192.0.2.1/".parse().unwrap();
        let refusal = |number| refusal(number, &url, &Names::default());
        // The numbers of Linux.
        assert_eq!(refusal(101), "Network is unreachable");
        assert_eq!(refusal(111), "Connect call failed ('192.0.2.1', 80)");
    }

    #[tokio::test]
    async fn a_closed_client_sends_nothing() {
        let client = WebClient::new(None, Duration::from_secs(5)).unwrap();
        client.clone().close().await;
        let url = "http://one.test/".parse().unwrap();
        let answer = client.post_form(url, HeaderValue::from_static("login"), &[]);
        assert_eq!(answer.await.err().unwrap(), "Session is closed");
    }

    /// Hermes also names the encoding. `reqwest` does not keep it.
    #[tokio::test]
    async fn an_answer_that_cannot_be_unpacked_is_an_error() {
        let head = "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 2\r\n\r\n{}";
        let text = "400, message:\n  Can not decode content-encoding";
        assert_eq!(error_for(head).await, text);
    }

    /// Hermes has the words of its own reader here, with the wrong line.
    #[tokio::test]
    async fn an_answer_that_is_not_http_is_an_error() {
        assert_eq!(
            error_for("hello\r\n\r\n").await,
            "invalid HTTP version parsed"
        );
    }

    /// The error for a server that answers with this text.
    async fn error_for(answer: &str) -> String {
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", server.local_addr().unwrap());
        let client = WebClient::new(None, Duration::from_secs(5)).unwrap();
        let login = HeaderValue::from_static("login");
        let request = client.post_form(url.parse().unwrap(), login, &[]);
        let serve = async {
            let (mut stream, _) = server.accept().await.unwrap();
            stream.read_u8().await.unwrap();
            stream.write_all(answer.as_bytes()).await.unwrap();
            stream
        };
        let (answer, _stream) = tokio::join!(request, serve);
        answer.err().unwrap()
    }
}
