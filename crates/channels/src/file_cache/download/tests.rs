use std::{fs, future::ready};

use super::*;
use crate::{
    Notices,
    httpx::tests::server::{Reads, Reply, Server},
    testing::{Log, read_branded_json, read_json},
};
use serde_json::{Value, json};

fn response(data: &Value) -> Reply {
    let body = base16ct::lower::decode_vec(data["body"].as_str().unwrap_or_default()).unwrap();
    let status = data["status"].as_str().unwrap_or("200 OK");
    let mut header = format!("HTTP/1.1 {status}\r\nConnection: close\r\n");
    if let Some(location) = data["location"].as_str() {
        header.push_str("Location: ");
        header.push_str(location);
        header.push_str("\r\n");
    }
    let mut bytes = header.into_bytes();
    if data["chunked"] == true {
        bytes.extend_from_slice(
            format!("Transfer-Encoding: chunked\r\n\r\n{:x}\r\n", body.len()).as_bytes(),
        );
        bytes.extend_from_slice(&body);
        bytes.extend_from_slice(b"\r\n0\r\n\r\n");
    } else {
        bytes.extend_from_slice(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes());
        bytes.extend_from_slice(&body);
    }
    Reply {
        hex: Some(base16ct::lower::encode_string(&bytes)),
        then: Some("close".to_owned()),
        ..Reply::default()
    }
}

fn settings() -> ChannelSettings {
    ChannelSettings {
        notices: Notices::in_language("en").unwrap(),
        shows_warnings: true,
        proxies: None,
    }
}

async fn run(case: &Value) -> Value {
    let home = tempfile::tempdir().unwrap();
    let policy = UrlPolicy::read(&Value::Null, &Value::Null, Some("true"));
    let cache =
        FileCache::new(home.path().into(), case["max"].as_u64(), None).with_url_policy(policy);
    let replies = case["responses"]
        .as_array()
        .unwrap()
        .iter()
        .map(response)
        .collect();
    let server = Server::start(replies, Reads::Immediately);
    let port = server.ports[0].1.to_string();
    let url = case["url"]
        .as_str()
        .unwrap_or("http://one.test:$PORT/file")
        .replace("$PORT", &port);
    let (kind, ext) = match case["kind"].as_str().unwrap() {
        "image" => (FileKind::Image, ".jpg"),
        "audio" => (FileKind::Audio, ".ogg"),
        other => panic!("unknown media {other}"),
    };
    let mut delays = Vec::new();
    Log::start();
    let result = cache
        .cache_url(&url, ext, &settings(), kind, |duration| {
            delays.push(duration.as_secs_f64());
            ready(())
        })
        .await;
    let log = Log::lines();
    let (received, _) = server.finish().await;
    let requests: Vec<_> = received
        .iter()
        .map(|r| {
            json!([
                r["line"],
                r["headers"]["user-agent"],
                r["headers"]["accept"]
            ])
        })
        .collect();
    let mut answer = json!({"requests":requests,"delays":delays,"log":log});
    match result {
        Ok(path) => {
            answer["body"] =
                Value::String(base16ct::lower::encode_string(&fs::read(&path).unwrap()));
            answer["extension"] =
                Value::String(format!(".{}", path.extension().unwrap().to_str().unwrap()));
        }
        Err(error) => answer["error"] = Value::String(error),
    }
    serde_json::from_str(&answer.to_string().replace(&format!(":{port}"), ":$PORT")).unwrap()
}

#[tokio::test]
async fn downloads_match_hermes_requests_delays_files_and_log() {
    let cases: Value = read_json("url_cases.json");
    let answers: Value = read_branded_json("url_answers.json");
    let items = cases["downloads"].as_array().unwrap();
    let expected = answers["downloads"].as_array().unwrap();
    assert_eq!(items.len(), expected.len());
    for (case, reference) in items.iter().zip(expected) {
        pretty_assertions::assert_eq!(&run(case).await, reference, "{case}");
    }
}

#[tokio::test]
async fn direct_image_download_checks_the_destination_again() {
    let home = tempfile::tempdir().unwrap();
    let cache = FileCache::new(home.path().into(), None, None);
    let result = cache
        .download_image("http://one.test:1/file", &settings())
        .await;
    assert_eq!(
        result.unwrap_err(),
        "Blocked request to private/internal address during connect: one.test -> 127.0.0.1"
    );
}

#[tokio::test]
async fn hermes_preserves_server_reason_on_retry_and_final_failure() {
    let result =
        run(&json!({"kind":"audio","responses":vec![json!({"status":"503 Slow Down"});3]})).await;
    assert!(result["error"].as_str().unwrap().contains("503 Slow Down"));
    assert!(result["log"].to_string().contains("503 Slow Down"));
}

#[tokio::test(start_paused = true)]
async fn hermes_media_retry_limit_and_read_timeout_apply_to_both_caches() {
    let home = tempfile::tempdir().unwrap();
    let policy = UrlPolicy::read(&Value::Null, &Value::Null, Some("true"));
    let cache = FileCache::new(home.path().into(), None, None).with_url_policy(policy);
    for (image, data) in [(true, "89504e470d0a1a0a"), (false, "4f676753")] {
        for retries in [0, 1] {
            let first = if retries == 0 {
                response(&json!({"status":"503 Slow Down"}))
            } else {
                Reply {
                    text: "HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\n".into(),
                    then: Some("wait".into()),
                    ..Reply::default()
                }
            };
            let server = Server::start(
                [first, response(&json!({"body":data}))].into(),
                Reads::Immediately,
            );
            let url = format!("http://one.test:{}/file", server.ports[0].1);
            let cache = cache.clone().with_download_retries(retries);
            let result = if image {
                cache.image_from_url(&url, ".png", &settings()).await
            } else {
                cache.audio_from_url(&url, ".ogg", &settings()).await
            };
            let (requests, _) = server.finish().await;
            assert_eq!(requests.len(), retries as usize + 1);
            if retries == 0 {
                assert!(result.unwrap_err().contains("503 Slow Down"));
            } else {
                assert_eq!(
                    base16ct::lower::encode_string(&fs::read(result.unwrap()).unwrap()),
                    data
                );
            }
        }
    }
}
