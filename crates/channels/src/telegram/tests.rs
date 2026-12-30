//! Saved results of running test-kit/telegram_oracle.py against Hermes v1.0.8.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::markdown;
use crate::testing::{read_branded_json, read_json};

pub(super) fn cases<I: DeserializeOwned, O: DeserializeOwned>(section: &str) -> Vec<(I, O)> {
    let load = |name| {
        let mut file = read_json::<Value>(name);
        let Value::Array(items) = file[section].take() else {
            panic!("unknown section {section}")
        };
        items
    };
    let inputs = load("telegram_cases.json");
    let answers = {
        let mut file = read_branded_json::<Value>("telegram_answers.json");
        let Value::Array(items) = file[section].take() else {
            panic!("unknown section {section}")
        };
        items
    };
    assert_eq!(inputs.len(), answers.len(), "{section}");
    assert_ne!(inputs.len(), 0, "{section}");
    inputs
        .into_iter()
        .zip(answers)
        .map(|(input, answer)| {
            (
                serde_json::from_value(input).unwrap(),
                serde_json::from_value(answer).unwrap(),
            )
        })
        .collect()
}

#[test]
fn telegram_formats_markdown_v2_like_hermes() {
    for (input, answer) in cases::<String, String>("markdown") {
        assert_eq!(markdown::format(&input), answer, "{input:?}");
    }
}

#[test]
fn fallback_and_quote_have_different_rules_for_code() {
    for (input, [plain, quote]) in cases::<String, [String; 2]>("plain") {
        assert_eq!(markdown::plain(&input), plain, "{input:?}");
        assert_eq!(markdown::quotable(&input, true), quote, "{input:?}");
    }
    for (input, answer) in cases::<String, bool>("empty") {
        assert_eq!(markdown::invisible(&input), answer, "{input:?}");
    }
}

#[test]
fn telegram_keeps_entities_open_across_utf16_cuts() {
    #[derive(Deserialize)]
    struct Chunk {
        unit: String,
        limit: usize,
        repeat: usize,
    }
    for (case, answer) in cases::<Chunk, Vec<String>>("chunks") {
        let text = markdown::format(&case.unit.repeat(case.repeat));
        assert_eq!(
            markdown::chunks(&text, case.limit),
            answer,
            "{:?}",
            case.unit
        );
    }
}

fn setting(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

fn settings(input: &Value) -> super::TelegramSettings {
    super::TelegramSettings::read(
        |key| match key {
            "TELEGRAM_REPLY_TO_MODE" => setting(&input["config"]["reply_to_mode"]),
            _ => setting(&input["env"][key]),
        },
        |key| input["extra"].get(key).cloned(),
    )
}

#[test]
fn group_mentions_preserve_configuration_patterns_and_diagnostics() {
    use crate::testing::Log;
    use serde_json::json;

    let mut results = Vec::new();
    let mut expected = Vec::new();
    for (case, answer) in cases::<Value, Value>("group_mentions") {
        Log::start();
        let cfg = settings(&case);
        let matches: Vec<_> = case["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|text| cfg.gates.matches_mention(text.as_str().unwrap()))
            .collect();
        let log: Vec<_> = Log::lines()
            .into_iter()
            .filter(|line| line.contains(" plugins.platforms.telegram.adapter: "))
            .collect();
        results.push(json!({"log": log, "matches": matches}));
        expected.push(answer);
    }
    pretty_assertions::assert_eq!(results, expected);
}

#[test]
fn profile_overrides_and_only_opt_in_cold_boot_discards_pending_updates() {
    use super::settings::{ReplyMode, Unlisted};
    use serde_json::json;
    for (input, answer) in cases::<Value, Value>("settings") {
        let cfg = settings(&input);
        let n = &cfg.network;
        let base = n.base.as_ref().map_or_else(
            || json!({}),
            |base| json!({"base_url":base.api,"base_file_url":base.file}),
        );
        let mode = match cfg.output.reply_mode {
            ReplyMode::All => "all",
            ReplyMode::Off => "off",
            ReplyMode::First => "first",
        };
        let actual = json!({
            "base":base, "pool":{
                "connection_pool_size":n.pool_size,
                "pool_timeout":n.timeouts.pool.as_secs_f64(),
                "read_timeout":n.timeouts.read.as_secs_f64(),
                "connect_timeout":n.timeouts.connect.as_secs_f64(),
                "write_timeout":n.timeouts.write.as_secs_f64(),
                "media_write_timeout":super::settings::MEDIA_WRITE_TIMEOUT.as_secs_f64(),
            },
            "fallback_ips":n.fallback_ips,
            "drop_pending":[cfg.drop_pending(false),cfg.drop_pending(true)],
            "max_concurrent_updates":cfg.max_concurrent_updates,
            "reply_mode":mode, "anchor":cfg.output.anchor,
            "disable_previews":cfg.output.disable_previews,
            "media_delay":cfg.batching.media.as_secs_f64(),
            "text_delay":cfg.batching.text.as_secs_f64(),
            "split_delay":cfg.batching.split.as_secs_f64(),
            "require_mention":cfg.gates.groups.require_mention,
            "exclusive":cfg.gates.groups.exclusive,
            "guest":cfg.gates.groups.unlisted==Unlisted::Guest,
            "allowed_chats":cfg.gates.allowed_chats,
            "ignored_threads":cfg.gates.ignored_threads,
            "free_topics":cfg.gates.free_topics,
        });
        assert_eq!(actual, answer, "{input}");
    }
}

fn event_record(event: &crate::MessageEvent) -> Value {
    let source = &event.source;
    let skill = event.auto_skill.as_ref().map(|skill| match skill {
        crate::AutoSkill::One(name) => serde_json::json!(name),
        crate::AutoSkill::Many(names) => serde_json::json!(names),
    });
    let reply = event.reply_to.as_ref();
    serde_json::json!({
        "text":event.text,"kind":event.kind.as_str(),"message":event.message_id,
        "edit":event.edit_revision,"update":event.platform_update_id,
        "source":[source.chat_id,source.chat_name,source.chat_kind.as_str(),source.chat_topic,source.thread_id,
            source.user_id,source.user_name,source.is_bot,source.message_id,source.shared_session],
        "actor":[event.user_id,event.user_name],
        "reply":[reply.and_then(|r|r.message_id.as_ref()),reply.and_then(|r|r.text.as_ref()),event.reply_expected],
        "prompt":event.channel_prompt,"skill":skill,
    })
}

#[test]
fn authorized_updates_keep_topics_actors_and_hidden_links() {
    use super::{entities::Bot, incoming::Routing};
    for (i, (mut input, answer)) in cases::<Value, Value>("incoming").into_iter().enumerate() {
        let cfg = settings(&input);
        let mut bot = Bot::new(123_456, "ExampleBot");
        let authorize = input["authorize"].as_bool();
        let mut routing = Routing::default();
        let event = routing
            .prepare(&cfg.gates, &mut input["update"], &|_, _, _, _, _| authorize)
            .unwrap()
            .and_then(|item| routing.admit(&mut bot, &cfg.gates, item, false));
        let actual = match event {
            None => Value::Null,
            Some(item) if item.observed => serde_json::json!({"observed":[item.event.text]}),
            Some(item) => event_record(&item.event),
        };
        assert_eq!(actual, answer, "Telegram incoming step {i}");
    }
}

#[test]
fn rich_markdown_preserves_literal_code_math_and_block_boundaries() {
    #[derive(Deserialize)]
    struct Source {
        text: String,
        limit: usize,
    }
    for (text, expected) in cases::<String, Value>("rich") {
        assert_eq!(markdown::rich::payload(&text), expected, "{text:?}");
    }
    for (step, expected) in cases::<Source, Vec<String>>("rich_chunks") {
        assert_eq!(
            markdown::rich::split(&step.text, step.limit),
            expected,
            "{:?}",
            step.text
        );
    }
}

mod callbacks;
mod certificate;
mod flow;
mod lifecycle;
mod peer;
mod random;
mod topics;
pub(super) mod uploads;
mod wire;

#[test]
fn hermes_group_bot_miss_defers_to_thread_authorization() {
    let cfg = settings(&serde_json::json!({"extra":{"allow_from":[111],"allow_bots":"all"}}));
    let mut input = serde_json::json!({"update_id":123,"message":{"message_id":17,"date":1_700_000_000,"from":{"id":222,"is_bot":true,"first_name":"Other"},"chat":{"id":-200,"type":"supergroup","is_forum":true},"is_topic_message":true,"message_thread_id":5,"text":"hello"}});
    let mut routing = super::incoming::Routing::default();
    let mut ordinary = input.clone();
    ordinary["message"]["chat"]["is_forum"] = serde_json::json!(false);
    ordinary["message"]["is_topic_message"] = serde_json::json!(false);
    let called = std::cell::Cell::new(false);
    routing
        .prepare(&cfg.gates, &mut ordinary, &|_, kind, _, _, thread| {
            called.set(true);
            assert_eq!((kind, thread), (crate::ChatKind::Group, None));
            Some(false)
        })
        .unwrap()
        .unwrap();
    assert!(called.replace(false));
    let item = routing
        .prepare(&cfg.gates, &mut input, &|user, kind, chat, bot, thread| {
            called.set(true);
            assert_eq!(
                (user, kind, chat, bot, thread),
                ("222", crate::ChatKind::Forum, "-200", true, Some("5"))
            );
            Some(false)
        })
        .unwrap()
        .unwrap();
    assert!(called.get());
    let mut bot = super::entities::Bot::new(123_456, "ExampleBot");
    assert!(routing.admit(&mut bot, &cfg.gates, item, false).is_none());
}
