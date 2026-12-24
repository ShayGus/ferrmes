//! `urllib.parse`, from the source of Python 3.14.

use std::{borrow::Cow, net::Ipv6Addr};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode, percent_encode};
use unicode_normalization::UnicodeNormalization;

use crate::{
    any::Generic,
    codec::Codec,
    prelude::*,
    record::{Record, items_of},
};

const USES_RELATIVE: &[&str] = &[
    "", "ftp", "http", "gopher", "nntp", "imap", "wais", "file", "https", "shttp", "mms",
    "prospero", "rtsp", "rtsps", "rtspu", "sftp", "svn", "svn+ssh", "ws", "wss",
];
const USES_NETLOC: &[&str] = &[
    "",
    "ftp",
    "http",
    "gopher",
    "nntp",
    "telnet",
    "imap",
    "wais",
    "file",
    "mms",
    "https",
    "shttp",
    "snews",
    "prospero",
    "rtsp",
    "rtsps",
    "rtspu",
    "rsync",
    "svn",
    "svn+ssh",
    "sftp",
    "nfs",
    "git",
    "git+ssh",
    "ws",
    "wss",
    "itms-services",
];
const USES_PARAMS: &[&str] = &[
    "", "ftp", "hdl", "prospero", "http", "imap", "https", "shttp", "rtsp", "rtsps", "rtspu",
    "sip", "sips", "mms", "sftp", "tel",
];

/// The parts of an address. A part that the address does not have is `None`.
#[derive(Clone, Default)]
struct Parts {
    scheme: Option<String>,
    netloc: Option<String>,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

fn is_control(letter: char) -> bool {
    letter <= ' '
}

impl Parts {
    fn of(url: &str, scheme: Option<&str>, allow_fragments: bool) -> Result<Self> {
        let clean = |text: &str| text.replace(['\t', '\r', '\n'], "");
        let mut url = clean(url.trim_start_matches(is_control));
        let mut scheme = scheme.map(|scheme| clean(scheme.trim_matches(is_control)));
        if let Some((name, rest)) = url.split_once(':')
            && name.starts_with(|letter: char| letter.is_ascii_alphabetic())
            && name
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || "+-.".contains(letter))
        {
            scheme = Some(name.to_ascii_lowercase());
            url = rest.to_owned();
        }
        let mut netloc = None;
        if let Some(rest) = url.strip_prefix("//") {
            let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            let (place, rest) = rest.split_at(end);
            if place.contains('[') != place.contains(']') {
                return Err(value_error("Invalid IPv6 URL"));
            }
            if place.contains('[') {
                check_brackets(place)?;
            }
            netloc = Some(place.to_owned());
            url = rest.to_owned();
        }
        let mut fragment = None;
        if allow_fragments && let Some((rest, part)) = url.split_once('#') {
            fragment = Some(part.to_owned());
            url = rest.to_owned();
        }
        let mut query = None;
        if let Some((rest, part)) = url.split_once('?') {
            query = Some(part.to_owned());
            url = rest.to_owned();
        }
        check_letters(netloc.as_deref().unwrap_or_default())?;
        Ok(Self {
            scheme,
            netloc,
            path: url,
            query,
            fragment,
        })
    }

    fn text(self) -> String {
        let mut url = self.path;
        if let Some(netloc) = &self.netloc {
            let slash = if url.is_empty() || url.starts_with('/') {
                ""
            } else {
                "/"
            };
            url = format!("//{netloc}{slash}{url}");
        } else if url.starts_with("//") {
            url = format!("//{url}");
        }
        if let Some(scheme) = self.scheme.filter(|scheme| !scheme.is_empty()) {
            url = format!("{scheme}:{url}");
        }
        if let Some(query) = self.query {
            url = format!("{url}?{query}");
        }
        if let Some(fragment) = self.fragment {
            url = format!("{url}#{fragment}");
        }
        url
    }
}

fn check_letters(netloc: &str) -> Result<()> {
    if netloc.is_ascii() {
        return Ok(());
    }
    let plain = netloc.replace(['@', ':', '#', '?'], "");
    let normal: String = plain.nfkc().collect();
    if plain != normal && normal.contains(['/', '?', '#', '@', ':']) {
        return Err(value_error(format!(
            "netloc '{netloc}' contains invalid characters under NFKC normalization"
        )));
    }
    Ok(())
}

fn check_brackets(netloc: &str) -> Result<()> {
    let place = netloc.rsplit('@').next().unwrap_or_default();
    let host = match place.split_once('[') {
        Some((before, rest)) => {
            let (host, port) = rest.split_once(']').unwrap_or((rest, ""));
            if !before.is_empty() || !port.is_empty() && !port.starts_with(':') {
                return Err(value_error("Invalid IPv6 URL"));
            }
            host
        }
        None => place.split(':').next().unwrap_or_default(),
    };
    if let Some(rest) = host.strip_prefix('v') {
        let is_good = rest.split_once('.').is_some_and(|(number, rest)| {
            !number.is_empty()
                && !rest.is_empty()
                && number.chars().all(|digit| digit.is_ascii_hexdigit())
        });
        return if is_good {
            Ok(())
        } else {
            Err(value_error("IPvFuture address is invalid"))
        };
    }
    if host.parse::<std::net::Ipv4Addr>().is_ok() {
        return Err(value_error("An IPv4 address cannot be in brackets"));
    }
    let (address, scope) = host
        .split_once('%')
        .map_or((host, None), |(host, scope)| (host, Some(scope)));
    if address.parse::<Ipv6Addr>().is_err()
        || scope.is_some_and(|scope| scope.is_empty() || scope.contains('%'))
    {
        let shown = Val::from(host).repr();
        return Err(value_error(format!(
            "{shown} does not appear to be an IPv4 or IPv6 address"
        )));
    }
    Ok(())
}

const SPLIT: &[&str] = &["scheme", "netloc", "path", "query", "fragment"];
const PARSE: &[&str] = &["scheme", "netloc", "path", "params", "query", "fragment"];

/// The name of the host and the port, still as texts.
fn host_and_port(netloc: &str) -> (Option<&str>, Option<&str>) {
    let place = netloc.rsplit_once('@').map_or(netloc, |(_, place)| place);
    let (host, port) = match place.split_once('[') {
        Some((_, rest)) => {
            let (host, port) = rest.split_once(']').unwrap_or((rest, ""));
            (host, port.split_once(':').map_or("", |(_, port)| port))
        }
        None => place.split_once(':').unwrap_or((place, "")),
    };
    let some = |text: &'_ str| !text.is_empty();
    (
        Some(host).filter(|text| some(text)),
        Some(port).filter(|text| some(text)),
    )
}

/// `parts.port`.
fn port(netloc: &str) -> Result<Option<u16>> {
    let Some(port) = host_and_port(netloc).1 else {
        return Ok(None);
    };
    if !port.chars().all(|digit| digit.is_ascii_digit()) {
        let shown = Val::from(port).repr();
        return Err(value_error(format!(
            "Port could not be cast to integer value as {shown}"
        )));
    }
    port.parse()
        .map(Some)
        .map_err(|_| value_error("Port out of range 0-65535"))
}

/// The fields that come from the name of the host.
fn more(parts: &Record, name: &str) -> Option<Val> {
    let netloc = parts.text("netloc");
    let person = netloc.rsplit_once('@').map(|(person, _)| person);
    Some(match name {
        "hostname" => {
            let host = host_and_port(&netloc).0;
            let host = host.map(|host| match host.split_once('%') {
                Some((host, scope)) => format!("{}%{scope}", host.to_lowercase()),
                None => host.to_lowercase(),
            });
            host.into()
        }
        "username" => person
            .map(|person| person.split(':').next().unwrap_or_default())
            .into(),
        "password" => person
            .and_then(|person| person.split_once(':'))
            .map(|(_, password)| password)
            .into(),
        _ => return None,
    })
}

fn port_of(parts: &Val, _: &World) -> Result {
    let parts = parts
        .as_object::<Record>()
        .ok_or_else(|| type_error("no address"))?;
    port(&parts.text("netloc")).map(Val::from)
}

fn split(args: &Args) -> Result<Parts> {
    let url = args.given(0, "url").and_then(|url| match url {
        Val::Bytes(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
        Val::None => Some(String::new()),
        url => text_of(url),
    });
    let url = url.ok_or_else(|| type_error("the address must be a text"))?;
    let scheme = args.maybe_text(1, "scheme").unwrap_or_default();
    Parts::of(&url, Some(&scheme), args.flag(2, "allow_fragments", true))
}

fn urlsplit(args: &Args) -> Result<Val> {
    let parts = split(args)?;
    let parts = [
        parts.scheme,
        parts.netloc,
        Some(parts.path),
        parts.query,
        parts.fragment,
    ];
    let parts = parts.map(|part| part.unwrap_or_default().into());
    Ok(Val::object(
        Record::new("urllib.parse:SplitResult", SPLIT, parts.to_vec()).with(more),
    ))
}

fn urlparse(args: &Args) -> Result<Val> {
    let parts = split(args)?;
    let mut path = parts.path;
    let mut params = None;
    if USES_PARAMS.contains(&parts.scheme.as_deref().unwrap_or_default()) {
        let last = path.rfind('/').unwrap_or_default();
        if let Some(place) = path[last..].find(';') {
            params = Some(path[last + place + 1..].to_owned());
            path.truncate(last + place);
        }
    }
    let parts = [
        parts.scheme,
        parts.netloc,
        Some(path),
        params,
        parts.query,
        parts.fragment,
    ];
    let parts = parts.map(|part| part.unwrap_or_default().into());
    Ok(Val::object(
        Record::new("urllib.parse:ParseResult", PARSE, parts.to_vec()).with(more),
    ))
}

/// `urlunsplit` for five parts, and `urlunparse` for six.
fn together(items: &[Val]) -> Result<String> {
    let texts: Vec<_> = items
        .iter()
        .map(|item| text_of(item).unwrap_or_default())
        .collect();
    let (scheme, netloc, mut path, query, fragment) = match texts.as_slice() {
        [scheme, netloc, path, query, fragment] => (scheme, netloc, path.clone(), query, fragment),
        [scheme, netloc, path, params, query, fragment] => {
            let path = if params.is_empty() {
                path.clone()
            } else {
                format!("{path};{params}")
            };
            (scheme, netloc, path, query, fragment)
        }
        other => {
            let count = other.len();
            return Err(value_error(format!(
                "not enough values to unpack (expected 6, got {count})"
            )));
        }
    };
    let some = |text: &String| (!text.is_empty()).then(|| text.clone());
    let is_known = !scheme.is_empty() && USES_NETLOC.contains(&scheme.as_str());
    let has_place = !netloc.is_empty() || is_known && (path.is_empty() || path.starts_with('/'));
    Ok(Parts {
        scheme: some(scheme),
        netloc: has_place.then(|| netloc.clone()),
        path: std::mem::take(&mut path),
        query: some(query),
        fragment: some(fragment),
    }
    .text())
}

async fn unsplit(args: Args, world: &World) -> Result<String> {
    let parts = args.need(0, "components")?;
    let items = match items_of(parts) {
        Some(items) => items,
        None => world.items(parts).await?,
    };
    together(&items)
}

/// `urljoin(base, url)`.
fn urljoin(args: &Args) -> Result<String> {
    let (base, url) = (args.maybe_text(0, "base"), args.maybe_text(1, "url"));
    let (base, url) = (base.unwrap_or_default(), url.unwrap_or_default());
    if base.is_empty() || url.is_empty() {
        return Ok(base + &url);
    }
    let allow = args.flag(2, "allow_fragments", true);
    let old = Parts::of(&base, None, allow)?;
    let mut new = Parts::of(&url, None, allow)?;
    new.scheme = new.scheme.or_else(|| old.scheme.clone());
    let scheme = new.scheme.clone().unwrap_or_default();
    if new.scheme != old.scheme || !scheme.is_empty() && !USES_RELATIVE.contains(&scheme.as_str()) {
        return Ok(url);
    }
    if USES_NETLOC.contains(&scheme.as_str()) {
        if new.netloc.as_ref().is_some_and(|netloc| !netloc.is_empty()) {
            return Ok(new.text());
        }
        new.netloc = old.netloc;
    }
    if new.path.is_empty() {
        new.path = old.path;
        if new.query.is_none() {
            new.query = old.query;
            new.fragment = new.fragment.or(old.fragment);
        }
        return Ok(new.text());
    }
    let mut parts: Vec<&str> = Vec::new();
    if !new.path.starts_with('/') {
        parts = old.path.split('/').collect();
        if parts.last().is_some_and(|last| !last.is_empty()) {
            parts.pop();
        }
    }
    let is_absolute = new.path.starts_with('/');
    parts.extend(new.path.split('/'));
    let last = parts.len() - 1;
    let mut place = 0;
    if !is_absolute {
        parts.retain(|part| {
            let is_kept = place == 0 || place == last || !part.is_empty();
            place += 1;
            is_kept
        });
    }
    let mut done = Vec::new();
    for part in &parts {
        match *part {
            ".." => drop(done.pop()),
            "." => {}
            part => done.push(part),
        }
    }
    if parts.last().is_some_and(|last| [".", ".."].contains(last)) {
        done.push("");
    }
    let path = done.join("/");
    new.path = if path.is_empty() {
        "/".to_owned()
    } else {
        path
    };
    Ok(new.text())
}

/// The bytes with `%20` and the like for all that is not a letter, a digit, or in `safe`.
pub(crate) fn quote(bytes: &[u8], safe: &str) -> String {
    const QUOTED: &AsciiSet = &NON_ALPHANUMERIC
        .remove(b'_')
        .remove(b'.')
        .remove(b'-')
        .remove(b'~');
    let is_safe = |letter: &u8| letter.is_ascii() && safe.as_bytes().contains(letter);
    let parts = bytes.chunk_by(|a, b| is_safe(a) == is_safe(b));
    let parts = parts.map(|part| match part {
        [first, ..] if is_safe(first) => String::from_utf8_lossy(part),
        part => percent_encode(part, QUOTED).into(),
    });
    parts.collect()
}

/// The bytes of a text or of bytes.
fn bytes_of(value: &Val, args: &Args, first: usize) -> Result<Vec<u8>> {
    if let Val::Bytes(bytes) = value {
        return Ok(bytes.to_vec());
    }
    let text = text_of(value).ok_or_else(|| type_error("quote_from_bytes() expected bytes"))?;
    let codec = Codec::named(
        args.maybe_text(first, "encoding")
            .as_deref()
            .unwrap_or("utf-8"),
    )?;
    let errors = args.maybe_text(first + 1, "errors");
    let bytes = codec.encode(&text, errors.as_deref().unwrap_or("strict"));
    bytes.map(Cow::into_owned)
}

fn quoted(args: &Args) -> Result<String> {
    let safe = args.maybe_text(1, "safe").unwrap_or_else(|| "/".to_owned());
    Ok(quote(
        &bytes_of(args.given(0, "string").unwrap_or(&Val::None), args, 2)?,
        &safe,
    ))
}

/// `quote_plus`: a space becomes `+`.
fn plus(bytes: &[u8], safe: &str) -> String {
    let parts: Vec<_> = bytes
        .split(|byte| *byte == b' ')
        .map(|part| quote(part, safe))
        .collect();
    parts.join("+")
}

fn unquote(text: &str, codec: Codec, errors: &str) -> Result<String> {
    // Only the parts of ASCII are decoded, so a letter outside of ASCII ends a broken sequence.
    let (mut done, mut part) = (String::new(), String::new());
    for letter in text.chars().map(Some).chain([None]) {
        match letter {
            Some(letter) if letter.is_ascii() => part.push(letter),
            letter => {
                let bytes: Cow<'_, [u8]> = percent_decode(part.as_bytes()).into();
                let text = codec.decode(&bytes, errors)?;
                done += &text;
                part.clear();
                done.extend(letter);
            }
        }
    }
    Ok(done)
}

fn unquoted(args: &Args, spaces: bool) -> Result<String> {
    let codec = Codec::named(args.maybe_text(1, "encoding").as_deref().unwrap_or("utf-8"))?;
    let errors = args
        .maybe_text(2, "errors")
        .unwrap_or_else(|| "replace".to_owned());
    match args.given(0, "string").unwrap_or(&Val::None) {
        Val::Bytes(bytes) => codec.decode(&Cow::from(percent_decode(bytes)), &errors),
        value => {
            let text = text_of(value).ok_or_else(|| {
                let class = crate::arguments::class_name(value);
                type_error(format!(
                    "argument of type '{class}' is not a container or iterable"
                ))
            })?;
            let text = if spaces { text.replace('+', " ") } else { text };
            unquote(&text, codec, &errors)
        }
    }
}

/// `parse_qsl(text)`: names and values.
fn pairs(args: &Args) -> Result<Vec<(String, String)>> {
    let text = match args.given(0, "qs").unwrap_or(&Val::None) {
        Val::Bytes(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        value => text_of(value).unwrap_or_default(),
    };
    let keeps_blank = args.flag(1, "keep_blank_values", false);
    let is_strict = args.flag(2, "strict_parsing", false);
    let codec = Codec::named(args.maybe_text(3, "encoding").as_deref().unwrap_or("utf-8"))?;
    let errors = args
        .maybe_text(4, "errors")
        .unwrap_or_else(|| "replace".to_owned());
    let most = args
        .whole(5, "max_num_fields")?
        .and_then(|most| usize::try_from(most).ok());
    let separator = args
        .maybe_text(6, "separator")
        .unwrap_or_else(|| "&".to_owned());
    if separator.is_empty() {
        return Err(value_error("Separator must be of type string or bytes."));
    }
    if text.is_empty() {
        return Ok(Vec::new());
    }
    if most.is_some_and(|most| 1 + text.matches(&separator).count() > most) {
        return Err(value_error("Max number of fields exceeded"));
    }
    let mut all = Vec::new();
    for part in text.split(&separator) {
        if part.is_empty() && !is_strict {
            continue;
        }
        let (name, value) = match part.split_once('=') {
            Some(pair) => pair,
            None if is_strict => {
                let shown = Val::from(part).repr();
                return Err(value_error(format!("bad query field: {shown}")));
            }
            None => (part, ""),
        };
        if value.is_empty() && !keeps_blank {
            continue;
        }
        let read = |text: &str| unquote(&text.replace('+', " "), codec, &errors);
        all.push((read(name)?, read(value)?));
    }
    Ok(all)
}

fn parse_qs(args: &Args) -> Result<Val> {
    let all = ferrmes_objects::Dict::default();
    for (name, value) in pairs(args)? {
        let known = all.get(&name);
        match known {
            Some(Val::List(values)) => values.items().push(value.into()),
            _ => all.put(name, [value].into_iter().collect::<Val>()),
        }
    }
    Ok(Val::Dict(Arc::new(all)))
}

/// `urlencode(query, doseq, safe, encoding, errors, quote_via)`.
async fn urlencode(args: Args, world: &World) -> Result<String> {
    let query = args.need(0, "query")?;
    let each = args.flag(1, "doseq", false);
    let safe = args.maybe_text(2, "safe").unwrap_or_default();
    let via = args.get(5, "quote_via").cloned();
    let fields: Vec<(Val, Val)> = match query {
        Val::Dict(dict) => {
            let items = dict.items().clone();
            items
                .into_iter()
                .map(|(key, value)| (key.0, value))
                .collect()
        }
        query => {
            let mut fields = Vec::new();
            for pair in world.items(query).await? {
                let pair = world.items(&pair).await?;
                let [name, value] = <[Val; 2]>::try_from(pair).map_err(|pair| {
                    let count = pair.len();
                    let what = if count < 2 { "not enough" } else { "too many" };
                    value_error(format!("{what} values to unpack (expected 2, got {count})"))
                })?;
                fields.push((name, value));
            }
            fields
        }
    };
    let quote = async |value: &Val| -> Result<String> {
        let bytes = match value {
            Val::Bytes(bytes) => bytes.to_vec(),
            Val::Text(_) => bytes_of(value, &args, 3)?,
            value => value.to_text().into_bytes(),
        };
        let Some(via) = &via else {
            return Ok(plus(&bytes, &safe));
        };
        let value = match value {
            Val::Bytes(_) => value.clone(),
            value => value.to_text().into(),
        };
        let given = Args::new([value, safe.as_str().into()]);
        Ok(world.run(via, given).await?.to_text())
    };
    let mut parts = Vec::new();
    for (name, value) in &fields {
        let name = quote(name).await?;
        let values = match value {
            Val::List(_) | Val::Tuple(_) | Val::Set(_) if each => world.items(value).await?,
            value => vec![value.clone()],
        };
        for value in values {
            parts.push(format!("{name}={}", quote(&value).await?));
        }
    }
    Ok(parts.join("&"))
}

fn whole_text(args: &Args) -> Result<String> {
    let parts: Arc<Record> = args.me()?;
    together(parts.items())
}

fn made(class: &'static str, names: &'static [&'static str], args: &Args) -> Result<Val> {
    let mut items = args.items.clone();
    for name in names.iter().skip(items.len()) {
        items.push(args.need(usize::MAX, name)?.clone());
    }
    Ok(Val::object(Record::new(class, names, items).with(more)))
}

pub(crate) static NAMES: Names = &[
    ("urllib.parse:urlsplit", quick!(urlsplit)),
    ("urllib.parse:urlparse", quick!(urlparse)),
    ("urllib.parse:urlunsplit", calls!(unsplit)),
    ("urllib.parse:urlunparse", calls!(unsplit)),
    ("urllib.parse:urljoin", quick!(urljoin)),
    (
        "urllib.parse:urldefrag",
        quick!(|args: &Args| {
            let mut parts = Parts::of(args.text(0, "url")?, None, true)?;
            let fragment = parts.fragment.take().unwrap_or_default();
            let items = vec![parts.text().into(), fragment.into()];
            Ok(Val::object(Record::new(
                "urllib.parse:DefragResult",
                &["url", "fragment"],
                items,
            )))
        }),
    ),
    ("urllib.parse:quote", quick!(quoted)),
    (
        "urllib.parse:quote_plus",
        quick!(|args: &Args| {
            let safe = args.maybe_text(1, "safe").unwrap_or_default();
            Ok(plus(
                &bytes_of(args.given(0, "string").unwrap_or(&Val::None), args, 2)?,
                &safe,
            ))
        }),
    ),
    (
        "urllib.parse:unquote",
        quick!(|args: &Args| unquoted(args, false)),
    ),
    (
        "urllib.parse:unquote_plus",
        quick!(|args: &Args| unquoted(args, true)),
    ),
    (
        "urllib.parse:unquote_to_bytes",
        quick!(|args: &Args| {
            let value = args.need(0, "string")?;
            Ok(percent_decode(&bytes_of(value, &Args::default(), 1)?).collect::<Vec<u8>>())
        }),
    ),
    ("urllib.parse:parse_qs", quick!(parse_qs)),
    (
        "urllib.parse:parse_qsl",
        quick!(|args: &Args| {
            let all = pairs(args)?.into_iter();
            let all = all.map(|(name, value)| Val::tuple([name.into(), value.into()]));
            Ok(all.collect::<Val>())
        }),
    ),
    ("urllib.parse:urlencode", calls!(urlencode)),
    (
        "urllib.parse:SplitResult",
        class!(
            &["builtins:tuple"],
            quickly!(|args: &Args| made("urllib.parse:SplitResult", SPLIT, args))
        ),
    ),
    (
        "urllib.parse:ParseResult",
        class!(
            &["builtins:tuple"],
            quickly!(|args: &Args| made("urllib.parse:ParseResult", PARSE, args))
        ),
    ),
    ("urllib.parse:SplitResult.port", Native::Field(port_of)),
    ("urllib.parse:ParseResult.port", Native::Field(port_of)),
    ("urllib.parse:SplitResult.geturl", quick!(whole_text)),
    ("urllib.parse:ParseResult.geturl", quick!(whole_text)),
    (
        "urllib.parse:uses_netloc",
        value!(USES_NETLOC.iter().copied().collect::<Val>()),
    ),
    (
        "urllib.parse:uses_relative",
        value!(USES_RELATIVE.iter().copied().collect::<Val>()),
    ),
];
