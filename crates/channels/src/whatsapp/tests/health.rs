use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::{answers, cases, channel, home, s, socket};
use crate::{ChannelSettings, Gateway, MessageEvent, Platform, Proxies, testing::Recorder};

#[derive(Default)]
struct StatusLog(Mutex<Vec<Value>>);
impl Gateway for StatusLog {
    fn handle_message(&self, _event: MessageEvent) {
        unreachable!("session health is not a chat")
    }
    fn await_typed_answer(&self, _question_id: &str) {}
    fn settings(&self) -> ChannelSettings {
        Recorder::new(&Value::Null, Proxies::default()).settings
    }
    fn set_degraded(&self, platform: Platform, reason: Option<(&'static str, &str)>) {
        assert_eq!(platform, Platform::WhatsApp);
        if let Some((code, _)) = reason {
            assert_eq!(code, "whatsapp_session_desync");
        }
        self.0
            .lock()
            .unwrap()
            .push(json!(reason.map(|(_, text)| text)));
    }
}

#[test]
fn decrypt_errors_degrade_before_dispatch_and_only_pairwise_success_recovers() {
    let home = home();
    let profile = channel(home.path(), &json!({}));
    let gateway = StatusLog::default();
    let bridge = socket::bridge(&profile, Arc::default());
    let expected = answers();
    let mut changes = Vec::new();
    let mut prior = Value::Null;
    for (index, step) in cases()["health"].as_array().unwrap().iter().enumerate() {
        let now = 1_764_700_000_000 + i64::try_from(index).unwrap();
        let mut state = bridge.state();
        state.enqueue(json!({"messageId":"broken"}));
        if step.is_null() {
            state.health.decrypted(now);
        } else {
            state
                .health
                .failed(s(&step[0]), s(&step[1]), s(&step[2]), now);
        }
        let change = state.health.change();
        drop(state);
        if let Some(change) = change {
            change.notify(&gateway);
        }
        let answer = &expected["health"][index];
        let degraded = &answer["degraded"];
        if prior != *degraded {
            changes.push(degraded.clone());
            prior = degraded.clone();
        }
        assert_eq!(*gateway.0.lock().unwrap(), changes);
        let health = bridge.health();
        assert_eq!(health["status"], "connected");
        assert_eq!(health["healthy"], degraded.is_null());
        assert_eq!(health["decrypt"], answer["snapshot"]);
        let mut state = bridge.state();
        let first = state.drain();
        assert_eq!(first[0]["messageId"], "broken");
        assert_eq!(first[1]["event"], "session_health");
        assert_eq!(first[1]["hint"] == "", degraded.is_null());
        assert_eq!(state.drain(), first[1..]);
        assert!(state.health.change().is_none());
    }
}
