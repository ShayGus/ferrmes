//! One connection per probe or poll. Preserve SEARCH order and distinguish a
//! refused FETCH from a successful one without a usable literal. The high-level
//! `uid_search` returns an unordered set and the high-level fetch hides that case.

mod responses;

use std::sync::Arc;

use imap_proto::{
    AttributeValue, Capability, MailboxDatum, Outcome, Response, ResponseCode, Status,
};
use tokio::task::spawn_blocking;
use tracing::{debug, error, info, warn};

use super::{
    Adapter, EmailSettings, LOG, decode,
    message::{self, Mail},
    settings::Security,
    transport::{Error, Stream, bytes_repr},
};
use crate::{ConnectError, python::ascii_error};
use responses::Responses;

const MAX_HEADERS: usize = 64 * 1024;
const HEADER_FIELDS: &str = "FROM AUTHENTICATION-RESULTS AUTO-SUBMITTED PRECEDENCE X-AUTO-RESPONSE-SUPPRESS LIST-UNSUBSCRIBE";
const ID: &str = r#"("name" "hermes-agent" "version" "1.0.8" "vendor" "NousResearch" "support-email" "noreply@nousresearch.com")"#;

struct Inbox {
    responses: Responses,
    next_tag: u64,
}

#[derive(Default)]
struct Reply {
    ok: bool,
    text: String,
    capabilities: Vec<String>,
    search: Option<Vec<u32>>,
    fetch: Option<Vec<u8>>,
    has_fetch: bool,
}

impl Reply {
    fn record_capabilities(&mut self, list: &[Capability<'_>]) {
        self.capabilities = list
            .iter()
            .filter_map(|cap| match cap {
                Capability::Imap4rev1 => Some("IMAP4REV1".to_owned()),
                Capability::Atom(name) => Some(name.to_ascii_uppercase()),
                Capability::Auth(_) => None,
            })
            .collect();
    }

    fn record_code(&mut self, outcome: &Outcome<'_>) {
        if let Some(ResponseCode::Capabilities(list)) = &outcome.code {
            self.record_capabilities(list);
        } else if outcome.code.is_none()
            && let Some(text) = outcome.information.as_deref()
            && let Some(code) = text.strip_prefix("[CAPABILITY ")
            && let Some((names, _)) = code.split_once(']')
        {
            // imap-proto leaves the code in the text when IMAP4rev1 is
            // absent. imaplib accepts IMAP4 too and permits an extension
            // list without the protocol name in the LOGIN reply.
            self.capabilities = names
                .split_ascii_whitespace()
                .map(str::to_ascii_uppercase)
                .collect();
        }
    }

    fn record(&mut self, response: &Response<'_>) {
        match response {
            Response::Capabilities(list) => self.record_capabilities(list),
            Response::Data {
                status: Status::Ok | Status::No | Status::Bad,
                outcome,
            }
            | Response::Done { outcome, .. } => self.record_code(outcome),
            Response::MailboxData(MailboxDatum::Search(uids)) if self.search.is_none() => {
                self.search = Some(uids.clone());
            }
            Response::Fetch(_, attributes) if !self.has_fetch => {
                self.has_fetch = true;
                self.fetch = attributes.iter().find_map(|attr| match attr {
                    AttributeValue::BodySection {
                        data: Some(bytes), ..
                    }
                    | AttributeValue::Rfc822(Some(bytes)) => Some(bytes.to_vec()),
                    _ => None,
                });
            }
            _ => {}
        }
    }

    fn supports(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|c| c == capability)
    }

    fn uids(self) -> Vec<u32> {
        if self.ok {
            self.search.unwrap_or_default()
        } else {
            Vec::new()
        }
    }
}

// A response can contain a literal. Only its status line belongs in a diagnostic.
fn status_line(bytes: &[u8]) -> &[u8] {
    let line = bytes.split(|&c| c == b'\n').next().unwrap_or_default();
    line.strip_suffix(b"\r").unwrap_or(line)
}

impl Reply {
    fn greeting(response: &Response<'_>, bytes: &[u8]) -> Result<Self, Error> {
        if !matches!(
            response,
            Response::Data {
                status: Status::Ok | Status::PreAuth,
                ..
            }
        ) {
            let text = decode::ascii(status_line(bytes));
            return Err(Error::Protocol(format!("invalid greeting: {text}")));
        }
        let mut reply = Self::default();
        reply.record(response);
        Ok(reply)
    }

    fn command(
        &mut self,
        name: &str,
        tag: &str,
        response: &Response<'_>,
        bytes: &[u8],
    ) -> Result<bool, Error> {
        let text = || {
            status_line(bytes)
                .splitn(3, |&b| b == b' ')
                .nth(2)
                .unwrap_or_default()
        };
        match response {
            Response::Done {
                tag: done, status, ..
            } if done.0 == tag => {
                if status == &Status::Bad {
                    return Err(Error::Protocol(format!(
                        "{name} command error: BAD [{}]",
                        bytes_repr(text())
                    )));
                }
                self.record(response);
                self.ok = status == &Status::Ok;
                self.text = String::from_utf8_lossy(text()).into_owned();
                Ok(true)
            }
            Response::Data {
                status: Status::Bye,
                ..
            } if name != "LOGOUT" => Err(Error::Protocol(format!(
                "command: {name} => {}",
                bytes_repr(text())
            ))),
            other => {
                self.record(other);
                Ok(false)
            }
        }
    }
}

impl Inbox {
    async fn command(&mut self, name: &str, args: &str) -> Result<Reply, Error> {
        let tag = format!("A{:04}", self.next_tag);
        self.next_tag += 1;
        let space = if args.is_empty() { "" } else { " " };
        let command = format!("{tag} {name}{space}{args}\r\n");
        self.responses.write(&command).await?;
        let mut reply = Reply::default();
        loop {
            let done = self
                .responses
                .read(|response, bytes| reply.command(name, &tag, response, bytes))
                .await?
                .ok_or_else(|| Error::Protocol(format!("command: {name} => socket error: EOF")))?;
            if done {
                return Ok(reply);
            }
        }
    }

    async fn capabilities(&mut self) -> Result<Reply, Error> {
        let reply = self.command("CAPABILITY", "").await?;
        if reply.capabilities.is_empty() {
            return Err(Error::Protocol(
                "no CAPABILITY response from server".to_owned(),
            ));
        }
        Ok(reply)
    }

    // imaplib consumes a server-supplied list before querying explicitly.
    // LOGIN may replace the capabilities advertised in the greeting.
    async fn refresh(&mut self, reply: Reply) -> Result<Reply, Error> {
        if reply.capabilities.is_empty() {
            self.capabilities().await
        } else {
            Ok(reply)
        }
    }

    async fn request_tls(&mut self, capabilities: &Reply) -> Result<(), Error> {
        if !capabilities.supports("STARTTLS") {
            return Err(Error::Protocol("TLS not supported by server".to_owned()));
        }
        if !self.command("STARTTLS", "").await?.ok {
            return Err(Error::Protocol("Couldn't establish TLS session".to_owned()));
        }
        Ok(())
    }

    async fn login(&mut self, settings: &EmailSettings) -> Result<(), Error> {
        let password = settings.password.replace('\\', "\\\\").replace('"', "\\\"");
        for value in [&settings.address, &password] {
            if value.contains(['\r', '\n']) {
                return Err(Error::Protocol("invalid IMAP login".to_owned()));
            }
            if let Some(error) = ascii_error(value) {
                return Err(Error::Protocol(error));
            }
        }
        let mut address = settings.address.clone();
        if address.contains(['(', ')', '{', ' ', '%', '*', '\\', '"'])
            && !(address.starts_with('"') && address.ends_with('"'))
        {
            address = format!("\"{}\"", address.replace('\\', "\\\\").replace('"', "\\\""));
        }
        let reply = self
            .command("LOGIN", &format!("{address} \"{password}\""))
            .await?;
        if !reply.ok {
            return Err(Error::Protocol(reply.text));
        }
        let capabilities = self.refresh(reply).await?;
        if capabilities.supports("ID") {
            if let Err(error) = self.command("ID", ID).await {
                debug!(target: LOG, "[Email] IMAP ID command not accepted: {error}");
            }
        } else {
            debug!(target: LOG, "[Email] Server does not advertise IMAP ID capability; skipping ID");
        }
        if !self.command("SELECT", "INBOX").await?.ok {
            return Err(Error::Protocol(
                "command UID illegal in state AUTH, only allowed in states SELECTED".to_owned(),
            ));
        }
        Ok(())
    }

    async fn open(settings: &EmailSettings) -> Result<Self, Error> {
        let server = &settings.imap;
        if server.security == Security::Tls {
            server.warn_if_unverified();
        }
        let stream = server.open(false).await?;
        let mut inbox = Self {
            responses: Responses::new(stream),
            next_tag: 1,
        };
        let reply = inbox
            .responses
            .read(Reply::greeting)
            .await?
            .ok_or_else(|| Error::Protocol("socket error: EOF".to_owned()))?;
        let capabilities = inbox.refresh(reply).await?;
        if !capabilities.supports("IMAP4REV1") && !capabilities.supports("IMAP4") {
            return Err(Error::Protocol("server not IMAP4 compliant".to_owned()));
        }
        if server.security == Security::StartTls {
            server.warn_if_unverified();
            if let Err(error) = inbox.request_tls(&capabilities).await {
                inbox.logout().await;
                return Err(error);
            }
            let tls = server.upgrade(inbox.responses.into_inner()).await?;
            inbox.responses = Responses::new(tls);
            if let Err(error) = inbox.capabilities().await {
                inbox.logout().await;
                return Err(error);
            }
        }
        if let Err(error) = inbox.login(settings).await {
            inbox.logout().await;
            return Err(error);
        }
        Ok(inbox)
    }

    async fn logout(mut self) {
        // Ignore LOGOUT errors, even when LOGIN failed. Dropping self also
        // closes a broken connection where the server never acknowledged it.
        drop(self.command("LOGOUT", "").await);
    }

    async fn fetch_one(&mut self, adapter: &Arc<Adapter>, uid: u32) -> Result<Option<Mail>, Error> {
        let request = format!(
            "FETCH {uid} (BODY.PEEK[HEADER.FIELDS ({HEADER_FIELDS})]<0.{}>)",
            MAX_HEADERS + 1
        );
        let reply = self.command("UID", &request).await?;
        if !reply.ok {
            return Ok(None);
        }
        let accepted = match reply.fetch {
            Some(raw) if raw.len() <= MAX_HEADERS => {
                match message::preflight(&raw, &adapter.settings.pin) {
                    Some(metadata) => adapter.accepts(&metadata.address, &metadata.auth).await,
                    None => false,
                }
            }
            _ => {
                warn!(target: LOG, "[Email] Unusable pre-authorization headers for UID b'{uid}', skipping");
                false
            }
        };
        if !accepted {
            adapter.consume(uid);
            if !self
                .command("UID", &format!(r"STORE {uid} +FLAGS.SILENT (\Seen)"))
                .await?
                .ok
            {
                warn!(target: LOG, "[Email] Could not mark rejected UID b'{uid}' seen");
            }
            return Ok(None);
        }
        let reply = self
            .command("UID", &format!("FETCH {uid} (RFC822)"))
            .await?;
        if !reply.ok {
            return Ok(None);
        }
        adapter.consume(uid);
        let Some(raw) = reply.fetch else {
            warn!(target: LOG, "[Email] Unexpected IMAP response structure for UID b'{uid}', skipping");
            return Ok(None);
        };
        let adapter = Arc::clone(adapter);
        match spawn_blocking(move || adapter.parse(&raw)).await {
            Ok(Ok(mail)) => Ok(mail),
            Ok(Err(error)) => {
                error!(target: LOG, "[Email] Failed to process message UID b'{uid}', skipping: {error}");
                Ok(None)
            }
            Err(error) => Err(Error::Io(std::io::Error::other(error))),
        }
    }

    async fn fetch(
        &mut self,
        adapter: &Arc<Adapter>,
        messages: &mut Vec<Mail>,
    ) -> Result<(), Error> {
        for uid in self.command("UID", "SEARCH UNSEEN").await?.uids() {
            if !adapter.has_seen(uid)
                && let Some(mail) = self.fetch_one(adapter, uid).await?
            {
                messages.push(mail);
            }
        }
        Ok(())
    }
}

impl Adapter {
    async fn baseline(&self, is_reconnect: bool) -> Result<(), Error> {
        let mut inbox = Inbox::open(&self.settings).await?;
        let snapshot = if is_reconnect {
            self.account(|state| state.snapshot.clone())
        } else {
            None
        };
        let result = if let Some(seen) = snapshot {
            *self.seen() = seen;
            info!(target: LOG, "[Email] IMAP reconnect test passed. Restored {} seen UIDs; messages received during the outage will be processed.", self.seen().len());
            Ok(())
        } else {
            inbox.command("UID", "SEARCH ALL").await.map(|reply| {
                self.seen().extend(reply.uids());
                self.trim_seen();
                info!(target: LOG, "[Email] IMAP connection test passed. {} existing messages skipped.", self.seen().len());
            })
        };
        inbox.logout().await;
        result?;
        self.snapshot();
        Ok(())
    }

    pub(super) async fn probe_imap(&self, is_reconnect: bool) -> Result<(), ConnectError> {
        self.baseline(is_reconnect).await.map_err(|cause| {
            error!(target: LOG, "[Email] IMAP connection failed: {cause}");
            let server = &self.settings.imap;
            ConnectError::Fatal {
                code: "email_imap_connect_error",
                text: format!(
                    "IMAP connection to {}:{} failed: {cause}",
                    server.host, server.port
                ),
                is_retryable: true,
            }
        })
    }

    pub(super) async fn check_inbox(self: &Arc<Self>) -> bool {
        let mut messages = Vec::new();
        let result = match Inbox::open(&self.settings).await {
            Ok(mut inbox) => {
                let result = inbox.fetch(self, &mut messages).await;
                inbox.logout().await;
                result
            }
            Err(cause) => Err(cause),
        };
        if let Err(cause) = &result {
            error!(target: LOG, "[Email] IMAP fetch error: {cause}");
        }
        self.snapshot();
        // A later UID may have failed after earlier ones became seen.
        // Hand those messages off before the gateway starts reconnecting.
        for mail in messages {
            self.dispatch(mail).await;
        }
        if let Err(cause) = result {
            self.gateway.notify_fatal_error(ConnectError::Fatal {
                code: "email_imap_fetch_failed",
                text: cause.to_string(),
                is_retryable: true,
            });
            return false;
        }
        true
    }
}
