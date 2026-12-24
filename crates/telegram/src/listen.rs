//! The server that gets the messages of Telegram, when Hermes does not ask for them.

use std::{io, sync::Arc};

use ferrmes_net::server::{
    self, Server,
    axum::{
        Router,
        extract::Request,
        http::{HeaderMap, HeaderValue, Method, StatusCode, header},
        response::{IntoResponse as _, Response},
    },
};

use crate::hook::{No, is_path};

/// The library takes no larger message.
const MOST: usize = 100 * 1024 * 1024;

const SECRET: &str = "X-Telegram-Bot-Api-Secret-Token";

/// Looks at one message: its content type, its secret and its content.
type Take = dyn Fn(Option<&str>, Option<&[u8]>, &[u8]) -> Result<(), No> + Send + Sync;

struct Hook {
    path: String,
    take: Box<Take>,
}

/// Listens at each address of this host. An empty one means all addresses of the computer.
pub(crate) async fn start(
    host: &str,
    port: u16,
    path: String,
    take: impl Fn(Option<&str>, Option<&[u8]>, &[u8]) -> Result<(), No> + Send + Sync + 'static,
) -> io::Result<Server> {
    let hook = Arc::new(Hook {
        path,
        take: Box::new(take),
    });
    // The path is a text of the person, and in a route some of its signs would have a meaning.
    let app = Router::new().fallback(async move |request| hook.answer(request).await);
    server::start(app, Some(host), port).await
}

/// A header that comes two times is wrong.
fn only<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a HeaderValue> {
    let mut all = headers.get_all(name).iter();
    all.next().filter(|_| all.next().is_none())
}

impl Hook {
    async fn answer(&self, request: Request) -> Response {
        let (head, body) = request.into_parts();
        if !is_path(&self.path, head.uri.path()) {
            return page(404, "Not Found", "text/html; charset=UTF-8");
        }
        let json = "application/json; charset=\"utf-8\"";
        if head.method != Method::POST {
            return page(405, "Method Not Allowed", json);
        }
        let Ok(body) = server::read(body, MOST).await else {
            return page(400, "Bad Request", json);
        };
        let kind = only(&head.headers, header::CONTENT_TYPE.as_str());
        let kind = kind.and_then(|kind| kind.to_str().ok());
        let secret = only(&head.headers, SECRET).map(HeaderValue::as_bytes);
        match (self.take)(kind, secret, &body) {
            Ok(()) => reply(200, json, String::new()),
            Err(no) => page(no.status, no.reason, json),
        }
    }
}

fn page(status: u16, reason: &str, kind: &'static str) -> Response {
    let text = format!("{status}: {reason}");
    let page = format!("<html><title>{text}</title><body>{text}</body></html>");
    reply(status, kind, page)
}

fn reply(status: u16, kind: &'static str, body: String) -> Response {
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::FORBIDDEN);
    (status, [(header::CONTENT_TYPE, kind)], body).into_response()
}
