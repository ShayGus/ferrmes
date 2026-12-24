//! `imaplib.IMAP4`: the mailbox. `async-imap` talks to the server.

use std::{
    io,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use async_channel::unbounded;
use async_imap::{
    Client, Session,
    error::Error as ImapError,
    imap_proto::{AttributeValue, Capability, MailboxDatum, Response, ResponseCode, Status},
    types::UnsolicitedResponse,
};
use ferrmes_base::python::quoted_bytes;
use ferrmes_net::trust::Trust;
use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use tokio::sync::Mutex as Turn;

use crate::{
    names::{Made, no_method, only_ascii, trust, wrong_type},
    wire::{Place, Wire, from_io},
};

const WRONG: &str = "imaplib:IMAP4.error";
/// The connection is of no use any more.
const LOST: &str = "imaplib:IMAP4.abort";

/// How far the connection is.
enum State {
    Closed,
    BeforeLogin(Client<Wire>),
    In {
        session: Session<Wire>,
        is_selected: bool,
    },
}

impl State {
    /// The name of it in `imaplib`.
    fn name(&self) -> &'static str {
        match self {
            Self::Closed => "LOGOUT",
            Self::BeforeLogin(_) => "NONAUTH",
            Self::In {
                is_selected: false, ..
            } => "AUTH",
            Self::In { .. } => "SELECTED",
        }
    }

    /// The error of an order that does not fit now.
    fn refuses(&self, order: &str, others: &str) -> Error {
        let (now, order) = (self.name(), order.to_uppercase());
        let text =
            format!("command {order} illegal in state {now}, only allowed in states {others}");
        Error::new(WRONG, text)
    }
}

/// `imaplib.IMAP4`
struct Mailbox {
    class: &'static str,
    host: String,
    state: Turn<State>,
    /// What the server can do.
    capabilities: Mutex<Vec<String>>,
}

impl Mailbox {
    async fn open(class: &'static str, args: Args, trust: Option<Trust>) -> Result {
        let place = Place::new(&args, if trust.is_some() { 993 } else { 143 }, false)?;
        let mut wire = place.connect().await?;
        if let Some(trust) = &trust {
            wire = wire.with_tls(trust, &place.host).await?;
        }
        let mut client = Client::new(wire);
        let hello = client.read_response().await;
        let hello = hello.map_err(|error| unread(error, &place.host))?;
        let hello = hello.ok_or_else(|| Error::new(LOST, "socket error: EOF"))?;
        if let Response::Data {
            status: Status::Bye,
            outcome,
        } = hello.parsed()
        {
            let text = said(outcome.code.as_ref(), outcome.information.as_deref());
            let line = format!("* BYE {text}");
            return Err(Error::new(WRONG, quoted_bytes(line.as_bytes())));
        }
        let mailbox = Self {
            class,
            host: place.host,
            state: Turn::new(State::Closed),
            capabilities: Mutex::default(),
        };
        mailbox.ask(&mut client).await?;
        if !mailbox.known().iter().any(|name| name == "IMAP4REV1") {
            return Err(Error::new(WRONG, "server not IMAP4 compliant"));
        }
        *mailbox.state.lock().await = State::BeforeLogin(client);
        Ok(Val::object(mailbox))
    }

    /// Asks the server what it can do.
    async fn ask(&self, client: &mut Client<Wire>) -> Result<()> {
        let (tell, told) = unbounded();
        let done = client.run_command_and_check_ok("CAPABILITY", Some(tell));
        done.await.map_err(|error| self.no("CAPABILITY", error))?;
        while let Ok(answer) = told.try_recv() {
            if let UnsolicitedResponse::Other(answer) = answer
                && let Response::Capabilities(known) = answer.parsed()
            {
                *self.known() = known.iter().map(name).collect();
                return Ok(());
            }
        }
        Err(Error::new(WRONG, "no CAPABILITY response from server"))
    }

    fn known(&self) -> MutexGuard<'_, Vec<String>> {
        self.capabilities
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The error of an order that failed.
    fn no(&self, order: &str, error: ImapError) -> Error {
        let error = match error {
            ImapError::Io(error) => unread(error, &self.host),
            ImapError::ConnectionLost => Error::new(LOST, "socket error: EOF"),
            ImapError::No(text) => return Error::new(WRONG, said_in(&text)),
            ImapError::Bad(text) => {
                let text = quoted_bytes(said_in(&text).as_bytes());
                return Error::new(WRONG, format!("{order} command error: BAD [{text}]"));
            }
            error => return Error::new(WRONG, error.to_string()),
        };
        in_order(order, error)
    }

    async fn login(&self, state: &mut State, user: &str, password: &str) -> Result {
        only_ascii(&[user, &format!("\"{password}")])?;
        let client = match std::mem::replace(state, State::Closed) {
            State::BeforeLogin(client) => client,
            other => {
                *state = other;
                return Err(state.refuses("LOGIN", "NONAUTH"));
            }
        };
        match client.login(user, password).await {
            Ok(session) => {
                *state = State::In {
                    session,
                    is_selected: false,
                };
                Ok(answer("OK", [b"LOGIN completed".to_vec()]))
            }
            Err((error, client)) => {
                *state = State::BeforeLogin(client);
                Err(self.no("LOGIN", error))
            }
        }
    }

    async fn starttls(&self, state: &mut State, trust: &Trust) -> Result {
        if !self.known().iter().any(|name| name == "STARTTLS") {
            return Err(Error::new(LOST, "TLS not supported by server"));
        }
        let mut client = match std::mem::replace(state, State::Closed) {
            State::BeforeLogin(client) => client,
            other => {
                *state = other;
                return Err(state.refuses("STARTTLS", "NONAUTH"));
            }
        };
        if let Err(error) = client.run_command_and_check_ok("STARTTLS", None).await {
            *state = State::BeforeLogin(client);
            return Err(match error {
                ImapError::No(_) => Error::new(WRONG, "Couldn't establish TLS session"),
                error => self.no("STARTTLS", error),
            });
        }
        // What came before TLS can be from anybody, and `into_inner` leaves it out.
        let wire = client.into_inner().with_tls(trust, &self.host).await?;
        let mut client = Client::new(wire);
        self.ask(&mut client).await?;
        *state = State::BeforeLogin(client);
        Ok(answer("OK", [Val::None]))
    }

    async fn logout(&self, state: &mut State) -> Result {
        let done = match std::mem::replace(state, State::Closed) {
            State::In { mut session, .. } => session.logout().await,
            State::BeforeLogin(mut client) => client.run_command_and_check_ok("LOGOUT", None).await,
            State::Closed => return Err(Error::new(LOST, "socket error: EOF")),
        };
        done.map_err(|error| self.no("LOGOUT", error))?;
        Ok(answer("BYE", [b"LOGOUT completed".to_vec()]))
    }

    /// Sends an order. `read` gets each answer, and the last one says whether it worked. The
    /// functions of `async-imap` for this take the end of a lost connection for the end of the answer.
    async fn order(
        &self,
        session: &mut Session<Wire>,
        order: &str,
        mut read: impl FnMut(&Response<'_>, &mut Vec<Val>) + Send,
    ) -> Result {
        let name = order.split(' ').next().unwrap_or_default();
        let number = session.run_command(order).await;
        let number = number.map_err(|error| match error {
            ImapError::Io(error) => {
                let text = from_io(error, &self.host).text();
                Error::new(LOST, format!("socket error: {text}"))
            }
            error => self.no(name, error),
        })?;
        let mut data = Vec::new();
        loop {
            let next = session.read_response().await;
            let next = next.map_err(|error| self.no(name, error.into()))?;
            let next = next.ok_or_else(|| self.no(name, ImapError::ConnectionLost))?;
            if let Response::Data {
                status: Status::Bye,
                outcome,
            } = next.parsed()
            {
                let text = said(outcome.code.as_ref(), outcome.information.as_deref());
                return Err(in_order(name, Error::new(LOST, text)));
            }
            read(next.parsed(), &mut data);
            let Response::Done {
                tag,
                status,
                outcome,
            } = next.parsed()
            else {
                continue;
            };
            if *tag != number {
                continue;
            }
            let text = said(outcome.code.as_ref(), outcome.information.as_deref());
            return match status {
                Status::Ok if data.is_empty() => Ok(answer("OK", [Val::None])),
                Status::Ok => Ok(answer("OK", data)),
                Status::No => Ok(answer("NO", [text.into_bytes()])),
                _ => {
                    let text = quoted_bytes(text.as_bytes());
                    let text = format!("{name} command error: BAD [{text}]");
                    Err(Error::new(WRONG, text))
                }
            };
        }
    }

    async fn uid(&self, session: &mut Session<Wire>, args: &Args) -> Result {
        let part = |place| {
            let part = args.need(place, "args")?;
            let text = match part {
                Val::Bytes(bytes) => str::from_utf8(bytes).ok(),
                part => part.text(),
            };
            text.ok_or_else(|| wrong_type("a part of an order is a text"))
        };
        let (order, read): (_, fn(&Response<'_>, &mut Vec<Val>)) = match args.text(0, "command")? {
            // `args[0]` is the charset, and Hermes gives none.
            "search" => (format!("UID SEARCH {}", part(2)?), found),
            "fetch" => (format!("UID FETCH {} {}", part(1)?, part(2)?), fetched),
            "store" => {
                let order = format!("UID STORE {} {} {}", part(1)?, part(2)?, part(3)?);
                (order, |_, _| ())
            }
            other => {
                let text = format!("Unknown IMAP4 UID command: {}", other.to_uppercase());
                return Err(Error::new(WRONG, text));
            }
        };
        self.order(session, &order, read).await
    }
}

/// The error of an answer that did not come, or that is no IMAP.
fn unread(error: io::Error, host: &str) -> Error {
    let error = from_io(error, host);
    if error.class() == "builtins:OSError" {
        let text = error.text();
        let line = text.rsplit_once(" during parsing of \"");
        let line = line.map_or(&*text, |(_, line)| line.trim_end_matches('"'));
        let line = line.trim_end_matches("\\n").trim_end_matches("\\r");
        return Error::new(LOST, format!("unexpected response: b'{line}'"));
    }
    error
}

/// `imaplib` says which order a lost connection stopped.
fn in_order(order: &str, error: Error) -> Error {
    if error.class() == LOST {
        return Error::new(LOST, format!("command: {order} => {}", error.text()));
    }
    error
}

fn name(capability: &Capability<'_>) -> String {
    match capability {
        Capability::Imap4rev1 => "IMAP4REV1".to_owned(),
        Capability::Auth(way) => format!("AUTH={way}").to_uppercase(),
        Capability::Atom(name) => name.to_uppercase(),
    }
}

/// The numbers of the mails.
fn found(answer: &Response<'_>, data: &mut Vec<Val>) {
    if let Response::MailboxData(MailboxDatum::Search(found)) = answer {
        let found: Vec<_> = found.iter().map(u32::to_string).collect();
        data.push(found.join(" ").into_bytes().into());
    }
}

/// The bytes of a mail or of its headers. Like in `imaplib`, they are the second part of a pair.
fn fetched(answer: &Response<'_>, data: &mut Vec<Val>) {
    let Response::Fetch(number, parts) = answer else {
        return;
    };
    let bytes = parts.iter().find_map(|part| match part {
        AttributeValue::BodySection { data, .. } | AttributeValue::Rfc822(data) => data.as_deref(),
        _ => None,
    });
    let line = Val::from(format!("{number} (").into_bytes());
    match bytes {
        Some(bytes) => {
            let pair = [line, bytes.to_vec().into()];
            data.extend([Val::tuple(pair), b")".to_vec().into()]);
        }
        None => data.push(line),
    }
}

/// What the server said, with its short code in front.
fn said(code: Option<&ResponseCode<'_>>, text: Option<&str>) -> String {
    let code = code.map(|code| format!("{code:?}")).unwrap_or_default();
    format!("{}{}", in_brackets(&code), text.unwrap_or_default())
}

/// The same for an order of the login. `async-imap` gives its answer as `code: Some(Alert), info: Some("..")`.
fn said_in(text: &str) -> String {
    let (code, text) = text.split_once(", info: ").unwrap_or(("", text));
    let code = code.trim_start_matches("code: Some(").trim_end_matches(')');
    let text = text
        .strip_prefix(r#"Some(""#)
        .and_then(|text| text.strip_suffix(r#"")"#));
    let text = text.unwrap_or_default();
    let text = text.replace(r#"\""#, r#"""#).replace(r"\\", r"\");
    format!("{}{text}", in_brackets(code))
}

/// A code without a value, as the server wrote it.
fn in_brackets(code: &str) -> &'static str {
    match code {
        "Alert" => "[ALERT] ",
        "Parse" => "[PARSE] ",
        "ReadOnly" => "[READ-ONLY] ",
        "ReadWrite" => "[READ-WRITE] ",
        "TryCreate" => "[TRYCREATE] ",
        _ => "",
    }
}

fn answer(word: &str, data: impl IntoIterator<Item = impl Into<Val>>) -> Val {
    let data: Val = data.into_iter().map(Into::into).collect();
    Val::tuple([word.into(), data])
}

impl Object for Mailbox {
    fn class(&self) -> &str {
        self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        let known = self.known();
        (name == "capabilities").then(|| Val::tuple(known.iter().map(|name| Val::from(&**name))))
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> Made<'a> {
        Box::pin(async move {
            let mut state = self.state.lock().await;
            match (name, &mut *state) {
                ("login", state) => {
                    let (user, password) = (args.text(0, "user")?, args.text(1, "password")?);
                    self.login(state, user, password).await
                }
                ("starttls", state) => {
                    let trust = trust(args.get(0, "ssl_context"))?;
                    self.starttls(state, &trust).await
                }
                ("logout", state) => self.logout(state).await,
                ("shutdown", state) => {
                    *state = State::Closed;
                    Ok(Val::None)
                }
                (
                    "select",
                    State::In {
                        session,
                        is_selected,
                    },
                ) => {
                    let mailbox = args.get(0, "mailbox").and_then(Val::text);
                    let order = format!("SELECT {}", mailbox.unwrap_or("INBOX"));
                    *is_selected = false;
                    let mut may_write = true;
                    let read = |answer: &Response<'_>, data: &mut Vec<Val>| match answer {
                        Response::MailboxData(MailboxDatum::Exists(count)) => {
                            data.push(count.to_string().into_bytes().into());
                        }
                        Response::Done {
                            outcome, status, ..
                        } => {
                            *is_selected = *status == Status::Ok;
                            may_write = outcome.code != Some(ResponseCode::ReadOnly);
                        }
                        _ => {}
                    };
                    let done = self.order(session, &order, read).await?;
                    if !may_write {
                        let text = format!("{} is not writable", mailbox.unwrap_or("INBOX"));
                        return Err(Error::new("imaplib:IMAP4.readonly", text));
                    }
                    Ok(done)
                }
                (
                    "uid",
                    State::In {
                        session,
                        is_selected: true,
                    },
                ) => self.uid(session, &args).await,
                // `ID`: the bot says its name.
                ("xatom", State::In { session, .. }) => {
                    let order = format!("{} {}", args.text(0, "name")?, args.text(1, "args")?);
                    self.order(session, &order, |_, _| ()).await
                }
                ("select", state) => Err(state.refuses(name, "AUTH, SELECTED")),
                ("uid", state) => Err(state.refuses(args.text(0, "command")?, "SELECTED")),
                ("xatom", state) => Err(state.refuses(args.text(0, "name")?, "AUTH, SELECTED")),
                _ => Err(no_method(self.class, name)),
            }
        })
    }
}

pub fn imap(args: Args, _: &World) -> Made<'_> {
    Box::pin(Mailbox::open("imaplib:IMAP4", args, None))
}

pub fn imap_tls(args: Args, _: &World) -> Made<'_> {
    Box::pin(async move {
        let trust = trust(args.named("ssl_context"))?;
        Mailbox::open("imaplib:IMAP4_SSL", args, Some(trust)).await
    })
}
