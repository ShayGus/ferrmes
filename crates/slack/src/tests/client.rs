//! The web client does what `slack_sdk` did with the same calls and the same answers of a server. The results of
//! `slack_sdk` are saved. `test-kit/slack/client.py` makes them.

use std::{collections::BTreeMap, path::Path, sync::Arc, time::Duration};

use crate::{
    Error,
    client::{Answer, Call, Client, Data, Named, Settings, Verb},
};
use serde_json::{Map, Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Mutex,
};

const RECORDED: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../test-kit/slack/client.json"
);

/// The texts of these errors have parts of the parser of `aiohttp`.
const OTHER_TEXT: [&str; 1] = ["no_http"];

/// The answers of a server, one for each request, and the requests that it saw.
#[derive(Default)]
struct Script {
    host: String,
    answers: Vec<String>,
    requests: Vec<Value>,
}

#[tokio::test]
async fn the_calls_are_those_of_the_python_library() {
    let recorded = std::fs::read_to_string(RECORDED).unwrap();
    let recorded: Value = serde_json::from_str(&recorded).unwrap();
    let folder = std::env::temp_dir().join(format!("ferrmes-slack-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    for (name, text) in recorded["files"].as_object().unwrap() {
        std::fs::write(folder.join(name), text.as_str().unwrap()).unwrap();
    }
    let cases = recorded["cases"].as_object().unwrap();
    let all = cases.iter().map(|(name, case)| check(name, case, &folder));
    let wrong: Vec<_> = futures_util::future::join_all(all).await;
    let wrong: Vec<_> = wrong.into_iter().flatten().collect();
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(cases.len() > 80, "only {} cases", cases.len());
}

async fn check(name: &str, case: &Value, folder: &Path) -> Option<String> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = listener.local_addr().unwrap().to_string();
    let answers = case["answers"].as_array().unwrap().iter();
    let script = Arc::new(Mutex::new(Script {
        host: host.clone(),
        answers: answers
            .map(|answer| answer.as_str().unwrap().to_owned())
            .collect(),
        requests: Vec::new(),
    }));
    let server = tokio::spawn({
        let script = Arc::clone(&script);
        async move {
            loop {
                let (socket, _) = listener.accept().await.unwrap();
                tokio::spawn(talk(socket, Arc::clone(&script)));
            }
        }
    });
    let client = Client::new(Settings {
        token: case["token"].as_str().unwrap(),
        agent: "HermesAgent/1.0.8",
        proxy: None,
        base: &format!("http://{host}/api/"),
        limit: if name == "wait" {
            Duration::from_secs(1)
        } else {
            Duration::from_secs(30)
        },
    })
    .unwrap();
    let folder = folder.to_str().unwrap();
    let mut gave = Vec::new();
    for call in case["calls"].as_array().unwrap() {
        let args = call["args"].to_string().replace("{DIR}", folder);
        let args = serde_json::from_str(&args).unwrap();
        gave.push(result(
            make(&client, call["name"].as_str().unwrap(), args).await,
        ));
    }
    server.abort();
    let requests = Value::Array(script.lock().await.requests.clone());
    let seen = json!({"requests": requests, "gave": gave}).to_string();
    let seen = seen.replace(&host, "{HOST}").replace(folder, "{DIR}");
    let mut seen: Value = serde_json::from_str(&seen).unwrap();
    let mut wanted = json!({"requests": case["requests"], "gave": case["gave"]});
    if OTHER_TEXT.contains(&name) {
        seen["gave"][0]["text"] = Value::Null;
        wanted["gave"][0]["text"] = Value::Null;
    }
    if name.starts_with("broken_json") {
        // `hyper` gives the names of headers in small letters. Slack itself also sends them so.
        for all in [&mut seen, &mut wanted] {
            let text = all["gave"][0]["text"].as_str().unwrap().to_lowercase();
            all["gave"][0]["text"] = text.into();
        }
    }
    (seen != wanted).then(|| format!("{name}\n  Hermes: {wanted}\n  Rust:   {seen}"))
}

async fn make(client: &Client, name: &str, mut args: Named) -> Result<Answer, Error> {
    if name != "api_call" {
        return client.call(name, args).await;
    }
    let mut map = |name: &str| match args.shift_remove(name) {
        Some(Value::Object(map)) => Some(map),
        _ => None,
    };
    let (params, json, data) = (map("params"), map("json"), map("data"));
    let verb = match args.get("http_verb").and_then(Value::as_str) {
        Some("GET") => Verb::Get,
        _ => Verb::Post,
    };
    let method = args["api_method"].as_str().unwrap();
    let call = Call {
        method,
        verb,
        params,
        json,
        data,
    };
    client.api_call(call).await
}

fn result(done: Result<Answer, Error>) -> Value {
    let data = |answer: &Answer| match &answer.data {
        Data::Json(data) => data.clone(),
        Data::Text(text) => text.clone().into(),
        Data::Broken => "?".into(),
    };
    match done {
        Ok(answer) => json!({
            "data": data(&answer),
            "status": answer.status,
            "scopes": answer.header("X-OAuth-Scopes"),
        }),
        Err(error) => {
            let mut gave = json!({"error": error.kind.class(), "text": error.to_string()});
            if let Some(answer) = error.answer().filter(|answer| answer.data != Data::Broken) {
                gave["status"] = answer.status.into();
                gave["data"] = data(answer);
                gave["retry-after"] = answer.header("Retry-After").into();
            }
            gave
        }
    }
}

async fn talk(mut socket: TcpStream, script: Arc<Mutex<Script>>) {
    while let Some(request) = read(&mut socket).await {
        let (host, answer) = {
            let mut script = script.lock().await;
            script.requests.push(request);
            (script.host.clone(), script.answers.remove(0))
        };
        match answer.as_str() {
            "drop" => return,
            "wait" => std::future::pending().await,
            _ => {}
        }
        let answer = answer.replace("{HOST}", &host);
        let length = answer.split_once("\r\n\r\n").unwrap().1.len().to_string();
        let answer = answer.replace("{LENGTH}", &length);
        socket.write_all(answer.as_bytes()).await.unwrap();
        if answer.contains("Content-Length: 100\r\n") || !answer.starts_with("HTTP") {
            return;
        }
    }
}

/// Reads one request, in the form of the recorded ones.
async fn read(socket: &mut TcpStream) -> Option<Value> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(socket.read_u8().await.ok()?);
    }
    let head = String::from_utf8(head).unwrap();
    let mut lines = head.trim_end().split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?, first.next()?);
    let headers = lines.filter_map(|line| line.split_once(": "));
    let headers: BTreeMap<_, _> = headers
        .map(|(name, value)| (name.to_ascii_lowercase(), value))
        .collect();
    let length = headers
        .get("content-length")
        .map_or(0, |length| length.parse().unwrap());
    let mut body = vec![0; length];
    socket.read_exact(&mut body).await.unwrap();
    let body = String::from_utf8(body).unwrap();
    let target = reqwest::Url::parse(&format!("http://x{target}")).unwrap();
    let mut query: Vec<_> = target.query_pairs().into_owned().collect();
    query.sort();
    let kind = headers.get("content-type");
    let is_json = kind.is_some_and(|kind| kind.contains("json")) && !body.is_empty();
    let body = if is_json {
        serde_json::from_str(&body).unwrap()
    } else {
        Value::String(body)
    };
    Some(Value::Object(Map::from_iter([
        ("method".to_owned(), method.into()),
        ("path".to_owned(), target.path().into()),
        ("query".to_owned(), json!(query)),
        ("content-type".to_owned(), json!(kind)),
        (
            "authorization".to_owned(),
            json!(headers.get("authorization")),
        ),
        ("body".to_owned(), body),
    ])))
}
