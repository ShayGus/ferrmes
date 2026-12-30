use super::{INTERVAL, REQUEST_TIMEOUT, TelegramOnboarding, owner, qr, valid_token};
use crate::{
    Proxies,
    httpx::tests::server::{Reads, Reply, Server},
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::Instant;

fn recorded() -> Value {
    crate::testing::apply_brand_json(
        serde_json::from_str(include_str!("../../hermes/telegram_setup.json")).unwrap(),
    )
}

#[test]
fn owner_token_and_api_url_match_hermes() {
    let cases = recorded();
    for pair in cases["owner_ids"].as_array().unwrap() {
        assert_eq!(json!(owner(&pair[0])), pair[1], "{pair}");
    }
    for pair in cases["tokens"].as_array().unwrap() {
        assert_eq!(pair[0].as_str().is_some_and(valid_token), pair[1], "{pair}");
    }
    let configured = |key: &str| {
        assert_eq!(key, "TELEGRAM_ONBOARDING_URL");
        Some("https://staging.test///".to_owned())
    };
    let mut urls = [None, Some(""), Some("https://custom.test/api///")]
        .map(|url| TelegramOnboarding::new(url, configured, Proxies::default()).url)
        .to_vec();
    urls.push(TelegramOnboarding::new(None, |_| None, Proxies::default()).url);
    assert_eq!(json!(urls), cases["urls"]);
}

#[test]
fn qr_rows_match_python_including_nonbreaking_spaces_and_trailing_newlines() {
    for pair in recorded()["qr"].as_array().unwrap() {
        let data = pair[0].as_str().unwrap();
        assert_eq!(qr::render(data).as_deref(), pair[1].as_str(), "{data}");
    }
}

fn reply(data: &Value) -> Reply {
    let text = if data.is_null() {
        String::new()
    } else {
        let body = data[1].as_str().unwrap();
        format!(
            "HTTP/1.1 {} OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            data[0],
            body.len()
        )
    };
    Reply {
        text,
        then: Some("close".to_owned()),
        ..Reply::default()
    }
}

#[tokio::test(start_paused = true)]
async fn pairing_uses_the_profile_proxy_and_the_recorded_read_timeout() {
    let data = recorded();
    let case = data["flows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|flow| flow["responses"][0].is_null())
        .unwrap();
    let expected = &case["requests"][0];
    let waiting = Reply {
        then: Some("wait".to_owned()),
        ..Reply::default()
    };
    let proxy = Server::start([waiting].into(), Reads::Immediately);
    // The server holds the origin port closed. Only the proxy can accept
    // the request, and it never sends a response.
    let origin = format!("http://127.0.0.1:{}", proxy.ports[1].1);
    let base = format!("{origin}/setup");
    let options = Proxies::from_variables([(
        "HTTP_PROXY".to_owned(),
        format!("http://127.0.0.1:{}", proxy.ports[0].1),
    )]);
    let client = TelegramOnboarding::new(Some(&base), |_| None, options);
    let mut output = String::new();
    let start = Instant::now();
    let bot = client
        .setup(Duration::from_secs(case["limit"].as_u64().unwrap()), |s| {
            output.push_str(s);
        })
        .await;
    let elapsed = start.elapsed();
    let (requests, connections) = proxy.finish().await;
    assert_eq!(connections, 1);
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0]["line"],
        format!(
            "POST {origin}{} HTTP/1.1",
            expected["path"].as_str().unwrap()
        )
    );
    assert_eq!(requests[0]["body"], expected["body"]);
    assert_eq!(
        elapsed,
        Duration::from_secs_f64(expected["timeout"].as_f64().unwrap())
    );
    assert!(bot.is_none());
    assert_eq!(
        output,
        case["stdout"]
            .as_str()
            .unwrap()
            .replace("http://127.0.0.1:9999/setup", &base)
    );
}

#[tokio::test(start_paused = true)]
async fn pairing_progress_authorization_retries_and_result_follow_recordings() {
    for (i, case) in recorded()["flows"].as_array().unwrap().iter().enumerate() {
        let server = Server::start(
            case["responses"]
                .as_array()
                .unwrap()
                .iter()
                .map(reply)
                .collect(),
            Reads::Immediately,
        );
        let base = format!("http://127.0.0.1:{}/setup", server.ports[0].1);
        let client =
            TelegramOnboarding::new(Some(&format!("{base}///")), |_| None, Proxies::default());
        let mut text = String::new();
        let mut ticks = vec![Duration::ZERO];
        let start = Instant::now();
        let bot = client
            .setup(Duration::from_secs(case["limit"].as_u64().unwrap()), |s| {
                if s.contains("Waiting for bot creation...") {
                    ticks.push(start.elapsed());
                }
                text.push_str(s);
            })
            .await;
        let (requests, connections) = server.finish().await;
        let expected = case["requests"].as_array().unwrap();
        assert_eq!(requests.len(), expected.len(), "case {i}");
        assert_eq!(connections, requests.len(), "case {i}");
        assert_eq!(ticks.len(), expected.len(), "case {i}");
        for ((actual, want), elapsed) in requests.iter().zip(expected).zip(ticks) {
            assert_eq!(
                actual["line"],
                format!(
                    "{} {} HTTP/1.1",
                    want["method"].as_str().unwrap(),
                    want["path"].as_str().unwrap()
                ),
                "case {i}"
            );
            assert_eq!(actual["body"], want["body"], "case {i}");
            assert_eq!(
                actual["headers"]["authorization"], want["authorization"],
                "case {i}"
            );
            assert_eq!(
                want["timeout"].as_f64(),
                Some(REQUEST_TIMEOUT.as_secs_f64())
            );
            assert_eq!(
                want["elapsed"].as_u64(),
                Some(elapsed.as_secs()),
                "case {i}"
            );
        }
        assert_eq!(INTERVAL, Duration::from_secs(2));
        assert_eq!(
            text,
            case["stdout"]
                .as_str()
                .unwrap()
                .replacen("http://127.0.0.1:9999/setup", &base, 1),
            "case {i}"
        );
        assert_eq!(json!(bot.map(|bot|json!({"token":bot.token,"bot_username":bot.bot_username,"owner_user_id":bot.owner_user_id}))),case["result"],"case {i}");
    }
}
