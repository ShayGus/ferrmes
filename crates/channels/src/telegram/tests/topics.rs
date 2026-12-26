//! Named topics, thread IDs saved since the boot-time snapshot, and the
//! distinction between configured targets and topics seen in messages.

use std::{fs, sync::Arc};

use serde_json::{Value, json};

use super::{cases, peer::Peer, wire::recorder};
use crate::{
    TelegramChannel,
    telegram::{api::Api, runtime::Link},
};

fn value(step: &Value, index: usize) -> &str {
    step[index].as_str().unwrap()
}

async fn exercise(input: &Value, peer: &Peer, api: &Arc<Api>) -> Vec<Value> {
    let connect = || {
        let channel = peer.channel(input, recorder());
        channel.live.send_replace(Link::Live(Arc::clone(api)));
        channel
    };
    let mut channel = connect();
    let mut answers = Vec::new();
    for step in input["steps"].as_array().unwrap() {
        let answer = match value(step, 0) {
            "setup" => {
                channel.core.setup_topics(api).await;
                continue;
            }
            "replace" => {
                channel = connect();
                continue;
            }
            "list" => targets(&channel).await,
            "ensure" => json!(
                channel
                    .ensure_dm_topic(value(step, 1), value(step, 2), step[3] == true)
                    .await
            ),
            "handoff" => json!(
                channel
                    .create_handoff_thread(value(step, 1), value(step, 2))
                    .await
            ),
            "rename" => {
                channel
                    .rename_dm_topic(value(step, 1), step[2].as_i64().unwrap(), value(step, 3))
                    .await
                    .unwrap();
                continue;
            }
            "info" => channel
                .core
                .topics
                .lock()
                .await
                .info(
                    peer.home.path(),
                    value(step, 1),
                    value(step, 2).parse().unwrap(),
                )
                .await
                .unwrap_or_default(),
            "cache" => {
                channel.core.topics.lock().await.remember(
                    value(step, 1),
                    value(step, 3),
                    value(step, 2).parse().unwrap(),
                    false,
                );
                continue;
            }
            other => panic!("unknown topic operation {other}"),
        };
        answers.push(answer);
    }
    answers
}

async fn targets(channel: &TelegramChannel) -> Value {
    let values:Vec<_>=channel.configured_channels().await.into_iter().map(|target|json!({
        "id":target.id,"thread_id":target.thread_id,"type":target.kind.as_str(),"name":target.name
    })).collect();
    Value::Array(values)
}

#[tokio::test]
async fn topic_creation_directory_and_atomic_yaml_updates_match_hermes() {
    let samples = cases::<Value, Value>("topics")
        .into_iter()
        .chain(cases("topic_flow"));
    for (input, expected) in samples {
        let peer = Peer::new(&input).await;
        let profile = peer.home.path().join("config.yaml");
        if let Some(raw) = input["raw"].as_str() {
            fs::write(&profile, raw).unwrap();
        } else if let Some(saved) = input.get("saved") {
            fs::write(&profile, saved.to_string()).unwrap();
        }
        let channel = peer.channel(&input, recorder());
        let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
        let answers = exercise(&input, &peer, &api).await;
        assert_eq!(json!(peer.take()), expected["calls"], "{input}");
        assert_eq!(json!(answers), expected["answers"], "{input}");
        let saved = if profile.exists() {
            let text = fs::read_to_string(profile).unwrap();
            if let Some(raw) = expected["raw"].as_str() {
                assert_eq!(text, raw, "{input}");
            }
            ferrmes_yaml::safe_load(&text).unwrap().to_json()
        } else {
            Value::Null
        };
        assert_eq!(saved, expected["saved"], "{input}");
        api.close().await;
        peer.close().await;
    }
}

#[derive(Default)]
struct Bindings(std::sync::Mutex<Vec<Value>>);

impl crate::Gateway for Bindings {
    fn handle_message(&self, _: crate::MessageEvent) {}
    fn await_typed_answer(&self, _: &str) {}
    fn settings(&self) -> crate::ChannelSettings {
        crate::Gateway::settings(recorder().as_ref())
    }
    fn prune_telegram_topic(&self, chat: &str, thread: &str, profile: Option<&str>) {
        self.0
            .lock()
            .unwrap()
            .push(json!({"chat_id":chat,"thread_id":thread,"profile_name":profile}));
    }
}

#[tokio::test]
async fn only_confirmed_deletions_prune_the_correct_profile_binding() {
    for (input, expected) in cases::<Value, Value>("pruning") {
        let peer = Peer::new(&input).await;
        let gateway = Arc::new(Bindings::default());
        let channel = peer.channel(&input, gateway.clone());
        channel.core.controls.seed(400);
        let api = Arc::new(Api::new(&channel.core.settings, None).await.unwrap());
        channel.live.send_replace(Link::Live(Arc::clone(&api)));
        let output = super::wire::operate(&peer, &channel, &input).await;
        assert_eq!(
            json!(*gateway.0.lock().unwrap()),
            expected["removed"],
            "{input}"
        );
        assert_eq!(json!(peer.take()), expected["calls"], "{input}");
        assert_eq!(output, expected["result"], "{input}");
        api.close().await;
        peer.close().await;
    }
}
