//! The connection to a mail server, with the errors of the `socket` and `ssl` modules of Python.

use std::{
    io,
    net::SocketAddr,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Duration,
};

use ferrmes_net::{connect::tls_error, trust::Trust};
use ferrmes_objects::{Args, Error, Result, Val};
use lettre::transport::smtp::client::AsyncTokioStream;
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::{TcpStream, lookup_host},
    time::timeout,
};
use tokio_io_timeout::TimeoutStream;
use tokio_rustls::{TlsConnector, rustls, rustls::pki_types::ServerName};

/// Where a mail server is, and how long one step may take.
pub struct Place {
    pub host: String,
    port: u16,
    limit: Option<Duration>,
    /// Use only addresses of the older kind. Some networks have the newer one (IPv6) and no way out with it.
    only_ipv4: bool,
}

impl Place {
    /// The server in the first two arguments. `default` is its port when Hermes gives none.
    pub fn new(args: &Args, default: u16, only_ipv4: bool) -> Result<Self> {
        let port = args.get(1, "port").and_then(Val::int);
        let port = port.filter(|port| *port != 0).unwrap_or(default.into());
        let port = u16::try_from(port).map_err(|_| {
            let text = "getsockaddrarg: port must be 0-65535.";
            Error::new("builtins:OverflowError", text)
        })?;
        let limit = args.named("timeout").and_then(Val::number);
        Ok(Self {
            host: args.text(0, "host")?.to_owned(),
            port,
            limit: limit.and_then(|limit| Duration::try_from_secs_f64(limit).ok()),
            only_ipv4,
        })
    }

    /// `socket.create_connection`: the first address that answers.
    pub async fn connect(&self) -> Result<Wire> {
        let found = lookup_host((&*self.host, self.port)).await;
        let found = found.map_err(|error| unknown_host(&error))?;
        let text = "[Errno -5] No address associated with hostname";
        let mut problem = Error::new("socket:gaierror", text);
        for address in found.filter(|address| !self.only_ipv4 || address.is_ipv4()) {
            let connection = TcpStream::connect(address);
            let connection = match self.limit {
                Some(limit) => timeout(limit, connection)
                    .await
                    .unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into())),
                None => connection.await,
            };
            match connection {
                Ok(stream) => {
                    let mut stream = TimeoutStream::new(stream);
                    stream.set_read_timeout(self.limit);
                    stream.set_write_timeout(self.limit);
                    return Ok(Wire {
                        stream: Box::pin(stream),
                        has_tls: false,
                    });
                }
                Err(error) => problem = of_system(&error),
            }
        }
        Err(problem)
    }
}

trait Stream: AsyncRead + AsyncWrite + Send + Sync {}
impl<T: AsyncRead + AsyncWrite + Send + Sync> Stream for T {}

/// A connection, with or without TLS. Each step of it has a time limit.
pub struct Wire {
    stream: Pin<Box<dyn Stream>>,
    has_tls: bool,
}

impl Wire {
    /// `context.wrap_socket(socket, server_hostname=host)`
    pub async fn with_tls(self, trust: &Trust, host: &str) -> Result<Self> {
        let config = trust.config().map_err(io::Error::other);
        let config = config.map_err(|error| of_tls(error, host))?;
        let name = ServerName::try_from(host.to_owned()).map_err(io::Error::other);
        let name = name.map_err(|error| of_tls(error, host))?;
        let start = TlsConnector::from(Arc::clone(&config)).connect(name, self);
        match start.await {
            Ok(stream) => Ok(Self {
                stream: Box::pin(stream),
                has_tls: true,
            }),
            Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                let text = "_ssl.c:1064: The handshake operation timed out";
                Err(Error::new("builtins:TimeoutError", text))
            }
            Err(error) => Err(from_io(error, host)),
        }
    }

    /// Python has another text when the server is late and the connection has TLS.
    fn late(&self, step: &str, error: io::Error) -> io::Error {
        if self.has_tls && error.kind() == io::ErrorKind::TimedOut {
            return io::Error::new(error.kind(), format!("The {step} operation timed out"));
        }
        error
    }
}

impl std::fmt::Debug for Wire {
    fn fmt(&self, form: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        form.write_str("Wire")
    }
}

impl AsyncRead for Wire {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let read = self.stream.as_mut().poll_read(context, buffer);
        read.map_err(|error| self.late("read", error))
    }
}

impl AsyncWrite for Wire {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let write = self.stream.as_mut().poll_write(context, bytes);
        write.map_err(|error| self.late("write", error))
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.stream.as_mut().poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.stream.as_mut().poll_shutdown(context)
    }
}

impl AsyncTokioStream for Wire {
    fn peer_addr(&self) -> io::Result<SocketAddr> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// The error of a step on a connection.
pub fn from_io(error: io::Error, host: &str) -> Error {
    let is_of_tls = error
        .get_ref()
        .and_then(|error| error.downcast_ref::<rustls::Error>())
        .is_some();
    if is_of_tls || error.kind() == io::ErrorKind::UnexpectedEof {
        of_tls(error, host)
    } else {
        of_system(&error)
    }
}

/// The error of the connection that is the reason for this one.
pub fn cause(error: &(dyn std::error::Error + 'static), host: &str) -> Option<Error> {
    let mut error = Some(error);
    while let Some(why) = error {
        if let Some(why) = why.downcast_ref::<rustls::Error>() {
            return Some(of_tls(io::Error::other(why.clone()), host));
        }
        error = why.source();
        if let Some(why) = why.downcast_ref::<io::Error>() {
            // The error of TLS is inside of this one.
            let inner = why
                .get_ref()
                .and_then(|why| why.downcast_ref::<rustls::Error>());
            return Some(match inner {
                Some(why) => of_tls(io::Error::other(why.clone()), host),
                None if why.kind() == io::ErrorKind::UnexpectedEof => {
                    of_tls(io::ErrorKind::UnexpectedEof.into(), host)
                }
                None => of_system(why),
            });
        }
    }
    None
}

fn of_tls(error: io::Error, host: &str) -> Error {
    let error = tls_error(error, host);
    Error::new(error.class(), error.to_string())
}

fn of_system(error: &io::Error) -> Error {
    let class = match error.kind() {
        io::ErrorKind::ConnectionRefused => "builtins:ConnectionRefusedError",
        io::ErrorKind::ConnectionReset => "builtins:ConnectionResetError",
        io::ErrorKind::ConnectionAborted => "builtins:ConnectionAbortedError",
        io::ErrorKind::BrokenPipe => "builtins:BrokenPipeError",
        io::ErrorKind::TimedOut => {
            return Error::new("builtins:TimeoutError", error.to_string());
        }
        io::ErrorKind::PermissionDenied => "builtins:PermissionError",
        _ => "builtins:OSError",
    };
    let text = error.to_string();
    let text = match error.raw_os_error() {
        Some(number) => {
            let end = format!(" (os error {number})");
            format!("[Errno {number}] {}", text.trim_end_matches(&end))
        }
        None => text,
    };
    Error::new(class, text)
}

/// The name server does not know the host. `error` has only the text of the system for it.
fn unknown_host(error: &io::Error) -> Error {
    let text = error.to_string();
    let text = text.rsplit_once(": ").map_or(text.as_str(), |(_, why)| why);
    let number = match text {
        "Temporary failure in name resolution" => -3,
        "Non-recoverable failure in name resolution" => -4,
        "No address associated with hostname" => -5,
        _ => -2,
    };
    Error::new("socket:gaierror", format!("[Errno {number}] {text}"))
}
