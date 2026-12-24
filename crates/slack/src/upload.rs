//! `files_upload_v2`: Slack gives an address for each file, takes the bytes there, and then shows the files in a chat.

use std::{fmt::Write as _, io, path::Path};

use ferrmes_base::python::json_dumps;
use serde_json::{Map, Value, json};

use crate::{
    client::{Answer, Call, Client, Data, Named, Verb},
    error::{Error, FileProblem, Kind},
};

/// The limit of Slack, 1 GB.
const MOST: u64 = 1024 * 1024 * 1024;

/// A file for Slack.
#[derive(Clone, Debug, Default)]
pub struct File {
    pub source: Source,
    pub name: Option<String>,
    pub title: Option<String>,
    /// A text for people who cannot see the picture.
    pub alt_text: Option<String>,
    pub snippet_type: Option<String>,
    pub highlight_type: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Source {
    Path(String),
    Bytes(Vec<u8>),
}

impl Default for Source {
    fn default() -> Self {
        Self::Bytes(Vec::new())
    }
}

/// Where the files go, and what the bot says to them.
#[derive(Clone, Debug, Default)]
pub struct Place {
    pub channel: Option<String>,
    pub thread: Option<String>,
    pub comment: Option<String>,
}

/// A file with its bytes.
struct Ready {
    name: String,
    title: String,
    bytes: Vec<u8>,
    alt_text: Option<String>,
    snippet_type: Option<String>,
    highlight_type: Option<String>,
}

impl File {
    async fn read(self) -> Result<Ready, Error> {
        let is_too_large = |size: u64, name: &str| {
            let text = format!(
                "Maximum upload file size is {MOST} bytes (file size: {size} bytes for filename: {name})"
            );
            Error::new(Kind::Request, text)
        };
        let (bytes, own_name) = match self.source {
            Source::Path(path) => {
                let own_name = Path::new(&path).file_name();
                let own_name = own_name.map(|name| name.to_string_lossy().into_owned());
                let own_name = own_name.unwrap_or_default();
                let problem = |error: io::Error| no_file(&error, &path);
                let size = tokio::fs::metadata(&path).await.map_err(problem)?.len();
                if size > MOST {
                    return Err(is_too_large(size, self.name.as_ref().unwrap_or(&own_name)));
                }
                (tokio::fs::read(&path).await.map_err(problem)?, own_name)
            }
            Source::Bytes(bytes) => (bytes, "Uploaded file".to_owned()),
        };
        let name = self.name.unwrap_or(own_name);
        if bytes.len() as u64 > MOST {
            return Err(is_too_large(bytes.len() as u64, &name));
        }
        Ok(Ready {
            title: self.title.unwrap_or_else(|| name.clone()),
            name,
            bytes,
            alt_text: self.alt_text,
            snippet_type: self.snippet_type,
            highlight_type: self.highlight_type,
        })
    }
}

/// The error of Python for a file that the bot cannot read.
fn no_file(error: &io::Error, path: &str) -> Error {
    let kind = match error.kind() {
        io::ErrorKind::NotFound => FileProblem::Missing,
        io::ErrorKind::PermissionDenied => FileProblem::NotAllowed,
        io::ErrorKind::IsADirectory => FileProblem::Folder,
        _ => FileProblem::Other,
    };
    let text = error.to_string();
    let reason = text.split(" (os error").next().unwrap_or_default();
    let number = error.raw_os_error().unwrap_or_default();
    let path = bytes(path);
    Error::new(
        Kind::File(kind),
        format!("[Errno {number}] {reason}: {path}"),
    )
}

/// `repr` of the bytes of a path. The library opens a file by its bytes.
fn bytes(path: &str) -> String {
    let quote = if path.contains('\'') && !path.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut text = format!("b{quote}");
    for &byte in path.as_bytes() {
        match char::from(byte) {
            letter if letter == quote || letter == '\\' => text.extend(['\\', letter]),
            letter @ ' '..='~' => text.push(letter),
            '\t' => text.push_str("\\t"),
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            // A `String` takes every text.
            _ => drop(write!(text, "\\x{byte:02x}")),
        }
    }
    text.push(quote);
    text
}

impl Client {
    /// Sends files and shows them in one message.
    pub async fn upload(&self, files: Vec<File>, place: Place) -> Result<Answer, Error> {
        self.upload_with(files, place, Named::new()).await
    }

    /// `more` goes to Slack as it is.
    pub(crate) async fn upload_with(
        &self,
        files: Vec<File>,
        place: Place,
        more: Named,
    ) -> Result<Answer, Error> {
        let mut ready = Vec::new();
        for file in files {
            ready.push(file.read().await?);
        }
        let mut addresses = Vec::new();
        for file in &ready {
            let ask = json!({
                "token": more.get("token"),
                "filename": file.name,
                "length": file.bytes.len(),
                "alt_txt": file.alt_text,
                "snippet_type": file.snippet_type,
            });
            let ask = filled(ask);
            let call = Call::with_params("files.getUploadURLExternal", Verb::Post, ask);
            addresses.push(self.api_call(call).await?);
        }
        let mut shown = Vec::new();
        for (file, address) in ready.into_iter().zip(&addresses) {
            let to = address.text("upload_url").unwrap_or_default();
            let answer = self.send_file(to, file.bytes).await?;
            if answer.status != 200 {
                let text = format!(
                    "Failed to upload a file (status: {}, body: {answer}, filename: {}, title: {})",
                    answer.status, file.name, file.title
                );
                return Err(Error::new(Kind::Request, text));
            }
            shown.push(filled(json!({
                "id": address.get("file_id"),
                "title": file.title,
                "highlight_type": file.highlight_type,
            })));
        }
        let shown =
            json_dumps(&shown).map_err(|error| Error::new(Kind::Request, error.to_string()))?;
        let mut last = more;
        last.extend(filled(json!({
            "files": shown,
            "channel_id": place.channel,
            "initial_comment": place.comment,
            "thread_ts": place.thread,
        })));
        let call = Call::with_params("files.completeUploadExternal", Verb::Post, last);
        let mut answer = self.api_call(call).await?;
        with_the_only_file(&mut answer)?;
        Ok(answer)
    }
}

/// An answer with one file has it as `file` too.
fn with_the_only_file(answer: &mut Answer) -> Result<(), Error> {
    let Data::Json(Value::Object(data)) = &mut answer.data else {
        return Ok(());
    };
    let Some(Value::Array(files)) = data.get("files") else {
        let text = "object of type 'NoneType' has no len()";
        return Err(Error::new(Kind::NoList, text));
    };
    if let [file] = files.as_slice() {
        let file = file.clone();
        data.insert("file".to_owned(), file);
    }
    Ok(())
}

fn filled(value: Value) -> Named {
    match value {
        Value::Object(map) => map
            .into_iter()
            .filter(|(_, value)| !value.is_null())
            .collect(),
        _ => Map::new(),
    }
}

/// `files_upload_v2` with the arguments of Python as JSON. `file` is a path. JSON has no bytes.
pub(crate) async fn files(client: &Client, mut named: Named) -> Result<Answer, Error> {
    let mut take = |name: &str| match named.shift_remove(name) {
        Some(Value::String(text)) => Some(text),
        _ => None,
    };
    let place = Place {
        channel: take("channel"),
        thread: take("thread_ts"),
        comment: take("initial_comment"),
    };
    let files = if let Some(Value::Array(files)) = named.shift_remove("file_uploads") {
        let files = files.into_iter().map(|file| match file {
            Value::Object(file) => file_of(|name| part(&file, name)),
            _ => Err(nothing_to_send()),
        });
        files.collect::<Result<_, _>>()?
    } else {
        const OF_THE_FILE: [&str; 7] = [
            "file",
            "content",
            "filename",
            "title",
            "alt_txt",
            "snippet_type",
            "highlight_type",
        ];
        let file = OF_THE_FILE.map(|name| (name.to_owned(), named.shift_remove(name)));
        let file = file
            .into_iter()
            .filter_map(|(name, value)| Some((name, value?)));
        let file: Named = file.collect();
        vec![file_of(|name| part(&file, name))?]
    };
    client.upload_with(files, place, named).await
}

fn nothing_to_send() -> Error {
    let text = "Any of file, content, and file_uploads must be specified.";
    Error::new(Kind::Request, text)
}

/// An argument of a file.
pub(crate) enum Part {
    Text(String),
    Bytes(Vec<u8>),
}

fn part(named: &Named, name: &str) -> Option<Part> {
    let text = named.get(name)?.as_str()?;
    Some(Part::Text(text.to_owned()))
}

/// The file with these arguments. `file` is a path or the bytes, and `content` is a text or the bytes.
pub(crate) fn file_of(get: impl Fn(&str) -> Option<Part>) -> Result<File, Error> {
    let text = |name: &str| match get(name)? {
        Part::Text(text) => Some(text),
        Part::Bytes(_) => None,
    };
    let source = match (get("file"), get("content")) {
        (Some(_), Some(_)) => {
            let text = "You cannot specify both the file and the content argument.";
            return Err(Error::new(Kind::Request, text));
        }
        (Some(Part::Text(path)), None) => Source::Path(path),
        (None, Some(Part::Text(content))) => Source::Bytes(content.into_bytes()),
        (Some(Part::Bytes(bytes)), None) | (None, Some(Part::Bytes(bytes))) => Source::Bytes(bytes),
        (None, None) => return Err(nothing_to_send()),
    };
    Ok(File {
        source,
        name: text("filename"),
        title: text("title"),
        alt_text: text("alt_txt"),
        snippet_type: text("snippet_type"),
        highlight_type: text("highlight_type"),
    })
}
