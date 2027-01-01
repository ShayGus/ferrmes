//! Connector media is referenced by URL. A bearer is attached only to a
//! re-host on the authenticated origin and under the same connector base path.
//! Port of Hermes v1.0.8 `gateway/relay/media.py` (MIT, see `hermes/relay_LICENSE`).

use axum::body::Bytes;
use encoding_rs::{Encoding, UTF_8};
use percent_encoding::percent_decode_str;
use std::{
    collections::HashSet,
    io::Write as _,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::Duration,
};
use tokio::{task::spawn_blocking, time::sleep};
use tracing::{info, warn};

use super::{
    RelaySettings,
    auth::Credentials,
    event::clean_filename,
    http::{Api, Body, MEDIA_LIMIT, Origin, Reply, Request, loopback, media_base},
    settings::{nonempty, text},
};
use crate::{
    Attachment, MessageEvent,
    python::{latin1_error, mime, strip},
    url::SplitUrl,
};

const LOG: &str = "gateway.relay.media";
const MISSING: &str = "[The user sent an attachment (file) that could not be retrieved.]";

pub(super) struct Media {
    base: String,
    credentials: Credentials,
    warned: Mutex<HashSet<Origin>>,
}

pub(super) fn is_rehost(base: &str, url: &str) -> bool {
    let (Ok(base), Ok(parsed)) = (SplitUrl::new(base), SplitUrl::new(url)) else {
        return false;
    };
    let Some(origin) = Origin::of(&parsed) else {
        return false;
    };
    if parsed.authority.contains(['@', '\\']) || Some(origin) != Origin::of(&base) {
        return false;
    }
    if parsed.scheme == "http"
        && !parsed
            .host()
            .is_some_and(|host| host == "localhost." || loopback(&host))
    {
        return false;
    }
    if percent_decode_str(&parsed.path)
        .decode_utf8_lossy()
        .split(['/', '\\'])
        .any(|part| part == "..")
    {
        return false;
    }
    parsed
        .path
        .starts_with(&format!("{}/relay/media/", base.path.trim_end_matches('/')))
}

async fn read_attachment(path: &Path) -> Result<Bytes, String> {
    use tokio::io::AsyncReadExt as _;
    let unreadable = |_: std::io::Error| {
        warn!(target:LOG,"relay media upload: cannot read {}",path.display());
        "attachment file is unreadable".to_owned()
    };
    let invalid = |len: u64| {
        warn!(target:LOG,"relay media upload: {} size {len} outside (0, {MEDIA_LIMIT}]",path.display());
        format!("attachment size {len} outside (0, {MEDIA_LIMIT}]")
    };
    let file = tokio::fs::File::open(path).await.map_err(unreadable)?;
    let len = file.metadata().await.map_err(unreadable)?.len();
    if len > MEDIA_LIMIT as u64 {
        return Err(invalid(len));
    }
    let mut bytes = Vec::new();
    file.take(MEDIA_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .await
        .map_err(unreadable)?;
    if bytes.is_empty() || bytes.len() > MEDIA_LIMIT {
        return Err(invalid(bytes.len() as u64));
    }
    Ok(Bytes::from(bytes))
}

impl Media {
    pub fn new(settings: &RelaySettings) -> Option<Self> {
        Some(Self {
            base: media_base(&settings.url()?).ok()?,
            credentials: settings.credentials()?,
            warned: Mutex::default(),
        })
    }

    fn warn_foreign(&self, url: &str) {
        let (Ok(parsed), Ok(base)) = (SplitUrl::new(url), SplitUrl::new(&self.base)) else {
            return;
        };
        let Some(origin) = Origin::of(&parsed) else {
            return;
        };
        if !parsed.path.contains("/relay/media/") || Origin::of(&base).as_ref() == Some(&origin) {
            return;
        }
        if self
            .warned
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(origin)
        {
            warn!(target:LOG,"relay media: {}://{} serves a /relay/media/ path but is not on the relay origin {}, so it is fetched without the gateway bearer; if it is the connector, its PUBLIC_BASE_URL must share GATEWAY_RELAY_URL's origin",parsed.scheme,parsed.authority,self.base);
        }
    }

    pub(super) async fn download(
        &self,
        settings: &RelaySettings,
        url: &str,
        suggested: Option<&str>,
    ) -> Option<(PathBuf, Option<String>)> {
        let bearer = if is_rehost(&self.base, url) {
            Some(self.credentials.upgrade_token())
        } else {
            self.warn_foreign(url);
            None
        };
        let response = Request {
            url,
            bearer: bearer.as_deref(),
            body: Body::Get,
            api: Api::Media,
        }
        .send(settings)
        .await;
        let reply = match response {
            Ok(reply) if reply.success() && !reply.data.is_empty() => reply,
            Ok(reply) if reply.success() => return None,
            Ok(reply) => {
                let status = reply.status;
                let reason = reqwest::StatusCode::from_u16(status)
                    .ok()
                    .and_then(|s| s.canonical_reason())
                    .unwrap_or("Unknown");
                warn!(target:LOG,"relay media download failed for {url}: HTTP Error {status}: {reason}");
                return None;
            }
            Err(error)
                if matches!(
                    error.as_str(),
                    "relay media download too large" | "relay media download incomplete"
                ) =>
            {
                warn!(target:LOG,"{error}: {url}");
                return None;
            }
            Err(error) => {
                warn!(target:LOG,"relay media download failed for {url}: {error}");
                return None;
            }
        };
        let name = suggested
            .and_then(|name| nonempty(&clean_filename(name)))
            .or_else(|| disposition(reply.header("content-disposition")?));
        let types = match mime::types().await {
            Ok(types) => types,
            Err(error) => {
                warn!(target:LOG,"relay media download failed for {url}: {error}");
                return None;
            }
        };
        let ext = extension(name.as_deref(), reply.header("content-type"), types);
        let folder = settings.variable("TMPDIR").map(PathBuf::from);
        let result = spawn_blocking(move || {
            let mut builder = tempfile::Builder::new();
            builder.prefix("relay_media_").suffix(&ext);
            let mut file = match folder {
                Some(dir) if dir.is_dir() => builder.tempfile_in(dir)?,
                _ => builder.tempfile()?,
            };
            file.write_all(&reply.data)?;
            let (_, path) = file.keep()?;
            Ok::<_, std::io::Error>(path)
        })
        .await;
        match result {
            Ok(Ok(path)) => Some((path, name)),
            Ok(Err(error)) => {
                warn!(target:LOG,"relay media download failed for {url}: {error}");
                None
            }
            Err(error) => {
                warn!(target:LOG,"relay media download failed for {url}: {error}");
                None
            }
        }
    }

    pub async fn upload(
        &self,
        settings: &RelaySettings,
        path: &str,
        filename: Option<&str>,
    ) -> Result<String, String> {
        let path = Path::new(path);
        let data = read_attachment(path).await?;
        let name = filename
            .filter(|s| !s.is_empty())
            .or_else(|| path.file_name()?.to_str())
            .unwrap_or_default();
        let types = mime::types().await.map_err(|error| error.to_string())?;
        let guessed = types.guess(name, mime::Scope::Strict);
        let mime = guessed.as_deref().unwrap_or(mime::BINARY);
        let name = crate::text::first_characters(name, 255);
        let url = format!("{}/relay/media", self.base);
        let delays = [2, 5];
        let attempts = delays.len() + 1;
        let accepted = |reply: &Reply| match reply.json() {
            Ok(payload) => match text(&payload["id"]) {
                id if id.is_empty() => Err("connector answered without a media id".to_owned()),
                id => Ok(format!("{url}/{id}")),
            },
            Err(error) => Err(format!("unreadable connector response: {error}")),
        };
        if let Some(error) = latin1_error(name) {
            let reason = format!("unreadable connector response: {error}");
            warn!(target:LOG,"relay media upload of {name} failed (attempt 1/{attempts}): {reason}");
            return Err(reason);
        }
        let mut retries = delays.iter();
        loop {
            let bearer = self.credentials.upgrade_token();
            let body = Body::Upload {
                data: data.clone(),
                name,
                mime,
            };
            let request = Request {
                url: &url,
                bearer: Some(&bearer),
                body,
                api: Api::Media,
            };
            let attempt = attempts - retries.len();
            let (reason, retry) = match request.send(settings).await {
                Ok(reply) if reply.success() => match accepted(&reply) {
                    Ok(reference) => {
                        if attempt > 1 {
                            info!(target:LOG,"relay media upload of {name} succeeded on attempt {attempt}");
                        }
                        return Ok(reference);
                    }
                    Err(reason) => (reason, false),
                },
                Ok(reply) => (
                    reply.description(&[&bearer, &self.credentials.secret]),
                    matches!(reply.status, 403 | 408 | 429 | 500 | 502..=504),
                ),
                Err(error) => (format!("transport error: {error}"), true),
            };
            let Some(&seconds) = retries.next().filter(|_| retry) else {
                warn!(target:LOG,"relay media upload of {name} failed (attempt {attempt}/{attempts}): {reason}");
                return Err(reason);
            };
            warn!(target:LOG,"relay media upload of {name} failed (attempt {attempt}/{attempts}): {reason}; retrying in {seconds}s");
            sleep(Duration::from_secs(seconds)).await;
        }
    }
}

pub(super) async fn localize(
    settings: &RelaySettings,
    media: Option<&Media>,
    event: &mut MessageEvent,
) {
    if event.attachments.is_empty() {
        return;
    }
    let mut retained = Vec::new();
    let flags = std::mem::take(&mut event.media_text_inlined);
    for (i, file) in std::mem::take(&mut event.attachments)
        .into_iter()
        .enumerate()
    {
        if let Some(file) = localized(settings, media, file).await {
            retained.push(file);
            if !flags.is_empty() {
                event
                    .media_text_inlined
                    .push(flags.get(i).copied().flatten());
            }
        } else {
            if !event.text.is_empty() {
                event.text.push('\n');
            }
            event.text.push_str(MISSING);
        }
    }
    event.attachments = retained;
}

async fn localized(
    settings: &RelaySettings,
    media: Option<&Media>,
    mut file: Attachment,
) -> Option<Attachment> {
    let url = file.path.to_str().filter(|s| !s.is_empty())?;
    if let Some(client) = media {
        if let Some((path, name)) = client
            .download(settings, url, file.original_name.as_deref())
            .await
        {
            file.path = path;
            file.original_name = name;
        } else if is_rehost(&client.base, url) {
            return None;
        }
    } else if url.contains("/relay/media/") {
        return None;
    }
    Some(file)
}

fn extension(name: Option<&str>, mime: Option<&str>, types: &mime::Registry) -> String {
    if let Some(name) = name
        && let Some((base, ext)) = name.rsplit_once('.')
        && !base.trim_start_matches('.').is_empty()
        && !ext.is_empty()
        && ext.len() <= 15
        && ext.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return format!(".{ext}");
    }
    let mime = mime
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default();
    types.extension(mime).to_owned()
}

pub(super) fn disposition(header: &str) -> Option<String> {
    let (mut quoted, mut escaped) = (false, false);
    let parameters = header
        .split(|ch| {
            if ch == '"' && !escaped {
                quoted = !quoted;
            }
            escaped = ch == '\\' && !escaped;
            !quoted && ch == ';'
        })
        .skip(1);
    let mut plain = None;
    let mut segments = Vec::new();
    for (key, value) in parameters.filter_map(|item| item.split_once('=')) {
        let key = strip(key).to_ascii_lowercase();
        let value = strip(value);
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(value)
            .replace("\\\\", "\\")
            .replace("\\\"", "\"");
        if key == "filename" && plain.is_none() {
            plain = nonempty(&value);
        }
        if let Some(suffix) = key.strip_prefix("filename*") {
            let encoded = suffix.is_empty() || suffix.ends_with('*');
            let index = if suffix.is_empty() {
                0
            } else if let Ok(n) = suffix.trim_end_matches('*').parse::<usize>() {
                n
            } else {
                continue;
            };
            segments.push((index, encoded, value));
        }
    }
    segments.sort_by_key(|item| item.0);
    let mut encoding = UTF_8;
    let mut data = Vec::new();
    for (index, encoded, segment) in &segments {
        let mut value = segment.as_str();
        if *encoded {
            if *index == 0
                && let Some((charset, rest)) = value.split_once('\'')
                && let Some((_, text)) = rest.split_once('\'')
            {
                encoding = Encoding::for_label(charset.as_bytes()).unwrap_or(UTF_8);
                value = text;
            }
            data.extend(percent_decode_str(value));
        } else {
            data.extend_from_slice(value.as_bytes());
        }
    }
    let decoded = encoding.decode(&data).0;
    let result = if decoded.is_empty() {
        plain?
    } else {
        decoded.into_owned()
    };
    nonempty(&clean_filename(&result))
}
