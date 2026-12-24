//! The objects of the store do the work of the Python classes: the calls, their answers and errors, and the messages.

use std::sync::{Arc, Mutex};

use ferrmes_objects::{Args, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};

use super::live::{Order, Server};
use crate::objects::NAMES;

const CLIENT: &str = "slack_sdk.web.async_client:AsyncWebClient";
const APP: &str = "slack_bolt.async_app:AsyncApp";
const HANDLER: &str = "slack_bolt.adapter.socket_mode.async_handler:AsyncSocketModeHandler";

/// The store of the gateway has the log of Python.
static LOG: Names = &[(
    "logging:getLogger",
    Native::Function(|args, _| Box::pin(async move { Ok(args.need(0, "name")?.clone()) })),
)];

/// A function of Hermes: it keeps its arguments, and answers with `ack`.
struct Listener {
    asks: Vec<&'static str>,
    answer: Value,
    heard: Arc<Mutex<Vec<Args>>>,
}

impl Object for Listener {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let names = || Val::tuple(self.asks.iter().map(|name| (*name).into()));
        (name == "__parameters__").then(names)
    }

    fn call<'a>(
        self: Arc<Self>,
        _name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let own = world.clone();
            Ok(world.later(async move {
                if let Some(ack) = args.named("ack") {
                    let named = self.answer.as_object().unwrap().iter();
                    let named = named.map(|(name, value)| (name.clone(), value.clone()));
                    let named = named.map(|(name, value)| (name, Val::from_json(value)));
                    let named = named.collect();
                    let items = Vec::new();
                    own.run(ack, Args { items, named }).await?;
                }
                self.heard.lock().unwrap().push(args);
                Ok(Val::None)
            }))
        })
    }
}

async fn make(world: &World, class: &str, args: Args) -> Val {
    let class = world.name(class).unwrap();
    world.run(&class, args).await.unwrap()
}

async fn ask(world: &World, object: &Val, name: &str, args: Args) -> Result {
    world.wait(world.call(object, name, args).await?).await
}

fn field(object: &Val, name: &str) -> Val {
    match object {
        Val::Object(object) => object.get(name).unwrap(),
        _ => panic!("no object"),
    }
}

async fn client(world: &World, server: &Server) -> Val {
    let args = Args::default()
        .with("token", " xoxb-1\n")
        .with("base_url", format!("http://{}/api", server.host))
        .with("user_agent_prefix", "HermesAgent/1.0.8");
    let client = make(world, CLIENT, args).await;
    let Val::Object(object) = &client else {
        panic!("no object")
    };
    // A computer can have a proxy, and this server is not behind it.
    assert!(object.set("proxy", Val::None));
    client
}

#[tokio::test]
async fn a_call_gives_the_answer_or_the_error_of_python() {
    let world = World::new([NAMES, LOG]);
    let server =
        Server::start(json!({"auth": [{"ok": true, "user_id": "U_BOT"}, "ratelimited"]})).await;
    let client = client(&world, &server).await;
    assert_eq!(field(&client, "token").text(), Some("xoxb-1"));
    assert!(field(&client, "proxy").is_none());

    let answer = ask(&world, &client, "auth_test", Args::default())
        .await
        .unwrap();
    assert!(world.is_a(
        &answer,
        "slack_sdk.web.async_slack_response:AsyncSlackResponse"
    ));
    let get = |name: &str| Args::new([name.into(), "nothing".into()]);
    let get = async |name: &str| ask(&world, &answer, "get", get(name)).await.unwrap();
    assert_eq!(get("user_id").await.text(), Some("U_BOT"));
    assert_eq!(get("other").await.text(), Some("nothing"));
    assert_eq!(field(&answer, "status_code").int(), Some(200));
    let headers = field(&answer, "headers").to_json().unwrap();
    assert_eq!(headers["content-type"], "application/json");

    let error = ask(&world, &client, "auth_test", Args::default()).await;
    let error = Val::from(error.err().unwrap());
    assert!(world.is_a(&error, "slack_sdk.errors:SlackApiError"));
    assert!(world.is_a(&error, "slack_sdk.errors:SlackClientError"));
    let text = error.to_text();
    assert!(text.starts_with("The request to the Slack API failed. (url: http://"));
    let response = field(&error, "response");
    assert_eq!(field(&response, "status_code").int(), Some(429));
    let headers = field(&response, "headers").to_json().unwrap();
    assert_eq!(headers["retry-after"], "1");

    let error = ask(&world, &client, "no_method", Args::default()).await;
    assert_eq!(error.err().unwrap().class(), "builtins:AttributeError");
}

#[tokio::test]
async fn a_message_reaches_the_function_that_wants_it() {
    let world = World::new([NAMES, LOG]);
    let server = Server::start(json!({})).await;
    let web = client(&world, &server).await;
    let named = Args::default()
        .with("name", "hermes-slack")
        .with("client", web.clone());
    let app = make(&world, APP, named).await;
    assert_eq!(field(&app, "logger").text(), Some("hermes-slack:AsyncApp"));

    let heard = Arc::default();
    let want = async |kind: &str, name: &str, asks: &[&'static str], answer: Value| {
        let decorator = ask(&world, &app, kind, Args::new([name.into()])).await;
        let listener = Val::object(Listener {
            asks: asks.to_vec(),
            answer,
            heard: Arc::clone(&heard),
        });
        let decorator = decorator.unwrap();
        world.run(&decorator, Args::new([listener])).await.unwrap();
    };
    want("event", "message", &["event", "say", "body"], json!({})).await;
    let answer = json!({"response_type": "ephemeral", "text": "one moment"});
    want("command", "/hermes", &["ack", "command"], answer).await;
    want("action", "allow", &["ack", "body", "action"], json!({})).await;
    let answer = json!({"response_action": "errors", "errors": {"code": "wrong"}});
    want("view", "code", &["ack", "body", "view"], answer).await;

    let args = Args::new([app.clone(), "xapp-1".into()]).with("proxy", Val::None);
    let handler = make(&world, HANDLER, args).await;
    let live = field(&handler, "client");
    let is_connected = async || {
        let answer = ask(&world, &live, "is_connected", Args::default()).await;
        answer.unwrap().is_true()
    };
    assert!(!is_connected().await);
    let start = world.call(&handler, "start_async", Args::default()).await;
    let start = start.unwrap();
    let own = world.clone();
    let task = tokio::spawn(async move { own.wait(start).await });
    server.until(|seen| seen.connections.len() == 1).await;

    let click = json!({"type": "block_actions", "team": {"id": "T1"}, "user": {"id": "U1"}, "actions": [
        {"type": "button", "action_id": "allow", "value": "7"}
    ]});
    let frames = [
        json!({"type": "event_callback", "team_id": "T1", "event": {
            "type": "message", "user": "U1", "channel": "C1", "text": "hi"
        }}),
        json!({"command": "/hermes", "team_id": "T1", "user_id": "U1", "text": "x"}),
        click,
        json!({"type": "view_submission", "team": {"id": "T1"}, "user": {"id": "U1"}, "view": {
            "type": "modal", "callback_id": "code"
        }}),
    ];
    for (number, payload) in frames.iter().enumerate() {
        let frame = json!({"type": "any", "envelope_id": number, "payload": payload});
        let send = Order::Send(frame.to_string());
        let orders = server.seen.lock().unwrap().connections[0].orders.clone();
        orders.send(send).ok().unwrap();
        server
            .until(|seen| seen.connections[0].frames.len() > number)
            .await;
    }
    assert!(is_connected().await);
    let answers = server.seen.lock().unwrap().connections[0].frames.clone();
    let wanted = [
        json!({"envelope_id": 0}),
        json!({"envelope_id": 1, "payload": {"text": "one moment", "response_type": "ephemeral"}}),
        json!({"envelope_id": 2}),
        json!({"envelope_id": 3, "payload": {"response_action": "errors", "errors": {"code": "wrong"}}}),
    ];
    assert_eq!(answers, wanted);
    let parts = [
        ("event", "/event"),
        ("command", ""),
        ("action", "/actions/0"),
        ("view", "/view"),
    ];
    let all: Vec<Args> = heard.lock().unwrap().clone();
    assert_eq!(all.len(), parts.len());
    for ((args, payload), (name, place)) in all.iter().zip(&frames).zip(parts) {
        let part = args.named(name).unwrap().to_json();
        assert_eq!(part.as_ref(), payload.pointer(place));
    }

    ask(&world, &handler, "close_async", Args::default())
        .await
        .unwrap();
    assert!(!is_connected().await);
    // Hermes cancels this task. It does not end when the connection ends.
    assert!(!task.is_finished());
    task.abort();
}
