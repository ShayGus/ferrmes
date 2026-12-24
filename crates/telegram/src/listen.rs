//! The server that gets the messages of Telegram, when Hermes does not ask for them.

use std::{convert::Infallible, io, net::SocketAddr, sync::Arc};

use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    HeaderMap, Method, Request, Response, StatusCode,
    body::Incoming,
    header::{self, HeaderValue},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::{
    net::{TcpListener, TcpStream, lookup_host},
    task::JoinSet,
};

use crate::hook::{No, is_path};

/// The library takes no larger message.
const MOST: usize = 100 * 1024 * 1024;

const SECRET: &str = "X-Telegram-Bot-Api-Secret-Token";

/// Looks at one message: its content type, its secret and its content.
type Take = dyn Fn(Option<&str>, Option<&[u8]>, &[u8]) -> Result<(), No> + Send + Sync;

/// The server. Without an owner it stops too.
pub(crate) struct Listener(JoinSet<()>);

struct Hook {
    path: String,
    take: Box<Take>,
}

impl Listener {
    /// Listens at each address of this host. An empty one means all addresses of the computer.
    pub(crate) async fn start(
        host: &str,
        port: u16,
        path: String,
        take: impl Fn(Option<&str>, Option<&[u8]>, &[u8]) -> Result<(), No> + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let all = ["0.0.0.0", "::"];
        let hosts = if host.is_empty() { &all[..] } else { &[host] };
        let hook = Arc::new(Hook {
            path,
            take: Box::new(take),
        });
        let mut work = JoinSet::new();
        for host in hosts {
            for address in lookup_host((*host, port)).await? {
                let listener = match listen(address) {
                    // A computer without IPv6 still has the other addresses.
                    Err(_) if hosts.len() > 1 && address.is_ipv6() => continue,
                    listener => listener?,
                };
                work.spawn(serve(listener, Arc::clone(&hook)));
            }
        }
        Ok(Self(work))
    }

    /// Ends all connections. After it another server can have the same address.
    pub(crate) async fn stop(mut self) {
        self.0.shutdown().await;
    }
}

fn listen(address: SocketAddr) -> io::Result<TcpListener> {
    let socket = Socket::new(
        Domain::for_address(address),
        Type::STREAM.nonblocking(),
        Some(Protocol::TCP),
    )?;
    socket.set_reuse_address(true)?;
    if address.is_ipv6() {
        socket.set_only_v6(true)?;
    }
    socket.bind(&address.into())?;
    socket.listen(128)?;
    TcpListener::from_std(socket.into())
}

async fn serve(listener: TcpListener, hook: Arc<Hook>) {
    // They end together with the server.
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => {
                    connections.spawn(talk(stream, Arc::clone(&hook)));
                }
                Err(error) => {
                    tracing::warn!("The webhook server did not get a connection: {error}");
                    // Without a pause a computer without free files would only do this.
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                }
            },
            Some(_) = connections.join_next() => {}
        }
    }
}

async fn talk(stream: TcpStream, hook: Arc<Hook>) {
    let service = service_fn(move |request| {
        let hook = Arc::clone(&hook);
        async move { Ok::<_, Infallible>(hook.answer(request).await) }
    });
    let mut server = http1::Builder::new();
    server.timer(TokioTimer::new());
    let result = server.serve_connection(TokioIo::new(stream), service).await;
    if let Err(error) = result {
        tracing::debug!("A connection to the webhook server ended: {error}");
    }
}

/// A header that comes two times is wrong.
fn only<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a HeaderValue> {
    let mut all = headers.get_all(name).iter();
    all.next().filter(|_| all.next().is_none())
}

impl Hook {
    async fn answer(&self, request: Request<Incoming>) -> Response<Full<Bytes>> {
        let (head, body) = request.into_parts();
        if !is_path(&self.path, head.uri.path()) {
            return page(404, "Not Found", "text/html; charset=UTF-8");
        }
        let json = "application/json; charset=\"utf-8\"";
        if head.method != Method::POST {
            return page(405, "Method Not Allowed", json);
        }
        let Ok(body) = Limited::new(body, MOST).collect().await else {
            return page(400, "Bad Request", json);
        };
        let kind = only(&head.headers, header::CONTENT_TYPE.as_str());
        let kind = kind.and_then(|kind| kind.to_str().ok());
        let secret = only(&head.headers, SECRET).map(HeaderValue::as_bytes);
        match (self.take)(kind, secret, &body.to_bytes()) {
            Ok(()) => reply(200, json, Bytes::new()),
            Err(no) => page(no.status, no.reason, json),
        }
    }
}

fn page(status: u16, reason: &str, kind: &'static str) -> Response<Full<Bytes>> {
    let text = format!("{status}: {reason}");
    let page = format!("<html><title>{text}</title><body>{text}</body></html>");
    reply(status, kind, page.into())
}

fn reply(status: u16, kind: &'static str, body: Bytes) -> Response<Full<Bytes>> {
    let mut reply = Response::new(Full::new(body));
    *reply.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::FORBIDDEN);
    let kind = HeaderValue::from_static(kind);
    reply.headers_mut().insert(header::CONTENT_TYPE, kind);
    reply
}
