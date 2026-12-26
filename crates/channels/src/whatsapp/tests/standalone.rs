use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    body::to_bytes,
    extract::{Request, State},
    http::{StatusCode, header::AUTHORIZATION},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use tokio::{net::TcpListener, sync::oneshot};

use super::{answers, cases, home, read, recorded, s};
use crate::{
    Recipient,
    whatsapp::{WhatsAppChannel, bridge, identity, on, session, standalone::media_type, strings},
};

const KEY: &str = "synthetic-bridge-token";

struct Server {
    calls: Mutex<Vec<Value>>,
    session: PathBuf,
    foreign: PathBuf,
    reply: String,
}

async fn serve(State(state): State<Arc<Server>>, req: Request) -> Response {
    let (parts, body) = req.into_parts();
    let path = parts.uri.path();
    let bytes = to_bytes(body, 1024 * 1024).await.unwrap();
    let body: Value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    let auth = parts.headers.get(AUTHORIZATION);
    let mut calls = state.calls.lock().unwrap();
    calls.push(json!([parts.method.as_str(), path, auth.is_some(), body]));
    let reply = state.reply.as_str();
    match path {
        "/auth-proof" => {
            assert!(auth.is_none());
            let challenge = parts.headers.get("x-hermes-bridge-challenge").unwrap();
            assert_eq!(challenge.as_bytes().len(), 32);
            if reply == "malformed" {
                return "not JSON".into_response();
            }
            let key = if reply == "bad_proof" { "wrong" } else { KEY };
            Json(json!({"authProof":bridge::answer(key,challenge.as_bytes())})).into_response()
        }
        "/health" => {
            assert_eq!(auth.unwrap().to_str().unwrap(), format!("Bearer {KEY}"));
            if reply == "unhealthy" {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            let mut status = json!({});
            if reply != "no_session" {
                status["session"] = json!(if reply == "foreign" {
                    &state.foreign
                } else {
                    &state.session
                });
            }
            if reply != "no_mentions" {
                status["capabilities"] = json!({"outboundMentions":true});
            }
            Json(status).into_response()
        }
        "/send" | "/send-media" => {
            assert_eq!(auth.unwrap().to_str().unwrap(), format!("Bearer {KEY}"));
            if reply == "send_error" {
                return (StatusCode::CONFLICT, "fixture error").into_response();
            }
            Json(json!({"messageId":format!("OUT{}",calls.len()-2)})).into_response()
        }
        _ => unreachable!(),
    }
}

async fn scenario(dir: &Path, case: &Value, secondary: bool) -> Value {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let persisted = on(&case["persisted"]);
    let extra = if persisted {
        json!({})
    } else {
        json!({"bridge_port":port})
    };
    let settings = read(dir, &json!({"extra":extra}));
    let settings = if secondary {
        settings.secondary()
    } else {
        settings
    };
    let record = dir.join("platforms/whatsapp/bridge_port");
    fs::write(
        &record,
        if persisted {
            port.to_string()
        } else {
            "1".into()
        },
    )
    .unwrap();
    let mode = s(&case["reply"]);
    let path = settings.session.join(session::TOKEN_FILE);
    let token = format!("\u{feff}{KEY}\n");
    if mode != "no_token" {
        fs::write(&path, &token).unwrap();
    }
    let state = Arc::new(Server {
        calls: Mutex::default(),
        session: settings.session.clone(),
        foreign: dir.join("foreign"),
        reply: mode.into(),
    });
    let app = Router::new().fallback(serve).with_state(state.clone());
    let (stop, waiting) = oneshot::channel();
    let task = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                waiting.await.unwrap();
            })
            .await
            .unwrap();
    });
    let files = case["media"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| (dir.join(s(&v[0])), on(&v[1])))
        .collect::<Vec<_>>();
    let mentions = strings(&case["mentions"])
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let recipient = Recipient::chat("+1 (555) 000-0002");
    let sent = WhatsAppChannel::send_standalone(
        &settings,
        &recipient,
        s(&case["message"]),
        &files,
        on(&case["force_document"]),
        case["caption"].as_str(),
        &mentions,
    )
    .await;
    stop.send(()).unwrap();
    task.await.unwrap();
    if mode == "no_token" {
        assert!(!path.exists());
    } else {
        assert_eq!(fs::read_to_string(path).unwrap(), token);
    }
    assert_eq!(
        fs::read_to_string(record).unwrap(),
        if persisted {
            port.to_string()
        } else {
            "1".into()
        }
    );
    let result = match sent {
        Ok(sent) => {
            json!({"success":true,"platform":"whatsapp","chat_id":identity::target(&recipient.chat_id),"message_id":sent.message_id})
        }
        Err(error) => json!({"error":error.text.replace(&format!("port {port}"),"port $PORT")}),
    };
    let calls = state.calls.lock().unwrap();
    recorded(&json!({"result":result,"calls":*calls}), dir)
}

#[tokio::test]
async fn standalone_authentication_profile_and_media_match_hermes() {
    let expected = answers();
    let data = cases();
    for (i, ext) in strings(&data["extensions"]).enumerate() {
        let filename = PathBuf::from(format!("file.{ext}"));
        assert_eq!(
            media_type(&filename, false, false),
            expected["extensions"][i]
        );
        assert_eq!(media_type(&filename, true, false), "audio");
        assert_eq!(media_type(&filename, true, true), "document");
    }
    for (i, case) in data["standalone"].as_array().unwrap().iter().enumerate() {
        for secondary in [false, true] {
            let dir = home();
            pretty_assertions::assert_eq!(
                scenario(dir.path(), case, secondary).await,
                expected["standalone"][i],
                "standalone case {i}, secondary={secondary}"
            );
        }
    }
}
