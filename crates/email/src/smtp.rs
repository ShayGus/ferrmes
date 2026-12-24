//! `smtplib.SMTP`: the server that takes mails. `lettre` talks to it.

use std::{fs, sync::Arc};

use base64::{Engine, prelude::BASE64_STANDARD};
use ferrmes_net::trust::Trust;
use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use hmac::{Hmac, KeyInit, Mac};
use lettre::transport::smtp::{
    Error as SmtpError,
    authentication::{Credentials, Mechanism},
    client::{AsyncSmtpConnection, Certificate, CertificateStore, TlsParameters},
    commands::{Data, Mail, Rcpt, Rset},
    extension::{ClientId, Extension, MailBodyParameter, MailParameter},
    response::Response,
};
use md5::Md5;
use tokio::sync::Mutex as Turn;

use crate::{
    draft::Draft,
    names::{Made, no_method, only_ascii, trust, wrong_type},
    wire::{Place, cause},
};

/// Some servers say this after a login that is not the first one, and `smtplib` takes it as a yes.
const ALREADY_IN: u16 = 503;
/// The server knows logins, but not this way.
const UNKNOWN_WAY: u16 = 504;

/// `smtplib.SMTP`
struct Sender {
    class: &'static str,
    host: String,
    /// Nothing after the end.
    smtp: Turn<Option<AsyncSmtpConnection>>,
}

impl Sender {
    async fn open(
        class: &'static str,
        args: Args,
        trust: Option<Trust>,
        only_ipv4: bool,
    ) -> Result {
        let place = Place::new(&args, if trust.is_some() { 465 } else { 25 }, only_ipv4)?;
        let mut wire = place.connect().await?;
        if let Some(trust) = &trust {
            wire = wire.with_tls(trust, &place.host).await?;
        }
        let name = ClientId::default();
        let smtp = AsyncSmtpConnection::connect_with_transport(Box::new(wire), &name).await;
        let smtp = smtp.map_err(|error| wrong(&error, &place.host, "SMTPConnectError"))?;
        Ok(Val::object(Self {
            class,
            host: place.host,
            smtp: Turn::new(Some(smtp)),
        }))
    }

    async fn login(&self, smtp: &mut AsyncSmtpConnection, user: &str, password: &str) -> Result {
        only_ascii(&[&format!("\0{user}\0{password}")])?;
        let login = Credentials::new(user.to_owned(), password.to_owned());
        let error = |error| wrong(&error, &self.host, "SMTPAuthenticationError");
        let mut problem = None;
        for way in [Mechanism::Plain, Mechanism::Login] {
            if !smtp.server_info().supports_auth_mechanism(way) {
                continue;
            }
            match smtp.auth(&[way], &login).await {
                Ok(answer) => return Ok(reply(&answer)),
                Err(why) if why.status().map(u16::from) == Some(ALREADY_IN) => {
                    return Ok(answer(ALREADY_IN.into(), "already authenticated"));
                }
                // Some servers take only one of the ways that they offer.
                Err(why) if why.is_permanent() || why.is_transient() => problem = Some(why),
                Err(why) => return Err(error(why)),
            }
        }
        if let Some(why) = problem {
            return Err(error(why));
        }
        let no_way = || {
            let text = "No suitable authentication method found.";
            Error::new("smtplib:SMTPException", text)
        };
        if smtp
            .server_info()
            .supports_auth_mechanism(Mechanism::Xoauth2)
        {
            return Err(no_way());
        }
        // `lettre` does not know this way.
        let question = smtp.command("AUTH CRAM-MD5\r\n").await.map_err(|why| {
            if why.status().map(u16::from) == Some(UNKNOWN_WAY) {
                return no_way();
            }
            if why.is_permanent() {
                let text = "SMTP AUTH extension not supported by server.";
                return Error::new("smtplib:SMTPNotSupportedError", text);
            }
            error(why)
        })?;
        let question = BASE64_STANDARD.decode(question.first_word().unwrap_or_default());
        let question = question.map_err(|error| Error::new("binascii:Error", error.to_string()))?;
        let mut sum = Hmac::<Md5>::new_from_slice(password.as_bytes())
            .map_err(|error| Error::new("builtins:ValueError", error.to_string()))?;
        sum.update(&question);
        let sum = base16ct::lower::encode_string(&sum.finalize().into_bytes());
        let answer = BASE64_STANDARD.encode(format!("{user} {sum}"));
        let answer = smtp.command(format!("{answer}\r\n")).await.map_err(error)?;
        Ok(reply(&answer))
    }

    async fn starttls(&self, smtp: &mut AsyncSmtpConnection, trust: &Trust) -> Result {
        if !smtp.can_starttls() {
            let text = "STARTTLS extension not supported by server.";
            return Err(Error::new("smtplib:SMTPNotSupportedError", text));
        }
        let error = |error| wrong(&error, &self.host, "SMTPResponseException");
        let mut settings = TlsParameters::builder(self.host.clone())
            .certificate_store(CertificateStore::None)
            .dangerous_accept_invalid_certs(trust.accepts_any);
        for file in trust.files() {
            let certificate = fs::read(file).ok();
            let certificate = certificate.and_then(|file| Certificate::from_pem(&file).ok());
            if let Some(certificate) = certificate {
                settings = settings.add_root_certificate(certificate);
            }
        }
        let settings = settings.build_rustls().map_err(error)?;
        let done = smtp.starttls(settings, &ClientId::default()).await;
        done.map_err(error)?;
        Ok(answer(220, "ready"))
    }

    /// The steps of `smtp.send`, but each of them has its own error in Python.
    async fn send(&self, smtp: &mut AsyncSmtpConnection, mail: &Draft) -> Result {
        let mail = mail.message()?;
        let (people, text) = (mail.envelope(), mail.formatted());
        let mut about = Vec::new();
        let mut addresses = people.from().into_iter().chain(people.to());
        if !addresses.all(|address| AsRef::<str>::as_ref(address).is_ascii()) {
            if !smtp.server_info().supports_feature(Extension::SmtpUtfEight) {
                let text = "One or more source or delivery addresses require internationalized email support, but the \
                            server does not advertise the required SMTPUTF8 capability";
                return Err(Error::new("smtplib:SMTPNotSupportedError", text));
            }
            about.push(MailParameter::SmtpUtfEight);
        }
        if !text.is_ascii() {
            about.push(MailParameter::Body(MailBodyParameter::EightBitMime));
        }
        let start = smtp.command(Mail::new(people.from().cloned(), about));
        if let Err(why) = start.await {
            let error = wrong(&why, &self.host, "SMTPSenderRefused");
            let sender = people.from().map(ToString::to_string).unwrap_or_default();
            let error = match refusal(&why) {
                Some([number, text]) => with_answer(
                    Error::with_args(
                        error.class(),
                        vec![number.clone(), text.clone(), sender.into()],
                    ),
                    [number, text],
                ),
                None => error,
            };
            return Err(self.reset(smtp, error).await);
        }
        let mut refused = Vec::new();
        for address in people.to() {
            let ask = smtp.command(Rcpt::new(address.clone(), Vec::new()));
            if let Err(why) = ask.await {
                let Some(answer) = refusal(&why) else {
                    return Err(wrong(&why, &self.host, "SMTPException"));
                };
                refused.push((address.to_string(), Val::tuple(answer)));
            }
        }
        if refused.len() == people.to().len() {
            let refused: Val = refused.into_iter().collect();
            let error = Error::with_args("smtplib:SMTPRecipientsRefused", vec![refused.clone()]);
            let error = error.with("recipients", refused);
            return Err(self.reset(smtp, error).await);
        }
        let error = |why| wrong(&why, &self.host, "SMTPDataError");
        smtp.command(Data).await.map_err(error)?;
        if let Err(why) = smtp.message(&text).await {
            return Err(self.reset(smtp, error(why)).await);
        }
        Ok(refused.into_iter().collect())
    }

    /// Ends a mail that the server did not take.
    async fn reset(&self, smtp: &mut AsyncSmtpConnection, error: Error) -> Error {
        // The first error is the one that counts.
        smtp.command(Rset).await.ok();
        error
    }
}

/// The error in the words of `smtplib`. `class` is the one for a server that says no.
fn wrong(error: &SmtpError, host: &str, class: &str) -> Error {
    if let Some(error) = cause(error, host) {
        if error.class().starts_with("ssl:") {
            return error;
        }
        return lost(&format!(": {}", error.text()));
    }
    let text = std::error::Error::source(error).map_or_else(String::new, ToString::to_string);
    if let Some(answer) = refusal(error) {
        let error = Error::with_args(&format!("smtplib:{class}"), answer.to_vec());
        return with_answer(error, answer);
    }
    if error.is_response() && text == "incomplete response" {
        return lost("");
    }
    Error::new("smtplib:SMTPException", text)
}

/// The number and the text of a server that says no.
fn refusal(error: &SmtpError) -> Option<[Val; 2]> {
    let number = i64::from(u16::from(error.status()?));
    let text = std::error::Error::source(error).map_or_else(String::new, ToString::to_string);
    Some([number.into(), text.into_bytes().into()])
}

fn with_answer(error: Error, [number, text]: [Val; 2]) -> Error {
    error.with("smtp_code", number).with("smtp_error", text)
}

fn lost(why: &str) -> Error {
    let text = format!("Connection unexpectedly closed{why}");
    Error::new("smtplib:SMTPServerDisconnected", text)
}

fn answer(number: i64, text: &str) -> Val {
    Val::tuple([number.into(), text.as_bytes().to_vec().into()])
}

fn reply(response: &Response) -> Val {
    let number = u16::from(response.code());
    let lines: Vec<_> = response.message().collect();
    answer(number.into(), &lines.join("\n"))
}

impl Object for Sender {
    fn class(&self) -> &str {
        self.class
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> Made<'a> {
        Box::pin(async move {
            let mut place = self.smtp.lock().await;
            if name == "close" {
                *place = None;
                return Ok(Val::None);
            }
            let smtp = place.as_mut().ok_or_else(|| {
                Error::new(
                    "smtplib:SMTPServerDisconnected",
                    "please run connect() first",
                )
            })?;
            match name {
                "login" => {
                    let (user, password) = (args.text(0, "user")?, args.text(1, "password")?);
                    self.login(smtp, user, password).await
                }
                "starttls" => self.starttls(smtp, &trust(args.named("context"))?).await,
                "send_message" => {
                    let mail = args.need(0, "msg")?.as_object::<Draft>();
                    let mail = mail.ok_or_else(|| wrong_type("this is no new mail"))?;
                    self.send(smtp, &mail).await
                }
                "quit" => {
                    let done = smtp.quit().await;
                    *place = None;
                    let error = |error| wrong(&error, &self.host, "SMTPResponseException");
                    done.map(|done| reply(&done)).map_err(error)
                }
                _ => Err(no_method(self.class, name)),
            }
        })
    }
}

pub fn smtp(args: Args, _: &World) -> Made<'_> {
    Box::pin(Sender::open("smtplib:SMTP", args, None, false))
}

pub fn smtp_tls(args: Args, _: &World) -> Made<'_> {
    Box::pin(async move {
        let trust = trust(args.named("context"))?;
        Sender::open("smtplib:SMTP_SSL", args, Some(trust), false).await
    })
}

pub fn smtp_ipv4(args: Args, _: &World) -> Made<'_> {
    let class = "plugins.platforms.email.adapter:_IPv4SMTP";
    Box::pin(Sender::open(class, args, None, true))
}

pub fn smtp_ipv4_tls(args: Args, _: &World) -> Made<'_> {
    Box::pin(async move {
        let trust = trust(args.named("context"))?;
        let class = "plugins.platforms.email.adapter:_IPv4SMTP_SSL";
        Sender::open(class, args, Some(trust), true).await
    })
}
