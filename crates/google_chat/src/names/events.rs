//! The messages from Pub/Sub: `google-cloud-pubsub`.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use tokio::{
    sync::{Semaphore, oneshot, watch},
    time::timeout,
};

use super::{chat_of, raised, wrong_type};
use crate::events::{Event, Events, Reader, Trouble};

const CLIENT: &str = "google.cloud.pubsub_v1:SubscriberClient";
const FUTURE: &str = "google.cloud.pubsub_v1.subscriber.futures:StreamingPullFuture";
const FLOW: &str = "google.cloud.pubsub_v1.types:FlowControl";
const ERROR: &str = "google.api_core.exceptions:GoogleAPICallError";

pub(super) const NAMES: Names = &[
    (
        CLIENT,
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move {
                    let login = Arc::clone(chat_of(args.need(usize::MAX, "credentials")?)?.login());
                    let events = Events::new(&login).await.map_err(raised)?;
                    Ok(Val::object(Client(events)))
                })
            },
        },
    ),
    // Hermes writes `pubsub_v1.types.FlowControl`.
    (
        "google.cloud.pubsub_v1:types.FlowControl",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { flow(&args) }),
        },
    ),
    (ERROR, Native::Error(&["builtins:Exception"])),
    (
        "google.api_core.exceptions:NotFound",
        Native::Error(&[ERROR]),
    ),
    (
        "google.api_core.exceptions:PermissionDenied",
        Native::Error(&[ERROR]),
    ),
    (
        "google.api_core.exceptions:Unauthenticated",
        Native::Error(&[ERROR]),
    ),
];

fn refused(trouble: Trouble) -> Error {
    let (class, text) = match trouble {
        Trouble::NotFound(text) => ("google.api_core.exceptions:NotFound", text),
        Trouble::NotAllowed(text) => ("google.api_core.exceptions:PermissionDenied", text),
        Trouble::NoLogin(text) => ("google.api_core.exceptions:Unauthenticated", text),
        Trouble::Other(text) => (ERROR, text),
    };
    Error::new(class, text)
}

/// How much the bot takes at once.
struct Flow {
    messages: i64,
    bytes: i64,
}

impl Object for Flow {
    fn class(&self) -> &'static str {
        FLOW
    }
}

fn flow(args: &Args) -> Result {
    let known = |place, name, usual| match args.get(place, name) {
        Some(value) => value
            .int()
            .and_then(|number| i64::try_from(number).ok())
            .ok_or_else(|| wrong_type("this is no number")),
        None => Ok(usual),
    };
    let bytes = known(0, "max_bytes", 100 * 1024 * 1024)?;
    let messages = known(1, "max_messages", 1000)?;
    Ok(Val::object(Flow { messages, bytes }))
}

struct Client(Events);

impl Object for Client {
    fn class(&self) -> &'static str {
        CLIENT
    }

    fn has(&self, name: &str) -> bool {
        ["get_subscription", "subscribe", "close"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "get_subscription" => {
                    let request = args
                        .get(0, "request")
                        .and_then(Val::to_json)
                        .unwrap_or_default();
                    let list = request["subscription"].as_str().unwrap_or_default();
                    self.0.check(list).await.map_err(refused)?;
                    Ok(Val::None)
                }
                "subscribe" => {
                    let flow = args.named("flow_control").and_then(Val::as_object::<Flow>);
                    let (messages, bytes) =
                        flow.map_or((1000, 100 << 20), |flow| (flow.messages, flow.bytes));
                    let reader = self.0.read(args.text(0, "subscription")?, messages, bytes);
                    let callback = args.need(1, "callback")?.clone();
                    Ok(Val::object(Reading::start(
                        reader,
                        messages,
                        callback,
                        world.clone(),
                    )))
                }
                "close" => Ok(Val::None),
                _ => Err(Error::no_field(CLIENT, name)),
            }
        })
    }
}

/// A list of Pub/Sub that the bot reads.
struct Reading {
    stop: Mutex<Option<oneshot::Sender<()>>>,
    end: watch::Receiver<Option<Result>>,
}

impl Reading {
    fn start(mut reader: Reader, most: i64, callback: Val, world: World) -> Self {
        let free = Arc::new(Semaphore::new(
            usize::try_from(most).unwrap_or(1).clamp(1, 1000),
        ));
        let (stop, mut stopped) = oneshot::channel();
        let (ended, end) = watch::channel(None);
        tokio::spawn(async move {
            let result = loop {
                let next = tokio::select! {
                    next = reader.next() => next,
                    _ = &mut stopped => break Ok(Val::None),
                };
                match next {
                    None => break Ok(Val::None),
                    Some(Err(trouble)) => break Err(refused(trouble)),
                    Some(Ok(event)) => {
                        let (world, callback) = (world.clone(), callback.clone());
                        let Ok(place) = Arc::clone(&free).acquire_owned().await else {
                            break Ok(Val::None);
                        };
                        // A callback that waits does not stop the others, up to the number that the bot takes at once.
                        tokio::spawn(async move {
                            let _place = place;
                            let message = Val::object(Message::new(event));
                            if let Err(error) = world.run(&callback, Args::new([message])).await {
                                tracing::error!(
                                    "Top-level exception occurred in callback while processing a message: {error}"
                                );
                            }
                        });
                    }
                }
            };
            reader.stop().await;
            ended.send_replace(Some(result));
        });
        Self {
            stop: Mutex::new(Some(stop)),
            end,
        }
    }

    async fn result(&self, limit: Option<f64>) -> Result {
        let mut end = self.end.clone();
        let ended = end.wait_for(Option::is_some);
        let ended = match limit.and_then(|limit| Duration::try_from_secs_f64(limit).ok()) {
            Some(limit) => timeout(limit, ended)
                .await
                .map_err(|_| Error::new("concurrent.futures._base:TimeoutError", ""))?,
            None => ended.await,
        };
        ended.map_or(Ok(Val::None), |end| end.clone().unwrap_or(Ok(Val::None)))
    }
}

impl Object for Reading {
    fn class(&self) -> &'static str {
        FUTURE
    }

    fn has(&self, name: &str) -> bool {
        ["result", "cancel", "done"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "result" => {
                    self.result(args.get(0, "timeout").and_then(Val::number))
                        .await
                }
                "cancel" => {
                    let stop = self
                        .stop
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take();
                    // The reading can be at its end already. Then nobody listens.
                    let was_running = stop.is_some_and(|stop| stop.send(()).is_ok());
                    Ok(was_running.into())
                }
                "done" => Ok(self.end.borrow().is_some().into()),
                _ => Err(Error::no_field(FUTURE, name)),
            }
        })
    }
}

struct Message {
    data: Vec<u8>,
    attributes: HashMap<String, String>,
    event: Mutex<Option<Event>>,
}

impl Message {
    fn new(mut event: Event) -> Self {
        let (data, attributes) = (
            std::mem::take(&mut event.data),
            std::mem::take(&mut event.attributes),
        );
        Self {
            data,
            attributes,
            event: Mutex::new(Some(event)),
        }
    }
}

impl Object for Message {
    fn class(&self) -> &'static str {
        "google.cloud.pubsub_v1.subscriber.message:Message"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "data" => Some(self.data.clone().into()),
            "attributes" => Some(
                self.attributes
                    .iter()
                    .map(|(a, b)| (a.as_str(), b.as_str()))
                    .collect(),
            ),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        ["ack", "nack"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let confirm = match name {
                "ack" => Event::ack,
                "nack" => Event::nack,
                _ => return Err(Error::no_field(self.class(), name)),
            };
            if let Some(event) = self
                .event
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
            {
                confirm(event);
            }
            Ok(Val::None)
        })
    }
}
