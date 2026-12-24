//! A web address and its parts.

use std::net::Ipv6Addr;

use unicode_normalization::UnicodeNormalization;

use super::pattern::Pattern;

/// The parts of a web address, as `urllib.parse.urlsplit` finds them.
pub(super) struct Address {
    pub(super) scheme: String,
    pub(super) place: String,
    pub(super) path: String,
    pub(super) query: String,
    pub(super) fragment: String,
}

impl Address {
    /// `None` when the address cannot be right.
    pub(super) fn parse(url: &str) -> Option<Self> {
        let url = url.trim_start_matches(|letter: char| letter <= ' ');
        let url = url.replace(['\t', '\r', '\n'], "");
        let (mut scheme, mut rest) = (String::new(), url.as_str());
        if let Some((start, end)) = url.split_once(':')
            && start.starts_with(|letter: char| letter.is_ascii_alphabetic())
            && start
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '+' | '-' | '.'))
        {
            (scheme, rest) = (start.to_ascii_lowercase(), end);
        }
        let mut place = "";
        if let Some(after) = rest.strip_prefix("//") {
            let end = after.find(['/', '?', '#']).unwrap_or(after.len());
            (place, rest) = after.split_at(end);
        }
        let has = |bracket| place.contains(bracket);
        if has('[') != has(']') || (has('[') && !is_right_host(place)) || !is_plain(place) {
            return None;
        }
        let (rest, fragment) = rest.split_once('#').unwrap_or((rest, ""));
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        Some(Self {
            scheme,
            place: place.to_owned(),
            path: path.to_owned(),
            query: query.to_owned(),
            fragment: fragment.to_owned(),
        })
    }

    /// The part after the name and the password.
    pub(super) fn after_user(&self) -> &str {
        after_user(&self.place)
    }

    /// Whether a name or a password is before the computer.
    pub(super) fn has_user(&self) -> bool {
        let (user, _) = self.place.rsplit_once('@').unwrap_or_default();
        !matches!(user, "" | ":")
    }

    /// The name of the computer, in small letters.
    pub(super) fn host(&self) -> Option<String> {
        let (host, _) = host_and_port(self.after_user());
        if host.is_empty() {
            return None;
        }
        // The zone of an address keeps its letters.
        let end = host.find('%').unwrap_or(host.len());
        Some(host[..end].to_lowercase() + &host[end..])
    }

    /// The error is a port that is no number or too big.
    pub(super) fn port(&self) -> Result<Option<u16>, ()> {
        let (_, port) = host_and_port(self.after_user());
        if port.is_empty() {
            return Ok(None);
        }
        if !port.bytes().all(|digit| digit.is_ascii_digit()) {
            return Err(());
        }
        let digits = port.trim_start_matches('0');
        let digits = if digits.is_empty() { "0" } else { digits };
        digits.parse().map(Some).map_err(drop)
    }
}

fn after_user(place: &str) -> &str {
    place.rsplit('@').next().unwrap_or_default()
}

fn host_and_port(place: &str) -> (&str, &str) {
    let (host, after) = match place.split_once('[') {
        Some((_, rest)) => {
            let (host, after) = rest.split_once(']').unwrap_or((rest, ""));
            return (host, after.split_once(':').map_or("", |(_, port)| port));
        }
        None => place.split_once(':').unwrap_or((place, "")),
    };
    (host, after)
}

/// Whether the text in brackets is an address of the new kind (IPv6), with nothing beside it but the port.
fn is_right_host(place: &str) -> bool {
    static FUTURE: Pattern = Pattern::new(r"v[a-fA-F0-9]+\..+", "");
    let place = after_user(place);
    let host = match place.split_once('[') {
        Some((before, rest)) => {
            let (host, after) = rest.split_once(']').unwrap_or((rest, ""));
            if !before.is_empty() || !(after.is_empty() || after.starts_with(':')) {
                return false;
            }
            host
        }
        None => place.split(':').next().unwrap_or_default(),
    };
    if host.starts_with('v') {
        return FUTURE.fits(host).is_some();
    }
    let (number, zone) = host
        .split_once('%')
        .map_or((host, None), |(host, zone)| (host, Some(zone)));
    let is_zone = zone.is_none_or(|zone| !zone.is_empty() && !zone.contains('%'));
    is_zone && number.parse::<Ipv6Addr>().is_ok()
}

/// Whether no letter changes to one of the signs that divide an address, when a program makes the letters simple.
fn is_plain(place: &str) -> bool {
    if place.is_ascii() {
        return true;
    }
    let text = place.replace(['@', ':', '#', '?'], "");
    let simple: String = text.nfkc().collect();
    simple == text || !simple.contains(['/', '?', '#', '@', ':'])
}
