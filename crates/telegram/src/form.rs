//! The fields and the files of a request, in the form that Telegram reads.

use bytes::Bytes;
use serde_json::Value;
use uuid::Uuid;

use ferrmes_base::{mimes, python::json_dumps};
use ferrmes_net::{body::Form as Parts, error::Library};

/// A file that goes to Telegram.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upload {
    name: String,
    mime: String,
    content: Bytes,
}

impl Upload {
    /// A file without a name gets one from its kind, and a file without a kind is only bytes.
    pub fn new(name: Option<&str>, content: Bytes) -> Self {
        let name = name.filter(|name| !name.is_empty());
        let mime = name.and_then(|name| mimes::guess(name, false).0);
        let mime = mime.unwrap_or("application/octet-stream").to_owned();
        Self {
            name: name.map_or_else(|| mime.replace('/', "."), str::to_owned),
            mime,
            content,
        }
    }

    /// The same file with another name.
    pub(crate) fn named(self, name: &str) -> Self {
        Self::new(Some(name), self.content)
    }
}

/// The value of a field: something that Telegram can read, or a file.
#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    Plain(Value),
    File(Upload),
    /// Fields with files in some of them, such as a picture of an album.
    Fields(Vec<(String, Self)>),
    List(Vec<Self>),
}

impl From<Value> for Field {
    fn from(value: Value) -> Self {
        Self::Plain(value)
    }
}

/// The fields and files of one request.
#[derive(Clone, Debug, Default)]
pub struct Form {
    fields: Vec<(String, String)>,
    files: Vec<(String, Upload)>,
}

impl Form {
    pub const fn has_files(&self) -> bool {
        !self.files.is_empty()
    }

    /// Adds a field. Telegram does not take `null`, so such a field stays out.
    pub fn add(&mut self, name: &str, field: Field) -> serde_json::Result<()> {
        if let Field::File(file) = field {
            self.files.push((name.to_owned(), file));
            return Ok(());
        }
        let text = match self.as_json(field) {
            Value::Null => return Ok(()),
            Value::String(text) => text,
            value => json_dumps(&value)?,
        };
        self.fields.push((name.to_owned(), text));
        Ok(())
    }

    /// Takes the files out of a field. In their place comes the text that points to them.
    pub(crate) fn as_json(&mut self, field: Field) -> Value {
        match field {
            Field::Plain(value) => value,
            Field::File(file) => self.attach(file),
            Field::Fields(fields) => {
                let fields = fields.into_iter();
                let fields = fields.map(|(name, field)| (name, self.as_json(field)));
                Value::Object(fields.filter(|(_, value)| !value.is_null()).collect())
            }
            Field::List(fields) => fields
                .into_iter()
                .map(|field| self.as_json(field))
                .collect(),
        }
    }

    /// Adds a file with a name of its own, and gives the text that points to it.
    fn attach(&mut self, file: Upload) -> Value {
        let name = format!("attached{}", Uuid::new_v4().simple());
        let address = format!("attach://{name}");
        self.files.push((name, file));
        address.into()
    }

    /// The fields, for tests.
    #[cfg(test)]
    pub(crate) fn as_value(&self) -> Value {
        let fields = self.fields.iter();
        fields
            .map(|(name, text)| (name.clone(), text.clone()))
            .collect()
    }

    /// The fields as texts.
    pub(crate) fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.fields.iter().map(|(name, text)| (&**name, &**text))
    }

    /// The fields and then the files, for a request with files.
    pub(crate) fn parts(&self) -> Parts {
        let parts = Parts::new(Library::Httpx);
        let parts = self
            .pairs()
            .fold(parts, |parts, (name, text)| parts.text(name, text));
        self.files.iter().fold(parts, |parts, (name, file)| {
            parts.bytes(name, &file.name, file.content.clone(), &file.mime)
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn form(fields: impl IntoIterator<Item = (&'static str, Field)>) -> Form {
        let mut form = Form::default();
        for (name, field) in fields {
            form.add(name, field).unwrap();
        }
        form
    }

    fn picture() -> Upload {
        Upload::new(Some("m\u{fc} \"cat\".png"), Bytes::from_static(b"\x89PNG"))
    }

    #[test]
    fn text_stays_text_and_all_else_is_json() {
        let form = form([
            ("chat_id", Field::Plain(json!(-100))),
            ("text", Field::Plain("a b & ü~".into())),
            ("silent", Field::Plain(true.into())),
            ("parse_mode", Field::Plain(Value::Null)),
            ("reply_parameters", Field::Plain(json!({"message_id": 7}))),
        ]);
        let pairs: Vec<_> = form.pairs().collect();
        assert_eq!(
            pairs,
            [
                ("chat_id", "-100"),
                ("text", "a b & ü~"),
                ("silent", "true"),
                ("reply_parameters", r#"{"message_id": 7}"#),
            ]
        );
    }

    #[test]
    fn an_album_names_its_files() {
        let picture_with = |media: Field, more: &[(&str, &str)]| {
            let more = more
                .iter()
                .map(|(name, text)| (*name, Field::Plain((*text).into())));
            let fields = [("type", Field::Plain("photo".into())), ("media", media)];
            let fields = fields.into_iter().chain(more);
            Field::Fields(
                fields
                    .map(|(name, field)| (name.to_owned(), field))
                    .collect(),
            )
        };
        let address = Field::Plain("https://example.org/a.png".into());
        let form = form([(
            "media",
            Field::List(vec![
                picture_with(Field::File(picture()), &[("caption", "one")]),
                picture_with(address, &[]),
            ]),
        )]);
        let [(name, file)] = &form.files[..] else {
            panic!("one file")
        };
        assert_eq!(*file, picture());
        let media: Value = serde_json::from_str(&form.fields[0].1).unwrap();
        assert_eq!(
            media,
            json!([
                {"type": "photo", "media": format!("attach://{name}"), "caption": "one"},
                {"type": "photo", "media": "https://example.org/a.png"},
            ])
        );
    }

    #[test]
    fn a_file_without_a_name_gets_one() {
        let file = Upload::new(None, Bytes::new());
        assert_eq!(file.name, "application.octet-stream");
        let file = file.named("a.OGG");
        assert_eq!((&*file.name, &*file.mime), ("a.OGG", "audio/ogg"));
    }
}
