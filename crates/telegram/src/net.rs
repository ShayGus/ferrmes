//! The connections to the Telegram server.

use std::{net::Ipv4Addr, time::Duration};

use ferrmes_net::{
    client::{Client, Options, Timeouts},
    connect::{KeepAlive, Lookup},
    error::{Library, WebError},
    proxy::{Proxies, Proxy},
    trust::Trust,
};

use crate::{
    HOST,
    wire::{Answer, Fault, FaultKind, Request, Wire},
};

/// How the connections go out.
#[derive(Clone, Debug, Default)]
pub(crate) struct Route {
    pub(crate) proxy: Option<String>,
    /// Only the older key exchange of TLS.
    pub(crate) is_classic: bool,
    /// The most connections at the same time.
    pub(crate) most: Option<usize>,
    /// The most connections that stay open without a request.
    pub(crate) idle: Option<usize>,
    /// How long such a connection stays.
    pub(crate) expiry: Option<Duration>,
}

/// The connections of one way to the server.
pub(crate) struct Net {
    client: Result<Client, Fault>,
}

/// The library of Hermes sends this name.
const NAME: &str = "python-telegram-bot v22.8 (https://python-telegram-bot.org)";

/// The system asks an idle connection after 30 seconds if the other side is still there.
const KEEP_ALIVE: KeepAlive = KeepAlive {
    idle: Duration::from_secs(30),
    interval: Duration::from_secs(10),
    count: 3,
};

fn fault(error: &WebError) -> Fault {
    let kind = match error.class() {
        "httpx:PoolTimeout" => FaultKind::PoolTimeout,
        "httpx:ConnectTimeout" => FaultKind::ConnectTimeout,
        "httpx:ConnectError" => FaultKind::ConnectError,
        "httpx:WriteTimeout" => FaultKind::WriteTimeout,
        "httpx:WriteError" => FaultKind::WriteError,
        "httpx:ReadTimeout" => FaultKind::ReadTimeout,
        "httpx:ReadError" => FaultKind::ReadError,
        "httpx:ProxyError" => FaultKind::ProxyError,
        "httpx:UnsupportedProtocol" => FaultKind::UnsupportedProtocol,
        _ => FaultKind::RemoteProtocolError,
    };
    Fault::new(kind, error.to_string())
}

impl Net {
    pub(crate) fn new(route: &Route, address: Option<Ipv4Addr>) -> Self {
        let options = Options::new(Library::Httpx);
        let proxy = route.proxy.as_ref();
        let proxy = proxy
            .map(|proxy| Proxy::parse(Library::Httpx, proxy))
            .transpose();
        let client = proxy.map(|proxy| {
            Options {
                // Hermes looks for a proxy itself, also in the environment.
                proxies: proxy.map_or(Proxies::None, Proxies::Of),
                trust: Trust {
                    classic: route.is_classic,
                    ..Trust::default()
                },
                lookup: match address {
                    Some(address) => {
                        Lookup::Fixed([(HOST.to_owned(), vec![address.into()])].into())
                    }
                    None => Lookup::System,
                },
                keep_alive: Some(KEEP_ALIVE),
                max_connections: route.most,
                max_idle: route.idle,
                idle_for: route.expiry,
                has_cookies: false,
                ..options
            }
            .build()
        });
        Self {
            client: client.map_err(|error| fault(&error)),
        }
    }
}

impl Wire for Net {
    async fn send(&self, request: &Request) -> Result<Answer, Fault> {
        let client = self.client.as_ref().map_err(Clone::clone)?;
        let limits = request.limits;
        let own = match &request.form {
            None => client.get(&request.address),
            Some(form) if form.has_files() => client.post(&request.address).multipart(form.parts()),
            Some(form) => client.post(&request.address).form(form.pairs()),
        };
        let own = own.header("User-Agent", NAME).timeouts(Timeouts {
            total: None,
            pool: limits.pool,
            connect: limits.connect,
            read: limits.read,
            write: limits.write,
        });
        let mut reply = own.send().await.map_err(|error| fault(&error))?;
        let status = reply.status();
        let body = reply.bytes().await.map_err(|error| fault(&error))?;
        Ok(Answer { status, body })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    use super::*;
    use crate::{
        form::{Field, Form, Upload},
        wire::Limits,
    };

    /// Sends the form to a false server, and gives what arrives there.
    async fn arrives(form: Form) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/bot", listener.local_addr().unwrap());
        let server = async {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut all = String::new();
            let is_whole = |all: &str| {
                let (head, body) = all.split_once("\r\n\r\n")?;
                let length = head.to_lowercase();
                let length = length.split("content-length: ").nth(1)?.lines().next()?;
                (body.len() >= length.parse().ok()?).then_some(())
            };
            while is_whole(&all).is_none() {
                let mut part = [0; 4096];
                let count = stream.read(&mut part).await.unwrap();
                all += std::str::from_utf8(&part[..count]).unwrap();
            }
            let answer = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
            stream.write_all(answer).await.unwrap();
            all
        };
        let limit = Some(Duration::from_secs(5));
        let request = Request {
            address,
            form: Some(form),
            limits: Limits {
                connect: limit,
                read: limit,
                write: limit,
                pool: limit,
            },
        };
        let net = Net::new(&Route::default(), None);
        let (all, answer) = tokio::join!(server, net.send(&request));
        let answer = answer.unwrap();
        assert_eq!((answer.status, &answer.body[..]), (200, &b"ok"[..]));
        all
    }

    #[tokio::test]
    async fn fields_go_out_as_a_text() {
        let mut form = Form::default();
        form.add("chat_id", Field::Plain(json!(-100))).unwrap();
        form.add("text", Field::Plain("a b & ü~".into())).unwrap();
        let all = arrives(form).await;
        assert!(
            all.to_lowercase()
                .contains("content-type: application/x-www-form-urlencoded\r\n")
        );
        assert!(
            all.ends_with("\r\n\r\nchat_id=-100&text=a+b+%26+%C3%BC~"),
            "{all}"
        );
    }

    /// A line end or a quote in the name of a file must not change the request.
    #[tokio::test]
    async fn a_file_goes_out_with_its_name_and_its_kind() {
        let mut form = Form::default();
        let picture = Upload::new(Some("m\u{fc} \"cat\"\r\n.png"), "PNG".into());
        form.add("photo", Field::File(picture)).unwrap();
        form.add("caption", Field::Plain("ü".into())).unwrap();
        let all = arrives(form).await;
        let caption = "Content-Disposition: form-data; name=\"caption\"\r\n\r\nü\r\n--";
        let photo = "Content-Disposition: form-data; name=\"photo\"; filename=\"m\u{fc} %22cat%22%0D%0A.png\"\r\n\
                     Content-Type: image/png\r\n\r\nPNG\r\n--";
        assert!(all.contains(caption) && all.contains(photo), "{all}");
    }
}
