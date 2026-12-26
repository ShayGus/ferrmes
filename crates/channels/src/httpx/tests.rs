mod random;
pub(crate) mod server;

use std::collections::{BTreeMap, VecDeque};

use futures_util::{
    future::join_all,
    stream::{self, StreamExt as _},
};
use reqwest::header::HeaderName;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::sleep;

use super::*;
use crate::testing::read_json;
use server::{Reads, Reply, Server};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scenario {
    name: String,
    #[serde(default)]
    server: VecDeque<Reply>,
    #[serde(default)]
    server_reads: Reads,
    #[serde(default)]
    time_limits: Limits,
    most_connections: Option<usize>,
    proxy: Option<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    steps: Vec<Step>,
    // The four suggested exceptions are compared just as strictly.
    #[serde(rename = "own_words")]
    _own_words: Option<bool>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Limits {
    read: Option<f64>,
    write: Option<f64>,
    connect: Option<f64>,
    pool: Option<f64>,
}
impl From<Limits> for Timeouts {
    fn from(values: Limits) -> Self {
        let duration = |t: Option<f64>| Duration::from_secs_f64(t.unwrap_or(5.0));
        Self {
            connect: duration(values.connect),
            read: duration(values.read),
            write: duration(values.write),
            pool: duration(values.pool),
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Step {
    Request(Box<Call>),
    Together(Vec<Call>),
    Action(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Call {
    url: String,
    method: Option<String>,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    #[serde(default)]
    form: Vec<(String, String)>,
    json: Option<Value>,
    upload: Option<Vec<Upload>>,
    time_limits: Option<Limits>,
    after: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Upload {
    name: String,
    file: Option<String>,
    text: String,
    #[serde(rename = "type")]
    content_type: Option<String>,
    times: Option<usize>,
    #[serde(default)]
    on_disk: bool,
}

impl Upload {
    fn field(self) -> Field {
        let Some(filename) = self.file else {
            return Field::Text(self.name, self.text);
        };
        let mut bytes = self.text.repeat(self.times.unwrap_or(1)).into_bytes();
        if self.on_disk {
            let temporary = tempfile::NamedTempFile::new().unwrap();
            std::fs::write(temporary.path(), bytes).unwrap();
            bytes = std::fs::read(temporary.path()).unwrap();
        }
        Field::File {
            name: self.name,
            filename,
            content_type: self.content_type,
            scope: crate::python::mime::Scope::Strict,
            bytes,
        }
    }
}

struct Ports([(&'static str, u16); 3]);
impl Ports {
    fn fill(&self, mut text: String) -> String {
        for (name, port) in self.0 {
            text = text.replace(name, &port.to_string());
        }
        text
    }

    fn hide(&self, value: &mut Value) {
        match value {
            Value::Array(sequence) => sequence.iter_mut().for_each(|entry| self.hide(entry)),
            Value::Object(map) => map.values_mut().for_each(|entry| self.hide(entry)),
            Value::String(text) => {
                for (name, port) in self.0 {
                    *text = text.replace(&format!(":{port}"), &format!(":{name}"));
                }
            }
            _ => {}
        }
    }
}

async fn send(client: &HttpClient, ports: &Ports, call: Call) -> Value {
    let method = call.method.as_deref().unwrap_or("GET").parse().unwrap();
    let body = if let Some(fields) = call.upload {
        let before = call
            .form
            .into_iter()
            .map(|(name, value)| Field::Text(name, value));
        Body::Multipart(
            before
                .chain(fields.into_iter().map(Upload::field))
                .collect(),
        )
    } else if let Some(value) = call.json {
        Body::Json(crate::wire_json::utf8(&value, true).into_bytes())
    } else if call.form.is_empty() {
        Body::Empty
    } else {
        Body::Form(call.form)
    };
    let mut headers = HeaderMap::new();
    for (name, value) in call.headers {
        headers.insert(
            name.parse::<HeaderName>().unwrap(),
            HeaderValue::from_str(&value).unwrap(),
        );
    }
    if let Some(after) = call.after {
        sleep(Duration::from_secs_f64(after)).await;
    }
    let url = ports.fill(call.url);
    let answer = client
        .request_limited(
            method,
            &url,
            headers,
            body,
            call.time_limits.map(Into::into),
            None,
        )
        .await;
    match answer {
        Err(error) => json!({"error":error.kind.as_str(),"text":error.text}),
        Ok(answer) => {
            let mut result = json!({
                "status":answer.status,
                "body_hex":base16ct::lower::encode_string(&answer.encoded_body),
                "text":answer.text(),
            });
            match answer.json() {
                Ok(value) => result["json_text"] = Value::String(crate::wire_json::ascii(&value)),
                Err(error) => result["json_error"] = Value::String(error),
            }
            result
        }
    }
}

async fn run(case: Scenario) -> Value {
    let server = Server::start(case.server, case.server_reads);
    let ports = Ports(server.ports);
    let env = case.env.into_iter().map(|(k, v)| (k, ports.fill(v)));
    let options = ClientOptions {
        timeouts: case.time_limits.into(),
        max_connections: case.most_connections.unwrap_or(100),
        proxies: Some(Proxies::from_variables(env)),
        proxy: case.proxy.map(|v| ports.fill(v)),
        ..ClientOptions::default()
    };
    let mut results = Vec::new();
    match HttpClient::new(options) {
        Ok(client) => {
            for step in case.steps {
                match step {
                    Step::Action(action) => {
                        assert_eq!(action, "close");
                        client.close().await;
                    }
                    Step::Request(call) => results.push(send(&client, &ports, *call).await),
                    Step::Together(calls) => results.extend(
                        join_all(calls.into_iter().map(|call| send(&client, &ports, call))).await,
                    ),
                }
            }
            client.close().await;
        }
        Err(error) => results.push(json!({"raised":error.text})),
    }
    let (requests, count) = server.finish().await;
    if case.name == "two requests on one connection" {
        assert_eq!(count, 1);
    }
    let mut answer = json!({"name":case.name,"results":results,"requests":requests});
    ports.hide(&mut answer);
    answer
}

// Each row gives the exact payload, Python's recording, then the caller's
// field in ferrmes-r6p. No expected value is parsed by the channel reader.
const UNUSUAL: [(&str, &str, &str); 8] = [
    (r#"{"a": "\ud83d"}"#, r#"{"a": "\ud83d"}"#, "\u{fffd}"),
    (r#"{"a": "\udc00"}"#, r#"{"a": "\udc00"}"#, "\u{fffd}"),
    (r#"{"a": NaN}"#, r#"{"a": NaN}"#, "nan"),
    (r#"{"a": Infinity}"#, r#"{"a": Infinity}"#, "inf"),
    (r#"{"a": -Infinity}"#, r#"{"a": -Infinity}"#, "-inf"),
    (r#"{"a": 1e999}"#, r#"{"a": Infinity}"#, "inf"),
    (
        r#"{"a": 18446744073709551616}"#,
        r#"{"a": 18446744073709551616}"#,
        "18446744073709551616",
    ),
    (
        r#"{"a": -9223372036854775809}"#,
        r#"{"a": -9223372036854775809}"#,
        "-9223372036854775809",
    ),
];

#[test]
fn unusual_answers_succeed_with_the_documented_values() {
    let answers: Vec<Value> = read_json("httpx_answers.json");
    for (wire, python, channel) in UNUSUAL {
        let digits = base16ct::lower::encode_string(wire.as_bytes());
        let recorded = answers
            .iter()
            .flat_map(|case| case["results"].as_array().unwrap())
            .find(|result| result["body_hex"] == digits)
            .unwrap();
        assert_eq!(recorded["json_text"], python);
        let body = base16ct::lower::decode_vec(recorded["body_hex"].as_str().unwrap()).unwrap();
        let response = Response {
            status: 200,
            reason: "OK".into(),
            headers: HeaderMap::new(),
            encoded_body: body.clone(),
            body,
        };
        assert_eq!(response.status, recorded["status"]);
        assert_eq!(response.encoded_body, wire.as_bytes());
        assert_eq!(response.text(), recorded["text"]);
        assert_eq!(response.json().unwrap(), json!({"a":channel}));
    }
}

#[tokio::test]
async fn matches_httpx_requests_responses_and_errors() {
    let input: Vec<Scenario> = read_json("httpx_scenarios.json");
    let expected: Vec<Value> = read_json("httpx_answers.json");
    assert_eq!(input.len(), expected.len());
    let actual = stream::iter(input)
        .map(run)
        .buffered(8)
        .collect::<Vec<_>>()
        .await;
    let mut checked = 0;
    for (got, mut want) in actual.iter().zip(expected) {
        for result in want["results"].as_array_mut().unwrap() {
            for (wire, python, channel) in UNUSUAL {
                if result["body_hex"] == base16ct::lower::encode_string(wire.as_bytes()) {
                    assert_eq!(result["json_text"], python);
                    let field = if channel == "\u{fffd}" {
                        r"\ufffd"
                    } else {
                        channel
                    };
                    result["json_text"] = Value::String(format!(r#"{{"a": "{field}"}}"#));
                    checked += 1;
                }
            }
        }
        pretty_assertions::assert_eq!(got, &want, "{}", want["name"]);
    }
    assert_eq!(checked, UNUSUAL.len());
}

#[tokio::test]
async fn closing_a_client_stops_an_unanswered_request() {
    let server = Server::start(VecDeque::new(), Reads::Never);
    let client = HttpClient::new(ClientOptions::default()).unwrap();
    let url = Ports(server.ports).fill("http://one.test:$SERVER/".into());
    let result =
        client.request_limited(Method::GET, &url, HeaderMap::new(), Body::Empty, None, None);
    let close = async {
        sleep(Duration::from_millis(20)).await;
        client.close().await;
    };
    let (answer, ()) = tokio::join!(result, close);
    assert!(matches!(
        answer,
        Err(HttpError {
            kind: ErrorKind::RuntimeError,
            ..
        })
    ));
    assert_eq!(server.finish().await.0, Vec::<Value>::new());
}
