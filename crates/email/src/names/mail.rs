//! Mails as objects.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chrono::{DateTime, Local};
use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;

use super::{Made, wrong_type};
use crate::{
    address::{parse_all, parse_one, unquote},
    message::{Content, Message, Param, Payload, Value},
    parse::{self, TooDeep},
    words::{self, Part},
    write,
};

/// A mail that Hermes can change. The parts of it are mails too.
pub(super) struct Mail {
    class: &'static str,
    message: Mutex<Arc<Message>>,
}

impl Mail {
    fn object(class: &'static str, message: Arc<Message>) -> Val {
        let message = Mutex::new(message);
        Val::object(Self { class, message })
    }

    fn part(message: &Arc<Message>) -> Val {
        Self::object("email.message:Message", Arc::clone(message))
    }

    fn lock(&self) -> MutexGuard<'_, Arc<Message>> {
        self.message.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The mail as it is now.
    pub(super) fn message(&self) -> Arc<Message> {
        Arc::clone(&self.lock())
    }

    fn change<T>(&self, change: impl FnOnce(&mut Message) -> T) -> T {
        change(Arc::make_mut(&mut self.lock()))
    }

    fn do_now(&self, name: &str, args: &Args) -> Result {
        let message = self.message();
        let default = |place| args.get(place, "failobj").cloned().unwrap_or(Val::None);
        Ok(match name {
            "get" => message
                .get(args.text(0, "name")?)
                .map_or_else(|| default(1), value),
            "__getitem__" => message.get(args.text(0, "name")?).map_or(Val::None, value),
            "get_all" => {
                let mut all = message.get_all(args.text(0, "name")?).map(value).peekable();
                if all.peek().is_none() {
                    return Ok(default(1));
                }
                all.collect()
            }
            "items" => {
                let pairs = message.headers.iter();
                pairs
                    .map(|(name, of)| Val::tuple([name.as_str().into(), value(of)]))
                    .collect()
            }
            "keys" => message.headers.iter().map(|(name, _)| &**name).collect(),
            "values" => message.headers.iter().map(|(_, of)| value(of)).collect(),
            "__contains__" => message.get(args.text(0, "name")?).is_some().into(),
            "__len__" => message.headers.len().into(),
            "walk" => message.walk().iter().map(Self::part).collect(),
            "is_multipart" => message.is_multipart().into(),
            "get_content_type" => message.content_type().into(),
            "get_content_maintype" => message.main_type().into(),
            "get_content_subtype" => message.sub_type().into(),
            "get_content_charset" => message
                .content_charset()
                .map_or_else(|| default(0), Val::from),
            "get_filename" => message.file_name().map_or_else(|| default(0), Val::from),
            "get_boundary" => message.boundary().map_or_else(|| default(0), Val::from),
            "get_params" => {
                let header = args.get(1, "header").and_then(Val::text);
                match message.params(header.unwrap_or("content-type")) {
                    Some(params) => params
                        .iter()
                        .map(|(name, of)| Val::tuple([name.as_str().into(), param(of)]))
                        .collect(),
                    None => default(0),
                }
            }
            "get_param" => {
                let header = args.get(2, "header").and_then(Val::text);
                let header = header.unwrap_or("content-type");
                let found = message.param(args.text(0, "param")?, header);
                found.as_ref().map_or_else(|| default(1), param)
            }
            "get_payload" => {
                if args.get(1, "decode").is_some_and(Val::is_true) {
                    message.bytes().into()
                } else {
                    match message.content() {
                        Content::None => Val::None,
                        Content::Text(text) => text.into(),
                        Content::Parts(parts) => parts.iter().map(Self::part).collect(),
                    }
                }
            }
            "__setitem__" => {
                self.change(|message| {
                    message.add(args.text(0, "name")?, args.text(1, "val")?);
                    Ok::<_, Error>(())
                })?;
                Val::None
            }
            "add_header" => {
                self.change(|message| {
                    message.add(args.text(0, "_name")?, args.text(1, "_value")?);
                    Ok::<_, Error>(())
                })?;
                Val::None
            }
            "__delitem__" => {
                let name = args.text(0, "name")?;
                self.change(|message| message.remove(name));
                Val::None
            }
            "set_payload" => {
                let payload = match args.need(0, "payload")? {
                    Val::Text(text) => text.as_bytes().to_owned(),
                    Val::Bytes(bytes) => bytes.to_vec(),
                    _ => return Err(wrong_type("the content of a mail is a text or bytes")),
                };
                self.change(|message| message.payload = Payload::Text(payload));
                Val::None
            }
            "attach" => {
                let part = args.need(0, "payload")?.as_object::<Self>();
                let part = part.ok_or_else(|| wrong_type("a part of a mail is a mail"))?;
                let part = part.message();
                if self.class == "email.mime.text:MIMEText" {
                    let text = "Cannot attach additional subparts to non-multipart/*";
                    return Err(Error::new("email.errors:MultipartConversionError", text));
                }
                let attached = self.change(|message| message.attach(part));
                let text = "Attach is not valid on a message with a non-multipart payload";
                attached.map_err(|()| wrong_type(text))?;
                Val::None
            }
            _ => {
                let class = self.class.rsplit(':').next().unwrap_or_default();
                let text = format!("'{class}' object has no attribute '{name}'");
                return Err(Error::new("builtins:AttributeError", text));
            }
        })
    }
}

impl Object for Mail {
    fn class(&self) -> &str {
        self.class
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> Made<'a> {
        Box::pin(async move { self.do_now(name, &args) })
    }

    /// A mail without headers counts as empty.
    fn is_true(&self) -> bool {
        !self.lock().headers.is_empty()
    }
}

/// A header with bytes that are no ASCII. Python has an own class for it.
struct Header(Vec<u8>);

impl Object for Header {
    fn class(&self) -> &'static str {
        "email.header:Header"
    }

    fn text(&self) -> Option<String> {
        Some(crate::text::ascii(&self.0).into_owned())
    }

    fn key(&self) -> Option<Val> {
        self.text().map(Val::from)
    }
}

fn value(value: &Value) -> Val {
    match value {
        Value::Text(text) => text.as_str().into(),
        Value::Raw(bytes) => Val::object(Header(bytes.clone())),
    }
}

fn param(param: &Param) -> Val {
    match param {
        Param::Text(text) => text.as_str().into(),
        Param::Coded(charset, language, text) => Val::tuple([
            charset.clone().into(),
            language.clone().into(),
            text.as_str().into(),
        ]),
    }
}

fn too_deep(_: TooDeep) -> Error {
    Error::new(
        "builtins:RecursionError",
        "maximum recursion depth exceeded",
    )
}

fn bytes_of(args: &Args, name: &str) -> Result<Vec<u8>> {
    let bytes = args.need(0, name)?.bytes();
    let bytes = bytes.ok_or_else(|| wrong_type("a mail is bytes"))?;
    Ok(bytes.to_vec())
}

/// Work that needs no time.
fn now<'a>(work: impl FnOnce() -> Result + Send + 'a) -> BoxFuture<'a, Result> {
    Box::pin(async move { work() })
}

pub(super) fn parsed(args: Args, _: &World) -> Made<'_> {
    now(move || {
        let message = parse::message(&bytes_of(&args, "s")?).map_err(too_deep)?;
        Ok(Mail::part(&message))
    })
}

/// `BytesHeaderParser`, which has no state.
struct HeaderParser;

impl Object for HeaderParser {
    fn class(&self) -> &'static str {
        "email.parser:BytesHeaderParser"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> Made<'a> {
        now(move || {
            if name != "parsebytes" {
                let text = format!("'BytesHeaderParser' object has no attribute '{name}'");
                return Err(Error::new("builtins:AttributeError", text));
            }
            let message = parse::headers(&bytes_of(&args, "text")?).map_err(too_deep)?;
            Ok(Mail::part(&message))
        })
    }
}

pub(super) fn header_parser(_: Args, _: &World) -> Made<'_> {
    now(|| Ok(Val::object(HeaderParser)))
}

pub(super) fn message(_: Args, _: &World) -> Made<'_> {
    now(|| Ok(Mail::part(&Arc::default())))
}

pub(super) fn mime_base(args: Args, _: &World) -> Made<'_> {
    now(move || {
        let kind = format!(
            "{}/{}",
            args.text(0, "_maintype")?,
            args.text(1, "_subtype")?
        );
        let part = write::single(&kind);
        Ok(Mail::object("email.mime.base:MIMEBase", Arc::new(part)))
    })
}

pub(super) fn mime_multipart(_: Args, _: &World) -> Made<'_> {
    let class = "email.mime.multipart:MIMEMultipart";
    now(move || Ok(Mail::object(class, Arc::new(write::multipart()))))
}

/// A text in UTF-8. Hermes writes no other one.
pub(super) fn mime_text(args: Args, _: &World) -> Made<'_> {
    now(move || {
        let kind = args.get(1, "_subtype").and_then(Val::text);
        if args.get(2, "_charset").and_then(Val::text) != Some("utf-8") {
            let text = "a text of a new mail is in utf-8";
            return Err(Error::new("builtins:ValueError", text));
        }
        let part = write::text(args.text(0, "_text")?, kind.unwrap_or("plain"));
        Ok(Mail::object("email.mime.text:MIMEText", Arc::new(part)))
    })
}

pub(super) fn encoded(args: Args, _: &World) -> Made<'_> {
    now(move || {
        let mail = args.need(0, "msg")?.as_object::<Mail>();
        let mail = mail.ok_or_else(|| wrong_type("this is no mail"))?;
        mail.change(write::encode_base64);
        Ok(Val::None)
    })
}

pub(super) fn decoded_header(args: Args, _: &World) -> Made<'_> {
    now(move || {
        let header = args.need(0, "header")?;
        if let Some(header) = header.as_object::<Header>() {
            let part = [header.0.clone().into(), "unknown-8bit".into()];
            return Ok([Val::tuple(part)].into_iter().collect());
        }
        let parts = words::decode(args.text(0, "header")?)
            .map_err(|_| Error::new("email.errors:HeaderParseError", "Base64 decoding error"))?;
        let part = |part| match part {
            Part::Text(text) => Val::tuple([text.into(), Val::None]),
            Part::Bytes(bytes, charset) => Val::tuple([bytes.into(), charset.into()]),
        };
        Ok(parts.into_iter().map(part).collect())
    })
}

pub(super) fn collapsed(args: Args, _: &World) -> Made<'_> {
    now(move || {
        let part = |part: &Val| part.text().map(str::to_owned);
        let value = match args.need(0, "value")? {
            Val::Tuple(parts) if parts.len() == 3 => Param::Coded(
                part(&parts[0]),
                part(&parts[1]),
                part(&parts[2]).unwrap_or_default(),
            ),
            _ => Param::Text(args.text(0, "value")?.to_owned()),
        };
        Ok(value.collapsed().into())
    })
}

/// `formatdate(localtime=True)`: the time now. Hermes uses no other form.
pub(super) fn formatted_date(args: Args, _: &World) -> Made<'_> {
    now(move || {
        let is_local = args.get(1, "localtime").is_some_and(Val::is_true);
        if !is_local || args.get(0, "timeval").is_some() {
            let text = "the date of a new mail is the local time now";
            return Err(Error::new("builtins:ValueError", text));
        }
        let now: DateTime<Local> = Local::now();
        Ok(write::date(now).into())
    })
}

fn person((name, address): (String, String)) -> Val {
    Val::tuple([name.into(), address.into()])
}

pub(super) fn parsed_address(args: Args, _: &World) -> Made<'_> {
    now(move || {
        let header = args.need(0, "addr")?.text();
        Ok(person(header.map_or_default(parse_one)))
    })
}

pub(super) fn parsed_addresses(args: Args, _: &World) -> Made<'_> {
    now(move || {
        let fields: Vec<_> = match args.need(0, "fieldvalues")? {
            Val::List(list) => list.items().iter().map(Val::to_text).collect(),
            Val::Tuple(items) => items.iter().map(Val::to_text).collect(),
            _ => return Err(wrong_type("the headers are no list")),
        };
        let people = parse_all(fields.iter().map(String::as_str));
        Ok(people.into_iter().map(person).collect())
    })
}

pub(super) fn in_quotes_no_more(args: Args, _: &World) -> Made<'_> {
    now(move || Ok(unquote(args.text(0, "str")?).into()))
}
