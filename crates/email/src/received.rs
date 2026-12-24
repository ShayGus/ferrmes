//! `email.message`: a mail that came. `mail-parser` reads it.

use std::sync::Arc;

use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use mail_parser::{Header, Message, MessageParser, MessagePart, PartId};

use crate::{
    address::{parse_all, parse_one},
    decode,
    names::{Made, no_method, now, wrong_type},
};

/// A mail, or a part of it.
struct Received {
    mail: Arc<Message<'static>>,
    part: PartId,
}

impl Received {
    fn read(bytes: &[u8]) -> Result {
        let mail = MessageParser::default()
            .parse(bytes)
            .map(Message::into_owned);
        // `mail-parser` takes everything but nothing.
        let mail = mail.ok_or_else(|| Error::new("builtins:ValueError", "the mail is empty"))?;
        let part = mail.root().root_part().id();
        let mail = Arc::new(mail);
        Ok(Val::object(Self { mail, part }))
    }

    fn part(&self) -> Result<MessagePart<'_>> {
        let part = self.mail.part(self.part);
        part.ok_or_else(|| Error::new("builtins:LookupError", "there is no such part"))
    }

    fn do_now(&self, name: &str, args: &Args) -> Result {
        let part = self.part()?;
        let default = |place| args.get(place, "failobj").cloned().unwrap_or(Val::None);
        Ok(match name {
            "get" => part
                .headers()
                .get(args.text(0, "name")?)
                .map_or_else(|| default(1), |header| value(&header)),
            "get_all" => {
                let headers = part.headers().all(args.text(0, "name")?);
                let mut all = headers.map(|header| value(&header)).peekable();
                if all.peek().is_none() {
                    return Ok(default(1));
                }
                all.collect()
            }
            "items" => {
                let pair =
                    |header: Header<'_>| Val::tuple([header.raw_name().into(), value(&header)]);
                part.headers().iter().map(pair).collect()
            }
            "walk" => {
                let mut all = Vec::new();
                walk(part, &mut all);
                let object = |part| {
                    let mail = Arc::clone(&self.mail);
                    Val::object(Self { mail, part })
                };
                all.into_iter().map(object).collect()
            }
            "is_multipart" => has_parts(part).into(),
            "get_content_type" => {
                let (kind, form) = kind(part);
                format!("{kind}/{form}").into()
            }
            "get_content_subtype" => kind(part).1.into(),
            "get_content_charset" => {
                let charset = part
                    .content_type()
                    .and_then(|kind| kind.attribute("charset"));
                charset.map_or_else(|| default(0), |charset| charset.to_lowercase().into())
            }
            "get_filename" => part.attachment_name().map_or_else(|| default(0), Val::from),
            // Hermes asks only for the bytes.
            "get_payload" if has_parts(part) => Val::None,
            "get_payload" => content(part).into(),
            _ => return Err(no_method("email.message:Message", name)),
        })
    }
}

/// Whether other parts are inside of this one. That is so for a mail in a mail too.
fn has_parts(part: MessagePart<'_>) -> bool {
    part.is_multipart() || part.is_message()
}

/// The bytes of a part without the code for the way. `mail-parser` does not know `uuencode`.
fn content(part: MessagePart<'_>) -> Vec<u8> {
    let bytes = part.decoded();
    let code = part.headers().get("content-transfer-encoding");
    let code = code.map(|code| code.raw_value().trim_ascii().to_ascii_lowercase());
    if let Some(b"x-uuencode" | b"uuencode" | b"uue" | b"x-uue") = code.as_deref()
        && let Ok(file) = uuencoding::decode(&bytes)
    {
        return file.data;
    }
    bytes.into_owned()
}

/// The part and all that are inside of it.
fn walk(part: MessagePart<'_>, all: &mut Vec<PartId>) {
    all.push(part.id());
    if let Some(mail) = part.nested() {
        walk(mail.root_part(), all);
    }
    for part in part.children() {
        walk(part, all);
    }
}

/// The kind of a part, such as `text` and `html`.
fn kind(part: MessagePart<'_>) -> (String, String) {
    let kind = part.content_type();
    let kind = kind.and_then(|kind| Some((kind.ctype(), kind.subtype()?)));
    let (kind, form) = kind.unwrap_or(("text", "plain"));
    (kind.to_lowercase(), form.to_lowercase())
}

/// The value of a header as it stands in the mail.
fn value(header: &Header<'_>) -> Val {
    let bytes = header.raw_value();
    let start = bytes
        .iter()
        .take_while(|byte| b" \t\r\n".contains(byte))
        .count();
    let end = bytes
        .iter()
        .rev()
        .take_while(|byte| b"\r\n".contains(byte))
        .count();
    let bytes = bytes.get(start..bytes.len() - end).unwrap_or_default();
    match str::from_utf8(bytes) {
        Ok(text) if text.is_ascii() => text.into(),
        _ => Val::object(Foreign(bytes.to_owned())),
    }
}

impl Object for Received {
    fn class(&self) -> &'static str {
        "email.message:Message"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> Made<'a> {
        now(move || self.do_now(name, &args))
    }
}

/// `email.header.Header`: a header with bytes that are no ASCII. Its text has a sign for each of them. So nobody can
/// write with an address that only looks like one that Hermes trusts.
struct Foreign(Vec<u8>);

impl Object for Foreign {
    fn class(&self) -> &'static str {
        "email.header:Header"
    }

    fn text(&self) -> Option<String> {
        let letter = |byte: &u8| {
            if byte.is_ascii() {
                char::from(*byte)
            } else {
                char::REPLACEMENT_CHARACTER
            }
        };
        Some(self.0.iter().map(letter).collect())
    }

    fn key(&self) -> Option<Val> {
        self.text().map(Val::from)
    }
}

pub fn parsed(args: Args, _: &World) -> Made<'_> {
    now(move || Received::read(bytes_of(&args, "s")?))
}

fn bytes_of<'a>(args: &'a Args, name: &str) -> Result<&'a [u8]> {
    let bytes = args.need(0, name)?.bytes();
    bytes.ok_or_else(|| wrong_type("a mail is bytes"))
}

/// `BytesHeaderParser`, which has no state.
struct HeaderParser;

impl Object for HeaderParser {
    fn class(&self) -> &'static str {
        "email.parser:BytesHeaderParser"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> Made<'a> {
        now(move || match name {
            "parsebytes" => Received::read(bytes_of(&args, "text")?),
            _ => Err(no_method("email.parser:BytesHeaderParser", name)),
        })
    }
}

pub fn header_parser(_: Args, _: &World) -> Made<'_> {
    now(|| Ok(Val::object(HeaderParser)))
}

/// `decode_header`, but the whole text is one part.
pub fn decoded_header(args: Args, _: &World) -> Made<'_> {
    now(move || {
        let header = args.need(0, "header")?;
        let text = match header.as_object::<Foreign>() {
            Some(header) => decode(&header.0, "utf-8").into_owned(),
            None => header_text(args.text(0, "header")?),
        };
        Ok([Val::tuple([text.into(), Val::None])].into_iter().collect())
    })
}

/// The text of a header with words in other charsets (RFC 2047).
fn header_text(raw: &str) -> String {
    let mail = format!("Subject: {raw}\r\n\r\n");
    let mail = MessageParser::default().parse(mail.as_bytes());
    let text = mail.as_ref().and_then(Message::subject);
    text.unwrap_or(raw).to_owned()
}

fn person((name, address): (String, String)) -> Val {
    Val::tuple([name.into(), address.into()])
}

pub fn parsed_address(args: Args, _: &World) -> Made<'_> {
    now(move || {
        let header = args.need(0, "addr")?.text();
        Ok(person(header.map_or_default(parse_one)))
    })
}

pub fn parsed_addresses(args: Args, _: &World) -> Made<'_> {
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

#[cfg(test)]
mod tests {
    use super::*;

    const MAIL: &str = "From: =?utf-8?b?U2XDoW4=?= <sean@example.com>\r\n\
        Received: one\r\n\
        Received: two\r\n\
        Subject: =?utf-8?q?gr=C3=BC=C3=9Fe?=\r\n\
        Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n\
        --b\r\nContent-Type: text/HTML; charset=ISO-8859-1\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n\
        <p>caf=E9</p>\r\n\
        --b\r\nContent-Type: application/pdf; name=\"no.pdf\"\r\n\
        Content-Disposition: attachment; filename=\"a b.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\n\
        aGVsbG8=\r\n\
        --b\r\nContent-Type: text/plain\r\nContent-Transfer-Encoding: x-uuencode\r\n\r\n\
        begin 644 a.txt\r\n%:&5L;&\\\r\n`\r\nend\r\n\
        --b--\r\n";

    fn ask(mail: &Val, name: &str, args: &[&str]) -> Result<String> {
        let Some(mail) = mail.as_object::<Received>() else {
            return Err(wrong_type("this is no mail"));
        };
        let args = Args::new(args.iter().map(|part| Val::from(*part)));
        Ok(mail.do_now(name, &args)?.repr())
    }

    fn header(raw: &[u8]) -> Result<Val> {
        let mail = Received::read(&[b"From: ", raw, b"\r\n\r\nhello"].concat())?;
        let mail = mail.as_object::<Received>();
        mail.ok_or_else(|| wrong_type("this is no mail"))?
            .do_now("get", &Args::new(["from".into()]))
    }

    #[test]
    fn headers_stay_as_they_came() -> Result<()> {
        let mail = Received::read(MAIL.as_bytes())?;
        let from = "'=?utf-8?b?U2XDoW4=?= <sean@example.com>'";
        assert_eq!(ask(&mail, "get", &["FROM"])?, from);
        assert_eq!(ask(&mail, "get_all", &["received"])?, "['one', 'two']");
        assert_eq!(ask(&mail, "get_all", &["Bcc"])?, "None");
        assert_eq!(ask(&mail, "get", &["Bcc", "nobody"])?, "'nobody'");
        Ok(())
    }

    #[test]
    fn a_mail_has_its_parts() -> Result<()> {
        let mail = Received::read(MAIL.as_bytes())?;
        assert_eq!(ask(&mail, "is_multipart", &[])?, "True");
        assert_eq!(ask(&mail, "get_payload", &[])?, "None");
        let own = mail.as_object::<Received>();
        let own = own.ok_or_else(|| wrong_type("this is no mail"))?;
        let Val::List(parts) = own.do_now("walk", &Args::default())? else {
            return Err(wrong_type("the parts are no list"));
        };
        let parts = parts.items();
        let of_all =
            |name| -> Result<Vec<_>> { parts.iter().map(|part| ask(part, name, &[])).collect() };
        let kinds = [
            "'multipart/mixed'",
            "'text/html'",
            "'application/pdf'",
            "'text/plain'",
        ];
        assert_eq!(of_all("get_content_type")?, kinds);
        assert_eq!(
            of_all("get_filename")?,
            ["None", "None", "'a b.pdf'", "None"]
        );
        let charsets = ["None", "'iso-8859-1'", "None", "None"];
        assert_eq!(of_all("get_content_charset")?, charsets);
        let bytes = ["None", r"b'<p>caf\xe9</p>'", "b'hello'", "b'hello'"];
        assert_eq!(of_all("get_payload")?, bytes);
        Ok(())
    }

    /// Such an address must not look like one that Hermes trusts.
    #[test]
    fn a_header_with_strange_bytes_says_so() -> Result<()> {
        let from = header(b"m\xffe@example.com")?;
        assert_eq!(from.to_text(), "m\u{fffd}e@example.com");
        assert!(from.as_object::<Foreign>().is_some());
        Ok(())
    }

    #[test]
    fn a_header_has_words_in_other_charsets() {
        assert_eq!(header_text("=?utf-8?q?gr=C3=BC=C3=9Fe?="), "grüße");
        assert_eq!(header_text("a =?iso-8859-1?b?6Q==?= b"), "a é b");
        assert_eq!(header_text("=?x?z?="), "=?x?z?=");
        assert_eq!(header_text("plain"), "plain");
    }
}
