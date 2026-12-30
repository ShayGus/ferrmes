//! Compare the port to the recorded Hermes v1.0.8 adapter and local bridge.
//! All transport calls stay inside the synthetic socket.
mod channel;
mod health;
pub(super) mod socket;
mod standalone;

use std::{fs, path::Path, sync::Arc};

use regex::Regex;
use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

use super::{WhatsAppChannel, WhatsAppSettings, format, identity, s, settings};
use crate::{
    ChatKind, MessageEvent, Proxies,
    testing::{Recorder, read_branded_json, read_json},
};

pub(super) fn cases() -> Value {
    read_json("whatsapp_cases.json")
}
pub(super) fn answers() -> Value {
    read_branded_json("whatsapp_answers.json")
}

pub(super) fn home() -> TempDir {
    let dir = tempdir().unwrap();
    let session = dir.path().join("platforms/whatsapp/session");
    fs::create_dir_all(&session).unwrap();
    let cases = cases();
    for (key, value) in cases["mappings"].as_object().unwrap() {
        fs::write(
            session.join(format!("lid-mapping-{key}.json")),
            value.to_string(),
        )
        .unwrap();
    }
    for (file, value) in cases["files"].as_object().unwrap() {
        let target = dir.path().join(file);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, value.as_str().unwrap()).unwrap();
    }
    dir
}

pub(super) fn read(dir: &Path, case: &Value) -> WhatsAppSettings {
    let mut env = case["variables"].clone();
    env["HOME"] = json!(dir);
    env["HERMES_GATEWAY_LOCK_DIR"] = json!(dir.join("locks"));
    let extra = case["extra"].as_object().cloned().unwrap_or_default();
    WhatsAppSettings::read(dir.to_owned(), &extra, move |name| {
        env[name].as_str().map(str::to_owned)
    })
    .unwrap()
}

pub(super) fn channel(dir: &Path, case: &Value) -> WhatsAppChannel {
    let gateway = Arc::new(Recorder::new(&json!({}), Proxies::default()));
    WhatsAppChannel::new(read(dir, case), gateway)
}

fn localized(value: &Value, root: &Path) -> Value {
    serde_json::from_str(&value.to_string().replace("$HOME", root.to_str().unwrap())).unwrap()
}

fn recorded(value: &Value, root: &Path) -> Value {
    let normalized = value.to_string().replace(root.to_str().unwrap(), "$HOME");
    let path = Regex::new(r"/(doc|img|vid|aud|sticker)_[0-9a-f]{12}([_.])").unwrap();
    serde_json::from_str(&path.replace_all(&normalized, "/${1}_ID$2")).unwrap()
}

fn project(event: Option<&MessageEvent>) -> Value {
    let Some(event) = event else {
        return Value::Null;
    };
    let source = &event.source;
    let reply = event.reply_to.clone().unwrap_or_default();
    let fields = event.whatsapp.as_ref().unwrap();
    let mut metadata = json!({});
    if let Some(kind) = &fields.native_type {
        metadata["whatsapp_native_type"] = json!(kind);
    }
    if let Some(native) = &fields.native {
        metadata["whatsapp_native"] = native.clone();
    }
    if fields.from_owner {
        metadata["whatsapp_from_owner"] = json!(true);
    }
    let files: Vec<_> = event
        .attachments
        .iter()
        .map(|f| json!([f.path, f.media_type]))
        .collect();
    json!({
        "text":event.text,"kind":event.kind.as_str(),"chat_id":source.chat_id,"chat_name":source.chat_name,
        "chat_kind":if source.chat_kind==ChatKind::Group{"group"}else{"dm"},
        "user_id":source.user_id,"user_name":source.user_name,"id":event.message_id,"source_id":source.message_id,
        "attachments":files,"inlined":event.media_text_inlined,
        "reply":[reply.message_id,reply.text,reply.author_id,reply.is_own],
        "metadata":metadata,"reply_expected":event.reply_expected,
    })
}

#[test]
fn formatting_and_web_versions_match_hermes() {
    let data = cases();
    let expected = answers();
    for (idx, text) in data["format"].as_array().unwrap().iter().enumerate() {
        assert_eq!(
            format::message(s(text)),
            expected["format"][idx],
            "format case {idx}"
        );
    }
    for (idx, version) in data["versions"].as_array().unwrap().iter().enumerate() {
        let actual = version_answer(version);
        assert_eq!(actual, expected["versions"][idx], "web_version case {idx}");
    }
}

fn version_answer(version: &Value) -> Value {
    match settings::web_version(version) {
        Ok(Some((text, _))) => json!(text),
        Ok(None) => json!(""),
        Err(error) => json!({"error":error}),
    }
}

#[test]
#[ignore = "requires the test-kit Python and Hermes pin"]
fn generated_formatting_targets_and_pins_match_hermes() {
    use crate::testing::{Oracle, compare_generated};
    use proptest::prelude::*;

    let tokens = prop::sample::select(vec![
        "## ",
        "a",
        "**",
        "*",
        "__",
        "~~",
        " ",
        "\n",
        "\t",
        "⚡",
        "`",
        "```",
        " [label](url)",
        "\u{feff}",
        "\u{200b}",
        "\u{a0}",
        "عربي",
    ]);
    let markdown =
        prop::collection::vec(tokens, 0..40).prop_map(|pieces| json!(["format", pieces.concat()]));
    let targets = "[0123456789１٢٠ +().:@a-z\\t-]{0,42}".prop_map(|text| json!(["target", text]));
    let versions = prop_oneof![
        "[0123456789 .+a-]{0,20}".prop_map(|text| json!(text)),
        prop::collection::vec(-2i64..=4_294_967_300, 0..5).prop_map(|parts| json!(parts)),
        (any::<u32>(), any::<u32>(), any::<u32>())
            .prop_map(|(a, b, c)| json!(format!(" {a}.{b}.{c} "))),
    ]
    .prop_map(|version| json!(["version", version]));
    let oracle = Oracle::start("whatsapp_oracle.py", &["--generated"]);
    compare_generated(
        prop_oneof![markdown, targets, versions],
        oracle,
        |case| match s(&case[0]) {
            "format" => json!(format::message(s(&case[1]))),
            "target" => json!(identity::target(s(&case[1]))),
            "version" => version_answer(&case[1]),
            other => panic!("unknown fixture {other}"),
        },
    );
}

#[tokio::test]
async fn group_mentions_follow_live_profile_settings_and_recorded_patterns() {
    use crate::testing::Log;
    use std::sync::Mutex;

    let home = home();
    let data = cases();
    let mut results = Vec::new();
    for case in data["group_mentions"].as_array().unwrap() {
        let variables = Arc::new(Mutex::new(case["variables"].clone()));
        let profile = variables.clone();
        Log::start();
        let settings = WhatsAppSettings::read(
            home.path().to_owned(),
            case["extra"].as_object().unwrap(),
            move |name| profile.lock().unwrap()[name].as_str().map(str::to_owned),
        )
        .unwrap();
        let gateway = Arc::new(Recorder::new(&json!({}), Proxies::default()));
        let channel = WhatsAppChannel::new(settings, gateway);
        let mut received = Vec::new();
        for step in case["steps"].as_array().unwrap() {
            if let Some(changes) = step["update"].as_object() {
                let mut values = variables.lock().unwrap();
                for (key, value) in changes {
                    values[key] = value.clone();
                }
            }
            let event = channel.adapter.receive(step["message"].clone()).await;
            received.push(event.map(|event| event.text));
        }
        let log: Vec<_> = Log::lines()
            .into_iter()
            .filter(|line| line.contains(" gateway.platforms.whatsapp_common: "))
            .collect();
        results.push(json!({"log": log, "received": received}));
    }
    assert_eq!(results.len(), 6);
    pretty_assertions::assert_eq!(Value::Array(results), answers()["group_mentions"]);
}

#[tokio::test]
async fn jid_targets_and_profile_aliases_match_hermes() {
    let home = home();
    let session = home.path().join("platforms/whatsapp/session");
    let data = cases();
    let expected = answers();
    for (idx, value) in data["targets"].as_array().unwrap().iter().enumerate() {
        assert_eq!(identity::target(s(value)), expected["targets"][idx]);
    }
    for (idx, value) in data["aliases"].as_array().unwrap().iter().enumerate() {
        assert_eq!(
            json!(identity::aliases(&session, s(value)).await),
            expected["aliases"][idx]
        );
    }
}

#[test]
fn config_and_scoped_variables_match_hermes() {
    let home = home();
    let data = cases();
    let expected = answers();
    for (index, case) in data["settings"].as_array().unwrap().iter().enumerate() {
        let cfg = read(home.path(), case);
        let value = json!({
            "adapter_prefix":cfg.adapter_prefix,"bridge_prefix":cfg.bridge_prefix,"limit":cfg.chunk_limit(),
            "dm":cfg.direct.policy.as_str(),"group":cfg.groups.policy.as_str(),
            "allowed":cfg.direct.ids,"groups":cfg.groups.ids,"receipts":cfg.receipts,
            "mention":cfg.require_mention(),"delay":cfg.delays.text.as_secs_f64(),"split_delay":cfg.delays.split.as_secs_f64(),
        });
        let mut expected_case = expected["settings"][index].clone();
        if expected_case["adapter_prefix"].as_str() == Some("❖ *ferrmes*\n────────────\n")
            && let Some(limit) = expected_case["limit"].as_u64()
        {
            // "☤ *Hermes Agent*" -> "❖ *ferrmes*" shortens the default prefix by 5 bytes (ferrmes-mma.48).
            let delta = ("☤ *Hermes Agent*".len() - "❖ *ferrmes*".len()) as u64;
            expected_case["limit"] = json!(limit + delta);
        }
        pretty_assertions::assert_eq!(value, expected_case, "settings case {index}");
    }
}

#[tokio::test]
async fn adapter_intake_matches_hermes() {
    let home = home();
    let data = cases();
    let expected = answers();
    for (index, case) in data["inbound"].as_array().unwrap().iter().enumerate() {
        let adapter = channel(home.path(), case).adapter;
        for (i, event) in case["messages"].as_array().unwrap().iter().enumerate() {
            let result = adapter.receive(localized(event, home.path())).await;
            let answer = recorded(&project(result.as_ref()), home.path());
            pretty_assertions::assert_eq!(
                answer,
                expected["inbound"][index][i],
                "adapter case {index}/{i}"
            );
        }
    }
}
