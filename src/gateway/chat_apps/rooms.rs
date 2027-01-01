//! What one chat or topic has instead of the settings of all: `channel_overrides`.
//!
//! Ported from `gateway/run_config_loaders.py` and `gateway/run.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use ferrmes_channels::SessionSource;
use serde_json::{Map, Value};

use super::config::{EXTRA, merge_sections, object, section};

const KEY: &str = "channel_overrides";
const SILENCE: &str = "allow_silence";

/// The settings of the place of a message. The most exact is not the first: as in Hermes, the chat wins over its topic.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Room {
    /// The place has settings of its own, whatever they are.
    pub(super) is_known: bool,
    pub(super) model: Option<String>,
    pub(super) provider: Option<String>,
    pub(super) system_prompt: Option<String>,
    /// Whether an answer of only a marker for silence stays unsaid. `None`: the usual rule.
    pub(super) may_be_silent: Option<bool>,
}

impl Room {
    /// `settings` is the whole `config.yaml`. As `_profile_channel_overrides`: the places of a platform make one block,
    /// and a block of the platform at the root wins over it, but not over what stands under `extra`.
    pub(super) fn of(settings: &Value, source: &SessionSource) -> Self {
        let platform = source.platform.as_str();
        let mut platforms = Map::new();
        merge_sections(platform, settings, &mut platforms);
        let merged = object(platforms.remove(platform).unwrap_or_default());
        let section = section(settings, platform);
        let of_section = section.and_then(|(block, _)| block.get(KEY));
        let rooms = of_section
            .filter(|rooms| rooms.is_object())
            .or_else(|| merged.get(KEY));
        let ids = [Some(&source.chat_id), source.thread_id.as_ref()];
        let mut ids = ids.into_iter().flatten().filter(|id| !id.is_empty());
        let room = ids.find_map(|id| rooms?.get(id).filter(|room| room.is_object()));
        let text = |name: &str| {
            let text = room?.get(name)?.as_str()?.trim();
            (!text.is_empty()).then(|| text.to_owned())
        };
        let of_all = || {
            let at_root = section
                .filter(|(_, is_root)| *is_root)
                .map(|(block, _)| block);
            let below = |block: &'_ Map<String, Value>| block.get(EXTRA)?.get(SILENCE).cloned();
            let own = below(&merged)
                .or_else(|| below(at_root?))
                .or_else(|| at_root?.get(SILENCE).cloned())
                .or_else(|| merged.get(SILENCE).cloned());
            allows_silence(&own?)
        };
        Self {
            is_known: room.is_some(),
            model: text("model"),
            provider: text("provider"),
            system_prompt: text("system_prompt"),
            may_be_silent: room
                .and_then(|room| allows_silence(&room[SILENCE]))
                .or_else(of_all),
        }
    }
}

/// `_allow_silence_value`: a text can only forbid it.
fn allows_silence(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(is_allowed) => Some(*is_allowed),
        Value::String(text) => {
            let is_no = ["0", "false", "no", "off"].contains(&&*text.trim().to_lowercase());
            is_no.then_some(false)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use ferrmes_channels::Platform;
    use serde_json::json;

    use super::*;

    fn place(thread: Option<&str>) -> SessionSource {
        let mut source = SessionSource::new(Platform::Telegram, "-1001");
        source.thread_id = thread.map(str::to_owned);
        source
    }

    /// `channel_overrides` of Hermes: `gateway/run_config_loaders.py`, `_channel_override_lookup_keys` and
    /// `_effective_allow_silence`.
    #[test]
    fn a_place_has_its_own_model_and_text() {
        let settings = json!({"platforms": {"telegram": {
            "allow_silence": true,
            "channel_overrides": {"-1001": {"model": "small"}, "7": {"system_prompt": "Be short."}},
        }}});
        let of_chat = Room::of(&settings, &place(Some("7")));
        assert!(of_chat.is_known);
        assert_eq!(of_chat.model.as_deref(), Some("small"));
        assert_eq!(of_chat.system_prompt, None);
        assert_eq!(of_chat.may_be_silent, Some(true));
        let settings = json!({
            "telegram": {"channel_overrides": {"7": {"system_prompt": " Be short. ", "allow_silence": "no"}}},
            "platforms": settings["platforms"],
        });
        let of_topic = Room::of(&settings, &place(Some("7")));
        assert_eq!(of_topic.model, None);
        assert_eq!(of_topic.system_prompt.as_deref(), Some("Be short."));
        assert_eq!(of_topic.may_be_silent, Some(false));
        let other = Room {
            may_be_silent: Some(true),
            ..Room::default()
        };
        assert_eq!(Room::of(&settings, &place(None)), other);
    }

    #[test]
    fn a_text_can_only_forbid_silence() {
        assert_eq!(allows_silence(&json!("true")), None);
        assert_eq!(allows_silence(&json!("false")), Some(false));
        assert_eq!(allows_silence(&json!(1)), None);
    }
}
