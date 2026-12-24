//! The connection to a mail server, with the errors of the `socket` and `ssl` modules of Python.

use std::{io, net::SocketAddr, sync::Arc, time::Duration};

use ferrmes_net::{connect::tls_error, trust::Trust};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpStream, lookup_host},
    time::timeout,
};
use tokio_rustls::{TlsConnector, rustls::pki_types::ServerName};

/// An error of the system, with its class in Python.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{text}")]
pub struct SystemError {
    pub class: &'static str,
    pub text: String,
}

impl SystemError {
    fn new(class: &'static str, text: impl Into<String>) -> Self {
        let text = text.into();
        Self { class, text }
    }

    fn late(text: &str) -> Self {
        Self::new("builtins:TimeoutError", text)
    }

    /// What Python says after `close()`.
    fn closed() -> Self {
        Self::of(&io::Error::from_raw_os_error(9))
    }

    fn of(error: &io::Error) -> Self {
        let class = match error.kind() {
            io::ErrorKind::ConnectionRefused => "builtins:ConnectionRefusedError",
            io::ErrorKind::ConnectionReset => "builtins:ConnectionResetError",
            io::ErrorKind::ConnectionAborted => "builtins:ConnectionAbortedError",
            io::ErrorKind::BrokenPipe => "builtins:BrokenPipeError",
            io::ErrorKind::TimedOut => "builtins:TimeoutError",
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
        Self::new(class, text)
    }

    /// The name server does not know the host. `error` has only the text of the system for it.
    fn unknown_host(error: &io::Error) -> Self {
        let text = error.to_string();
        let text = text.rsplit_once(": ").map_or(text.as_str(), |(_, why)| why);
        let number = match text {
            "Temporary failure in name resolution" => -3,
            "Non-recoverable failure in name resolution" => -4,
            "No address associated with hostname" => -5,
            _ => -2,
        };
        Self::new("socket:gaierror", format!("[Errno {number}] {text}"))
    }

    pub(crate) fn is_connection_error(&self) -> bool {
        self.class.contains(":Connection") || self.class == "builtins:BrokenPipeError"
    }
}

type Result<T> = std::result::Result<T, SystemError>;

/// Where a mail server is, and how long one step may take.
#[derive(Clone, Debug)]
pub struct Place {
    pub host: String,
    pub port: u16,
    pub limit: Option<Duration>,
    /// Use only addresses of the older kind. Some networks have the newer one (IPv6) and no way out with it.
    pub only_ipv4: bool,
}

impl Place {
    async fn addresses(&self) -> Result<Vec<SocketAddr>> {
        let found = lookup_host((&*self.host, self.port)).await;
        let mut found: Vec<_> = found
            .map_err(|error| SystemError::unknown_host(&error))?
            .collect();
        if self.only_ipv4 {
            found.retain(SocketAddr::is_ipv4);
        }
        if found.is_empty() {
            let is_number = self.host.contains(':');
            let text = if is_number {
                "[Errno -9] Address family for hostname not supported"
            } else {
                "[Errno -5] No address associated with hostname"
            };
            return Err(SystemError::new("socket:gaierror", text));
        }
        Ok(found)
    }
}

async fn in_time<T>(
    limit: Option<Duration>,
    late: &str,
    work: impl Future<Output = io::Result<T>>,
) -> Result<io::Result<T>> {
    match limit {
        Some(limit) => {
            let done = timeout(limit, work).await;
            done.map_err(|_| SystemError::late(late))
        }
        None => Ok(work.await),
    }
}

trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

/// A connection. Each step of it has the time limit.
pub(crate) struct Wire {
    /// Nothing after `close()`, and when TLS did not start.
    stream: Option<Box<dyn Stream>>,
    is_open: bool,
    host: String,
    limit: Option<Duration>,
    is_safe: bool,
    /// What the server sent and nobody read yet.
    unread: Vec<u8>,
}

impl Wire {
    /// `socket.create_connection`: the first address that answers.
    pub(crate) async fn open(place: &Place) -> Result<Self> {
        let mut last = None;
        for address in place.addresses().await? {
            let connection = in_time(place.limit, "timed out", TcpStream::connect(address)).await;
            match connection.and_then(|stream| stream.map_err(|error| SystemError::of(&error))) {
                Ok(stream) => {
                    return Ok(Self {
                        stream: Some(Box::new(stream)),
                        is_open: true,
                        host: place.host.clone(),
                        limit: place.limit,
                        is_safe: false,
                        unread: Vec::new(),
                    });
                }
                Err(error) => last = Some(error),
            }
        }
        let none = || SystemError::new("builtins:OSError", "getaddrinfo returns an empty list");
        Err(last.unwrap_or_else(none))
    }

    /// `context.wrap_socket(socket, server_hostname=host)`. After an error the connection is of no use.
    pub(crate) async fn start_tls(&mut self, trust: &Trust) -> Result<()> {
        // What came before TLS can be from anybody.
        self.unread.clear();
        let stream = self.stream.take().ok_or_else(SystemError::closed)?;
        let wrong = |error: String| SystemError::new("ssl:SSLError", error);
        let config = trust.config().map_err(|error| wrong(error.to_string()))?;
        let name = ServerName::try_from(self.host.clone());
        let name = name.map_err(|error| wrong(error.to_string()))?;
        let start = TlsConnector::from(Arc::clone(&config)).connect(name, stream);
        let late = "_ssl.c:1064: The handshake operation timed out";
        match in_time(self.limit, late, start).await? {
            Ok(stream) => {
                self.stream = Some(Box::new(stream));
                self.is_safe = true;
                Ok(())
            }
            Err(error) if error.raw_os_error().is_some() => Err(SystemError::of(&error)),
            Err(error) => {
                let is_end = error.kind() == io::ErrorKind::UnexpectedEof;
                let error = tls_error(error, &self.host);
                let class = if is_end {
                    "ssl:SSLEOFError"
                } else {
                    error.class()
                };
                Err(SystemError::new(class, error.to_string()))
            }
        }
    }

    /// Reads what the server sends next. `false` when it sends nothing more.
    async fn fill(&mut self) -> Result<bool> {
        let stream = self.stream.as_mut().ok_or_else(SystemError::closed)?;
        let late = if self.is_safe {
            "The read operation timed out"
        } else {
            "timed out"
        };
        self.unread.reserve(8192);
        match in_time(self.limit, late, stream.read_buf(&mut self.unread)).await? {
            Ok(count) => Ok(count > 0),
            // The server closed the connection and did not say so in TLS. Python takes that as the end too.
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
            Err(error) => Err(SystemError::of(&error)),
        }
    }

    /// The next line with its end. It has at most `longest` bytes, and less when the server sends nothing more.
    pub(crate) async fn line(&mut self, longest: usize) -> Result<Vec<u8>> {
        let mut known = 0;
        loop {
            let end = self.unread[known..].iter().position(|byte| *byte == b'\n');
            if let Some(end) = end {
                return Ok(self.take((known + end + 1).min(longest)));
            }
            known = self.unread.len();
            if known >= longest || !self.fill().await? {
                return Ok(self.take(known.min(longest)));
            }
        }
    }

    /// The next `count` bytes, or less when the server sends nothing more.
    pub(crate) async fn bytes(&mut self, count: usize) -> Result<Vec<u8>> {
        while self.unread.len() < count && self.fill().await? {}
        Ok(self.take(count.min(self.unread.len())))
    }

    fn take(&mut self, count: usize) -> Vec<u8> {
        let rest = self.unread.split_off(count);
        std::mem::replace(&mut self.unread, rest)
    }

    pub(crate) async fn write(&mut self, bytes: &[u8]) -> Result<()> {
        let stream = self.stream.as_mut().ok_or_else(SystemError::closed)?;
        let late = if self.is_safe {
            "The write operation timed out"
        } else {
            "timed out"
        };
        let work = async {
            stream.write_all(bytes).await?;
            stream.flush().await
        };
        let done = in_time(self.limit, late, work).await?;
        done.map_err(|error| SystemError::of(&error))
    }

    pub(crate) fn is_open(&self) -> bool {
        self.is_open
    }

    /// Closes the connection. The server may be gone, so this gives no error.
    pub(crate) async fn close(&mut self) {
        const WAIT: Duration = Duration::from_secs(1);
        if let Some(mut stream) = self.stream.take() {
            timeout(WAIT, stream.shutdown()).await.ok();
        }
        self.is_open = false;
        self.unread.clear();
    }
}
