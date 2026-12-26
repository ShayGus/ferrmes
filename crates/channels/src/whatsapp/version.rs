//! Build information exposed by `/health`, pairing and the bridge log.
//! Hermes v1.0.8 `bridge_helpers.js` (MIT, see `hermes/whatsapp_LICENSE`).

use regex::Regex;
use std::{fmt, sync::LazyLock, time::Duration};
use tokio::time::{Instant, sleep_until};

// This exact fallback comes from the reference bridge's locked package.
// The label in /health describes the source of the version number.
const FALLBACK: [u32; 3] = [2, 3000, 1_035_194_821];
const CACHED: &str = "last automatic lookup; version sources unreachable";
const AUTOMATIC: &str = "automatic lookup";
const BUNDLED: &str = "Baileys built-in default; version sources unreachable";
const PIN: &str = "whatsapp.web_version in config.yaml";

type Answer = Result<[u32; 3], String>;

#[derive(Clone, Copy)]
pub(super) struct Build {
    pub version: [u32; 3],
    pub source: &'static str,
}

impl Build {
    pub fn pinned(version: [u32; 3]) -> Self {
        Self {
            version,
            source: PIN,
        }
    }
    pub fn number(self) -> String {
        dotted(self.version)
    }
}

fn dotted([a, b, c]: [u32; 3]) -> String {
    format!("{a}.{b}.{c}")
}

impl fmt::Display for Build {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WhatsApp Web {} ({})", self.number(), self.source)
    }
}

pub(super) struct Selection {
    pub build: Build,
    pub message: Option<String>,
}

#[derive(Default)]
pub(super) struct Selector {
    pub pin: Option<[u32; 3]>,
    cached: Option<[u32; 3]>,
    pub selected: Option<Build>,
    retry_after: Option<Instant>,
}

impl Selector {
    pub fn new(pin: Option<[u32; 3]>) -> Self {
        Self {
            pin,
            ..Self::default()
        }
    }

    fn choose(&mut self, answers: [Answer; 2]) -> Selection {
        let mut message = None;
        let build = if let Some(version) = self.pin {
            Build::pinned(version)
        } else if let Some(&newest) = answers.iter().flatten().max() {
            let value = self.cached.map_or(newest, |old| newest.max(old));
            if self.cached != Some(value)
                && let [Ok(a), Ok(b)] = answers
                && a != b
            {
                message = Some(format!(
                    "ℹ️  WhatsApp Web version sources disagree ({}, {}); using {}.",
                    dotted(a),
                    dotted(b),
                    dotted(value)
                ));
            }
            self.cached = Some(value);
            Build {
                version: value,
                source: AUTOMATIC,
            }
        } else {
            let failures = answers
                .into_iter()
                .filter_map(Result::err)
                .collect::<Vec<_>>()
                .join("; ");
            let kind = if self.cached.is_some() {
                "cached version"
            } else {
                "library default"
            };
            message = Some(format!(
                "⚠️  WhatsApp Web version fetch failed ({failures}); using {kind}."
            ));
            self.cached.map_or(
                Build {
                    version: FALLBACK,
                    source: BUNDLED,
                },
                |version| Build {
                    version,
                    source: CACHED,
                },
            )
        };
        self.selected = Some(build);
        Selection { build, message }
    }

    pub fn schedule(&mut self, refused: &mut u32, reason: i32) -> Option<(Duration, bool)> {
        if self.retry_after.is_some() {
            return None;
        }
        let (delay, hint) = closed(refused, reason);
        self.retry_after = Some(Instant::now() + delay);
        Some((delay, hint))
    }

    pub async fn next(&mut self) -> Selection {
        if let Some(deadline) = self.retry_after {
            sleep_until(deadline).await;
            self.retry_after = None;
        }
        if let Some(version) = self.pin {
            return self.choose([Ok(version), Ok(version)]);
        }
        let (first, second) = tokio::join!(fetch(Site::Repository), fetch(Site::Web));
        self.choose([first, second])
    }
}

#[derive(Clone, Copy)]
enum Site {
    Repository,
    Web,
}

impl Site {
    fn url(self) -> &'static str {
        match self {
            Self::Repository => {
                "https://raw.githubusercontent.com/WhiskeySockets/Baileys/master/src/Defaults/index.ts"
            }
            Self::Web => "https://web.whatsapp.com/sw.js",
        }
    }

    #[expect(
        clippy::expect_used,
        reason = "The constant expressions are checked against recorded version responses"
    )]
    fn parse(self, input: &str) -> Option<[u32; 3]> {
        static REPO: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"const version = \[([0-9]+),\s*([0-9]+),\s*([0-9]+)\]")
                .expect("version metadata")
        });
        static WEB: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"\\?"client_revision\\?":\s*([0-9]+)"#).expect("web revision")
        });
        match self {
            Self::Repository => {
                let captures = REPO.captures(input.split('\n').nth(6)?)?;
                Some([
                    captures[1].parse().ok()?,
                    captures[2].parse().ok()?,
                    captures[3].parse().ok()?,
                ])
            }
            Self::Web => Some([2, 3000, WEB.captures(input)?[1].parse().ok()?]),
        }
    }
}

async fn fetch(site: Site) -> Answer {
    if cfg!(test) {
        return Err("stale or missing version".into());
    }
    fetch_from(site, site.url()).await
}

async fn fetch_from(site: Site, url: &str) -> Answer {
    let diagnostic = |error: reqwest::Error| {
        if error.is_timeout() {
            "version fetch timed out".to_owned()
        } else {
            "fetch failed".to_owned()
        }
    };
    let response = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(diagnostic)?
        .get(url)
        .send()
        .await
        .map_err(diagnostic)?;
    if !response.status().is_success() {
        let label = match site {
            Site::Repository => "latest Baileys version",
            Site::Web => "sw.js",
        };
        let reason = response.status().canonical_reason().unwrap_or_default();
        return Err(format!("Failed to fetch {label}: {reason}"));
    }
    let body = response.bytes().await.map_err(diagnostic)?;
    site.parse(&String::from_utf8_lossy(&body))
        .ok_or_else(|| match site {
            Site::Repository => "Could not parse version from Defaults/index.ts".into(),
            Site::Web => "Could not find client revision in the fetched content".into(),
        })
}

pub(super) fn closed(refused: &mut u32, reason: i32) -> (Duration, bool) {
    if reason != 405 {
        *refused = 0;
        return (
            Duration::from_secs(if reason == 515 { 1 } else { 3 }),
            false,
        );
    }
    *refused = refused.saturating_add(1);
    let seconds = (3_u64 << (*refused - 1).min(7)).min(300);
    (Duration::from_secs(seconds), *refused >= 3)
}

#[cfg(test)]
mod tests {
    use super::{FALLBACK, Selector, Site, closed};
    use crate::testing::read_json;
    use serde_json::{Value, json};

    #[tokio::test]
    async fn rejected_version_certificates_use_the_bridge_fallback_message() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("https://{}", listener.local_addr().unwrap());
        let server = async {
            for _ in 0..2 {
                let (stream, _) = listener.accept().await.unwrap();
                assert!(
                    crate::testing::tls::SELF_SIGNED
                        .accept(stream)
                        .await
                        .is_err()
                );
            }
        };
        let (repository, web, ()) =
            tokio::time::timeout(std::time::Duration::from_secs(10), async {
                tokio::join!(
                    super::fetch_from(Site::Repository, &url),
                    super::fetch_from(Site::Web, &url),
                    server
                )
            })
            .await
            .unwrap();
        let selected = Selector::default().choose([repository, web]);
        assert_eq!(selected.build.version, FALLBACK);
        let answers: Value = read_json("whatsapp_build_answers.json");
        for expected in answers["certificates"].as_object().unwrap().values() {
            assert_eq!(json!([selected.message]), expected["log"]);
        }
    }

    #[test]
    fn automatic_sources_cache_fallback_and_refusals_match_hermes() {
        let input = read_json::<Value>("whatsapp_build_cases.json");
        let input = &input["web_builds"];
        let expected = read_json::<Value>("whatsapp_build_answers.json");
        assert_eq!(json!(FALLBACK), expected["fallback"]);
        let mut sources = Vec::new();
        for source in input["sources"].as_array().unwrap() {
            let site = if source["site"] == "repo" {
                Site::Repository
            } else {
                Site::Web
            };
            sources.push(site.parse(source["text"].as_str().unwrap()));
        }
        assert_eq!(json!(sources), expected["sources"]);
        let mut steps = Vec::new();
        for scenario in input["steps"].as_array().unwrap() {
            let mut selector =
                Selector::new(serde_json::from_value(scenario["pin"].clone()).unwrap());
            let mut versions = Vec::new();
            let mut log = Vec::new();
            for row in scenario["answers"].as_array().unwrap() {
                let parsed: [Option<[u32; 3]>; 2] = serde_json::from_value(row.clone()).unwrap();
                let chosen = selector
                    .choose(parsed.map(|v| v.ok_or_else(|| "stale or missing version".into())));
                versions.push(json!({"version":chosen.build.version,"source":chosen.build.source}));
                log.extend(chosen.message);
            }
            steps.push(json!({"versions":versions,"log":log}));
        }
        assert_eq!(json!(steps), expected["steps"]);
        let mut refused = 0;
        let mut closes = Vec::new();
        for value in input["closes"].as_array().unwrap() {
            if value.is_null() {
                refused = 0;
                continue;
            }
            let code = serde_json::from_value(value.clone()).unwrap();
            let (delay, hint) = closed(&mut refused, code);
            closes.push(json!({"delayMs":delay.as_millis(),"refused":refused,"hint":hint}));
        }
        assert_eq!(json!(closes), expected["closes"]);
    }
}
