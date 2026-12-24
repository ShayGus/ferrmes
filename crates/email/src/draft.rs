//! `email.mime`: a new mail and its parts. `lettre` writes it.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chrono::Local;
use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use lettre::{
    Address,
    address::Envelope,
    message::{
        MultiPart, SinglePart,
        header::{
            ContentDisposition, ContentTransferEncoding, ContentType, HeaderName, HeaderValue,
            MIME_VERSION_1_0,
        },
    },
};

use crate::{
    address::parse_all,
    names::{Made, no_method, now, wrong_type},
};

/// What Hermes writes before the name of a file.
const FILE: &str = "attachment; filename=";

enum Content {
    /// The texts and the files of the mail.
    Parts(Vec<Arc<Draft>>),
    /// A text and its kind, such as `plain`.
    Text(String, String),
    /// A file and its kind, such as `application/octet-stream`.
    File(Vec<u8>, String),
}

struct Inside {
    headers: Vec<(String, String)>,
    content: Content,
}

/// A mail as it goes to the server.
pub struct Mail {
    pub envelope: Envelope,
    pub text: Vec<u8>,
}

/// A mail that is not sent yet, or a part of one.
pub struct Draft {
    class: &'static str,
    inside: Mutex<Inside>,
}

fn wrong(error: &dyn std::fmt::Display) -> Error {
    Error::new("builtins:ValueError", error.to_string())
}

impl Draft {
    fn object(class: &'static str, content: Content) -> Val {
        let headers = Vec::new();
        let inside = Mutex::new(Inside { headers, content });
        Val::object(Self { class, inside })
    }

    fn lock(&self) -> MutexGuard<'_, Inside> {
        self.inside.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The whole mail, and who sends it to whom.
    pub fn message(&self) -> Result<Mail> {
        let inside = self.lock();
        let people = |names: &[&str]| -> Result<Vec<Address>> {
            let is_one = |name: &str| names.iter().any(|one| name.eq_ignore_ascii_case(one));
            let headers = inside.headers.iter().filter(|(name, _)| is_one(name));
            let people = parse_all(headers.map(|(_, value)| &**value));
            let people = people
                .into_iter()
                .filter(|(_, address)| !address.is_empty());
            people
                .map(|(_, address)| address.parse().map_err(|error| wrong(&error)))
                .collect()
        };
        let from = people(&["From"])?.into_iter().next();
        let envelope =
            Envelope::new(from, people(&["To", "Cc", "Bcc"])?).map_err(|error| wrong(&error))?;
        let Content::Parts(parts) = &inside.content else {
            return Err(wrong_type("a new mail has parts"));
        };
        // Python writes the kind and the version first.
        let mut mail = MultiPart::mixed().header(MIME_VERSION_1_0).build();
        for (name, value) in &inside.headers {
            if !name.eq_ignore_ascii_case("Bcc") {
                mail.headers_mut().insert_raw(header(name, value)?);
            }
        }
        for part in parts {
            mail = mail.singlepart(part.part()?);
        }
        Ok(Mail {
            envelope,
            text: mail.formatted(),
        })
    }

    fn part(&self) -> Result<SinglePart> {
        let inside = self.lock();
        let kind = |kind: &str| {
            let kind = ContentType::parse(kind).map_err(|error| wrong(&error))?;
            let part = SinglePart::builder().header(kind).header(MIME_VERSION_1_0);
            Ok::<_, Error>(part.header(ContentTransferEncoding::Base64))
        };
        match &inside.content {
            // As bytes, because `lettre` changes the line breaks of a text and Python does not.
            Content::Text(text, form) => {
                Ok(kind(&format!("text/{form}; charset=\"utf-8\""))?.body(text.clone().into_bytes()))
            }
            Content::File(bytes, form) => {
                let name = inside
                    .headers
                    .iter()
                    .find_map(|(_, value)| value.strip_prefix(FILE));
                Ok(kind(form)?
                    .header(ContentDisposition::attachment(name.unwrap_or("attachment")))
                    .body(bytes.clone()))
            }
            Content::Parts(_) => Err(wrong_type("a part of a new mail has no parts")),
        }
    }
}

fn header(name: &str, value: &str) -> Result<HeaderValue> {
    let name = HeaderName::new_from_ascii(name.to_owned()).map_err(|error| wrong(&error))?;
    Ok(HeaderValue::new(name, value.to_owned()))
}

impl Object for Draft {
    fn class(&self) -> &str {
        self.class
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> Made<'a> {
        now(move || {
            let mut inside = self.lock();
            match name {
                "__setitem__" | "add_header" => {
                    let pair = (
                        args.text(0, "name")?.to_owned(),
                        args.text(1, "val")?.to_owned(),
                    );
                    inside.headers.push(pair);
                }
                "set_payload" => {
                    let bytes = args.need(0, "payload")?.bytes();
                    let bytes = bytes.ok_or_else(|| wrong_type("a file is bytes"))?;
                    let Content::File(content, _) = &mut inside.content else {
                        return Err(wrong_type("only a file has bytes"));
                    };
                    bytes.clone_into(content);
                }
                "attach" => {
                    let part = args.need(0, "payload")?.as_object::<Self>();
                    let part = part.ok_or_else(|| wrong_type("a part of a mail is a mail"))?;
                    let Content::Parts(parts) = &mut inside.content else {
                        let text = "Attach is not valid on a message with a non-multipart payload";
                        return Err(wrong_type(text));
                    };
                    parts.push(part);
                }
                _ => return Err(no_method(self.class, name)),
            }
            Ok(Val::None)
        })
    }
}

pub fn mime_multipart(_: Args, _: &World) -> Made<'_> {
    let content = Content::Parts(Vec::new());
    now(|| Ok(Draft::object("email.mime.multipart:MIMEMultipart", content)))
}

/// A text. It goes out in UTF-8, and Hermes uses no other charset.
pub fn mime_text(args: Args, _: &World) -> Made<'_> {
    now(move || {
        let kind = args
            .get(1, "_subtype")
            .and_then(Val::text)
            .unwrap_or("plain");
        let content = Content::Text(args.text(0, "_text")?.to_owned(), kind.to_owned());
        Ok(Draft::object("email.mime.text:MIMEText", content))
    })
}

pub fn mime_base(args: Args, _: &World) -> Made<'_> {
    now(move || {
        let (kind, form) = (args.text(0, "_maintype")?, args.text(1, "_subtype")?);
        let content = Content::File(Vec::new(), format!("{kind}/{form}"));
        Ok(Draft::object("email.mime.base:MIMEBase", content))
    })
}

/// `encode_base64(part)`. `lettre` does this for each file.
pub fn encoded(_: Args, _: &World) -> Made<'_> {
    now(|| Ok(Val::None))
}

/// `formatdate(localtime=True)`: the time now. Hermes uses no other form.
pub fn formatted_date(_: Args, _: &World) -> Made<'_> {
    now(|| Ok(Local::now().to_rfc2822().into()))
}

#[cfg(test)]
mod tests {
    use mail_parser::{Message as MailMessage, MessageParser};

    use super::*;

    fn draft(content: Content, pairs: &[(&str, &str)]) -> Draft {
        let own = |(name, value): &(&str, &str)| ((*name).to_owned(), (*value).to_owned());
        let headers = pairs.iter().map(own).collect();
        Draft {
            class: "email.mime.multipart:MIMEMultipart",
            inside: Mutex::new(Inside { headers, content }),
        }
    }

    fn written(draft: &Draft) -> Result<String> {
        let mail = String::from_utf8(draft.message()?.text);
        mail.map_err(|error| wrong(&error))
    }

    /// The subject comes from a mail of somebody else.
    #[test]
    fn a_line_break_does_not_make_a_new_header() -> Result<()> {
        for end in ["\r\n", "\n", "\r"] {
            let bad = format!("a{end}Bcc: evil@example.com");
            let headers = [
                ("From", "bot@example.com"),
                ("To", "me@example.com"),
                ("Subject", &*bad),
                ("In-Reply-To", &*bad),
            ];
            let mail = written(&draft(Content::Parts(Vec::new()), &headers))?;
            assert!(!mail.contains("\nBcc") && !mail.contains("\rBcc"), "{mail}");
        }
        Ok(())
    }

    #[test]
    fn a_mail_has_a_text_and_a_file() -> Result<()> {
        let text = Content::Text("schöne grüße".to_owned(), "plain".to_owned());
        let file = Content::File(b"hello".to_vec(), "application/octet-stream".to_owned());
        let name = "attachment; filename=müller a.txt";
        let parts = [
            draft(text, &[]),
            draft(file, &[("Content-Disposition", name)]),
        ];
        let headers = [
            ("From", "bot@example.com"),
            ("To", "Me <me@example.com>"),
            ("Subject", "schön"),
        ];
        let parts = parts.map(Arc::new).to_vec();
        let draft = draft(Content::Parts(parts), &headers);
        let mail = draft.message()?;
        let to: Vec<_> = mail
            .envelope
            .to()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(to, ["me@example.com"]);
        let mail = MessageParser::default()
            .parse(&mail.text)
            .map(MailMessage::into_owned);
        let mail = mail.ok_or_else(|| wrong(&"the mail is empty"))?;
        assert_eq!(mail.subject(), Some("schön"));
        assert_eq!(mail.body_text(0).as_deref(), Some("schöne grüße"));
        let file = mail.attachments().next().ok_or_else(|| wrong(&"no file"))?;
        assert_eq!(file.attachment_name(), Some("müller a.txt"));
        assert_eq!(&*file.decoded(), b"hello");
        Ok(())
    }
}
