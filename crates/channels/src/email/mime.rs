//! Wire form of a Python compat32 `MIMEMultipart`. In particular, text uses
//! `MIMEText(..., "plain", "utf-8")` even when it contains only ASCII.

use std::{io, path::Path};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::Local;
use tokio::fs;
use tracing::warn;
use uuid::Uuid;

use super::{LOG, Thread, transport::bytes_repr};
use crate::{
    Recipient, SendError,
    python::{os_error, str_repr},
};

const LINE: usize = 78;
const PLAIN: &str = "Content-Type: text/plain; charset=\"utf-8\"\r\nMIME-Version: 1.0\r\nContent-Transfer-Encoding: base64\r\n";
const FILE: &str = "Content-Type: application/octet-stream\r\nMIME-Version: 1.0\r\nContent-Transfer-Encoding: base64\r\n";

fn quoted_printable(bytes: &[u8]) -> String {
    let mut result = String::new();
    for &byte in bytes {
        match byte {
            b' ' => result.push('_'),
            b'!' | b'*' | b'+' | b'-' | b'/' | b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' => {
                result.push(char::from(byte));
            }
            _ => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                result.push('=');
                result.push(char::from(HEX[usize::from(byte >> 4)]));
                result.push(char::from(HEX[usize::from(byte & 15)]));
            }
        }
    }
    result
}

fn words(value: &str, first: usize) -> String {
    let use_base64 = value.len().div_ceil(3) * 4 < quoted_printable(value.as_bytes()).len();
    let encode = |text: &str| {
        if use_base64 {
            format!("=?utf-8?b?{}?=", STANDARD.encode(text))
        } else {
            format!("=?utf-8?q?{}?=", quoted_printable(text.as_bytes()))
        }
    };
    let mut result = String::new();
    let (mut start, mut limit) = (0, first);
    for (end, ch) in value.char_indices() {
        if encode(&value[start..end + ch.len_utf8()]).len() > limit {
            result += &encode(&value[start..end]);
            result += "\r\n ";
            start = end;
            limit = LINE - 1;
        }
    }
    result += &encode(&value[start..]);
    result
}

fn fold_ascii(value: &str, mut limit: usize) -> String {
    let mut line = value;
    let mut result = String::new();
    while line.len() > limit {
        let take = &line[..=limit];
        let split = [';', ',', ' ', '\t'].iter().find_map(|&separator| {
            take.char_indices().rev().find_map(|(i, c)| {
                let split = i > 0
                    && matches!(c, ' ' | '\t')
                    && (c == separator || take[..i].ends_with(separator));
                split.then_some(i)
            })
        });
        if let Some(split) = split {
            result += &line[..split];
            result += "\r\n";
            line = &line[split..];
        } else if result.is_empty() {
            result += "\r\n ";
        } else if let Some(next) = line[1..].find([' ', '\t']) {
            result += &line[..=next];
            result += "\r\n";
            line = &line[next + 1..];
        } else {
            break;
        }
        limit = LINE;
    }
    result += line;
    result
}

fn header(target: &mut String, key: &str, value: &str) -> Result<(), SendError> {
    let mut lines = value.replace("\r\n", "\n").replace('\r', "\n");
    if lines.contains('\n') {
        for continuation in lines.split('\n').skip(1) {
            if !continuation.starts_with([' ', '\t']) {
                if continuation.contains(':') {
                    return Err(SendError::new(format!(
                        "header value appears to contain an embedded header: {}",
                        str_repr(&lines)
                    )));
                }
                let raw = format!("{key}: {}\r\n", lines.replace('\n', "\r\n"));
                return Err(SendError::new(format!(
                    "folded header contains newline: {}",
                    bytes_repr(raw.as_bytes())
                )));
            }
        }
        lines = lines.replace('\n', "\r\n");
    }
    let first = LINE - key.len() - 2;
    let folded = if !lines.is_ascii() {
        words(&lines, first)
    } else if lines.len() > first && !lines.contains('\n') {
        fold_ascii(&lines, first)
    } else {
        lines
    };
    *target += key;
    *target += ": ";
    *target += &folded;
    *target += "\r\n";
    Ok(())
}

fn encode(target: &mut String, data: &[u8]) {
    // 57 bytes encode as 76 base64 characters. The part separator adds a
    // further CRLF, including when the payload was the empty string.
    for chunk in data.chunks(57) {
        STANDARD.encode_string(chunk, target);
        *target += "\r\n";
    }
}

fn date() -> String {
    Local::now().format("%a, %d %b %Y %H:%M:%S %z").to_string()
}

pub(super) fn standalone(
    from: &str,
    to: &str,
    subject: &str,
    text: &str,
) -> Result<String, SendError> {
    let mut result = PLAIN.to_owned();
    header(&mut result, "From", from)?;
    header(&mut result, "To", to)?;
    header(&mut result, "Subject", subject)?;
    header(&mut result, "Date", &date())?;
    result += "\r\n";
    encode(&mut result, text.as_bytes());
    Ok(result)
}

pub(super) struct Reply {
    pub id: String,
    pub subject: String,
    pub message: String,
}

pub(super) enum Include<'a> {
    Text,
    Document {
        path: &'a str,
        name: Option<&'a str>,
    },
    Images(&'a [String]),
}

fn file_error(error: &io::Error, path: &str) -> SendError {
    let detail = error
        .raw_os_error()
        .map_or_else(|| error.to_string(), os_error);
    SendError::new(format!("{detail}: {}", str_repr(path)))
}

fn delimiter(message: &mut String, boundary: &str, ending: &str) {
    *message += "--";
    *message += boundary;
    *message += ending;
}

async fn attach(
    message: &mut String,
    boundary: &str,
    path: &str,
    name: Option<&str>,
) -> Result<(), SendError> {
    let bytes = fs::read(path).await.map_err(|err| file_error(&err, path))?;
    let name = name
        .filter(|value| !value.is_empty())
        .or_else(|| Path::new(path).file_name()?.to_str())
        .unwrap_or_default();
    let mut header_fields = FILE.to_owned();
    header(
        &mut header_fields,
        "Content-Disposition",
        &format!("attachment; filename={name}"),
    )?;
    delimiter(message, boundary, "\r\n");
    *message += &header_fields;
    *message += "\r\n";
    encode(message, &bytes);
    *message += "\r\n";
    Ok(())
}

pub(super) async fn reply(
    from: &str,
    to: &Recipient,
    thread: Option<Thread>,
    text: &str,
    include: Include<'_>,
) -> Result<Reply, SendError> {
    let Thread {
        mut subject,
        id: previous,
    } = thread.unwrap_or_else(|| Thread {
        subject: "Hermes Agent".to_owned(),
        id: String::new(),
    });
    if !subject.starts_with("Re:") {
        subject.insert_str(0, "Re: ");
    }
    let domain = from
        .rsplit_once('@')
        .map(|(_, domain)| domain)
        .filter(|domain| !domain.is_empty())
        .unwrap_or("localhost");
    let id = format!(
        "<hermes-{}@{domain}>",
        &Uuid::new_v4().simple().to_string()[..12]
    );
    let boundary = format!("==============={:019}==", rand::random::<u64>() >> 1);
    let mut message =
        format!("Content-Type: multipart/mixed; boundary=\"{boundary}\"\r\nMIME-Version: 1.0\r\n");
    header(&mut message, "From", from)?;
    header(&mut message, "To", &to.chat_id)?;
    header(&mut message, "Subject", &subject)?;
    let parent = to
        .reply_to
        .as_deref()
        .filter(|id| !id.is_empty())
        .unwrap_or(&previous);
    if !parent.is_empty() {
        header(&mut message, "In-Reply-To", parent)?;
        header(&mut message, "References", parent)?;
    }
    header(&mut message, "Date", &date())?;
    header(&mut message, "Message-ID", &id)?;
    message += "\r\n";
    if !text.is_empty() || matches!(include, Include::Text) {
        delimiter(&mut message, &boundary, "\r\n");
        message += PLAIN;
        message += "\r\n";
        encode(&mut message, text.as_bytes());
        message += "\r\n";
    }
    match include {
        Include::Text => {}
        Include::Document { path, name } => attach(&mut message, &boundary, path, name).await?,
        Include::Images(paths) => {
            let mut count = 0;
            for path in paths {
                match attach(&mut message, &boundary, path, None).await {
                    Ok(()) => count += 1,
                    Err(error) => warn!(target: LOG, "[Email] Failed to attach {path}: {error}"),
                }
            }
            if count == 0 && text.is_empty() {
                delimiter(&mut message, &boundary, "\r\n\r\n");
            }
        }
    }
    delimiter(&mut message, &boundary, "--\r\n");
    Ok(Reply {
        id,
        subject,
        message,
    })
}
