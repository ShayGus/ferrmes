//! IMAP and SMTP share the same TLS policy. Use the account's resolver
//! for one connection, without ever changing DNS for other channels.

use std::{fmt::Debug, io, time::Duration};

use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
    task::spawn_blocking,
    time::timeout,
};
use tokio_io_timeout::TimeoutStream;
use tokio_native_tls::{TlsConnector, native_tls};
use tracing::warn;

use super::{
    LOG,
    settings::{Security, Server},
};
use crate::{
    certificates::{name_mismatch, verification_failed},
    python::os_error,
    web_client::names::look_up,
};

pub(super) const TIMEOUT: Duration = Duration::from_secs(30);

pub(super) trait MailStream: AsyncRead + AsyncWrite + Unpin + Debug + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Debug + Send> MailStream for T {}
pub(super) type Stream = Box<dyn MailStream>;

#[cfg(test)]
tokio::task_local! {
    // Only the current command can trust its disposable peer. The process
    // environment and system trust store stay unchanged during wire tests.
    pub(super) static TEST_ROOT: Option<native_tls::Certificate>;
}

#[derive(Debug, thiserror::Error)]
pub(super) enum Error {
    #[error("{}", io_message(.0))]
    Io(#[from] io::Error),
    #[error("{text}")]
    Tls {
        source: native_tls::Error,
        text: String,
    },
    #[error("{0}")]
    Protocol(String),
    // A local codec error is a ValueError in Python. Reconnecting through
    // IPv4 only applies to errors derived from OSError.
    #[error("{0}")]
    Encoding(String),
    #[error("{text}")]
    Login { code: i32, text: String },
}

fn tls_error(source: native_tls::Error, host: &str) -> Error {
    // native-tls keeps X509VerifyResult private. Its OpenSSL backend
    // appends the verification reason in parentheses to the error stack.
    // Preserve unrelated TLS failures and the original source in all cases.
    let text = source.to_string();
    let text = if text.contains(":certificate verify failed:")
        && let Some((_, reason)) = text.strip_suffix(')').and_then(|s| s.rsplit_once(" ("))
    {
        match reason {
            "hostname mismatch" | "IP address mismatch" => name_mismatch(host),
            _ => verification_failed(reason),
        }
    } else {
        text
    };
    Error::Tls { source, text }
}

fn io_message(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::TimedOut => "timed out".to_owned(),
        _ => error
            .raw_os_error()
            .map_or_else(|| error.to_string(), os_error),
    }
}

pub(super) fn bytes_repr(bytes: &[u8]) -> String {
    let quote = if bytes.contains(&b'\'') && !bytes.contains(&b'"') {
        '"'
    } else {
        '\''
    };
    let mut text = format!("b{quote}");
    for &byte in bytes {
        match byte {
            b'\n' => text.push_str("\\n"),
            b'\r' => text.push_str("\\r"),
            b'\t' => text.push_str("\\t"),
            32..=126 => {
                let ch = char::from(byte);
                if ch == quote || ch == '\\' {
                    text.push('\\');
                }
                text.push(ch);
            }
            _ => {
                text += "\\x";
                text += &base16ct::lower::encode_string(&[byte]);
            }
        }
    }
    text.push(quote);
    text
}

impl Server {
    pub(super) fn warn_if_unverified(&self) {
        if !self.verify && !matches!(self.host.as_str(), "127.0.0.1" | "::1" | "localhost") {
            warn!(target: LOG, "TLS verification disabled for non-loopback host {}", self.host);
        }
    }

    async fn deadline<T>(&self, work: impl Future<Output = T>) -> io::Result<T> {
        if let Some(limit) = self.timeout {
            timeout(limit, work)
                .await
                .map_err(|_| io::ErrorKind::TimedOut.into())
        } else {
            Ok(work.await)
        }
    }

    async fn tcp(&self, ipv4_only: bool) -> io::Result<TcpStream> {
        let port: u16 = self
            .port
            .parse()
            .map_err(|_| io::Error::other("port must be 0-65535."))?;
        let mut last = None;
        for mut address in look_up(&self.host).await? {
            if ipv4_only && !address.is_ipv4() {
                continue;
            }
            address.set_port(port);
            match self.deadline(TcpStream::connect(address)).await {
                Ok(Ok(stream)) => return Ok(stream),
                Ok(Err(error)) => last = Some(error),
                Err(_) => last = Some(io::ErrorKind::TimedOut.into()),
            }
        }
        Err(last.unwrap_or_else(|| {
            io::Error::other(format!("No IPv4 address found for {}:{port}", self.host))
        }))
    }

    pub(super) async fn open(&self, ipv4_only: bool) -> Result<Stream, Error> {
        let tcp = self.tcp(ipv4_only).await?;
        let mut stream = TimeoutStream::new(tcp);
        stream.set_read_timeout(self.timeout);
        stream.set_write_timeout(self.timeout);
        let stream: Stream = Box::new(Box::pin(stream));
        if self.security == Security::Tls {
            self.upgrade(stream).await
        } else {
            Ok(stream)
        }
    }

    pub(super) async fn upgrade(&self, stream: Stream) -> Result<Stream, Error> {
        let verify = self.verify;
        #[cfg(test)]
        let root = TEST_ROOT.try_with(Clone::clone).ok().flatten();
        let connector = spawn_blocking(move || {
            let mut builder = native_tls::TlsConnector::builder();
            #[cfg(test)]
            if let Some(cert) = root {
                builder.add_root_certificate(cert);
            }
            // Explicit opt-out is used by local mail bridges with self-signed
            // certificates. An unknown mode can never opt out.
            builder
                .danger_accept_invalid_certs(!verify)
                .danger_accept_invalid_hostnames(!verify)
                .build()
        })
        .await
        .map_err(io::Error::other)?
        .map_err(|source| tls_error(source, &self.host))?;
        let tls = TlsConnector::from(connector);
        Ok(Box::new(
            self.deadline(tls.connect(&self.host, stream))
                .await?
                .map_err(|source| tls_error(source, &self.host))?,
        ))
    }
}
