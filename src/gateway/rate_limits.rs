//! What a model server says about its limits in the headers of an answer.
//!
//! The rules and the texts are from `agent/rate_limit_tracker.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use ferrmes_yaml::Yaml;
use reqwest::header::HeaderMap;
use serde::Serialize;

/// The limits of a server, as `session.stats` has them.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(super) struct RateLimits {
    requests_min: Bucket,
    requests_hour: Bucket,
    tokens_min: Bucket,
    tokens_hour: Bucket,
    captured_at: f64,
    provider: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
struct Bucket {
    limit: i64,
    remaining: i64,
    reset_seconds: f64,
    /// In seconds from 1970.
    captured_at: f64,
}

impl RateLimits {
    /// `None` if the server says nothing about limits. `now` is in seconds from 1970.
    pub(super) fn read(headers: &HeaderMap, provider: &str, now: f64) -> Option<Self> {
        let mut names = headers.keys();
        if !names.any(|name| name.as_str().starts_with("x-ratelimit-")) {
            return None;
        }
        let bucket = |tag: &str| {
            let number = |part: &str| {
                let text = headers.get(format!("x-ratelimit-{part}-{tag}"));
                let number = text
                    .and_then(|text| text.to_str().ok())
                    .and_then(|text| Yaml::Text(text.to_owned()).to_float());
                number
                    .filter(|number| number.is_finite())
                    .unwrap_or_default()
            };
            #[expect(
                clippy::cast_possible_truncation,
                reason = "`int` of Python cuts the fraction off, and no limit is near 2^63"
            )]
            let whole = |part: &str| number(part) as i64;
            Bucket {
                limit: whole("limit"),
                remaining: whole("remaining"),
                reset_seconds: number("reset"),
                captured_at: now,
            }
        };
        Some(Self {
            requests_min: bucket("requests"),
            requests_hour: bucket("requests-1h"),
            tokens_min: bucket("tokens"),
            tokens_hour: bucket("tokens-1h"),
            captured_at: now,
            provider: provider.to_owned(),
        })
    }

    /// One line for `/usage`: `format_rate_limit_compact`.
    pub(super) fn line(&self, now: f64) -> String {
        let plain: fn(i64) -> String = |number| number.to_string();
        let windows = [
            ("RPM", self.requests_min, plain, false),
            ("RPH", self.requests_hour, short, true),
            ("TPM", self.tokens_min, short, false),
            ("TPH", self.tokens_hour, short, true),
        ];
        let windows = windows
            .into_iter()
            .filter(|(_, bucket, ..)| bucket.limit > 0);
        let windows = windows.map(|(tag, bucket, shown, tells_reset)| {
            let counts = format!("{tag}: {}/{}", shown(bucket.remaining), shown(bucket.limit));
            if tells_reset {
                let left = bucket.reset_seconds - (now - bucket.captured_at);
                format!("{counts} (resets {})", duration(left))
            } else {
                counts
            }
        });
        windows.collect::<Vec<_>>().join(" | ")
    }
}

fn short(number: i64) -> String {
    #[expect(
        clippy::cast_precision_loss,
        reason = "the text has one digit after the point"
    )]
    let float = number as f64;
    match number {
        1_000_000.. => format!("{:.1}M", float / 1e6),
        1000.. => format!("{:.1}K", float / 1e3),
        _ => number.to_string(),
    }
}

fn duration(seconds: f64) -> String {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "`int` of Python cuts the fraction off, and the number is not below zero"
    )]
    let seconds = seconds.max(0.0) as u64;
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, seconds) => format!("{seconds}s"),
        (0, minutes, 0) => format!("{minutes}m"),
        (0, minutes, seconds) => format!("{minutes}m {seconds}s"),
        (hours, 0, _) => format!("{hours}h"),
        (hours, minutes, _) => format!("{hours}h {minutes}m"),
    }
}
