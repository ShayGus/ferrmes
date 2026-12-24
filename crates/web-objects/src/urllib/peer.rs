//! Requests to the gateway of another person's room: a time limit for all of the request, a size limit for the answer,
//! and never a redirect.

use std::sync::{Arc, Mutex, PoisonError};

use ferrmes_net::{client::Options, proxy::Proxies};
use ferrmes_objects::{Args, Error, Result, Val, World};
use tokio::time::timeout;

use super::{
    LIBRARY, Policy,
    answer::{Answer, http_error},
    fetch,
    place::{host_of, scheme_of},
    request::Request,
};
use crate::{
    common::{raise, seconds},
    record::field,
};

pub(super) const READ: &str = "tui_gateway.hosted_room_peer_http:_read_bounded_response";
pub(super) const TOO_LARGE: &str = "tui_gateway.hosted_room_peer_http:_PeerResponseTooLarge";
pub(super) const TOO_LATE: &str = "tui_gateway.hosted_room_peer_http:_PeerResponseDeadlineExceeded";

const MOST_BYTES: usize = 16 * 1024 * 1024;
const MOST_BYTES_OF_ERROR: usize = 16 * 1024;
const MOST_ATTEMPTS: usize = 4;

type Target = (String, Option<u16>);

/// The servers that have a request now. Each one gets one at a time.
static BUSY: Mutex<Vec<Target>> = Mutex::new(Vec::new());

/// One place in [`BUSY`], until the request ends.
struct Attempt(Target);

impl Attempt {
    fn start(target: Target) -> Result<Self> {
        let mut busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
        if busy.len() >= MOST_ATTEMPTS || busy.contains(&target) {
            let text = "peer request capacity reached; retry later";
            return Err(raise("builtins:TimeoutError", text));
        }
        busy.push(target.clone());
        Ok(Self(target))
    }
}

impl Drop for Attempt {
    fn drop(&mut self) {
        let mut busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
        busy.retain(|target| *target != self.0);
    }
}

/// `open_peer_url`
pub(super) async fn open(args: Args) -> Result {
    let request = args.need(0, "request")?.as_object::<Request>();
    let request = request.ok_or_else(|| raise("builtins:TypeError", "this is no Request"))?;
    let limit = args.named("timeout").and_then(seconds).unwrap_or_default();
    let (host, port) = host_of(&request.url);
    let is_safe = scheme_of(&request.url).is_some_and(|scheme| scheme == "https");
    let usual = if is_safe { 443 } else { 80 };
    let port = port.map_or(Some(usual), |port| port.parse().ok());
    let _attempt = Attempt::start((host, port))?;
    let mut options = Options::new(LIBRARY);
    options.redirects = 0;
    options.proxies = Proxies::None;
    let policy = Policy {
        is_refused: true,
        ..Policy::default()
    };
    let all = async {
        let (answer, is_error) = match fetch(&request, &options, &policy).await {
            Ok(answer) => (Arc::new(answer), false),
            Err(error) => match answer_of(&error.clone().into()) {
                Some(answer) => (answer, true),
                None => return Err(error),
            },
        };
        let most = if is_error {
            MOST_BYTES_OF_ERROR
        } else {
            MOST_BYTES
        };
        let body = whole(&answer, most).await?;
        let answer = answer.copy_with(body);
        if is_error {
            return Err(http_error(answer, "peer request refused".to_owned()));
        }
        Ok(Val::object(answer))
    };
    let late = |_| raise("builtins:TimeoutError", "peer request deadline exceeded");
    timeout(limit, all).await.map_err(late)?
}

/// `_read_bounded_response(response, max_bytes=…, deadline=…)`. The deadline is a time of `time.monotonic()`.
pub(super) async fn read(args: Args, world: &World) -> Result {
    let answer = answer_of(args.need(0, "response")?);
    let answer = answer.ok_or_else(|| raise("builtins:TypeError", "this is no answer"))?;
    let most = args
        .named("max_bytes")
        .and_then(Val::int)
        .unwrap_or_default();
    let clock = world.name("time:monotonic")?;
    let now = world.call(&clock, "__call__", Args::default()).await?;
    let time = |value: Option<&Val>| value.and_then(seconds).unwrap_or_default();
    let left = time(args.named("deadline")).saturating_sub(time(Some(&now)));
    let body = timeout(
        left,
        whole(&answer, usize::try_from(most).unwrap_or_default()),
    );
    let body = body.await.map_err(|_| Error::new(TOO_LATE, ""))?;
    Ok(body?.into())
}

/// The answer, or the one in an `HTTPError`.
fn answer_of(value: &Val) -> Option<Arc<Answer>> {
    let inner = || field(value, "fp").as_object::<Answer>();
    value.as_object::<Answer>().or_else(inner)
}

async fn whole(answer: &Answer, most: usize) -> Result<Vec<u8>> {
    let too_large = || Error::new(TOO_LARGE, "");
    let length = answer.headers.value("content-length");
    if length
        .and_then(|length| length.parse().ok())
        .is_some_and(|length: usize| length > most)
    {
        return Err(too_large());
    }
    let mut body = Vec::new();
    loop {
        let piece = answer.read_some(most + 1 - body.len()).await?;
        if piece.is_empty() {
            return Ok(body);
        }
        body.extend_from_slice(&piece);
        if body.len() > most {
            return Err(too_large());
        }
    }
}
