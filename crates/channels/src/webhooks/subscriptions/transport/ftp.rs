//! Only the passive, read-only FTP operations Python's `urllib` performs
//! when a webhook command follows a redirect. A transfer owns its two
//! sockets. Cancelling the command drops both without a background task.

use crate::{
    python::{os_error, str_repr, utf8_error},
    web_client::names::look_up,
    webhooks::pattern,
};
use axum::http::Uri;
use percent_encoding::{CONTROLS, percent_decode_str, percent_encode};
use reqwest::Url;
use std::{borrow::Cow, io, net::SocketAddr, pin::Pin, sync::LazyLock};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader},
    net::TcpStream,
    time::timeout,
};
use tokio_io_timeout::TimeoutStream;

use super::LIMIT;

// The URL parser normalizes dot segments in FTP paths. urllib passes them
// to the server, where '..' requests CDUP. Preserve the original selector.
pub(super) fn location(location: &str, parsed: &Url) -> String {
    const ESCAPE: &percent_encoding::AsciiSet = &CONTROLS.add(b' ');
    let Some((_, rest)) = location.split_once("://") else {
        return parsed.to_string();
    };
    let rest = rest.split_once('#').map_or(rest, |(s, _)| s);
    let Some((authority, selector)) = rest.split_once('/') else {
        return parsed.to_string();
    };
    // The HTTP transport read the Location bytes as Latin-1.
    let bytes: Vec<_> = selector
        .chars()
        .filter_map(|ch| u8::try_from(ch).ok())
        .collect();
    let path = percent_encode(&bytes, ESCAPE);
    format!("ftp://{authority}/{path}")
}

fn unquote(value: &str) -> Cow<'_, str> {
    percent_decode_str(value).decode_utf8_lossy()
}

struct Target<'a> {
    address: SocketAddr,
    user: Cow<'a, str>,
    password: Cow<'a, str>,
    directory: Cow<'a, str>,
    name: Cow<'a, str>,
    kind: char,
}

impl<'a> Target<'a> {
    fn new(address: SocketAddr, url: Option<&'a Url>, selector: &'a str) -> Self {
        // With an FTP proxy urllib uses the absolute selector and logs into
        // the proxy anonymously. Only direct requests use URL credentials.
        let user = url.map_or("", Url::username);
        let mut user = unquote(user);
        if user.is_empty() {
            user = Cow::Borrowed("anonymous");
        }
        let mut password = unquote(url.and_then(Url::password).unwrap_or_default());
        if user == "anonymous" && matches!(password.as_ref(), "" | "-") {
            password.to_mut().push_str("anonymous@");
        }

        let mut parts = selector.split(';');
        let path = parts.next().unwrap_or_default();
        let path = path.strip_prefix('/').unwrap_or(path);
        let (directory, name) = path.rsplit_once('/').unwrap_or(("", path));
        let kind = parts
            .filter_map(|part| {
                let (key, value) = part.split_once('=')?;
                if !key.eq_ignore_ascii_case("type") {
                    return None;
                }
                match value {
                    "a" | "A" => Some('A'),
                    "i" | "I" => Some('I'),
                    "d" | "D" => Some('D'),
                    _ => None,
                }
            })
            .next_back()
            .unwrap_or(if name.is_empty() { 'D' } else { 'I' });
        Self {
            address,
            user,
            password,
            directory: unquote(directory),
            name: unquote(name),
            kind,
        }
    }
}

// urllib wraps FTP and IO failures, while invalid command fields and
// Unicode errors retain their original messages. Only 5xx responses can
// trigger the RETR-to-LIST fallback.
enum Failure {
    Ftp(String),
    Permanent(String),
    Value(String),
}

fn ftp_error(text: &str) -> String {
    format!("<urlopen error ftp error: {text}>")
}

impl Failure {
    fn message(self) -> String {
        match self {
            Self::Ftp(text) | Self::Permanent(text) => ftp_error(&text),
            Self::Value(text) => text,
        }
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Ftp(io_message(&error))
    }
}

fn io_message(error: &io::Error) -> String {
    if error.kind() == io::ErrorKind::TimedOut {
        return "timed out".to_owned();
    }
    error
        .raw_os_error()
        .map_or_else(|| error.to_string(), os_error)
}

type Result<T> = std::result::Result<T, Failure>;
type Socket = Pin<Box<TimeoutStream<TcpStream>>>;

// Python passes the timeout to each socket. A timeout while setting TYPE
// can therefore trigger a retry, and continuing data gets a fresh deadline.
async fn connect(address: SocketAddr) -> Result<Socket> {
    let socket = timeout(LIMIT, TcpStream::connect(address))
        .await
        .map_err(|_| Failure::Ftp("timed out".to_owned()))??;
    let mut stream = TimeoutStream::new(socket);
    stream.set_read_timeout(Some(LIMIT));
    stream.set_write_timeout(Some(LIMIT));
    Ok(Box::pin(stream))
}

struct Control(BufReader<Socket>);

impl Control {
    async fn line(&mut self) -> Result<String> {
        // ftplib uses a text stream. CR, LF and CRLF each terminate the
        // line, and the translated newline counts towards the limit.
        const MAX: usize = 8192;
        let mut bytes = vec![];
        let terminated = loop {
            let chunk = self.0.fill_buf().await?;
            if chunk.is_empty() {
                if bytes.is_empty() {
                    return Err(Failure::Ftp(String::new()));
                }
                break false;
            }
            let count = chunk
                .iter()
                .position(|b| matches!(b, b'\n' | b'\r'))
                .unwrap_or(chunk.len());
            let end = chunk.get(count).copied();
            bytes.extend_from_slice(&chunk[..count]);
            self.0.consume(count + usize::from(end.is_some()));
            if let Some(byte) = end {
                if byte == b'\r' && self.0.fill_buf().await?.first() == Some(&b'\n') {
                    self.0.consume(1);
                }
                break true;
            }
            // A UTF-8 character takes at most four bytes. Bound storage
            // even if the server never sends a line ending.
            if bytes.len() > 4 * MAX {
                break false;
            }
        };
        let line = String::from_utf8(bytes)
            .map_err(|e| Failure::Value(utf8_error(e.as_bytes(), e.utf8_error())))?;
        if line.chars().count() + usize::from(terminated) > MAX {
            return Err(Failure::Ftp(format!("got more than {MAX} bytes")));
        }
        Ok(line)
    }

    async fn reply(&mut self) -> Result<String> {
        let mut answer = self.line().await?;
        if answer.chars().nth(3) == Some('-') {
            let code: String = answer.chars().take(3).collect();
            loop {
                let line = self.line().await?;
                answer.push('\n');
                answer.push_str(&line);
                if line
                    .strip_prefix(&code)
                    .is_some_and(|rest| !rest.starts_with('-'))
                {
                    break;
                }
            }
        }
        match answer.as_bytes().first() {
            Some(b'1'..=b'3') => Ok(answer),
            Some(b'5') => Err(Failure::Permanent(answer)),
            _ => Err(Failure::Ftp(answer)),
        }
    }

    async fn command(&mut self, command: &str) -> Result<String> {
        // Validate after percent decoding. Never put a command, especially
        // PASS, in diagnostics or tracing.
        if command.contains(['\r', '\n']) {
            return Err(Failure::Value(
                "an illegal newline character should not be contained".to_owned(),
            ));
        }
        let line = format!("{command}\r\n");
        self.0.write_all(line.as_bytes()).await?;
        self.reply().await
    }

    async fn expect_ok(&mut self, command: &str) -> Result<()> {
        let response = self.command(command).await?;
        if response.starts_with('2') {
            Ok(())
        } else {
            Err(Failure::Ftp(response))
        }
    }

    async fn cwd(&mut self, directory: &str) -> Result<()> {
        if directory == ".." {
            match self.expect_ok("CDUP").await {
                Err(Failure::Permanent(text)) if text.starts_with("500") => {}
                outcome => return outcome,
            }
        }
        let path = if directory.is_empty() { "." } else { directory };
        self.expect_ok(&format!("CWD {path}")).await
    }

    async fn login(target: &Target<'_>) -> Result<Self> {
        let mut control = Self(BufReader::new(connect(target.address).await?));
        control.reply().await?;
        let mut reply = control.command(&format!("USER {}", target.user)).await?;
        if reply.starts_with('3') {
            reply = control
                .command(&format!("PASS {}", target.password))
                .await?;
        }
        if reply.starts_with('3') {
            reply = control.command("ACCT ").await?;
        }
        if !reply.starts_with('2') {
            return Err(Failure::Ftp(reply));
        }
        control.cwd(&target.directory).await?;
        Ok(control)
    }

    async fn transfer(&mut self, command: &str) -> Result<Socket> {
        static PASSIVE: LazyLock<regex::Regex> =
            LazyLock::new(|| pattern(r"(?:[0-9]+,){4}([0-9]+),([0-9]+)"));
        let passive = self.command("PASV").await?;
        let numbers = PASSIVE
            .captures(&passive)
            .filter(|_| passive.starts_with("227"));
        let port = numbers
            .and_then(|digits| {
                digits[1]
                    .parse::<u16>()
                    .ok()?
                    .checked_mul(256)?
                    .checked_add(digits[2].parse().ok()?)
            })
            .ok_or(Failure::Ftp(passive))?;
        // CPython deliberately ignores the address advertised by PASV.
        let control: &TimeoutStream<TcpStream> = self.0.get_ref();
        let mut endpoint = control.get_ref().peer_addr()?;
        endpoint.set_port(port);
        let data = connect(endpoint).await?;
        let mut response = self.command(command).await?;
        if response.starts_with('2') {
            response = self.reply().await?;
        }
        if !response.starts_with('1') {
            return Err(Failure::Ftp(response));
        }
        Ok(data)
    }

    async fn list(&mut self, name: &str) -> Result<Socket> {
        self.expect_ok("TYPE A").await?;
        if name.is_empty() {
            return self.transfer("LIST").await;
        }
        let response = self.command("PWD").await?;
        if !response.starts_with('2') {
            return Err(Failure::Ftp(response));
        }
        // Doubled double quotes escape a quote in a 257 path.
        let mut current = String::new();
        if let Some(path) = response.strip_prefix("257 \"") {
            let mut chars = path.chars().peekable();
            while let Some(ch) = chars.next() {
                if ch == '"' && chars.next_if_eq(&'"').is_none() {
                    break;
                }
                current.push(ch);
            }
        }
        let exists = self.cwd(name).await;
        self.cwd(&current).await?;
        if let Err(Failure::Permanent(ref reason)) = exists {
            let detail = format!("error_perm({})", str_repr(reason));
            return Err(Failure::Ftp(ftp_error(&detail)));
        }
        exists?;
        self.transfer(&format!("LIST {name}")).await
    }

    async fn start(target: &Target<'_>) -> Result<(Self, Socket)> {
        let mut control = Self::login(target).await?;
        let mode = if target.kind == 'I' {
            "TYPE I"
        } else {
            "TYPE A"
        };
        // urllib retries TYPE once on a new control connection.
        match control.expect_ok(mode).await {
            Ok(()) => {}
            Err(err @ Failure::Value(_)) => return Err(err),
            Err(_) => {
                drop(control);
                control = Self::login(target).await?;
                control.expect_ok(mode).await?;
            }
        }
        if target.kind != 'D' && !target.name.is_empty() {
            match control.transfer(&format!("RETR {}", target.name)).await {
                Ok(data) => return Ok((control, data)),
                Err(Failure::Permanent(reason)) => {
                    if !reason.starts_with("550") {
                        return Err(Failure::Ftp(ftp_error(&reason)));
                    }
                }
                Err(err) => return Err(err),
            }
        }
        let data = control.list(&target.name).await?;
        Ok((control, data))
    }
}

async fn address(url: &Url) -> std::result::Result<SocketAddr, String> {
    let name = url.host_str().ok_or_else(|| ftp_error("no host given"))?;
    // urllib resolves an FTP server using IPv4 gethostbyname.
    let mut address = look_up(name)
        .await
        .map_err(|error| {
            let text = error.to_string();
            let reason = text
                .strip_prefix("failed to lookup address information: ")
                .unwrap_or(&text);
            format!("<urlopen error [Errno -2] {reason}>")
        })?
        .into_iter()
        .find(SocketAddr::is_ipv4)
        .ok_or("<urlopen error [Errno -5] No address associated with hostname>")?;
    address.set_port(url.port().filter(|&port| port > 0).unwrap_or(21));
    Ok(address)
}

pub(super) async fn fetch(
    url: &Url,
    uri: &Uri,
    proxy: Option<&Url>,
) -> std::result::Result<String, String> {
    let (server, credentials, selector) = if let Some(proxy) = proxy {
        (proxy, None, Cow::Owned(uri.to_string()))
    } else {
        (
            url,
            Some(url),
            Cow::Borrowed(
                uri.path_and_query()
                    .map_or("/", axum::http::uri::PathAndQuery::as_str),
            ),
        )
    };
    let target = Target::new(address(server).await?, credentials, &selector);
    let (mut control, mut data) = Control::start(&target).await.map_err(Failure::message)?;
    let mut bytes = vec![];
    data.read_to_end(&mut bytes)
        .await
        .map_err(|err| io_message(&err))?;
    drop(data);
    // urllib reads the closing status but ignores FTP errors at this stage.
    if let Err(Failure::Value(error)) = control.reply().await {
        return Err(error);
    }
    String::from_utf8(bytes).map_err(|e| utf8_error(e.as_bytes(), e.utf8_error()))
}
