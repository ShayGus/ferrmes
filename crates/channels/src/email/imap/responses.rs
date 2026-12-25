//! Keep one buffer for IMAP messages, including literals and replies that
//! arrive together. Only an untagged capability list needs a parser fallback.

use std::{borrow::Cow, io};

use imap_proto::{Capability, ParseResult, Response};
use nom::Needed;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio_util::bytes::{Buf as _, BufMut as _, BytesMut};

use super::{Error, Stream};

// Preserve the previous async-imap reader's maximum frame size.
const MAX_RESPONSE: usize = 512 * 1024 * 1024;

fn parse(bytes: &[u8]) -> ParseResult<'_> {
    let error = match Response::parse(bytes) {
        Ok(frame) => return Ok(frame),
        Err(error) => error,
    };
    // imap-proto requires IMAP4rev1 even for the extension list after
    // LOGIN. imaplib checks the version only at the initial greeting.
    let Some(items) = bytes.strip_prefix(b"* CAPABILITY ") else {
        return Err(error);
    };
    let Some(end) = items.iter().position(|&byte| byte == b'\n') else {
        return Err(nom::Err::Incomplete(Needed::Unknown));
    };
    let Some(line) = items[..end].strip_suffix(b"\r") else {
        return Err(error);
    };
    let Ok(names) = std::str::from_utf8(line) else {
        return Err(error);
    };
    if !names.is_ascii()
        || names
            .split_ascii_whitespace()
            .any(|name| name.eq_ignore_ascii_case("IMAP4REV1"))
    {
        return Err(error);
    }
    let capabilities = names
        .split_ascii_whitespace()
        .map(|name| Capability::Atom(Cow::Borrowed(name)))
        .collect();
    Ok((&items[end + 1..], Response::Capabilities(capabilities)))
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
                let limit = MAX_RESPONSE - self.pending.len();
                let mut room = (&mut self.pending).limit(limit);
                if self.stream.read_buf(&mut room).await? == 0 {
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
                Ok((rest, response)) => {
                    let used = self.pending.len() - rest.len();
                    (used, inspect(&response, &self.pending[..used]))
                }
                Err(nom::Err::Incomplete(needed)) => {
                    // Wait for a whole declared literal before parsing it
                    // again. Never reserve the server's requested length.
                    let more = match needed {
                        Needed::Size(size) => size.get(),
                        Needed::Unknown => 1,
                    };
                    if more > MAX_RESPONSE - self.pending.len() {
                        return Err(invalid());
                    }
                    required = self.pending.len() + more;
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

    use super::{Error, MAX_RESPONSE, Responses};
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
    async fn reject_oversized_literal_before_allocating_it() {
        let input = format!("* 1 FETCH (RFC822 {{{MAX_RESPONSE}}}\r\n");
        let mut reader = buffered(input.as_bytes()).await;
        let error = reader.read(|_, _| Ok(())).await.unwrap_err();
        assert!(matches!(error, Error::Protocol(_)));
        assert_eq!(error.to_string(), "unexpected IMAP response");
        assert!(reader.pending.capacity() < MAX_RESPONSE);
    }
}
