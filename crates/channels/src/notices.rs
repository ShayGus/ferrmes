use std::{collections::HashMap, sync::LazyLock};

use serde::Deserialize;

/// The texts that a channel sends by itself, in one language.
///
/// `notices.json` has them from Hermes. `test-kit/channel_oracle.py` writes this file.
#[derive(Debug, Deserialize)]
pub struct Notices {
    #[serde(skip)]
    language: String,
    #[serde(rename = "gateway.notify.media_kind.audio")]
    pub(crate) audio: String,
    #[serde(rename = "gateway.notify.media_kind.video")]
    pub(crate) video: String,
    #[serde(rename = "gateway.notify.media_kind.file")]
    pub(crate) file: String,
    #[serde(rename = "gateway.notify.media_kind.image")]
    pub(crate) image: String,
    #[serde(rename = "gateway.notify.media_delivery_failed")]
    media_failed: String,
    #[serde(rename = "gateway.notify.media_delivery_failed_with_name")]
    named_media_failed: String,
    #[serde(rename = "gateway.notify.delivery_failed_retry")]
    pub(crate) delivery_failed: String,
    #[serde(rename = "gateway.notify.plain_fallback_prefix")]
    plain_text: String,
    #[serde(rename = "gateway.clarify.question")]
    question: String,
    #[serde(rename = "gateway.clarify.option_line")]
    choice: String,
    #[serde(rename = "gateway.clarify.hint_single")]
    pub(crate) one_choice: String,
    #[serde(rename = "gateway.clarify.hint_multi")]
    pub(crate) many_choices: String,
    #[serde(rename = "platform.email.image_line")]
    email_image: String,
    #[serde(rename = "platform.email.standalone_subject")]
    pub(crate) email_standalone_subject: String,
}

#[expect(
    clippy::expect_used,
    reason = "the file is part of the program, and the tests read it"
)]
static LANGUAGES: LazyLock<HashMap<String, Notices>> = LazyLock::new(|| {
    let mut texts: HashMap<String, Notices> =
        serde_json::from_str(include_str!("notices.json")).expect("notices.json is wrong");
    for (language, words) in &mut texts {
        words.language.clone_from(language);
    }
    texts
});

impl Notices {
    /// The active language of the profile, shared with channel-specific notices.
    #[must_use]
    pub fn language(&self) -> &str {
        &self.language
    }

    /// The texts in a language of Hermes, for example `de` or `zh-hant`. There are none in another language.
    #[must_use]
    pub fn in_language(code: &str) -> Option<&'static Self> {
        LANGUAGES.get(code)
    }

    /// The texts in a language of Hermes, or in English.
    #[must_use]
    pub fn in_language_or_english(code: &str) -> &'static Self {
        #[expect(
            clippy::expect_used,
            reason = "the file is part of the program, and the tests read it"
        )]
        Self::in_language(code)
            .or_else(|| Self::in_language("en"))
            .expect("notices.json has English")
    }

    pub(crate) fn media_failed(&self, kind: &str, file_name: Option<&str>) -> String {
        match file_name.filter(|name| !name.is_empty()) {
            Some(name) => fill(
                &self.named_media_failed,
                &[("kind", kind), ("file_name", name)],
            ),
            None => fill(&self.media_failed, &[("kind", kind)]),
        }
    }

    pub(crate) fn plain_text(&self, content: &str) -> String {
        fill(&self.plain_text, &[("content", content)])
    }

    pub(crate) fn question(&self, question: &str) -> String {
        fill(&self.question, &[("question", question)])
    }

    pub(crate) fn choice(&self, number: usize, choice: &str) -> String {
        fill(
            &self.choice,
            &[("index", &number.to_string()), ("choice", choice)],
        )
    }

    pub(crate) fn email_image_line(&self, url: &str) -> String {
        fill(&self.email_image, &[("url", url)])
    }
}

/// Puts the values into the places `{name}` of a text. A value can have such places itself, and they stay.
fn fill(text: &str, values: &[(&str, &str)]) -> String {
    let mut parts = text.split('{');
    let mut filled = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let place = part
            .split_once('}')
            .and_then(|(place, rest)| {
                let (_, value) = values.iter().find(|(name, _)| *name == place)?;
                Some([*value, rest])
            })
            .unwrap_or(["{", part]);
        filled.extend(place);
    }
    filled
}
