//! Thoughts that are the answer (`_promoted_reasoning_answer` of `agent/turn_final_response.py` and
//! `agent/reasoning_promotion.py`). Some servers put a whole answer among the thoughts when its mark is missing.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde_json::Value;
use tracing::warn;

use super::LOG;
use crate::json_fmt::{python_int, strip};

/// `ipaddress._IPv4Constants` of Python 3.14, and the addresses of Tailscale.
const LOCAL_V4: [(Ipv4Addr, u32); 12] = [
    (Ipv4Addr::UNSPECIFIED, 8),
    (Ipv4Addr::new(10, 0, 0, 0), 8),
    (Ipv4Addr::new(127, 0, 0, 0), 8),
    (Ipv4Addr::new(169, 254, 0, 0), 16),
    (Ipv4Addr::new(172, 16, 0, 0), 12),
    (Ipv4Addr::new(192, 0, 0, 0), 24),
    (Ipv4Addr::new(192, 0, 2, 0), 24),
    (Ipv4Addr::new(192, 168, 0, 0), 16),
    (Ipv4Addr::new(198, 18, 0, 0), 15),
    (Ipv4Addr::new(198, 51, 100, 0), 24),
    (Ipv4Addr::new(203, 0, 113, 0), 24),
    (Ipv4Addr::new(240, 0, 0, 0), 4),
];
const PUBLIC_V4: [Ipv4Addr; 2] = [Ipv4Addr::new(192, 0, 0, 9), Ipv4Addr::new(192, 0, 0, 10)];
const TAILSCALE: (Ipv4Addr, u32) = (Ipv4Addr::new(100, 64, 0, 0), 10);
const LOCAL_V6: [(Ipv6Addr, u32); 10] = [
    (Ipv6Addr::LOCALHOST, 128),
    (Ipv6Addr::UNSPECIFIED, 128),
    (Ipv6Addr::new(0x64, 0xff9b, 1, 0, 0, 0, 0, 0), 48),
    (Ipv6Addr::new(0x100, 0, 0, 0, 0, 0, 0, 0), 64),
    (Ipv6Addr::new(0x2001, 0, 0, 0, 0, 0, 0, 0), 23),
    (Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0x2002, 0, 0, 0, 0, 0, 0, 0), 16),
    (Ipv6Addr::new(0x3fff, 0, 0, 0, 0, 0, 0, 0), 20),
    (Ipv6Addr::new(0xfc00, 0, 0, 0, 0, 0, 0, 0), 7),
    (Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 0), 10),
];
const PUBLIC_V6: [(Ipv6Addr, u32); 6] = [
    (Ipv6Addr::new(0x2001, 1, 0, 0, 0, 0, 0, 1), 128),
    (Ipv6Addr::new(0x2001, 1, 0, 0, 0, 0, 0, 2), 128),
    (Ipv6Addr::new(0x2001, 3, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0x2001, 4, 0x112, 0, 0, 0, 0, 0), 48),
    (Ipv6Addr::new(0x2001, 0x20, 0, 0, 0, 0, 0, 0), 28),
    (Ipv6Addr::new(0x2001, 0x30, 0, 0, 0, 0, 0, 0), 28),
];

/// An answer without text and without tool calls, but with thoughts.
#[derive(Clone, Copy, Debug)]
pub struct ThoughtsOnly<'a> {
    pub thoughts: &'a str,
    pub finish_reason: &'a str,
    /// `reasoning_details` of the answer.
    pub details: &'a [Value],
    pub model: &'a str,
    pub provider: &'a str,
    pub base_url: &'a str,
    /// `answer_in_reasoning` of the model or the provider in `custom_providers`.
    pub configured: Option<bool>,
    /// The requests of this turn.
    pub api_calls: usize,
    /// The answers with tool calls in the whole chat.
    pub tool_turns: usize,
}

impl<'a> ThoughtsOnly<'a> {
    /// The thoughts, if they are the answer. Then the row of the answer keeps an empty text, and the next requests get
    /// the thoughts as its text (`api_content`): a chat never shows thoughts as an answer that the model gave.
    #[must_use]
    pub fn promoted(&self) -> Option<&'a str> {
        let is_answer = self.finish_reason == "stop"
            && !self.thoughts.is_empty()
            && !self.details.iter().any(is_from_claude)
            && self.is_trusted_route();
        if !is_answer {
            return None;
        }
        warn!(target: LOG,
            "Reasoning-only clean stop ({} chars) — returning the reasoning as the final response (model={} \
             provider={} api_calls={} tool_turns={})",
            self.thoughts.chars().count(), self.model, self.provider, self.api_calls, self.tool_turns
        );
        Some(self.thoughts)
    }

    /// `answer_in_reasoning_capability`
    fn is_trusted_route(&self) -> bool {
        let host = host_of(self.base_url);
        let domain = host.trim_end_matches('.');
        let is_openrouter = strip(self.provider).eq_ignore_ascii_case("openrouter")
            || domain == "openrouter.ai"
            || domain.ends_with(".openrouter.ai");
        !is_openrouter
            && self.configured.unwrap_or_else(|| {
                self.model.to_lowercase().contains("nemotron-3.5-lightning") && is_local(&host)
            })
    }
}

/// Another model wrote these thoughts as a summary, so they are never the answer.
fn is_from_claude(detail: &Value) -> bool {
    let kind = detail["type"].as_str().unwrap_or_default();
    let has = |name: &str| detail[name].as_str().is_some_and(|text| !text.is_empty());
    ["thinking", "redacted_thinking"].contains(&kind) && (has("signature") || has("data"))
        || kind.ends_with(".native_assistant")
}

/// The host of an address that can lack its `http://`. The last `/` goes first, so the host of `http://` is `http`.
fn host_of(base_url: &str) -> String {
    let url = strip(base_url).trim_end_matches('/');
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let server = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let server = server.rsplit('@').next().unwrap_or_default();
    let host = match server.strip_prefix('[') {
        Some(address) => address.split(']').next(),
        None => server.split(':').next(),
    };
    host.unwrap_or_default().to_lowercase()
}

/// Whether the address is in the network of this computer (`is_local_endpoint` of `agent/model_metadata.py`).
#[must_use]
pub fn is_local_endpoint(base_url: &str) -> bool {
    is_local(&host_of(base_url))
}

fn is_local(host: &str) -> bool {
    const SUFFIXES: [&str; 4] = [
        ".docker.internal",
        ".containers.internal",
        ".lima.internal",
        ".local",
    ];
    let is_name = !host.contains(['.', ':']);
    if host.is_empty() {
        return false;
    }
    if is_name || SUFFIXES.iter().any(|suffix| host.ends_with(suffix)) {
        return true;
    }
    let address = host.split('%').next().unwrap_or_default();
    match address.parse() {
        Ok(IpAddr::V4(address)) => is_private(address) || contains_v4(TAILSCALE, address),
        Ok(IpAddr::V6(address)) => address.to_ipv4_mapped().map_or_else(
            || {
                let is_in = |network: &(Ipv6Addr, u32)| contains_v6(*network, address);
                LOCAL_V6.iter().any(is_in) && !PUBLIC_V6.iter().any(is_in)
            },
            is_private,
        ),
        Err(_) => looks_private(host),
    }
}

fn is_private(address: Ipv4Addr) -> bool {
    LOCAL_V4
        .iter()
        .any(|network| contains_v4(*network, address))
        && !PUBLIC_V4.contains(&address)
}

const fn contains_v4((network, bits): (Ipv4Addr, u32), address: Ipv4Addr) -> bool {
    (network.to_bits() ^ address.to_bits()) >> (32 - bits) == 0
}

const fn contains_v6((network, bits): (Ipv6Addr, u32), address: Ipv6Addr) -> bool {
    (network.to_bits() ^ address.to_bits()) >> (128 - bits) == 0
}

/// Four parts that are no address, such as `172.26.x.x`.
fn looks_private(host: &str) -> bool {
    let parts: Vec<_> = host.split('.').collect();
    let &[first, second, _, _] = parts.as_slice() else {
        return false;
    };
    let (Some(first), Some(second)) = (python_int(first), python_int(second)) else {
        return false;
    };
    first == 10
        || first == 172 && (16..=31).contains(&second)
        || first == 192 && second == 168
        || first == 100 && (64..=127).contains(&second)
}
