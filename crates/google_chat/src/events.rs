//! The messages that people write to the bot. Google puts them into a list of Pub/Sub, and the bot takes them from there.

use std::{collections::HashMap, env};

use google_cloud_auth::credentials::{Credentials, anonymous};
use google_cloud_pubsub::{
    client::{Subscriber, SubscriptionAdmin},
    subscriber::{MessageStream, handler::Handler},
};

use crate::{login::Login, tunnel::Door, web::Problem};

/// What Pub/Sub says about a problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    NotFound(String),
    /// The login may not read this list.
    NotAllowed(String),
    /// Pub/Sub does not know the login.
    NoLogin(String),
    Other(String),
}

/// The lists of Pub/Sub for one login.
pub struct Events {
    login: Credentials,
    subscriber: Subscriber,
    /// Another place than the usual one.
    address: Option<String>,
    _door: Option<Door>,
}

/// One message from the list. Pub/Sub sends it again when nobody confirms it.
pub struct Event {
    pub data: Vec<u8>,
    pub attributes: HashMap<String, String>,
    handler: Handler,
}

impl Event {
    /// The bot has the message.
    pub fn ack(self) {
        self.handler.ack();
    }

    /// The bot does not take the message, so it comes again.
    pub fn nack(self) {
        self.handler.nack();
    }
}

impl Events {
    pub async fn new(login: &Login) -> Result<Self, Problem> {
        let test = test_server();
        let login = match test {
            Some(_) => anonymous::Builder::new().build(),
            None => login.for_library()?,
        };
        let door = match test {
            Some(_) => None,
            None => Door::open()
                .await
                .map_err(|error| Problem::Connection(error.to_string()))?,
        };
        let address = test.or_else(|| door.as_ref().map(|door| door.address.clone()));
        let mut builder = Subscriber::builder().with_credentials(login.clone());
        if let Some(address) = &address {
            builder = builder.with_endpoint(address);
        }
        let subscriber = builder.build().await;
        let subscriber = subscriber.map_err(|error| Problem::Connection(error.to_string()))?;
        Ok(Self {
            login,
            subscriber,
            address,
            _door: door,
        })
    }

    /// Whether the list exists and the login may see it.
    pub async fn check(&self, list: &str) -> Result<(), Trouble> {
        let mut builder = SubscriptionAdmin::builder().with_credentials(self.login.clone());
        if let Some(address) = &self.address {
            builder = builder.with_endpoint(address);
        }
        let admin = builder.build().await;
        let admin = admin.map_err(|error| Trouble::Other(error.to_string()))?;
        let asked = admin.get_subscription().set_subscription(list).send().await;
        asked.map(|_| ()).map_err(|error| trouble(&error))
    }

    /// Starts to read. The bot holds at most this many messages, and this many bytes, that it did not confirm yet.
    pub fn read(&self, list: &str, messages: i64, bytes: i64) -> Reader {
        let stream = self.subscriber.subscribe(list);
        let stream = stream
            .set_max_outstanding_messages(messages)
            .set_max_outstanding_bytes(bytes);
        Reader(stream.build())
    }
}

pub struct Reader(MessageStream);

impl Reader {
    /// The next message. `None` after [`Self::stop`]. The library connects again after a short problem, so an error is one
    /// that stays.
    pub async fn next(&mut self) -> Option<Result<Event, Trouble>> {
        let (message, handler) = match self.0.next().await? {
            Ok(next) => next,
            Err(error) => return Some(Err(trouble(&error))),
        };
        Some(Ok(Event {
            data: message.data.into(),
            attributes: message.attributes,
            handler,
        }))
    }

    /// Ends the reading. The confirmations that are on their way still arrive.
    pub async fn stop(self) {
        let end = self.0.shutdown_token();
        drop(self.0);
        end.shutdown().await;
    }
}

/// The address of a Pub/Sub for tests, from the same variable as in the libraries of Google.
fn test_server() -> Option<String> {
    let host = env::var("PUBSUB_EMULATOR_HOST")
        .ok()
        .filter(|host| !host.is_empty())?;
    Some(format!("http://{host}"))
}

fn trouble(error: &google_cloud_pubsub::Error) -> Trouble {
    let Some(status) = error.status() else {
        return Trouble::Other(error.to_string());
    };
    // The number that HTTP has for each kind of error, as the Python library writes it.
    let text = |number: u16| format!("{number} {}", status.message);
    Trouble::Other(text(match status.code.name() {
        "NOT_FOUND" => return Trouble::NotFound(text(404)),
        "PERMISSION_DENIED" => return Trouble::NotAllowed(text(403)),
        "UNAUTHENTICATED" => return Trouble::NoLogin(text(401)),
        "INVALID_ARGUMENT" | "FAILED_PRECONDITION" | "OUT_OF_RANGE" => 400,
        "ALREADY_EXISTS" | "ABORTED" => 409,
        "RESOURCE_EXHAUSTED" => 429,
        "CANCELLED" => 499,
        "UNIMPLEMENTED" => 501,
        "UNAVAILABLE" => 503,
        "DEADLINE_EXCEEDED" => 504,
        _ => 500,
    }))
}
