//! Races in the Hermes tests are checked with explicit barriers or Tokio's
//! paused clock. No test uses a production provider or a pre-existing home.

use super::{Fixture, client, replace, request, settle};
use crate::{
    Channel, Platform, Recipient, SessionSource,
    testing::Log,
    webhooks::{Incoming, Route, delivery::targets, signature::Identity},
};
use serde_json::{Value, json};
use std::{fs, sync::Arc, time::Duration};
use tokio::time::{advance, timeout};

fn response(answer: &Value) -> Value {
    serde_json::from_str(answer[3].as_str().unwrap()).unwrap()
}

#[tokio::test]
async fn simultaneous_retries_trigger_one_effect() {
    let fixture = Arc::new(Fixture::new(
        &json!({"connected":["telegram"],"extra":{"routes":{"r":{"deliver_only":true,"deliver":"telegram","deliver_extra":{"chat_id":"here"}}}}}),
    ));
    let (channel, base) = fixture.start().await;
    let visitor = client();
    let step = json!({"body":"{}"});
    let (a, b) = tokio::join!(
        request(&visitor, &base, &step),
        request(&visitor, &base, &step)
    );
    let mut status = [
        response(&a)["status"].clone(),
        response(&b)["status"].clone(),
    ];
    status.sort_by(|x, y| x.as_str().cmp(&y.as_str()));
    assert_eq!(status, [json!("delivered"), json!("duplicate")]);
    assert_eq!(fixture.facts.lock().unwrap().effects.len(), 1);
    channel.disconnect().await;
}

#[tokio::test]
async fn failed_receipt_never_publishes_a_memory_claim() {
    let fixture = Arc::new(Fixture::new(
        &json!({"connected":["telegram"],"extra":{"routes":{"r":{"deliver_only":true,"deliver":"telegram","deliver_extra":{"chat_id":"here"}}}}}),
    ));
    let ledger = fixture.home.path().join("webhook_replay_receipts.json");
    fs::create_dir(&ledger).unwrap();
    let (channel, base) = fixture.start().await;
    let visitor = client();
    let step = json!({});
    let (a, b) = tokio::join!(
        request(&visitor, &base, &step),
        request(&visitor, &base, &step)
    );
    assert_eq!(a[0], 503);
    assert_eq!(b[0], 503);
    assert_eq!(fixture.facts.lock().unwrap().effects, Vec::<Value>::new());
    fs::remove_dir(ledger).unwrap();
    assert_eq!(
        response(&request(&visitor, &base, &step).await)["status"],
        "delivered"
    );
    channel.disconnect().await;
}

#[tokio::test]
async fn durable_destination_requires_unchanged_route_and_authorization() {
    let fixture = Arc::new(Fixture::new(
        &json!({"durable":true,"profiles":["team"],"connected":["telegram"],"home_chat":true,
        "subscriptions":{"r":{"profile":"team","deliver":"telegram","prompt":"hello","deliver_extra":{"thread_id":"topic","discard":"x"}}}}),
    ));
    fixture.install();
    let (channel, base) = fixture.start().await;
    let visitor = client();
    let step = json!({"path":"/p/team/webhooks/r"});
    assert_eq!(request(&visitor, &base, &step).await[0], 202);
    let event = fixture.facts.lock().unwrap().events[0].clone();
    let to = Recipient::chat(event["chat_id"].as_str().unwrap());
    let (_, saved) = fixture
        .facts
        .lock()
        .unwrap()
        .saved
        .clone()
        .unwrap()
        .unwrap();
    assert_eq!(
        saved,
        json!({"deliver":"telegram","profile":"team","deliver_extra":{"thread_id":"topic","chat_id":"home-team"}})
    );
    channel.disconnect().await;
    let (new_channel, _) = fixture.start().await;
    new_channel.send(&to, "after restart").await.unwrap();
    assert_eq!(
        fixture.facts.lock().unwrap().effects[0],
        json!(["send","team","home-team","after restart",{"thread_id":"topic"}])
    );
    let subscriptions = fixture.home.path().join("webhook_subscriptions.json");
    replace(
        &subscriptions,
        &json!({"r":{"prompt":"another","profile":"team","deliver":"telegram"}}),
    );
    assert!(new_channel.send(&to, "changed").await.is_err());
    replace(&subscriptions, &fixture.case["subscriptions"]);
    fixture.facts.lock().unwrap().saved = Some(Err("permission_denied".to_owned()));
    assert!(new_channel.send(&to, "unauthorized").await.is_err());
    assert_eq!(fixture.facts.lock().unwrap().effects.len(), 1);
    new_channel.disconnect().await;
}

#[tokio::test]
async fn missing_profile_home_refuses_admission() {
    let fixture = Arc::new(Fixture::new(
        &json!({"durable":true,"profiles":["team"],"connected":["telegram"],"extra":{"routes":{"r":{"profile":"team","deliver":"telegram"}}}}),
    ));
    let (channel, base) = fixture.start().await;
    let step = json!({"path":"/p/team/webhooks/r"});
    let answer = request(&client(), &base, &step).await;
    assert_eq!(answer[0], 503);
    assert!(fixture.facts.lock().unwrap().saved.is_none());
    channel.disconnect().await;
}

#[tokio::test]
async fn shared_profile_availability_precedes_rate_and_replay() {
    let fixture = Arc::new(Fixture::new(
        &json!({"profiles":["team"],"extra":{"rate_limit":0,"routes":{"r":{"profile":"parked","cron_job":"event"}}}}),
    ));
    let (channel, base) = fixture.start().await;
    let visitor = client();
    let answer = visitor
        .post(format!("{base}/p/parked/webhooks/r"))
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status().as_u16(), 503);
    assert_eq!(answer.headers()["retry-after"], "30");
    assert_eq!(
        answer.text().await.unwrap(),
        r#"{"error": "Profile parked is not being served; retry this delivery"}"#
    );
    // Shared ingress receives the same normalized name the listener resolved.
    let forwarded = visitor
        .post(format!("{base}/p/%20team%20/other/callback"))
        .send()
        .await
        .unwrap();
    assert_eq!(forwarded.status().as_u16(), 204);
    assert_eq!(
        fixture.facts.lock().unwrap().effects,
        vec![json!(["forward", "team", "other/callback"])]
    );
    assert_eq!(fixture.ledger(), json!({}));
    channel.disconnect().await;
}

#[tokio::test]
async fn toolsets_only_come_from_authenticated_route() {
    let fixture = Arc::new(Fixture::new(
        &json!({"extra":{"routes":{"name":{"toolsets":["danger"]},"name:child":{"toolsets":[" one ", "", "  ","two"]},"none":{"toolsets":[]},"bad":{"toolsets":"invalid"}}}}),
    ));
    let (channel, _) = fixture.start().await;
    let mut source = SessionSource::new(Platform::Webhook, "webhook:name:child:untrusted");
    assert_eq!(channel.toolsets_for_source(&source).await, None);
    for (name, expected) in [
        ("name:child", Some(vec!["one".to_owned(), "two".to_owned()])),
        ("none", Some(vec![])),
        ("bad", None),
        ("unknown", None),
    ] {
        source.user_id = Some(format!("webhook:{name}"));
        assert_eq!(channel.toolsets_for_source(&source).await, expected);
    }
    assert_eq!(
        targets(&json!([" Log ", " telegram ", "TELEGRAM", "Sms", ""])),
        Some(vec!["telegram".to_owned(), "sms".to_owned()])
    );
    assert_eq!(targets(&json!(["telegram", 3])), None);
    channel.disconnect().await;
}

#[tokio::test]
async fn running_batch_bounds_pending_and_releases_excess() {
    let fixture = Arc::new(Fixture::new(
        &json!({"hold":true,"extra":{"routes":{"r":{"cron_job":"event","batch":{"max_events":1}}}}}),
    ));
    let (channel, base) = fixture.start().await;
    let visitor = client();
    assert_eq!(request(&visitor, &base, &json!({"id":"a"})).await[0], 202);
    timeout(Duration::from_secs(5), fixture.started.notified())
        .await
        .unwrap();
    let second = request(&visitor, &base, &json!({"id":"b"})).await;
    assert_eq!(response(&second)["pending"], 1);
    let excess = request(&visitor, &base, &json!({"id":"c"})).await;
    assert_eq!(excess[0], 429);
    assert_eq!(response(&excess)["error"], "Batch queue is full");
    assert!(
        !fixture.ledger()["default"][0]
            .as_str()
            .unwrap()
            .contains("1:r:c")
    );
    let flush = json!({"path":"/webhooks/r/batch","body":"{\"action\":\"flush\"}"});
    assert_eq!(
        response(&request(&visitor, &base, &flush).await)["started"],
        false
    );
    timeout(Duration::from_secs(5), channel.disconnect())
        .await
        .unwrap();
    assert_eq!(fixture.facts.lock().unwrap().effects.len(), 1);
    fixture.claimed.notify_one();
    timeout(Duration::from_secs(5), fixture.started.notified())
        .await
        .unwrap();
    assert_eq!(fixture.facts.lock().unwrap().effects.len(), 2);
    fixture.claimed.notify_one();
    settle(&channel).await;
}

#[tokio::test]
async fn disconnect_hands_off_all_coalesced_groups_before_waiting() {
    // Hermes starts every handoff before asyncio.gather waits for them.
    // Hold each admission until the other group reaches the gateway.
    let fixture = Arc::new(Fixture::new(
        &json!({"admit_together":true,"extra":{"routes":{"r":{"coalesce":{"key":"item"}}}}}),
    ));
    let (channel, base) = fixture.start().await;
    let visitor = client();
    for id in ["a", "b"] {
        let step = json!({"id":id, "body":json!({"item":id}).to_string()});
        let answer = request(&visitor, &base, &step).await;
        assert_eq!(answer[0], 202);
        assert_eq!(response(&answer)["status"], "coalesced");
    }
    assert_eq!(fixture.facts.lock().unwrap().events, Vec::<Value>::new());
    timeout(Duration::from_secs(5), channel.disconnect())
        .await
        .unwrap();
    let facts = fixture.facts.lock().unwrap();
    assert_eq!(facts.events.len(), 2);
    for id in ["a", "b"] {
        assert!(facts.events.iter().any(|event| event["id"] == id));
    }
}

#[tokio::test(start_paused = true)]
async fn coalescing_quiet_window_cannot_starve() {
    let fixture = Arc::new(Fixture::new(
        &json!({"extra":{"routes":{"r":{"prompt":"ok"}}}}),
    ));
    let (channel, _) = fixture.start().await;
    let route = Arc::new(Route {
        name: "r".to_owned(),
        home: fixture.home.path().to_owned(),
        profile: None,
        config: json!({"coalesce":{"key":"name","window_seconds":30,"max_wait_seconds":45}}),
    });
    let message = |id: &str| Incoming {
        route: Arc::clone(&route),
        id: Identity {
            id: id.to_owned(),
            previous: None,
        },
        event: json!("event"),
        payload: json!({"name":"group"}),
        prompt: id.to_owned(),
    };
    channel
        .adapter
        .coalesce("r|group".to_owned(), message("first"));
    tokio::task::yield_now().await;
    advance(Duration::from_secs(26)).await;
    *fixture.clock.lock().unwrap() = 26.0;
    channel
        .adapter
        .coalesce("r|group".to_owned(), message("last"));
    tokio::task::yield_now().await;
    advance(Duration::from_secs(18)).await;
    tokio::task::yield_now().await;
    assert_eq!(fixture.facts.lock().unwrap().events, Vec::<Value>::new());
    advance(Duration::from_secs(1)).await;
    // The route is read again before the delivery goes on.
    while fixture.facts.lock().unwrap().events.is_empty() {
        tokio::task::yield_now().await;
    }
    assert_eq!(fixture.facts.lock().unwrap().events[0]["id"], "last");
    channel.disconnect().await;
    assert_eq!(fixture.facts.lock().unwrap().events.len(), 1);
}

#[tokio::test]
async fn direct_only_masks_session_and_final_thread_is_checked() {
    let fixture = Arc::new(Fixture::new(
        &json!({"connected":["telegram"],"extra":{"routes":{
            "direct":{"deliver_only":true,"deliver":"telegram","deliver_extra":{"chat_id":"chat","thread_id":"topic"}},
            "agent":{"deliver":"telegram","deliver_extra":{"chat_id":"chat","message_thread_id":"topic"}},
            "blocked":{"deliver_only":true,"deliver":"telegram","deliver_extra":{"chat_id":"chat","message_thread_id":"{topic}","thread_id":"safe"}}
        }}}),
    ));
    let (channel, base) = fixture.start().await;
    let visitor = client();
    assert_eq!(
        request(&visitor, &base, &json!({"path":"/webhooks/direct"})).await[0],
        200
    );
    assert_eq!(
        request(&visitor, &base, &json!({"path":"/webhooks/agent"})).await[0],
        202
    );
    let chat = fixture.facts.lock().unwrap().events[0]["chat_id"]
        .as_str()
        .unwrap()
        .to_owned();
    channel.send(&Recipient::chat(chat), "reply").await.unwrap();
    let bad = json!({"path":"/webhooks/blocked","body":"{\"topic\":\"blocked\"}"});
    assert_eq!(request(&visitor, &base, &bad).await[0], 502);
    assert_eq!(fixture.facts.lock().unwrap().direct, [true, false]);
    assert_eq!(fixture.facts.lock().unwrap().effects.len(), 2);
    channel.disconnect().await;
}

#[tokio::test]
async fn an_empty_topic_counts_only_for_the_copy() {
    let fixture = Arc::new(Fixture::new(
        &json!({"connected":["telegram"],"extra":{"routes":{"r":{"deliver_only":true,"mirror_to_session":true,
            "deliver":"telegram","deliver_extra":{"chat_id":"chat","thread_id":"{topic}"}}}}}),
    ));
    let (channel, base) = fixture.start().await;
    request(&client(), &base, &json!({"body":"{\"topic\":\"\"}"})).await;
    channel.disconnect().await;
    let effects = &fixture.facts.lock().unwrap().effects;
    let [sent, copied] = effects.as_slice() else {
        panic!("{effects:?}")
    };
    assert_eq!(sent[4], Value::Null);
    assert_eq!(copied[5]["thread_id"], "");
}

#[tokio::test]
async fn a_delivery_that_the_storage_cannot_take_is_an_error() {
    Log::start();
    let fixture = Arc::new(Fixture::new(
        &json!({"extra":{"routes":{"r":{"prompt":"ok"}}}}),
    ));
    fixture.facts.lock().unwrap().step = json!({"admission":"broken"});
    let (channel, base) = fixture.start().await;
    assert_eq!(request(&client(), &base, &json!({})).await[0], 503);
    channel.disconnect().await;
    let line = "ERROR gateway.platforms.webhook: [webhook] Durable admission failed for sample: database is locked";
    let lines = Log::lines();
    assert!(lines.iter().any(|found| found == line), "{lines:?}");
}

#[test]
fn moved_platform_command_survives_the_authority_bound() {
    use crate::webhooks::WebhookRuntime as _;
    let fixture = Fixture::new(&Value::Null);
    let profile = "p".repeat(64);
    let error = fixture
        .webhook_home("dingtalk", Some(&profile))
        .unwrap_err();
    assert!(error.starts_with(&format!(
        "not_found: run \x60hermes -p {profile} plugins install dingtalk\x60"
    )));
    assert!(error.strip_prefix("not_found: ").unwrap().chars().count() <= 160);
}

#[tokio::test]
async fn live_port_is_not_reused_and_disconnect_releases_it() {
    let fixture = Arc::new(Fixture::new(
        &json!({"extra":{"routes":{"r":{"prompt":"ok"}}}}),
    ));
    let (channel, base) = fixture.start().await;
    let port = base.rsplit_once(':').unwrap().1.parse::<u16>().unwrap();
    let extra =
        json!({"host":"127.0.0.1","port":port,"routes":{"r":{"secret":"INSECURE_NO_AUTH"}}});
    let settings =
        super::WebhookSettings::read(|_| None, fixture.home.path().to_owned(), Some(true), &extra)
            .unwrap();
    let other = super::WebhookChannel::new(settings, fixture);
    let error = other.connect(false).await.unwrap_err();
    assert!(matches!(error, crate::ConnectError::Logged), "{error}");
    assert_eq!(request(&client(), &base, &json!({})).await[0], 202);
    channel.disconnect().await;
    other.connect(true).await.unwrap();
    other.disconnect().await;
}

#[tokio::test]
async fn profile_comment_runs_off_loop_with_only_its_own_token() {
    let fixture = Arc::new(Fixture::new(
        &json!({"profiles":["team"],"extra":{"routes":{"r":{"profile":"team","deliver":"github_comment","deliver_only":true,"deliver_extra":{"repo":"test/project","pr_number":2}}}}}),
    ));
    // The fake program checks the selected identity, and never prints it.
    fixture.script(
        "gh",
        r#"#!/bin/sh
test "$GH_TOKEN" = fixture-only && test -z "$GITHUB_TOKEN" || exit 2
: > "$0.entered"
i=0
while test ! -f "$0.finish"; do
   i=$((i+1))
   test "$i" -lt 300 || exit 3
   sleep 0.01
done
"#,
    );
    let (channel, base) = fixture.start().await;
    let url = base.clone();
    let delivery = tokio::spawn(async move {
        request(&client(), &url, &json!({"path":"/p/team/webhooks/r"})).await
    });
    timeout(Duration::from_secs(5), async {
        while !fixture.home.path().join("gh.entered").exists() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let health = request(&client(), &base, &json!({"path":"/health","method":"GET"})).await;
    assert_eq!(health[0], 200);
    assert!(!delivery.is_finished());
    fs::write(fixture.home.path().join("gh.finish"), "ok").unwrap();
    assert_eq!(delivery.await.unwrap()[0], 200);
    channel.disconnect().await;
}

#[tokio::test]
async fn bounded_receipts_keep_newest_and_count_unicode_scalars() {
    let fixture = Arc::new(Fixture::new(
        &json!({"extra":{"routes":{"🌲":{"cron_job":"event"}}}}),
    ));
    let file = fixture.home.path().join("webhook_replay_receipts.json");
    let mut ledger = json!({});
    for n in 0..4096 {
        ledger[format!("1:r:{n}")] = json!(f64::from(n) / 10.0);
    }
    fs::write(&file, ledger.to_string()).unwrap();
    *fixture.clock.lock().unwrap() = 500.0;
    let (channel, base) = fixture.start().await;
    let answer = request(
        &client(),
        &base,
        &json!({"path":"/webhooks/%F0%9F%8C%B2","id":"next"}),
    )
    .await;
    assert_eq!(answer[0], 202);
    let saved: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved.as_object().unwrap().len(), 4096);
    assert!(saved.get("1:r:0").is_none());
    assert_eq!(saved["1:r:1"], 0.1);
    assert_eq!(saved["1:🌲:next"], 500.0);
    channel.disconnect().await;
    settle(&channel).await;
}

#[tokio::test]
async fn cli_signatures_reach_listener_before_and_after_edits() {
    use crate::webhooks::{WebhookSubscription, WebhookSubscriptions};
    use std::{
        collections::HashSet,
        process::ExitCode,
        time::{SystemTime, UNIX_EPOCH},
    };

    let fixture = Arc::new(Fixture::new(&json!({})));
    *fixture.clock.lock().unwrap() = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    let home = fixture.home.path();
    let (channel, base) = fixture.start().await;
    let port = base
        .strip_prefix("http://127.0.0.1:")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    fs::write(home.join("config.yaml"),format!("platforms:\n  webhook:\n    enabled: true\n    extra:\n      host: 127.0.0.1\n      port: {port}\n")).unwrap();
    let mut ids = HashSet::new();
    for pin in ["generic", "github", "gitlab", "linear"] {
        for step in 0..3 {
            if step != 1 {
                let mut options = Box::<WebhookSubscription>::default();
                options.name = pin.to_owned();
                options.prompt = format!("v{step}: {{message}}");
                if step == 0 {
                    options.set_signature(pin.to_owned()).unwrap();
                }
                let status = WebhookSubscriptions::Subscribe(options)
                    .run(home.to_owned())
                    .await;
                assert_eq!(status, ExitCode::SUCCESS);
            }
            let request = WebhookSubscriptions::Test {
                name: pin.to_owned(),
                payload: String::new(),
            };
            assert_eq!(request.run(home.to_owned()).await, ExitCode::SUCCESS);
            let facts = fixture.facts.lock().unwrap();
            assert_eq!(facts.events.len(), ids.len() + 1, "{pin} step {step}");
            let event = facts.events.last().unwrap();
            assert_eq!(event["raw"]["message"], "Hello from ferrmes webhook test");
            assert!(ids.insert(event["raw"]["id"].as_str().unwrap().to_owned()));
            assert!(event["text"].as_str().unwrap().contains(if step == 2 {
                "v2:"
            } else {
                "v0:"
            }));
        }
    }
    channel.disconnect().await;
}

#[tokio::test]
async fn cli_rebind_reloads_equal_length_snapshot_after_rename() {
    use crate::webhooks::{WebhookSubscription, WebhookSubscriptions};
    use std::{process::ExitCode, time::UNIX_EPOCH};

    let fixture = Arc::new(Fixture::new(&json!({"profiles":["compta"]})));
    let home = fixture.home.path();
    fs::write(
        home.join("config.yaml"),
        "platforms:\n  webhook:\n    enabled: true\n",
    )
    .unwrap();
    fs::write(home.join("profiles/compta/config.yaml"), "{}").unwrap();
    let file = home.join("webhook_subscriptions.json");
    let original = "s".repeat(42);
    let stamp = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let save = |profile: Option<&str>| {
        let mut options = Box::<WebhookSubscription>::default();
        options.name = "demo".into();
        options.route_profile = profile.map(str::to_owned);
        if profile.is_none() {
            options.secret.clone_from(&original);
        }
        WebhookSubscriptions::Subscribe(options).run(home.to_owned())
    };
    let backdate = || {
        let file = fs::File::options().write(true).open(&file).unwrap();
        file.set_modified(stamp).unwrap();
        file.metadata().unwrap().len()
    };
    assert_eq!(save(None).await, ExitCode::SUCCESS);
    let length = backdate();
    let (channel, _) = fixture.start().await;
    let old = channel.adapter.route("demo").await.unwrap();
    assert_eq!(old["profile"], "default");
    assert_eq!(old["secret"], original);
    assert_eq!(save(Some("compta")).await, ExitCode::SUCCESS);
    assert_eq!(backdate(), length);
    let updated = channel.adapter.route("demo").await.unwrap();
    assert_eq!(updated["profile"], "compta");
    assert_ne!(updated["secret"], old["secret"]);
    fs::write(&file, "{torn").unwrap();
    assert_eq!(channel.adapter.route("demo").await.unwrap(), updated);
    channel.disconnect().await;
}

#[tokio::test]
async fn hermes_null_coalescing_times_fail_before_enqueue() {
    for field in ["window_seconds", "max_wait_seconds"] {
        let fixture = Arc::new(Fixture::new(
            &json!({"extra":{"routes":{"r":{"coalesce":{"key":"item",(field):null}}}}}),
        ));
        let (channel, base) = fixture.start().await;
        let answer = request(
            &client(),
            &base,
            &json!({"body":json!({"item":"x"}).to_string()}),
        )
        .await;
        assert_eq!(answer[0], 500);
        channel.disconnect().await;
        assert_eq!(fixture.facts.lock().unwrap().events, Vec::<Value>::new());
    }
}

#[tokio::test]
async fn hermes_filters_repeated_header_spellings_by_first_value() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let fixture = Arc::new(Fixture::new(
        &json!({"connected":["telegram"],"extra":{"routes":{"r":{"deliver_only":true,"deliver":"telegram","deliver_extra":{"chat_id":"here"},"filters":[{"field":"headers.X-Environment","equals":"production"},{"field":"headers.x-environment","equals":"production"}]}}}}),
    ));
    let (channel, base) = fixture.start().await;
    let mut stream = tokio::net::TcpStream::connect(base.strip_prefix("http://").unwrap())
        .await
        .unwrap();
    stream.write_all(b"POST /webhooks/r HTTP/1.1\r\nHost: localhost\r\nX-Environment: production\r\nx-environment: staging\r\nX-Environment: test\r\nConnection: close\r\nContent-Length: 2\r\n\r\n{}").await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    assert!(response.contains("delivered"), "{response}");
    channel.disconnect().await;
}

#[tokio::test]
async fn hermes_immediate_cron_response_preserves_numeric_event_type() {
    let fixture = Arc::new(Fixture::new(
        &json!({"extra":{"routes":{"r":{"cron_job":"event"}}}}),
    ));
    let (channel, base) = fixture.start().await;
    let answer = request(&client(), &base, &json!({"body":r#"{"event_type":7}"#})).await;
    assert_eq!(answer[0], 202);
    assert_eq!(response(&answer)["event"], 7);
    channel.disconnect().await;
}

#[tokio::test]
async fn hermes_numeric_event_cannot_replace_template_text() {
    for route in [
        json!({"prompt":"event {event_type}"}),
        json!({"prompt":"{data} {event_type}","mcp_event":{}}),
        json!({"events":"123"}),
        json!({"coalesce":{"key":"event_type","window_seconds":2}}),
    ] {
        let fixture = Arc::new(Fixture::new(&json!({"extra":{"routes":{"r":route}}})));
        let (channel, base) = fixture.start().await;
        for field in ["type", "event_type"] {
            let answer = request(
                &client(),
                &base,
                &json!({"id":field,"body":json!({(field):2}).to_string()}),
            )
            .await;
            if route["mcp_event"].is_object() && field == "type" {
                assert_eq!(answer[0], 200);
                assert_eq!(response(&answer), json!({"status":"ignored","type":null}));
            } else {
                assert_eq!(answer[0], 500, "{route}: {answer}");
            }
        }
        channel.disconnect().await;
    }
}
