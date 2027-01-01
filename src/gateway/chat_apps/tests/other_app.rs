//! What Hermes v1.0.8 does for Telegram alone stays away from another chat app.

use std::{collections::BTreeMap, sync::Arc};

use ferrmes_approval::SlashAccessPolicy;
use ferrmes_channels::{
    Channel, ChatKind, FileCache, MessageEvent, MessageKind, Platform, RawMessage, SessionSource,
};
use serde_json::{Value, json};

use super::{Home, live_with};
use crate::gateway::{
    chat_apps::{
        access::Access,
        app::{App, NoChannel},
        config::{AppProfile, Warned},
        delivery::recipient,
        display::Shown,
        live::LiveProfile,
        port::Port,
        registry,
        variables::Variables,
    },
    stream_consumer::{StreamConsumerConfig, StreamingConfig},
};

/// An app that says only what each one must say.
pub(in crate::gateway::chat_apps) struct Other;

impl App for Other {
    fn platform(&self) -> Platform {
        Platform::Sms
    }

    fn home_variable(&self) -> &'static str {
        "SMS_HOME_CHANNEL"
    }

    fn shown(&self) -> Shown {
        Shown::HIGH
    }

    fn take_variables(&self, _: &mut AppProfile, _: &Variables, _: &Warned) {}

    fn can_connect(&self, _: &AppProfile) -> bool {
        false
    }

    fn channel(
        &self,
        _: &Arc<LiveProfile>,
        _: Arc<Port>,
        _: FileCache,
    ) -> Result<Arc<dyn Channel>, NoChannel> {
        unreachable!("no test here connects")
    }
}

/// `allow_from_covers_groups` and `allow_bots_env` in `gateway/authz_mixin.py`.
#[test]
fn the_people_of_direct_messages_and_bots_get_no_way_into_its_groups() {
    let lists = "  allow_from: ['7']\n  group_allow_from: ['8']\n  allow_bots: all\n";
    let may = |live: Arc<LiveProfile>, user, kind, is_bot| {
        let access = Access::new(live, Arc::default()).unwrap();
        access.may_press(user, kind, "-100", is_bot)
    };
    let home = Home::of(&json!({"files": {"config.yaml": format!("sms:\n{lists}")}}));
    let variables = BTreeMap::from([("SMS_ALLOW_BOTS".to_owned(), "all".to_owned())]);
    let other =
        LiveProfile::with(&Other, &home.path(), None, &variables, Warned::default()).unwrap();
    let other = Arc::new(other);
    let (_home, telegram) = live_with(&format!("telegram:\n{lists}"), "");

    for (live, is_telegram) in [(other, false), (telegram, true)] {
        let may = |user, kind, is_bot| may(Arc::clone(&live), user, kind, is_bot);
        assert!(may("7", ChatKind::Direct, false));
        assert_eq!(may("7", ChatKind::Group, false), is_telegram);
        assert!(may("8", ChatKind::Group, false));
        assert_eq!(may("9", ChatKind::Group, true), is_telegram);
    }
}

/// `_reply_anchor_for_event`: only a topic of Telegram gets its answers without a reply.
#[test]
fn an_answer_in_a_thread_answers_its_message() {
    for (platform, answered) in [(Platform::Sms, Some("5")), (Platform::Telegram, None)] {
        let mut source = SessionSource::new(platform, "-100");
        source.chat_kind = ChatKind::Group;
        source.thread_id = Some("3".to_owned());
        let raw = RawMessage::Json(Value::Null);
        let mut event = MessageEvent::new(source, "Hello", MessageKind::Text, raw);
        event.message_id = "5".to_owned();
        assert_eq!(recipient(&event).reply_to.as_deref(), answered);
    }
}

/// `_handle_help_command`: 15 commands on a page of Telegram, 20 on the others.
#[test]
fn a_page_of_the_help_has_more_lines() {
    for (platform, count) in [(Platform::Sms, 20), (Platform::Telegram, 15)] {
        let help = registry::help(platform, "1", "7", &SlashAccessPolicy::default(), true);
        assert_eq!(help.matches("\n`/").count(), count, "{help}");
    }
}

/// `fresh_final_after_seconds` in `gateway/run_turn.py`.
#[test]
fn a_long_answer_ends_in_its_own_message() {
    let settings = StreamingConfig {
        fresh_final_after_seconds: 60.0,
        ..StreamingConfig::default()
    };
    for (platform, seconds) in [(Platform::Sms, 0.0), (Platform::Telegram, 60.0)] {
        let settings = StreamConsumerConfig::from_streaming(&settings, platform, ChatKind::Direct);
        assert!((settings.fresh_final_after_seconds - seconds).abs() < f64::EPSILON);
    }
}
