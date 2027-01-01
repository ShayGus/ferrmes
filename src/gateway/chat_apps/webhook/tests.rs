//! What a webhook needs around the agent, without a server.

use ferrmes_storage::{AdmissionIntent, AdmissionRow, AdmissionStatus};
use ferrmes_types::Json;
use serde_json::{Value, json};

use super::{intake::is_same, mirror::find_in_index};

/// The hashes are those of `ingress_fingerprint` in Hermes for this delivery, the second one without the request.
#[test]
fn a_delivery_that_a_plugin_of_hermes_changed_is_known_by_its_hash() {
    let text = "Größe 1.0";
    let delivery = json!({"text": text, "native_text_v1": {
        "route": "agent:main:webhook",
        "event": {"message_id": "m1", "text": text},
        "webhook_identity": 1,
    }});
    let raw =
        json!({"title": "Größe", "size": 1.0, "many": [true, null, {"b": 1, "a": "\u{2028}"}]});
    let saved = |hash: &str| {
        let payload = json!({"text": "changed", "native_text_v1": {"webhook_identity": 1, "ingress_sha256": hash}});
        AdmissionRow {
            seq: 1,
            admission_id: String::new(),
            request_id: "m1".to_owned(),
            principal_id: String::new(),
            target_session_id: String::new(),
            payload: Json::from(payload),
            intent: AdmissionIntent::Queue,
            status: AdmissionStatus::Terminal,
            outcome: None,
            owner_epoch: None,
            generation: None,
            transcript_mark: None,
            queued_owner_epoch: None,
        }
    };
    let whole = saved("1489f4e4e856e656fe2774ca8263c916de72408b039fffaa61ac26b46486e72a");
    assert!(is_same(&whole, delivery.clone(), Some(&raw)));
    assert!(!is_same(&whole, delivery.clone(), None));
    let bare = saved("e967084a07c98a12ad37f30bff474cb5d9dd4104271dfb0fb7fbfdbc525e25ae");
    assert!(is_same(&bare, delivery, None));
}

/// The cases of `TestFindSessionId` in `tests/gateway/test_mirror.py` of Hermes, and two more of its code.
#[test]
fn an_older_version_of_hermes_has_its_chats_in_a_file() {
    let chat = |id: &str, origin: Value, month: u32| json!({"session_id": id, "origin": origin, "updated_at": format!("2026-0{month}-01T00:00:00")});
    let index = json!({
        "_README": chat("note", json!({"platform": "telegram", "chat_id": "12345"}), 9),
        "old": chat("old", json!({"platform": "telegram", "chat_id": "12345"}), 1),
        "new": chat("new", json!({"platform": "Telegram", "chat_id": 12345}), 2),
        "topic_a": chat("topic_a", json!({"platform": "telegram", "chat_id": "-1001", "thread_id": "10"}), 1),
        "topic_b": chat("topic_b", json!({"platform": "telegram", "chat_id": "-1001", "thread_id": "11"}), 2),
        "first": chat("first", json!({"platform": "telegram", "chat_id": "-7", "user_id": "ann"}), 1),
        "second": chat("second", json!({"platform": "telegram", "chat_id": "-7", "user_id": "ann"}), 1),
        "ann": chat("ann", json!({"platform": "telegram", "chat_id": "-5", "user_id": "ann"}), 1),
        "bob": chat("bob", json!({"platform": "telegram", "chat_id": "-5", "user_id": "bob"}), 2),
    });
    let find = |chat, thread| find_in_index(&index, "telegram", chat, thread);
    assert_eq!(find("12345", "").as_deref(), Some("new"));
    assert_eq!(find("-1001", "10").as_deref(), Some("topic_a"));
    assert_eq!(
        find("-7", "").as_deref(),
        Some("first"),
        "both are from the same moment"
    );
    assert_eq!(find("-5", ""), None, "two persons talk there");
    assert_eq!(find("1", ""), None);
}
