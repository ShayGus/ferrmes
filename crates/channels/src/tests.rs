//! The functions that all channels share give the same answers as in Hermes.
//!
//! `test-kit/channel_oracle.py` asks Hermes v1.0.8 for the answers in `hermes/`.

use std::time::{Duration, SystemTime};

use pretty_assertions::assert_eq;
use serde::Deserialize;

use crate::{
    SeenMessages, SendErrorKind, TextUnit, send::hide_phone, split, testing::cases,
    url::url_for_log, without_markdown,
};

#[test]
fn a_long_text_is_split() {
    #[derive(Debug, Deserialize)]
    struct Input(String, usize, #[serde(default)] String);
    for (Input(text, most, unit), parts) in cases::<Input, Vec<String>>("split") {
        let unit = if unit == "utf16" {
            TextUnit::Utf16
        } else {
            TextUnit::Character
        };
        assert_eq!(split(&text, most, unit), parts, "{text:?} {most}");
    }
}

/// The other texts with tables are in the saved cases. These ones only move the place of the cut.
#[test]
fn no_part_ends_with_the_header_of_a_table() {
    const HEADER: [&str; 2] = ["| name | value |", "|:---|---:|"];
    let rows: Vec<_> = (0..80)
        .map(|row| format!("| r{row} | {} |", "v".repeat(30)))
        .collect();
    for words in (0..400).step_by(3) {
        let start = format!("intro{}", " word".repeat(words));
        let text = [&start, HEADER[0], HEADER[1], &rows.join("\n"), "end"].join("\n");
        for most in [300, 500, 900] {
            for part in split(&text, most, TextUnit::Character) {
                let (body, _number) = part.rsplit_once(" (").unwrap();
                let last = body.trim_end().lines().last().unwrap();
                assert!(!HEADER.contains(&last), "{words} {most}");
                assert!(part.len() <= most, "{words} {most}");
            }
        }
    }
}

#[test]
fn markdown_is_removed() {
    for ([text], plain) in cases::<[String; 1], String>("without_markdown") {
        assert_eq!(without_markdown(&text), plain, "{text:?}");
    }
}

#[test]
fn a_phone_number_is_hidden() {
    for ([number], hidden) in cases::<[String; 1], String>("hide_phone") {
        assert_eq!(hide_phone(&number), hidden, "{number:?}");
    }
}

#[test]
fn an_address_in_the_log_has_no_secret() {
    #[derive(Debug, Deserialize)]
    struct Input(String, #[serde(default = "usual_length")] usize);
    fn usual_length() -> usize {
        80
    }
    for (Input(url, most), shown) in cases::<Input, String>("url_for_log") {
        assert_eq!(url_for_log(&url, most), shown, "{url:?} {most}");
    }
}

#[test]
fn an_error_has_a_kind() {
    for ([text], kind) in cases::<[String; 1], String>("error_kind") {
        let found = match SendErrorKind::of(&text) {
            SendErrorKind::TooLong => "too_long",
            SendErrorKind::BadFormat => "bad_format",
            SendErrorKind::Forbidden => "forbidden",
            SendErrorKind::NotFound => "not_found",
            SendErrorKind::RateLimited => "rate_limited",
            SendErrorKind::Transient => "transient",
            SendErrorKind::Unknown => "unknown",
        };
        assert_eq!(found, kind, "{text:?}");
    }
}

#[test]
fn a_message_that_comes_again_is_known() {
    type Input = (usize, u64, Vec<(f64, String)>);
    for ((most, kept_for, steps), answers) in cases::<Input, Vec<bool>>("seen") {
        let mut seen = SeenMessages::new(most, Duration::from_secs(kept_for));
        let start = SystemTime::UNIX_EPOCH;
        let answered: Vec<_> = steps
            .iter()
            .map(|(second, id)| {
                let now = start + Duration::from_secs_f64(1000.0 + second);
                seen.is_repeat(id, now)
            })
            .collect();
        assert_eq!(answered, answers, "{most} {kept_for} {steps:?}");
    }
}
