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
    #[serde(flatten)]
    pub(crate) whatsapp: WhatsAppNotices,
}

/// The words of the cards of a `WhatsApp` Business account.
#[derive(Debug, Deserialize)]
pub(crate) struct WhatsAppNotices {
    #[serde(rename = "platform.whatsapp.clarify_other_title")]
    pub(crate) other_title: String,
    #[serde(rename = "platform.whatsapp.clarify_other_description")]
    pub(crate) other_description: String,
    #[serde(rename = "platform.whatsapp.clarify_list_button")]
    pub(crate) list_button: String,
    #[serde(rename = "platform.whatsapp.clarify_list_section")]
    pub(crate) list_section: String,
    #[serde(rename = "platform.whatsapp.clarify_type_answer")]
    pub(crate) type_answer: String,
    #[serde(rename = "platform.whatsapp.approve_button")]
    pub(crate) approve: String,
    #[serde(rename = "platform.whatsapp.deny_button")]
    pub(crate) deny: String,
    #[serde(rename = "platform.whatsapp.approved")]
    pub(crate) approved: String,
    #[serde(rename = "platform.whatsapp.denied")]
    pub(crate) denied: String,
    #[serde(rename = "platform.whatsapp.approval_expired")]
    pub(crate) expired: String,
    #[serde(rename = "platform.whatsapp.slash_confirm_once")]
    pub(crate) confirm_once: String,
    #[serde(rename = "platform.whatsapp.slash_confirm_always")]
    pub(crate) confirm_always: String,
    #[serde(rename = "platform.whatsapp.slash_confirm_cancel")]
    pub(crate) confirm_cancel: String,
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

    /// Localized default reason when a dangerous-command approval carries no description
    /// (`ea_default_reason_text` in `gateway/platforms/base_exec_approval.py`).
    #[must_use]
    pub fn exec_approval_default_reason(&self) -> &'static str {
        crate::telegram::control::tr(&self.language, "default_reason")
    }

    /// The texts in a language of Hermes, for example `de` or `zh-hant`. There are none in another language.
    #[must_use]
    pub fn in_language(code: &str) -> Option<&'static Self> {
        LANGUAGES.get(code)
    }

    /// The texts in a language of Hermes, or in English.
    #[must_use]
    pub fn in_language_or_english(code: &str) -> &'static Self {
        Self::in_language(code).unwrap_or_else(|| &LANGUAGES["en"])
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

#[cfg(test)]
mod tests {
    use super::Notices;

    #[test]
    fn exec_approval_default_reason_follows_profile_language() {
        assert_eq!(
            Notices::in_language_or_english("en").exec_approval_default_reason(),
            "dangerous command"
        );
        assert_eq!(
            Notices::in_language_or_english("de").exec_approval_default_reason(),
            "gefährlicher Befehl"
        );
        assert_eq!(
            Notices::in_language_or_english("zh").exec_approval_default_reason(),
            "危险命令"
        );
    }
}
