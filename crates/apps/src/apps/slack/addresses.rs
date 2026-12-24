//! The addresses that can get the token of the bot.
//!
//! To load a file, the bot sends its token to an address from the message. Another person can write a false address
//! there, so only the places where Slack keeps files get the token. Slack reads a path in ways of its own: `\` is `/`,
//! and `;` begins a part that does not count.

use percent_encoding::percent_decode_str;

use crate::{
    commands::step::Step,
    rules::{Rule, live::Live, macros::inner},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.slack.file_urls:is_slack_file_url",
        &[],
        |call| Some(is_file(&call.get::<String>("url")?)?.into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.file_urls:is_slack_signin_redirect",
        &[],
        |call| {
            let address: String = call.get("url")?;
            let address = Address::of(&address)?;
            Some((address.is_of_slack() && ["", "/"].contains(&address.path.as_str())).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.file_urls:_is_slack_file_path",
        &[],
        |call| Some(is_file_path(&call.get::<String>("path")?).into()),
    ),
    inner!(
        "plugins.platforms.slack.file_urls:_is_slack_host",
        |call| async {
            let address = Live::argument(call, "parsed");
            let host: Option<String> = address.field("hostname").await?;
            let scheme: String = address.field("scheme").await?;
            Step::Ok(scheme == "https" && is_of_slack(&host.unwrap_or_default().to_lowercase()))
        }
    ),
];

/// Whether this server is one of Slack.
fn is_of_slack(host: &str) -> bool {
    let host = host.trim_end_matches('.');
    ["slack.com", "slack-files.com"].into_iter().any(|name| {
        host.strip_suffix(name)
            .is_some_and(|before| before.is_empty() || before.ends_with('.'))
    })
}

/// The parts of an address as `urllib.parse.urlsplit` finds them.
struct Address {
    is_https: bool,
    host: String,
    path: String,
}

impl Address {
    /// `None` is an address with signs that need the rules of Python: one that is not ASCII, or a number of IPv6.
    fn of(address: &str) -> Option<Self> {
        let address = address
            .trim_start_matches(|letter| letter <= ' ')
            .replace(['\t', '\r', '\n'], "");
        let is_scheme = |text: &str| {
            text.starts_with(|first: char| first.is_ascii_alphabetic())
                && text
                    .bytes()
                    .all(|letter| letter.is_ascii_alphanumeric() || b"+-.".contains(&letter))
        };
        let (scheme, rest) = address
            .split_once(':')
            .filter(|(scheme, _)| is_scheme(scheme))
            .unwrap_or(("", &address));
        let (server, rest) = match rest.strip_prefix("//") {
            Some(rest) => rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len())),
            None => ("", rest),
        };
        if !server.is_ascii() || server.contains(['[', ']']) {
            return None;
        }
        let host = server.rsplit('@').next()?.split(':').next()?;
        Some(Self {
            is_https: scheme.eq_ignore_ascii_case("https"),
            host: host.to_ascii_lowercase(),
            path: rest.split('#').next()?.split('?').next()?.to_owned(),
        })
    }

    fn is_of_slack(&self) -> bool {
        self.is_https && is_of_slack(&self.host)
    }
}

/// Whether Slack keeps a file at this address.
pub(super) fn is_file(address: &str) -> Option<bool> {
    let address = Address::of(address)?;
    Some(address.is_of_slack() && is_file_path(&address.path))
}

fn is_file_path(path: &str) -> bool {
    let path = percent_decode_str(path).decode_utf8_lossy();
    let mut parts = path
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .peekable();
    let root = parts.next().unwrap_or_default();
    let mut parts = parts.map(|part| part.split(';').next().unwrap_or_default());
    let is_there = ["files-pri", "files-tmb"].contains(&root);
    is_there
        && parts.clone().any(|part| !part.is_empty())
        && !parts.any(|part| [".", ".."].contains(&part))
}

#[cfg(test)]
mod tests {
    use super::is_file;

    #[test]
    fn only_the_files_of_slack_get_the_token() {
        for address in [
            "https://files.slack.com/files-pri/T1-F1/a.png",
            "HTTPS://user@Team.Slack.com.:443//files-tmb\\T1-F1/a?x=1#y",
            "https://slack-files.com/files-pri/T1-F1/a;b",
        ] {
            assert_eq!(is_file(address), Some(true), "{address}");
        }
        for address in [
            "http://files.slack.com/files-pri/T1-F1/a.png",
            "https://evilslack.com/files-pri/T1-F1/a.png",
            "https://files.slack.com@evil.com/files-pri/T1-F1/a.png",
            "https://files.slack.com/files-pri/..;x/api/chat.postMessage",
            "https://files.slack.com/files-pri/%2e%2e/api/chat.postMessage",
            "https://files.slack.com/files-pri/",
            "https://files.slack.com/api/files-pri/T1",
            "//files.slack.com/files-pri/T1-F1/a.png",
        ] {
            assert_eq!(is_file(address), Some(false), "{address}");
        }
        assert_eq!(is_file("https://[::1]/files-pri/T1"), None);
    }
}
