//! The expected values come from `test-kit/relay_oracle.py`. All services in
//! these tests bind to ephemeral loopback ports and use invented identities.

mod account;
mod files;
mod lifecycle;
mod server;
mod wire;
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::{Value, json};
use std::{path::Path, sync::Arc, time::Duration};

use super::{
    RelayDescriptor, RelaySettings, auth,
    context::{Arrival, Context},
    discord,
    driver::{self, Backoff, Redial},
    event::{self, Incoming},
    http,
    line::End,
    media,
    settings::{nonempty, text},
    socket,
};
use crate::{
    Admission, Proxies,
    testing::{Recorder, read_json},
};

fn cases(kind: &str) -> Vec<(Value, Value)> {
    let data = |file| read_json::<Value>(file)[kind].as_array().unwrap().clone();
    let input = data("relay_cases.json");
    let answers = data("relay_answers.json");
    assert_ne!(input, Vec::<Value>::new(), "empty relay fixture for {kind}");
    assert_eq!(input.len(), answers.len());
    input.into_iter().zip(answers).collect()
}

fn settings(home: &Path, config: &Value, env: &Value) -> RelaySettings {
    let variables = env.clone();
    let mut settings = RelaySettings::read(home.to_owned(), config, move |key| {
        variables[key].as_str().map(str::to_owned)
    });
    settings.hostname = "fixture".into();
    settings
}

fn recorder() -> Arc<Recorder> {
    Arc::new(Recorder::new(&Value::Null, Proxies::default()))
}

fn project(incoming: &Incoming) -> Value {
    let event = &incoming.event;
    let src = &event.source;
    let relay = src.relay.as_ref().unwrap();
    let files = &event.attachments;
    let reply = event.reply_to.clone().unwrap_or_default();
    let source = json!({
        "chat_id":src.chat_id,"chat_type":src.chat_kind.as_str(),"chat_name":src.chat_name,
        "user_id":src.user_id,"user_name":src.user_name,"thread_id":src.thread_id,"chat_topic":src.chat_topic,
        "user_id_alt":relay.user_id_alt,"chat_id_alt":relay.chat_id_alt,"scope_id":relay.scope_id,
        "parent_chat_id":relay.parent_chat_id,"message_id":src.message_id,"profile":relay.profile,
        "auto_thread_created":relay.auto_thread_created,"auto_thread_initial_name":relay.auto_thread_initial_name,
        "prospective_thread_id":relay.prospective_thread_id,"delivered_via_upstream_relay":true
    });
    json!({
        "text":event.text,"kind":event.kind.as_str(),"id":event.message_id,
        "platform":src.platform.as_str(),"source":source,
        "reply":[reply.message_id,reply.text,reply.author_name,reply.is_own],
        "media":[files.iter().map(|f|&f.path).collect::<Vec<_>>(),
                 files.iter().map(|f|&f.media_type).collect::<Vec<_>>(),
                 files.iter().map(|f|f.original_name.as_deref().unwrap_or_default()).collect::<Vec<_>>(),event.media_text_inlined],
        "context":event.channel_context,"prompt":incoming.prompt.is_some()
    })
}

fn forward(case: &Value) -> Value {
    json!({"platform":"discord","profile":case["profile"],"bodyB64":BASE64_STANDARD.encode(case["body"].to_string())})
}

fn descriptor(input: &Value) -> Value {
    let Ok(descriptor) = serde_json::from_value::<RelayDescriptor>(input.clone()) else {
        return Value::Null;
    };
    assert!(descriptor.max_message_length() > 0);
    let operations = [
        "send",
        "edit",
        "typing",
        "follow_up",
        "send_media",
        "delete",
        "prompt",
    ];
    json!({"descriptor":descriptor,"ops":operations.map(|op|descriptor.supports_op(op))})
}

fn options(settings: &RelaySettings) -> Value {
    let (fronted, exclusive) = settings.channel_view();
    let ids = settings.identities();
    let policies = ids
        .iter()
        .map(|id| settings.relevance_policy(&id.platform))
        .collect::<Vec<_>>();
    let bots = ids
        .iter()
        .map(|id| settings.shared_bot_url(&id.platform, Some("a=b: ")))
        .collect::<Vec<_>>();
    json!({
        "url":settings.url(),"disabled":settings.disabled(),"fronted":fronted,"exclusive":exclusive,
        "identities":ids.iter().map(|id|(&id.platform,&id.bot_id)).collect::<Vec<_>>(),
        "policies":policies,"bots":bots,"endpoint":nonempty(settings.setting("relay_endpoint").trim_end_matches('/')),
        "wake":nonempty(settings.setting("relay_wake_url").trim_end_matches('/')),
        "instance":nonempty(&settings.setting("relay_instance_id")),"display":settings.display_name(),
        "routes":settings.route_keys(),"drain":settings.disconnect_grace(Duration::ZERO).as_secs_f64()
    })
}

fn evaluate(kind: &str, input: &Value) -> Value {
    match kind {
        "extensions" => json!(socket::validate_extensions(input.as_str().unwrap()).is_ok()),
        "event" => project(&Incoming::decode(input)),
        "discord" => discord::interaction(&forward(input))
            .as_ref()
            .map_or(Value::Null, project),
        "auth" => json!(auth::token(
            &text(&input["payload"]),
            &text(&input["secret"]),
            input["now"].as_i64().unwrap(),
            input["ttl"].as_i64().unwrap()
        )),
        "descriptor" => descriptor(input),
        "settings" => options(&settings(Path::new("."), &input["config"], &input["env"])),
        "url" => json!([
            socket::dial_url(&text(input)),
            http::media_base(&text(input)).unwrap_or_else(|err| err)
        ]),
        "origin" => json!(media::is_rehost(&text(&input[0]), &text(&input[1]))),
        "filename" => json!(event::clean_filename(input.as_str().unwrap_or_default())),
        "disposition" => json!(media::disposition(input.as_str().unwrap()).unwrap_or_default()),
        _ => panic!("unknown oracle operation {kind}"),
    }
}

#[test]
fn recorded_identity_settings_auth_descriptors_and_wire_events() {
    for kind in [
        "extensions",
        "event",
        "discord",
        "auth",
        "descriptor",
        "settings",
        "url",
        "origin",
        "filename",
        "disposition",
    ] {
        for (input, answer) in cases(kind) {
            assert_eq!(evaluate(kind, &input), answer, "{kind} {input}");
        }
    }
}

#[tokio::test]
async fn media_names_mime_and_inline_markers_follow_their_url() {
    let home = tempfile::tempdir().unwrap();
    let config = settings(
        home.path(),
        &Value::Null,
        &json!({"GATEWAY_RELAY_URL":"https://connector.test","GATEWAY_RELAY_ID":"gw","GATEWAY_RELAY_SECRET":"fixture"}),
    );
    let service = media::Media::new(&config).unwrap();
    for (case, answer) in cases("localize") {
        let mut incoming = Incoming::decode(&case["event"]);
        if let Some(flags) = case.get("flags") {
            incoming.event.media_text_inlined = serde_json::from_value(flags.clone()).unwrap();
        }
        // The injected resolver refuses external hosts before any dial.
        media::localize(
            &config,
            (case["enabled"] == true).then_some(&service),
            &mut incoming.event,
        )
        .await;
        assert_eq!(project(&incoming), answer);
    }
}

#[tokio::test(start_paused = true)]
async fn redial_windows_count_1013_and_reset_only_after_a_minute() {
    for (case, answer) in cases("backoff") {
        let mut backoff = Backoff::default();
        let mut records = Vec::new();
        for row in case.as_array().unwrap() {
            if let Some(age) = row[0].as_u64() {
                backoff.up();
                tokio::time::advance(Duration::from_secs(age)).await;
                backoff.up();
            }
            backoff.down(serde_json::from_value(row[1].clone()).unwrap());
            records.push(json!([
                Duration::from_secs(backoff.window()).as_secs_f64(),
                backoff.next(0.5).as_secs_f64()
            ]));
        }
        assert_eq!(json!(records), answer);
    }
}

#[test]
fn unauthorized_close_has_distinct_boot_expiration_and_revocation_outcomes() {
    let mut end = End {
        code: Some(4401),
        ..End::default()
    };
    assert_eq!(driver::redial(&end, false, false, false), Redial::Missing);
    assert_eq!(driver::redial(&end, true, false, false), Redial::Backoff);
    assert_eq!(driver::redial(&end, true, true, false), Redial::Immediate);
    assert_eq!(driver::redial(&end, true, true, true), Redial::Revoked);
    end.reason = "expired".into();
    assert_eq!(driver::redial(&end, true, true, true), Redial::Backoff);
}

/// Whether the gateway takes the message, at once or later.
pub(super) async fn takes(context: &Context, incoming: Incoming) -> bool {
    match context.inbound(incoming).await {
        Arrival::Taken => true,
        Arrival::Refused => false,
        Arrival::Admitting(admission) => admission.await != Admission::Retry,
    }
}

#[tokio::test]
async fn replay_fifo_is_bounded_and_independent_of_media_and_prompt_answers() {
    let home = tempfile::tempdir().unwrap();
    let gateway = recorder();
    let context = Context::new(
        settings(home.path(), &Value::Null, &Value::Null),
        gateway.clone(),
    );
    let incoming = |id: &str, platform: &str| {
        Incoming::decode(&json!({
            "source":{"chat_id":"c","platform":platform},"message_id":id,"text":"hello"
        }))
    };
    for n in 0..512 {
        assert!(takes(&context, incoming(&n.to_string(), "slack")).await);
    }
    crate::testing::Log::start();
    assert!(takes(&context, incoming("0", "slack")).await);
    assert!(crate::testing::Log::lines().iter().any(|line| line
        == "INFO gateway.relay.adapter: relay inbound dropped as replay (dedupe key=slack:c:0)"));
    assert_eq!(gateway.events.lock().unwrap().len(), 512);
    assert!(takes(&context, incoming("0", "telegram")).await);
    assert!(takes(&context, incoming("0", "slack")).await);
    for _ in 0..2 {
        assert!(takes(&context, incoming("", "slack")).await);
    }
    let mut prompt = incoming("answer", "slack");
    prompt.prompt = Some(("other.123".into(), "once".into()));
    assert!(takes(&context, prompt).await);
    assert_eq!(gateway.events.lock().unwrap().len(), 516);
}

#[tokio::test]
async fn session_authority_receives_repeated_messages_but_not_repeated_commands() {
    let home = tempfile::tempdir().unwrap();
    let gateway = recorder();
    let context = Context::new(
        settings(home.path(), &Value::Null, &Value::Null).with_session_authority(true),
        gateway.clone(),
    );
    crate::testing::Log::start();
    for _ in 0..2 {
        for text in ["ordinary", "/help", "/", "/ some text", "/@bot"] {
            let event = json!({"source":{"chat_id":"c"},"message_id":"1","text":text});
            assert!(takes(&context, Incoming::decode(&event)).await);
        }
    }
    let events = gateway.events.lock().unwrap();
    assert_eq!(events.len(), 9);
    assert!(
        events[2..]
            .iter()
            .all(|event| event.timestamp == std::time::UNIX_EPOCH)
    );
    assert_eq!(events[0].timestamp, std::time::UNIX_EPOCH);
    assert!(events[0].received_at > events[0].timestamp);
    assert_ne!(events[1].timestamp, std::time::UNIX_EPOCH);
    assert_eq!(events[2].timestamp, std::time::UNIX_EPOCH);
    assert_eq!(
        crate::testing::Log::lines()
            .iter()
            .filter(|line| line.contains("relay inbound dropped as replay"))
            .count(),
        1
    );
}

#[test]
#[ignore = "requires the test-kit Python and Hermes pin"]
fn generated_relay_decisions_match_hermes() {
    use crate::testing::{Oracle, compare_generated};
    use proptest::prelude::*;
    let commands = (
        prop::sample::select(vec![
            "new", "unknown", "help", "compact", "topup", "model", "/plugin", "",
        ]),
        "[a-zA-Z0-9 _:/⚡\\t]{0,16}",
        any::<bool>(),
    )
        .prop_map(|(word, tail, reply)| {
            json!({"kind": "event", "value": {
                "source": {
                    "platform": "slack", "chat_id": "C",
                    "user_display_name": tail, "user_handle": "handle"
                },
                "text": format!(" /hermes {word} {tail}"),
                "reply_to": {"is_own": reply}
            }})
        });
    let files = "[a-zA-Z0-9_. /\\\\\\r\\n\\u{202e}⚡]{0,300}"
        .prop_map(|value| json!({"kind":"filename","value":value}));
    let auth = ("[a-zA-Z0-9_:⚡]{0,24}", "[a-zA-Z0-9:.]{1,50}", -1i64..400).prop_map(
        |(payload, key, ttl)| {
            json!({"kind": "auth", "value": {
                "payload": payload, "secret": key, "now": 1_700_000_000, "ttl": ttl
            }})
        },
    );
    let oracle = Oracle::start("relay_oracle.py", &["--generated"]);
    compare_generated(prop_oneof![commands, files, auth], oracle, |case| {
        evaluate(case["kind"].as_str().unwrap(), &case["value"])
    });
}

#[tokio::test]
async fn hermes_single_profile_keeps_egress_only() {
    let home = tempfile::tempdir().unwrap();
    for (runner, multiplex, expected) in [
        (false, false, Some("work")),
        (true, false, None),
        (true, true, Some("work")),
    ] {
        let gateway = recorder();
        let config = if multiplex {
            json!({"multiplex_profiles":true})
        } else {
            json!({})
        };
        let context = Context::new(
            settings(home.path(), &config, &Value::Null).with_session_authority(runner),
            gateway.clone(),
        );
        assert!(takes(&context, Incoming::decode(&json!({"source":{"platform":"telegram","chat_id":"14","profile":"work"},"text":"hello"}))).await);
        assert_eq!(context.route("14").profile.as_deref(), Some("work"));
        assert_eq!(
            gateway.events.lock().unwrap()[0]
                .source
                .relay
                .as_ref()
                .unwrap()
                .profile
                .as_deref(),
            expected
        );
    }
}

#[tokio::test]
async fn hermes_discord_labels_survive_restart_by_scope() {
    let home = tempfile::tempdir().unwrap();
    let gateway = recorder();
    let profile = settings(
        home.path(),
        &json!({"platforms":{"discord":{"extra":{"allow_admin_from":"sender"}}}}),
        &Value::Null,
    )
    .with_session_authority(true);
    let first = Context::new(profile.clone(), gateway.clone());
    let mut event = json!({"source":{"platform":"discord","chat_id":"c","user_id":"sender","scope_id":"tenant","chat_name":"garden","chat_topic":"flowers"},"text":"hi"});
    assert!(takes(&first, Incoming::decode(&event)).await);
    drop(first);
    event["source"]["chat_name"] = Value::Null;
    event["source"]["chat_topic"] = Value::Null;
    event["text"] = json!("/help");
    let after = Context::new(profile.clone(), gateway.clone());
    after.interaction(Incoming::decode(&event)).await;
    event["source"]["scope_id"] = json!("other");
    after.interaction(Incoming::decode(&event)).await;
    let other = Context::new(profile, gateway.clone());
    event["source"]["chat_name"] = json!("renamed");
    assert!(takes(&other, Incoming::decode(&event)).await);
    event["source"]["chat_name"] = Value::Null;
    after.interaction(Incoming::decode(&event)).await;
    event["source"]["scope_id"] = json!("tenant");
    event["source"]["chat_name"] = json!("renamed");
    assert!(takes(&other, Incoming::decode(&event)).await);
    event["source"]["chat_name"] = Value::Null;
    after.interaction(Incoming::decode(&event)).await;
    let events = gateway.events.lock().unwrap();
    assert!(events[4].source.chat_name.is_none());
    assert_eq!(events[6].source.chat_name.as_deref(), Some("garden"));
    assert_eq!(events[1].source.chat_name.as_deref(), Some("garden"));
    assert_eq!(events[1].source.chat_topic.as_deref(), Some("flowers"));
    assert!(events[2].source.chat_name.is_none());
    assert_eq!(events[2].timestamp, std::time::UNIX_EPOCH);
}

#[tokio::test]
async fn hermes_slack_drafts_and_finals_respect_explicit_unfurl_hints() {
    let home = tempfile::tempdir().unwrap();
    for key in ["unfurl_links", "unfurl_media"] {
        for flag in [false, true] {
            let mut profile = settings(
                home.path(),
                &Value::Null,
                &json!({"GATEWAY_RELAY_PLATFORMS":"slack"}),
            );
            profile.extra = json!({"slack":{(key):flag}});
            let mut channel = super::RelayChannel::new(profile, recorder());
            let desc = &mut Arc::get_mut(&mut channel.context).unwrap().initial;
            desc.platform = "slack".into();
            desc.supports_draft_streaming = true;
            desc.supported_ops = vec!["draft".into()];
            assert!(!channel.supports_draft_streaming("C"));
            assert!(
                channel
                    .send_draft("C", 1, "draft", Value::Null)
                    .await
                    .is_err()
            );
            let link = "https://example.test";
            assert_eq!(
                channel.prefers_fresh_final_streaming(link, &Value::Null, Some("C")),
                flag
            );
            assert!(!channel.prefers_fresh_final_streaming(
                link,
                &json!({"platform":"discord"}),
                None
            ));
            assert!(!channel.prefers_fresh_final_streaming("no link", &Value::Null, None));
        }
    }
}

#[test]
fn hermes_slack_parent_uses_active_gateway_commands() {
    for (section, key, cmd) in [
        ("display", "tool_progress_command", "verbose"),
        ("skills", "write_approval", "skills"),
    ] {
        let raw = json!({"source":{"platform":"slack"},"text":format!("/hermes {cmd} all")});
        assert_eq!(Incoming::decode(&raw).event.text, format!("{cmd} all"));
        let config = json!({(section):{(key):true}});
        let event = Incoming::configured(&raw, &config).event;
        assert_eq!(event.text, format!("/{cmd} all"));
        assert_eq!(event.kind, crate::MessageKind::Command);
    }
}
