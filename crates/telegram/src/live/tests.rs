//! The running app against a false Telegram and a false adapter of Hermes.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use ferrmes_objects::{Args, Dict, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    time::{sleep, timeout},
};

use super::NAMES;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// It has the updates that the bot did not take yet, and all requests except the questions for updates.
#[derive(Default)]
struct Telegram {
    inbox: Mutex<Vec<Value>>,
    asked: Mutex<Vec<(String, Value)>>,
}

impl Telegram {
    async fn start() -> (Arc<Self>, String) {
        let own = Arc::new(Self::default());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/bot", listener.local_addr().unwrap());
        let telegram = Arc::clone(&own);
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(Arc::clone(&telegram).serve(stream));
            }
        });
        (own, address)
    }

    async fn serve(self: Arc<Self>, stream: TcpStream) {
        let mut stream = BufReader::new(stream);
        let mut line = String::new();
        while stream.read_line(&mut line).await.is_ok_and(|read| read > 0) {
            let method = line.split(' ').nth(1).unwrap().rsplit('/').next().unwrap();
            let (method, mut length) = (method.to_owned(), 0);
            loop {
                line.clear();
                stream.read_line(&mut line).await.unwrap();
                let Some((name, value)) = line.split_once(':') else {
                    break;
                };
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse().unwrap();
                }
            }
            line.clear();
            let mut body = vec![0; length];
            stream.read_exact(&mut body).await.unwrap();
            let given = url::form_urlencoded::parse(&body).into_owned();
            let given: Value = given
                .map(|(name, value)| (name, Value::from(value)))
                .collect();
            let answer = json!({"ok": true, "result": self.answer(&method, given).await});
            let answer = answer.to_string();
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                answer.len()
            );
            let answer = head + &answer;
            if stream.write_all(answer.as_bytes()).await.is_err() {
                return;
            }
        }
    }

    async fn answer(&self, method: &str, given: Value) -> Value {
        if method != "getUpdates" {
            lock(&self.asked).push((method.to_owned(), given.clone()));
        }
        match method {
            "getMe" => json!({"id": 7, "is_bot": true, "first_name": "Bot", "username": "bot"}),
            "getUpdates" => {
                let first: i64 = given["offset"].as_str().unwrap().parse().unwrap();
                sleep(Duration::from_millis(5)).await;
                let mut inbox = lock(&self.inbox);
                inbox.retain(|update| update["update_id"].as_i64().unwrap() >= first);
                inbox.clone().into()
            }
            "sendMessage" => json!({
                "message_id": 100, "date": 1, "text": given["text"], "chat": {"id": 1, "type": "private"},
            }),
            _ => true.into(),
        }
    }

    fn says(&self, id: i64, more: &Value) {
        let mut message = json!({
            "message_id": id, "date": 1, "chat": {"id": 1, "type": "private"},
            "from": {"id": 1, "is_bot": false, "first_name": "Ann"},
        });
        message
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        lock(&self.inbox).push(json!({"update_id": id, "message": message}));
    }
}

/// The adapter of Hermes. It writes down its calls and answers a text.
#[derive(Default)]
struct Adapter {
    fields: Mutex<HashMap<String, Val>>,
    calls: Mutex<Vec<String>>,
}

impl Adapter {
    fn new() -> Arc<Self> {
        let own = Self::default();
        for name in ["_seen_update_ids", "_inflight_update_ids"] {
            own.set(name, Val::Dict(Arc::new(Dict::default())));
        }
        Arc::new(own)
    }

    /// Waits until the adapter had so many calls.
    async fn calls(&self, count: usize) -> Vec<String> {
        let all = async {
            while lock(&self.calls).len() < count {
                sleep(Duration::from_millis(2)).await;
            }
        };
        let is_all = timeout(Duration::from_secs(10), all).await;
        let calls = lock(&self.calls).clone();
        assert!(is_all.is_ok(), "only these calls came: {calls:?}");
        calls
    }
}

/// `update.effective_message.text`
fn text_of(update: &Val) -> String {
    let part = |value: &Val, name: &str| match value {
        Val::Object(object) => object.get(name).unwrap_or_default(),
        _ => Val::None,
    };
    part(&part(update, "effective_message"), "text").to_text()
}

impl Object for Adapter {
    fn class(&self) -> &'static str {
        "plugins.platforms.telegram.adapter:TelegramAdapter"
    }

    fn get(&self, name: &str) -> Option<Val> {
        lock(&self.fields).get(name).cloned()
    }

    fn set(&self, name: &str, value: Val) -> bool {
        lock(&self.fields).insert(name.to_owned(), value);
        true
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let (near, name) = (world.clone(), name.to_owned());
            Ok(world.later(async move {
                if name == "_on_platform_update" {
                    return Ok(Val::None);
                }
                let update = args.need(0, "update")?;
                let text = text_of(update);
                // A slow first message must not let the second one pass.
                if text == "slow" {
                    sleep(Duration::from_millis(50)).await;
                }
                lock(&self.calls).push(format!("{name} {text}"));
                if text == "broken" {
                    return Err(Error::new("builtins:ValueError", "no"));
                }
                if name == "_handle_text_message" {
                    let Val::Object(update) = update else {
                        unreachable!()
                    };
                    let message = update.get("effective_message").unwrap_or_default();
                    let args = Args::new([format!("re: {text}").into()]);
                    near.wait(near.call(&message, "reply_text", args).await?)
                        .await?;
                }
                Ok(Val::None)
            }))
        })
    }
}

/// `contextvars.ContextVar`, for a test with one task.
#[derive(Default)]
struct Now(Mutex<Val>);

impl Object for Now {
    fn class(&self) -> &'static str {
        "contextvars:ContextVar"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let mut now = lock(&self.0);
            Ok(match name {
                "get" => now.clone(),
                _ => std::mem::replace(&mut *now, args.items[0].clone()),
            })
        })
    }
}

fn adapter_of(args: &Args) -> Arc<Adapter> {
    args.items[0].as_object().unwrap()
}

/// What the app needs from the modules of Hermes and of Python.
const OTHERS: Names = &[
    (
        "builtins:id",
        Native::Function(|_, _| Box::pin(async { Ok(1.into()) })),
    ),
    (
        "builtins:set",
        Native::Function(|args, _| Box::pin(async move { Ok(args.items[0].clone()) })),
    ),
    (
        "contextvars:ContextVar",
        Native::Function(|_, _| Box::pin(async { Ok(Val::object(Now::default())) })),
    ),
    (
        "plugins.platforms.telegram.update_admission:_load_receipts",
        Native::Function(|_, _| Box::pin(async { Ok(Val::None) })),
    ),
    (
        "plugins.platforms.telegram.update_admission:_field_names",
        Native::Function(|_, _| Box::pin(async { Ok("message".into()) })),
    ),
    (
        "plugins.platforms.telegram.update_admission:_record_receipt",
        Native::Function(|args, _| {
            Box::pin(async move {
                let adapter = adapter_of(&args);
                lock(&adapter.calls).push(format!("served {}", args.items[1].to_text()));
                if let Some(Val::Dict(seen)) = adapter.get("_seen_update_ids") {
                    seen.put(args.items[1].clone(), Val::None);
                }
                Ok(Val::None)
            })
        }),
    ),
    (
        "plugins.platforms.telegram.telegram_entities:rich_message_text",
        Native::Function(|_, _| Box::pin(async { Ok(Val::None) })),
    ),
];

async fn run(world: &World, name: &str, args: Args) -> Val {
    world.run(&world.name(name).unwrap(), args).await.unwrap()
}

async fn call(world: &World, object: &Val, name: &str, args: Args) -> Val {
    let value = world.call(object, name, args).await.unwrap();
    world.wait(value).await.unwrap()
}

/// An app as Hermes makes it. It does not get updates yet.
async fn app(world: &World, adapter: &Arc<Adapter>, address: &str) -> Val {
    let mut builder = run(world, "telegram.ext:Application.builder", Args::default()).await;
    let more = Dict::default();
    more.put("adapter", Val::Object(Arc::clone(adapter) as _));
    let class = world.name("plugins.platforms.telegram.update_admission:TelegramApplication");
    let lanes = "plugins.platforms.telegram.update_admission:PerChatUpdateProcessor";
    let lanes = run(world, lanes, Args::new([8.into()])).await;
    for (step, args) in [
        ("token", Args::new(["7:secret".into()])),
        (
            "application_class",
            Args::new([class.unwrap(), Val::Dict(Arc::new(more))]),
        ),
        ("base_url", Args::new([address.into()])),
        ("concurrent_updates", Args::new([lanes])),
    ] {
        builder = call(world, &builder, step, args).await;
    }
    let app = call(world, &builder, "build", Args::default()).await;
    let register = "plugins.platforms.telegram.adapter:TelegramAdapter._register_handlers";
    let args = Args::new([Val::Object(Arc::clone(adapter) as _), app.clone()]);
    run(world, register, args).await;
    for step in ["initialize", "start"] {
        call(world, &app, step, Args::default()).await;
    }
    app
}

/// Asks the false Telegram for updates.
async fn ask(world: &World, app: &Val) {
    let args = Args::default().with("drop_pending_updates", false);
    call(world, &updater(app), "start_polling", args).await;
}

fn updater(app: &Val) -> Val {
    let Val::Object(app) = app else {
        unreachable!()
    };
    app.get("updater").unwrap()
}

async fn end(world: &World, app: &Val) {
    call(world, &updater(app), "stop", Args::default()).await;
    for step in ["stop", "shutdown"] {
        call(world, app, step, Args::default()).await;
    }
}

#[tokio::test]
async fn each_update_goes_to_its_function_in_the_order_of_the_chat() {
    let (telegram, address) = Telegram::start().await;
    let (world, adapter) = (World::new([NAMES, OTHERS]), Adapter::new());
    let app = app(&world, &adapter, &address).await;
    ask(&world, &app).await;
    telegram.says(1, &json!({"text": "slow"}));
    telegram.says(
        2,
        &json!({
            "text": "/new", "entities": [{"type": "bot_command", "offset": 0, "length": 4}],
        }),
    );
    telegram.says(
        3,
        &json!({"voice": {"file_id": "f", "file_unique_id": "f", "duration": 1}}),
    );
    let calls = adapter.calls(6).await;
    assert_eq!(
        calls,
        [
            "_handle_text_message slow",
            "served 7:1",
            "_handle_command /new",
            "served 7:2",
            "_handle_media_message None",
            "served 7:3",
        ]
    );
    end(&world, &app).await;
    let asked = lock(&telegram.asked).clone();
    let names: Vec<_> = asked.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["getMe", "deleteWebhook", "sendMessage"]);
    assert_eq!(asked[2].1, json!({"chat_id": "1", "text": "re: slow"}));
}

#[tokio::test]
async fn telegram_sends_an_update_again_when_its_function_failed() {
    let (telegram, address) = Telegram::start().await;
    let (world, adapter) = (World::new([NAMES, OTHERS]), Adapter::new());
    let app = app(&world, &adapter, &address).await;
    ask(&world, &app).await;
    telegram.says(1, &json!({"text": "broken"}));
    telegram.says(2, &json!({"text": "good"}));
    let calls = adapter.calls(3).await;
    assert_eq!(
        calls,
        [
            "_handle_text_message broken",
            "_handle_text_message good",
            "served 7:2"
        ]
    );
    let Some(Val::Dict(in_work)) = adapter.get("_inflight_update_ids") else {
        unreachable!()
    };
    assert!(in_work.items().is_empty());
    end(&world, &app).await;
}

#[tokio::test]
async fn telegram_can_send_the_updates_itself() {
    let (telegram, address) = Telegram::start().await;
    let (world, adapter) = (World::new([NAMES, OTHERS]), Adapter::new());
    let app = app(&world, &adapter, &address).await;
    let free = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let start = async || {
        let args = Args::default()
            .with("listen", "127.0.0.1")
            .with("port", i64::from(port))
            .with("url_path", "/telegram")
            .with("webhook_url", "https://example.org/telegram")
            .with("secret_token", "s3cret");
        call(&world, &updater(&app), "start_webhook", args).await;
    };
    let send = async |path: &str, secret: &str| {
        let body = json!({"update_id": 1, "message": {
            "message_id": 1, "date": 1, "text": "hi", "chat": {"id": 1, "type": "private"},
        }})
        .to_string();
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let request = format!(
            "POST {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/json\r\n\
             X-Telegram-Bot-Api-Secret-Token: {secret}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        answer.split(' ').nth(1).unwrap().to_owned()
    };
    start().await;
    assert_eq!(send("/telegram", "wrong").await, "403");
    assert_eq!(send("/other", "s3cret").await, "404");
    assert_eq!(send("/telegram", "s3cret").await, "200");
    let calls = adapter.calls(2).await;
    assert_eq!(calls, ["_handle_text_message hi", "served 7:1"]);
    call(&world, &updater(&app), "stop", Args::default()).await;
    // The address is free again.
    start().await;
    end(&world, &app).await;
    let asked = lock(&telegram.asked).clone();
    let hook = asked.iter().find(|(name, _)| name == "setWebhook").unwrap();
    assert_eq!(hook.1["url"], "https://example.org/telegram");
    assert_eq!(hook.1["secret_token"], "s3cret");
}
