//! Bounded diagnostics for untrusted replies. Strip caller-supplied credentials
//! before truncation, even when the connector echoes them inside a header.

use super::http::Reply;
use crate::python::{str_repr, strip};
use regex::Regex;
use std::sync::LazyLock;

/// The close frame as displayed by websockets 15.0.1 in a read error.
pub(super) fn close_frame(code: u16, reason: &str) -> String {
    let label = match code {
        1002 => "protocol error",
        1003 => "unsupported data",
        1007 => "invalid frame payload data",
        1008 => "policy violation",
        1009 => "message too big",
        1010 => "mandatory extension",
        1011 => "internal error",
        1012 => "service restart",
        1013 => "try again later",
        1014 => "bad gateway",
        3000..4000 => "registered",
        4000..5000 => "private use",
        _ => "unknown",
    };
    let space = if reason.is_empty() { "" } else { " " };
    format!("{code} ({label}){space}{reason}")
}

const HOPS: [&str; 4] = ["server", "via", "proxy-status", "x-squid-error"];
const PROXIES: [&str; 8] = [
    "squid",
    "envoy",
    "cloudflare",
    "zscaler",
    "bluecoat",
    "proxysg",
    "netskope",
    "forcepoint",
];

fn scrub(input: &str, secrets: &[&str]) -> String {
    let mut cleaned = input.to_owned();
    for secret in secrets.iter().filter(|secret| !secret.is_empty()) {
        cleaned = cleaned.replace(*secret, "***");
    }
    cleaned
}

pub(super) fn redact(input: &str, secrets: &[&str]) -> String {
    #[expect(
        clippy::expect_used,
        reason = "The constant redaction pattern is exercised on connector errors in tests"
    )]
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r#"(?i)(\bbearer\s+|(?:access[_-]?token|api[_-]?key|password|secret|client_secret|token)["']?\s*[:=]\s*["']?)([^\s"',;&}]+)"#
    ).expect("constant diagnostic credential pattern")
    });
    TOKEN
        .replace_all(&scrub(input, secrets), "$1***")
        .into_owned()
}

fn one_line(s: &str) -> String {
    s.split(crate::python::is_whitespace)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

impl Reply {
    pub(super) fn connector_reason(&self, secrets: &[&str]) -> String {
        let Ok(value) = self.json() else {
            return String::new();
        };
        redact(strip(value["error"].as_str().unwrap_or_default()), secrets)
    }

    pub(super) fn by_proxy(&self) -> bool {
        if HOPS[1..].iter().any(|key| self.header(key).is_some()) {
            return true;
        }
        let server = self.header("server").unwrap_or_default().to_lowercase();
        PROXIES.iter().any(|name| server.contains(name))
    }

    pub(super) fn description(&self, secrets: &[&str]) -> String {
        let mut parts = Vec::new();
        for key in HOPS {
            if let Some(value) = self.header(key) {
                let value = redact(&one_line(value), secrets)
                    .chars()
                    .take(120)
                    .collect::<String>();
                parts.push(format!("{key}={value}"));
            }
        }
        let text = scrub(&one_line(&String::from_utf8_lossy(&self.data)), secrets);
        if !text.is_empty() {
            let mut excerpt: String = text.chars().take(200).collect();
            if text.chars().nth(200).is_some() {
                excerpt.push('…');
            }
            parts.push(format!("body={}", str_repr(&redact(&excerpt, secrets))));
        }
        if parts.is_empty() {
            format!("HTTP {}", self.status)
        } else {
            format!("HTTP {} ({})", self.status, parts.join(" "))
        }
    }
}
