//! Keep one buffer for IMAP messages, including literals and replies that
//! arrive together. What imap-proto refuses gets a second, looser reader.

use std::{borrow::Cow, io};

use imap_proto::{AttributeValue, Capability, MailboxDatum, Response};
use nom::{IResult, Needed};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio_util::bytes::{Buf as _, BytesMut};

use super::{Error, Stream};

/// A response of the server. `None`: one that imaplib reads too, and that no command here asks for.
type Known<'a> = Option<Response<'a>>;

fn parse(bytes: &[u8]) -> IResult<&[u8], Known<'_>> {
    // Some servers send an empty line after a literal.
    if let Some(rest) = bytes.strip_prefix(b"\r\n") {
        return Ok((rest, None));
    }
    match Response::parse(bytes) {
        Ok((rest, response)) => Ok((rest, Some(response))),
        Err(nom::Err::Incomplete(needed)) => Err(nom::Err::Incomplete(needed)),
        Err(error) => parse_loosely(bytes).unwrap_or(Err(error)),
    }
}

/// The size of the literal that follows this line.
fn literal(line: &[u8]) -> Option<usize> {
    let size = line
        .strip_suffix(b"}")?
        .rsplit(|&byte| byte == b'{')
        .next()?;
    str::from_utf8(size).ok()?.parse().ok()
}

/// imap-proto wants each blank and word of the standard. imaplib takes `* WORD` and `* NUMBER WORD` with any text behind
/// (`_get_response`), and Hermes splits this text at its blanks. `None`: imaplib does not take the line either, or it says
/// how a command ended.
fn parse_loosely(bytes: &[u8]) -> Option<IResult<&[u8], Known<'_>>> {
    let (mut first, mut text, mut rest) = (None, None, bytes);
    loop {
        let Some(end) = rest.iter().position(|&byte| byte == b'\n') else {
            return Some(Err(nom::Err::Incomplete(Needed::Unknown)));
        };
        let line = rest[..end].strip_suffix(b"\r")?;
        first = first.or(Some(line));
        rest = &rest[end + 1..];
        let Some(size) = literal(line) else {
            break;
        };
        let Some((content, behind)) = rest.split_at_checked(size) else {
            let missing = Needed::new(size - rest.len());
            return Some(Err(nom::Err::Incomplete(missing)));
        };
        text = text.or(Some(content));
        rest = behind;
    }
    let line = first?.strip_prefix(b"* ")?;
    let digits = line.iter().take_while(|byte| byte.is_ascii_digit()).count();
    let (number, line) = line.split_at(digits);
    let line = match digits {
        0 => line,
        _ => line.strip_prefix(b" ")?,
    };
    let is_of_word = |byte: &&u8| byte.is_ascii_uppercase() || **byte == b'-';
    let (word, line) = line.split_at(line.iter().take_while(is_of_word).count());
    let words = || Some(str::from_utf8(line).ok()?.split_ascii_whitespace());
    let response = match word {
        b"" | b"OK" | b"NO" | b"BAD" | b"BYE" | b"PREAUTH" => return None,
        b"CAPABILITY" if !line.is_ascii() => return None,
        b"CAPABILITY" => {
            let names = words()?.map(|name| Capability::Atom(name.into()));
            Some(Response::Capabilities(names.collect()))
        }
        b"SEARCH" => {
            let numbers = words()?.map(str::parse).collect::<Result<_, _>>();
            Some(Response::MailboxData(MailboxDatum::Search(numbers.ok()?)))
        }
        b"FETCH" => {
            let text = AttributeValue::Rfc822(text.map(Cow::Borrowed));
            let number = str::from_utf8(number).ok()?.parse().ok()?;
            Some(Response::Fetch(number, vec![text]))
        }
        _ => None,
    };
    Some(Ok((rest, response)))
}

fn invalid() -> Error {
    // Parser errors include the raw response, which can contain an email.
    Error::Protocol("unexpected IMAP response".to_owned())
}

pub(super) struct Responses {
    stream: Stream,
    pending: BytesMut,
}

impl Responses {
    pub(super) fn new(stream: Stream) -> Self {
        Self {
            stream,
            pending: BytesMut::with_capacity(4096),
        }
    }

    // STARTTLS must discard all buffered plaintext before reading any
    // responses from the new TLS session.
    pub(super) fn into_inner(self) -> Stream {
        self.stream
    }

    pub(super) async fn write(&mut self, command: &str) -> Result<(), Error> {
        self.stream.write_all(command.as_bytes()).await?;
        self.stream.flush().await?;
        Ok(())
    }

    pub(super) async fn read<T>(
        &mut self,
        inspect: impl FnOnce(&Response<'_>, &[u8]) -> Result<T, Error>,
    ) -> Result<Option<T>, Error> {
        let mut required = 1;
        loop {
            while self.pending.len() < required {
                if self.stream.read_buf(&mut self.pending).await? == 0 {
                    return if self.pending.is_empty() {
                        Ok(None)
                    } else {
                        Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "bytes remaining in stream",
                        )
                        .into())
                    };
                }
            }
            let (used, result) = match parse(&self.pending) {
                Ok((rest, Some(response))) => {
                    let used = self.pending.len() - rest.len();
                    (used, inspect(&response, &self.pending[..used]))
                }
                Ok((rest, None)) => {
                    let used = self.pending.len() - rest.len();
                    self.pending.advance(used);
                    required = 1;
                    continue;
                }
                Err(nom::Err::Incomplete(needed)) => {
                    // Wait for a whole declared literal before parsing it
                    // again. Never reserve the server's requested length.
                    let more = match needed {
                        Needed::Size(size) => size.get(),
                        Needed::Unknown => 1,
                    };
                    required = self.pending.len().checked_add(more).ok_or_else(invalid)?;
                    continue;
                }
                Err(_) => return Err(invalid()),
            };
            self.pending.advance(used);
            return result.map(Some);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use tokio::io::{AsyncWriteExt as _, duplex};

    use super::{Error, Responses};
    use crate::{email::imap::Reply, testing::read_json};

    #[tokio::test]
    async fn split_and_coalesced_replies_preserve_literals() {
        let answers = read_json::<Value>("email_protocol.json");
        let capability = answers["imap_legacy_capabilities"][0]["imap"][0][1][1]
            .as_str()
            .unwrap()
            .replace("<TAG>", "A0001");
        // A line in a literal must never be treated as a server response.
        let body = "Subject: test\r\n\r\n* CAPABILITY ID\r\nA0002 OK done\r\n";
        let wire = format!(
            "{capability}* 1 FETCH (RFC822 {{{}}}\r\n{body})\r\nA0002 OK done\r\n",
            body.len()
        );
        for capacity in [1, wire.len()] {
            let (mut peer, client) = duplex(capacity);
            let mut reader = Responses::new(Box::new(client));
            let send = async {
                peer.write_all(wire.as_bytes()).await.unwrap();
                peer.shutdown().await.unwrap();
            };
            let receive = async {
                let mut reply = Reply::default();
                for (name, tag) in [("CAPABILITY", "A0001"), ("UID", "A0002")] {
                    for expected in [false, true] {
                        let done = reader
                            .read(|response, bytes| reply.command(name, tag, response, bytes))
                            .await
                            .unwrap();
                        assert_eq!(done, Some(expected));
                    }
                }
                assert_eq!(reply.capabilities, ["IMAP4"]);
                assert_eq!(reply.fetch.as_deref(), Some(body.as_bytes()));
                assert!(reader.read(|_, _| Ok(())).await.unwrap().is_none());
            };
            tokio::join!(send, receive);
        }
    }

    async fn buffered(input: &[u8]) -> Responses {
        let (mut peer, client) = duplex(input.len());
        peer.write_all(input).await.unwrap();
        Responses::new(Box::new(client))
    }

    #[tokio::test]
    async fn starttls_discards_pending_plaintext() {
        let mut reader = buffered(b"A0001 OK begin TLS\r\n* CAPABILITY IMAP4 ID\r\n").await;
        let mut reply = Reply::default();
        let done = reader
            .read(|response, bytes| reply.command("STARTTLS", "A0001", response, bytes))
            .await
            .unwrap();
        assert_eq!(done, Some(true));
        assert!(!reader.pending.is_empty());
        let mut next = Responses::new(reader.into_inner());
        assert!(next.read(|_, _| Ok(())).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn hermes_large_literal_waits_for_bytes_without_preallocating() {
        let mut reader = buffered(b"* 1 FETCH (RFC822 {536870912}\r\n").await;
        let error = reader.read(|_, _| Ok(())).await.unwrap_err();
        assert!(matches!(error, Error::Io(e) if e.kind()==std::io::ErrorKind::UnexpectedEof));
        assert!(reader.pending.capacity() < 512 * 1024 * 1024);
    }

    #[tokio::test]
    async fn a_loose_line_takes_its_literal_in_pieces() {
        let (mut peer, client) = duplex(64);
        let mut reader = Responses::new(Box::new(client));
        let mut reply = Reply::default();
        // imap-proto refuses the two blanks.
        let first = b"* 1 FETCH  (RFC822 {5}\r\nHell";
        peer.write_all(first).await.unwrap();
        let receive = reader.read(|response, bytes| reply.command("UID", "A0001", response, bytes));
        let send = async {
            peer.write_all(b"o)\r\n").await.unwrap();
            peer.shutdown().await.unwrap();
        };
        let (done, ()) = tokio::join!(biased; receive, send);
        assert_eq!(done.unwrap(), Some(false));
        assert_eq!(reply.fetch.as_deref(), Some(&b"Hello"[..]));
    }

    /// imaplib gives up here too ("unexpected response").
    #[tokio::test]
    async fn a_line_without_a_word_is_an_error() {
        let mut reader = buffered(b"* hello\r\n").await;
        let error = reader.read(|_, _| Ok(())).await.unwrap_err();
        assert!(matches!(error, Error::Protocol(_)));
    }
}
