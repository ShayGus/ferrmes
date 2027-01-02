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
        a2a::AgentToAgent,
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

/// SEC-016 (`gateway/test_upstream_native_admission.py`): an app that checks senders upstream
/// (`checks_senders() == true`) admits a peer without an allowlist, while an app with the same
/// platform that does not declare `checks_senders()` refuses that same peer.
#[test]
fn only_an_app_that_checks_senders_upstream_admits_without_an_allowlist() {
    struct UndeclaredA2a;

    impl App for UndeclaredA2a {
        fn platform(&self) -> Platform {
            Platform::A2A
        }

        fn home_variable(&self) -> &'static str {
            "A2A_HOME_CHANNEL"
        }

        fn shown(&self) -> Shown {
            Shown::UNTOLD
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

    let home = Home::of(&json!({"files": {"config.yaml": ""}}));
    let empty = BTreeMap::new();
    let mut source = SessionSource::new(Platform::A2A, "ctx-1");
    source.user_id = Some("peer".to_owned());
    source.user_name = Some("peer".to_owned());

    let admitted =
        LiveProfile::with(&AgentToAgent, &home.path(), None, &empty, Warned::default()).unwrap();
    let admitted = Access::new(Arc::new(admitted), Arc::default()).unwrap();
    assert!(admitted.may_use(&source));

    let undeclared = LiveProfile::with(
        &UndeclaredA2a,
        &home.path(),
        None,
        &empty,
        Warned::default(),
    )
    .unwrap();
    let undeclared = Access::new(Arc::new(undeclared), Arc::default()).unwrap();
    assert!(!undeclared.may_use(&source));

    let non_upstream =
        LiveProfile::with(&Other, &home.path(), None, &empty, Warned::default()).unwrap();
    let non_upstream = Access::new(Arc::new(non_upstream), Arc::default()).unwrap();
    let mut other_source = SessionSource::new(Platform::Sms, "456");
    other_source.user_id = Some("123".to_owned());
    assert!(!non_upstream.may_use(&other_source));
}

/// `raw_policy_layers` keeps profile and managed layers separate without gateway block validation,
/// so a `null` managed pin never erases the profile's `allow_private_urls` and broken profile YAML
/// never discards administrator-pinned managed SSRF rules.
#[test]
fn raw_policy_layers_keep_profile_and_managed_independent() {
    let empty = BTreeMap::new();

    let home = Home::of(&json!({
        "files": {
            "config.yaml": "security:\n  allow_private_urls: true\n",
            "managed/config.yaml": "security:\n  allow_private_urls: null\n",
        }
    }));
    let managed = home.path().join("managed");
    let live = LiveProfile::with(
        &AgentToAgent,
        &home.path(),
        Some(managed),
        &empty,
        Warned::default(),
    )
    .unwrap();
    let (profile, managed_layer) = live.raw_policy_layers();
    assert_eq!(profile["security"]["allow_private_urls"], Value::Bool(true));
    assert_eq!(managed_layer["security"]["allow_private_urls"], Value::Null);

    let broken = Home::of(&json!({
        "files": {
            "config.yaml": "platforms:\n  a2a:\n    extra: not-a-mapping\nsecurity: [unclosed\n",
            "managed/config.yaml": "security:\n  allow_private_urls: true\n",
        }
    }));
    let broken_managed = broken.path().join("managed");
    let live = LiveProfile::with(
        &AgentToAgent,
        &broken.path(),
        Some(broken_managed),
        &empty,
        Warned::default(),
    )
    .unwrap();
    let (profile, managed_layer) = live.raw_policy_layers();
    assert_eq!(profile, Value::Null);
    assert_eq!(
        managed_layer["security"]["allow_private_urls"],
        Value::Bool(true)
    );
}

/// `_should_redact_pii` in `gateway/session.py`: `Agent2Agent` is not in the PII-safe set, so
/// `privacy.redact_pii: true` keeps its peer/chat IDs readable while hashing PII-safe channels.
#[test]
fn privacy_redact_pii_keeps_a2a_peer_ids_unhashed() {
    let home = Home::of(&json!({
        "files": {
            "config.yaml": "privacy:\n  redact_pii: true\n",
        }
    }));
    let empty = BTreeMap::new();
    let a2a =
        LiveProfile::with(&AgentToAgent, &home.path(), None, &empty, Warned::default()).unwrap();
    let sms = LiveProfile::with(&Other, &home.path(), None, &empty, Warned::default()).unwrap();
    assert!(!a2a.now().hides_ids());
    assert!(sms.now().hides_ids());
    assert_eq!(AgentToAgent.home_variable(), "A2A_HOME_CHANNEL");
}
