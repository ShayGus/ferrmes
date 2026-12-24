//! What `websockets` says about the answer of a server that must switch to a web socket.

use hyper::HeaderMap;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;

const ACCEPT: &str = "Sec-WebSocket-Accept";
const EXTENSIONS: &str = "Sec-WebSocket-Extensions";
const PROTOCOL: &str = "Sec-WebSocket-Protocol";

const HEADER: &str = "websockets.exceptions:InvalidHeader";
const FORMAT: &str = "websockets.exceptions:InvalidHeaderFormat";
const VALUE: &str = "websockets.exceptions:InvalidHeaderValue";
const UPGRADE: &str = "websockets.exceptions:InvalidUpgrade";
const NEGOTIATION: &str = "websockets.exceptions:NegotiationError";

/// The name and the parameters of an extension.
pub(super) type Extension = (String, Vec<(String, Option<String>)>);

/// Why the answer is wrong: the class of the error in Python, and its text.
#[derive(Debug)]
pub(super) struct Refusal {
    pub(super) class: &'static str,
    pub(super) text: String,
}

impl Refusal {
    pub(super) fn negotiation(text: impl Into<String>) -> Self {
        Self {
            class: NEGOTIATION,
            text: text.into(),
        }
    }

    fn header(class: &'static str, name: &str, value: Option<&str>) -> Self {
        let text = match value {
            None => format!("missing {name} header"),
            Some("") => format!("empty {name} header"),
            Some(value) => format!("invalid {name} header: {value}"),
        };
        Self { class, text }
    }
}

/// Checks the headers that make the connection a web socket.
pub(super) fn check(headers: &HeaderMap, key: &str) -> Result<(), Refusal> {
    let wrong = |name, found: &[String]| {
        let found = (!found.is_empty()).then(|| found.join(", "));
        Err(Refusal::header(UPGRADE, name, found.as_deref()))
    };
    let options = Reader::list(headers, "Connection", Reader::word)?;
    if !options
        .iter()
        .any(|option| option.eq_ignore_ascii_case("upgrade"))
    {
        return wrong("Connection", &options);
    }
    let protocols = Reader::list(headers, "Upgrade", Reader::protocol)?;
    if !matches!(&protocols[..], [only] if only.eq_ignore_ascii_case("websocket")) {
        return wrong("Upgrade", &protocols);
    }
    let mut keys = headers.get_all(ACCEPT).iter();
    match (keys.next(), keys.next()) {
        (None, _) => Err(Refusal::header(HEADER, ACCEPT, None)),
        (_, Some(_)) => {
            let why = Some("multiple values");
            Err(Refusal::header(HEADER, ACCEPT, why))
        }
        (Some(found), None) if found.as_bytes() == derive_accept_key(key.as_bytes()).as_bytes() => {
            Ok(())
        }
        (Some(found), None) => {
            let found = String::from_utf8_lossy(found.as_bytes());
            Err(Refusal::header(VALUE, ACCEPT, Some(&found)))
        }
    }
}

/// The protocol that the server chose from these.
pub(super) fn protocol(headers: &HeaderMap, known: &[String]) -> Result<Option<String>, Refusal> {
    if !headers.contains_key(PROTOCOL) {
        return Ok(None);
    }
    if known.is_empty() {
        return Err(Refusal::negotiation("no subprotocols supported"));
    }
    let chosen = Reader::list(headers, PROTOCOL, Reader::word)?;
    match &chosen[..] {
        [only] if known.contains(only) => Ok(Some(only.clone())),
        [only] => Err(Refusal::negotiation(format!(
            "unsupported subprotocol: {only}"
        ))),
        several => {
            let why = format!("multiple values: {}", several.join(", "));
            Err(Refusal::header(HEADER, PROTOCOL, Some(&why)))
        }
    }
}

/// Reads a header as `websockets` does.
pub(super) struct Reader {
    header: String,
    at: usize,
}

impl Reader {
    /// The items of a list that can stand in several headers with this name.
    fn list<T>(
        headers: &HeaderMap,
        name: &str,
        item: impl Fn(&mut Reader) -> Result<T, String>,
    ) -> Result<Vec<T>, Refusal> {
        let mut found = Vec::new();
        for value in headers.get_all(name) {
            let mut reader = Reader {
                header: String::from_utf8_lossy(value.as_bytes()).into_owned(),
                at: 0,
            };
            let mut read = || {
                while reader.skip(',') {}
                loop {
                    found.push(item(&mut reader)?);
                    if reader.rest().is_empty() {
                        return Ok(());
                    }
                    if !reader.skip(',') {
                        return Err(reader.wrong("expected comma"));
                    }
                    while reader.skip(',') {}
                    if reader.rest().is_empty() {
                        return Ok(());
                    }
                }
            };
            read().map_err(|why| Refusal::header(FORMAT, name, Some(&why)))?;
        }
        Ok(found)
    }

    pub(super) fn extensions(headers: &HeaderMap) -> Result<Vec<Extension>, Refusal> {
        Self::list(headers, EXTENSIONS, Reader::extension)
    }

    fn rest(&self) -> &str {
        &self.header[self.at..]
    }

    fn wrong(&self, what: &str) -> String {
        format!("{what} at {} in {}", self.at, self.header)
    }

    /// Goes over so many bytes and the spaces after them.
    fn go(&mut self, length: usize) {
        self.at += length;
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start_matches([' ', '\t']).len();
    }

    /// Goes over this letter, if it is the next one.
    fn skip(&mut self, letter: char) -> bool {
        let is_next = self.rest().starts_with(letter);
        if is_next {
            self.go(letter.len_utf8());
        }
        is_next
    }

    fn word(&mut self) -> Result<String, String> {
        let rest = self.rest();
        let length = rest.find(|letter| !is_of_word(letter));
        let word = rest[..length.unwrap_or(rest.len())].to_owned();
        if word.is_empty() {
            return Err(self.wrong("expected token"));
        }
        self.go(word.len());
        Ok(word)
    }

    /// The name of a protocol, and a version if it has one.
    fn protocol(&mut self) -> Result<String, String> {
        let rest = self.rest();
        let length = |text: &str| {
            text.find(|letter| !is_of_word(letter))
                .unwrap_or(text.len())
        };
        let mut end = length(rest);
        if end == 0 {
            return Err(self.wrong("expected protocol"));
        }
        if let Some(version) = rest[end..].strip_prefix('/') {
            let length = length(version);
            end += if length == 0 { 0 } else { length + 1 };
        }
        let protocol = rest[..end].to_owned();
        self.go(end);
        Ok(protocol)
    }

    fn quoted(&mut self) -> Result<String, String> {
        let mut word = String::new();
        let mut letters = self.rest().char_indices().skip(1);
        while let Some((at, letter)) = letters.next() {
            match letter {
                '"' if word.is_empty() || !word.chars().all(is_of_word) => {
                    return Err(self.wrong("invalid quoted header content"));
                }
                '"' => {
                    self.go(at + 1);
                    return Ok(word);
                }
                '\\' => word.extend(letters.next().map(|(_, letter)| letter)),
                letter => word.push(letter),
            }
        }
        Err(self.wrong("expected quoted string"))
    }

    fn extension(&mut self) -> Result<Extension, String> {
        let name = self.word()?;
        let mut parameters = Vec::new();
        while self.skip(';') {
            let name = self.word()?;
            let value = match self.skip('=') {
                false => None,
                true if self.rest().starts_with('"') => Some(self.quoted()?),
                true => Some(self.word()?),
            };
            parameters.push((name, value));
        }
        Ok((name, parameters))
    }
}

fn is_of_word(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || "-!#$%&'*+.^_`|~".contains(letter)
}
