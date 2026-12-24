//! `imaplib.IMAP4`: the mailbox. `async-imap` talks to the server.

use std::{
    io,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use async_imap::{
    Client, Session,
    error::Error as ImapError,
    imap_proto::{AttributeValue, Capability, MailboxDatum, Response, ResponseCode, Status},
};
use ferrmes_base::python::quoted_bytes;
use ferrmes_net::trust::Trust;
use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use tokio::sync::Mutex as Turn;

use crate::{
    names::{Made, no_method, trust, wrong_type},
    wire::{Place, Wire, from_io},
};

const WRONG: &str = "imaplib:IMAP4.error";
/// The connection is of no use any more.
const LOST: &str = "imaplib:IMAP4.abort";

/// How far the connection is.
enum State {
    Closed,
    BeforeLogin(Client<Wire>),
    In(Session<Wire>),
}

/// `imaplib.IMAP4`
struct Mailbox {
    class: &'static str,
    host: String,
    state: Turn<State>,
    /// What the server can do. It says so after the login.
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
            let text = outcome.information.as_deref().unwrap_or_default();
            return Err(Error::new(WRONG, quoted_bytes(text.as_bytes())));
        }
        Ok(Val::object(Self {
            class,
            host: place.host,
            state: Turn::new(State::BeforeLogin(client)),
            capabilities: Mutex::default(),
        }))
    }

    fn known(&self) -> MutexGuard<'_, Vec<String>> {
        self.capabilities
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn error(&self, error: ImapError) -> Error {
        match error {
            ImapError::Io(error) => unread(error, &self.host),
            ImapError::ConnectionLost => Error::new(LOST, "socket error: EOF"),
            ImapError::No(text) | ImapError::Bad(text) => {
                Error::new(WRONG, quoted_bytes(said(&text).as_bytes()))
            }
            error => Error::new(WRONG, error.to_string()),
        }
    }

    async fn login(&self, state: &mut State, user: &str, password: &str) -> Result {
        let client = match std::mem::replace(state, State::Closed) {
            State::BeforeLogin(client) => client,
            other => {
                *state = other;
                return Err(out_of_turn("login"));
            }
        };
        let mut session = match client.login(user, password).await {
            Ok(session) => session,
            Err((error, client)) => {
                *state = State::BeforeLogin(client);
                return Err(self.error(error));
            }
        };
        let read = |answer: &Response<'_>, _: &mut Vec<Val>| {
            if let Response::Capabilities(known) = answer {
                *self.known() = known.iter().map(name).collect();
            }
        };
        let known = self.order(&mut session, "CAPABILITY", read).await;
        *state = State::In(session);
        known?;
        Ok(answer("OK", [b"LOGIN completed".to_vec()]))
    }

    async fn starttls(&self, state: &mut State, trust: &Trust) -> Result {
        let mut client = match std::mem::replace(state, State::Closed) {
            State::BeforeLogin(client) => client,
            other => {
                *state = other;
                return Err(out_of_turn("starttls"));
            }
        };
        if let Err(error) = client.run_command_and_check_ok("STARTTLS", None).await {
            *state = State::BeforeLogin(client);
            return Err(self.error(error));
        }
        // What came before TLS can be from anybody, and `into_inner` leaves it out.
        let wire = client.into_inner().with_tls(trust, &self.host).await?;
        *state = State::BeforeLogin(Client::new(wire));
        Ok(answer("OK", [Val::None]))
    }

    async fn logout(&self, state: &mut State) -> Result {
        let done = match std::mem::replace(state, State::Closed) {
            State::In(mut session) => session.logout().await,
            State::BeforeLogin(mut client) => client.run_command_and_check_ok("LOGOUT", None).await,
            State::Closed => return Err(out_of_turn("logout")),
        };
        done.map_err(|error| self.error(error))?;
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
        let number = session.run_command(order).await;
        let number = number.map_err(|error| {
            let text = format!("socket error: {}", self.error(error).text());
            Error::new(LOST, text)
        })?;
        let mut data = Vec::new();
        loop {
            let next = session.read_response().await;
            let next = next.map_err(|error| unread(error, &self.host))?;
            let next = next.ok_or_else(|| self.error(ImapError::ConnectionLost))?;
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
            let text = outcome.information.as_deref().unwrap_or_default();
            return match status {
                Status::Ok if data.is_empty() => Ok(answer("OK", [Val::None])),
                Status::Ok => Ok(answer("OK", data)),
                Status::No => Ok(answer("NO", [text.as_bytes().to_vec()])),
                _ => {
                    let name = order.split(' ').next().unwrap_or_default();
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
        return Error::new(LOST, format!("unexpected response: {}", error.text()));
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

/// What the server said about the login. `async-imap` gives it as `code: .., info: Some("..")`.
fn said(text: &str) -> &str {
    let said = text.split_once(r#"info: Some(""#);
    said.and_then(|(_, said)| said.strip_suffix(r#"")"#))
        .unwrap_or(text)
}

fn answer(word: &str, data: impl IntoIterator<Item = impl Into<Val>>) -> Val {
    let data: Val = data.into_iter().map(Into::into).collect();
    Val::tuple([word.into(), data])
}

fn out_of_turn(name: &str) -> Error {
    let text = format!("command {} illegal in this state", name.to_uppercase());
    Error::new(WRONG, text)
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
                ("select", State::In(session)) => {
                    let mailbox = args.get(0, "mailbox").and_then(Val::text);
                    let order = format!("SELECT {}", mailbox.unwrap_or("INBOX"));
                    let mut may_write = true;
                    let read = |answer: &Response<'_>, data: &mut Vec<Val>| match answer {
                        Response::MailboxData(MailboxDatum::Exists(count)) => {
                            data.push(count.to_string().into_bytes().into());
                        }
                        Response::Done { outcome, .. } => {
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
                ("uid", State::In(session)) => self.uid(session, &args).await,
                // `ID`: the bot says its name.
                ("xatom", State::In(session)) => {
                    let order = format!("{} {}", args.text(0, "name")?, args.text(1, "args")?);
                    self.order(session, &order, |_, _| ()).await
                }
                ("select" | "uid" | "xatom", _) => Err(out_of_turn(name)),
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
