//! The connections to mail servers as objects.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use ferrmes_net::trust::Trust;
use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use tokio::sync::Mutex as Turn;

use super::{Made, mail::Mail, wrong_type};
use crate::{
    imap::{Answer, Data, Imap, ImapError},
    smtp::{Refused, Reply, Smtp, SmtpError},
    wire::Place,
};

/// Whom the connection trusts, out of the settings that `ssl` made.
fn trust(context: Option<&Val>) -> Result<Trust> {
    let context = context.ok_or_else(|| wrong_type("the connection has no settings for TLS"))?;
    let is_checked = match context {
        Val::Object(context) => context.get("check_hostname"),
        _ => None,
    };
    let is_checked = is_checked.ok_or_else(|| wrong_type("these are no settings for TLS"))?;
    Ok(Trust {
        accepts_any: !is_checked.is_true(),
        ..Trust::default()
    })
}

/// The server in the first two arguments. `default` is its port when Hermes gives none.
fn place(args: &Args, default: u16, only_ipv4: bool) -> Result<Place> {
    let port = args.get(1, "port").and_then(Val::int);
    let port = port.filter(|port| *port != 0).unwrap_or(default.into());
    let port = u16::try_from(port).map_err(|_| {
        Error::new(
            "builtins:OverflowError",
            "getsockaddrarg: port must be 0-65535.",
        )
    })?;
    let limit = args.named("timeout").and_then(Val::number);
    let limit = limit.and_then(|limit| Duration::try_from_secs_f64(limit).ok());
    Ok(Place {
        host: args.text(0, "host")?.to_owned(),
        port,
        limit,
        only_ipv4,
    })
}

fn no_method(class: &str, name: &str) -> Error {
    let class = class.rsplit(':').next().unwrap_or_default();
    let text = format!("'{class}' object has no attribute '{name}'");
    Error::new("builtins:AttributeError", text)
}

impl From<ImapError> for Error {
    fn from(error: ImapError) -> Self {
        Self::new(error.class(), error.to_string())
    }
}

fn answer((word, data): Answer) -> Val {
    let data = data.into_iter().map(|data| match data {
        Data::None => Val::None,
        Data::Text(text) => text.into(),
        Data::Literal(line, bytes) => Val::tuple([line.into(), bytes.into()]),
    });
    Val::tuple([word.into(), data.collect()])
}

/// `imaplib.IMAP4`
struct Mailbox {
    class: &'static str,
    imap: Turn<Imap>,
    capabilities: Mutex<Vec<String>>,
}

impl Mailbox {
    async fn open(class: &'static str, args: Args, trust: Option<Trust>) -> Result {
        let default = if trust.is_some() { 993 } else { 143 };
        let imap = Imap::open(&place(&args, default, false)?, trust.as_ref()).await?;
        let capabilities = Mutex::new(imap.capabilities().to_vec());
        let imap = Turn::new(imap);
        Ok(Val::object(Self {
            class,
            imap,
            capabilities,
        }))
    }
}

impl Object for Mailbox {
    fn class(&self) -> &str {
        self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        let known = || {
            self.capabilities
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        };
        (name == "capabilities").then(|| Val::tuple(known().iter().map(|name| Val::from(&**name))))
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> Made<'a> {
        Box::pin(async move {
            let mut imap = self.imap.lock().await;
            // The parts of an order that are not `None`.
            let parts = |from: usize| -> Result<Vec<&[u8]>> {
                let parts = args.items.iter().skip(from).filter(|part| !part.is_none());
                let part = |part: &'_ Val| match part {
                    Val::Text(_) | Val::Bytes(_) => Ok(()),
                    _ => Err(wrong_type("a part of an order is a text or bytes")),
                };
                parts.clone().try_for_each(part)?;
                Ok(parts
                    .filter_map(|part| part.bytes().or_else(|| part.text().map(str::as_bytes)))
                    .collect())
            };
            let done = match name {
                "login" => {
                    let (user, password) = (args.text(0, "user")?, args.text(1, "password")?);
                    imap.login(user, password).await?
                }
                "select" => {
                    let mailbox = args.get(0, "mailbox").and_then(Val::text);
                    let is_read_only = args.get(1, "readonly").is_some_and(Val::is_true);
                    imap.select(mailbox.unwrap_or("INBOX"), is_read_only)
                        .await?
                }
                "uid" => imap.uid(args.text(0, "command")?, &parts(1)?).await?,
                "xatom" => imap.xatom(args.text(0, "name")?, &parts(1)?).await?,
                "starttls" => {
                    let trust = trust(args.get(0, "ssl_context"))?;
                    let done = imap.starttls(&trust).await?;
                    let mut known = self
                        .capabilities
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    *known = imap.capabilities().to_vec();
                    done
                }
                "logout" => imap.logout().await?,
                "shutdown" => {
                    imap.shutdown().await;
                    return Ok(Val::None);
                }
                _ => return Err(no_method(self.class, name)),
            };
            Ok(answer(done))
        })
    }
}

pub(super) fn imap(args: Args, _: &World) -> Made<'_> {
    Box::pin(Mailbox::open("imaplib:IMAP4", args, None))
}

pub(super) fn imap_tls(args: Args, _: &World) -> Made<'_> {
    Box::pin(async move {
        let trust = trust(args.named("ssl_context"))?;
        Mailbox::open("imaplib:IMAP4_SSL", args, Some(trust)).await
    })
}

fn reply((number, text): Reply) -> [Val; 2] {
    [number.into(), text.into()]
}

impl From<SmtpError> for Error {
    fn from(error: SmtpError) -> Self {
        let class = error.class();
        match error {
            SmtpError::Refused(step, answer) => {
                let [number, text] = reply(answer);
                let mut args = vec![number.clone(), text.clone()];
                let sender = match step {
                    Refused::Sender(address) => Some(Val::from(address)),
                    _ => None,
                };
                args.extend(sender.clone());
                let error = Self::with_args(class, args)
                    .with("smtp_code", number)
                    .with("smtp_error", text);
                match sender {
                    Some(sender) => error.with("sender", sender),
                    None => error,
                }
            }
            SmtpError::TooLong => {
                let args: Vec<Val> = vec![500.into(), "Line too long.".into()];
                Self::with_args(class, args.clone())
                    .with("smtp_code", args[0].clone())
                    .with("smtp_error", args[1].clone())
            }
            SmtpError::Recipients(people) => {
                let people = refused(people);
                Self::with_args(class, vec![people.clone()]).with("recipients", people)
            }
            error => Self::new(class, error.to_string()),
        }
    }
}

/// The people that the server did not take, with its answers.
fn refused(people: impl IntoIterator<Item = (String, Reply)>) -> Val {
    let people = people.into_iter();
    people
        .map(|(address, answer)| (address, Val::tuple(reply(answer))))
        .collect()
}

/// `smtplib.SMTP`
struct Sender {
    class: &'static str,
    smtp: Turn<Smtp>,
}

impl Sender {
    async fn open(
        class: &'static str,
        args: Args,
        trust: Option<Trust>,
        only_ipv4: bool,
    ) -> Result {
        let default = if trust.is_some() { 465 } else { 25 };
        let place = place(&args, default, only_ipv4)?;
        let smtp = Turn::new(Smtp::open(&place, trust.as_ref()).await?);
        Ok(Val::object(Self { class, smtp }))
    }
}

impl Object for Sender {
    fn class(&self) -> &str {
        self.class
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> Made<'a> {
        Box::pin(async move {
            let mut smtp = self.smtp.lock().await;
            let done = match name {
                "login" => {
                    let (user, password) = (args.text(0, "user")?, args.text(1, "password")?);
                    smtp.login(user, password).await?
                }
                "starttls" => smtp.starttls(&trust(args.named("context"))?).await?,
                "send_message" => {
                    let mail = args.need(0, "msg")?.as_object::<Mail>();
                    let mail = mail.ok_or_else(|| wrong_type("this is no mail"))?;
                    return Ok(refused(smtp.send_message(&mail.message()).await?));
                }
                "quit" => smtp.quit().await?,
                "close" => {
                    smtp.close().await;
                    return Ok(Val::None);
                }
                _ => return Err(no_method(self.class, name)),
            };
            Ok(Val::tuple(reply(done)))
        })
    }
}

pub(super) fn smtp(args: Args, _: &World) -> Made<'_> {
    Box::pin(Sender::open("smtplib:SMTP", args, None, false))
}

pub(super) fn smtp_tls(args: Args, _: &World) -> Made<'_> {
    Box::pin(async move {
        let trust = trust(args.named("context"))?;
        Sender::open("smtplib:SMTP_SSL", args, Some(trust), false).await
    })
}

pub(super) fn smtp_ipv4(args: Args, _: &World) -> Made<'_> {
    let class = "plugins.platforms.email.adapter:_IPv4SMTP";
    Box::pin(Sender::open(class, args, None, true))
}

pub(super) fn smtp_ipv4_tls(args: Args, _: &World) -> Made<'_> {
    Box::pin(async move {
        let trust = trust(args.named("context"))?;
        let class = "plugins.platforms.email.adapter:_IPv4SMTP_SSL";
        Sender::open(class, args, Some(trust), true).await
    })
}
