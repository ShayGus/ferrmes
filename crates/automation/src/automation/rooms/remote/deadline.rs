//! A question to another gateway that has one time limit for all its parts: the search for the address, the
//! connection, and each piece of the answer. It never follows the answer to another address.

use std::{
    collections::BTreeSet,
    net::{IpAddr, ToSocketAddrs},
    str::FromStr,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use ferrmes_net::{
    body::Body,
    client::{Options, Timeouts},
    connect::{Guard, Lookup, Refusal},
    error::{ErrorKind, Library, WebError},
};
use futures_util::future::BoxFuture;
use hyper::Method;
use serde_json::{Value, json};
use tokio::task::spawn_blocking;
use url::Url;

use crate::{
    access::{
        ask::{Done, except, is_a},
        dictionary::Dictionary,
    },
    busy::made,
    python::str_of,
    rules::{Call, HermesError, Rule, live::Live, macros::flow, values::Bytes},
    turn::tools::{all_of, error_of, given, new, set_all, start_as},
};

macro_rules! here {
    ($name:literal) => {
        concat!("tui_gateway.hosted_room_peer_deadline:", $name)
    };
}

macro_rules! http {
    ($name:literal) => {
        concat!("tui_gateway.hosted_room_peer_http:", $name)
    };
}

/// These arguments stay in Python.
const KEPT: &[&str] = &["args", "kwargs", "request", "response"];

/// A question that the next connection answers when the first one cannot. Hermes makes these methods in a loop.
macro_rules! ask {
    ($method:literal) => {
        flow!(
            concat!(
                "tui_gateway.hosted_room_peer_transport:FailoverHostedRoomPeerClient.",
                $method
            ),
            |call| async {
                let named = all_of(call, "kwargs").await?.into();
                let this = Live::argument(call, "self");
                this.make_named("_call", [$method], named).await
            }
        )
        .keeps(KEPT)
    };
}

pub(in crate::automation) const RULES: &[Rule] = &[
    flow!(here!("open_peer_url"), |call, timeout: f64| open_url(
        call, timeout
    ))
    .keeps(KEPT),
    flow!(
        http!("_set_response_socket_timeout"),
        |call, remaining: f64| async {
            limit_reads(&Live::argument(call, "response"), remaining).await
        }
    )
    .keeps(KEPT),
    flow!(
        http!("_read_bounded_response"),
        |call, max_bytes: usize, deadline: f64| async {
            read_all(&Live::argument(call, "response"), max_bytes, deadline)
                .await
                .map(Bytes)
        }
    )
    .keeps(KEPT),
    flow!(
        http!("PeerRunsHTTPError.__init__"),
        |call, status_code: Value, error_code: Value| async {
            let this = Live::argument(call, "self");
            start_as(&this, "builtins:RuntimeError", vec![given("message")]).await?;
            let codes = this.other(http!("_REAUTHORIZATION_CODES"));
            let needs = (status_code == 401 || status_code == 403)
                && codes.call("__contains__", [&error_code]).await?;
            let rows = [
                ("retryable", given("retryable")),
                ("ambiguous", given("ambiguous")),
                ("not_admitted", given("not_admitted")),
                ("status_code", status_code),
                ("error_code", error_code),
                ("needs_reauthorization", needs.into()),
            ];
            set_all(&this, &rows).await
        }
    ),
    ask!("prepare"),
    ask!("dispatch"),
    ask!("history"),
    ask!("status"),
    ask!("stop"),
];

fn late() -> HermesError {
    HermesError::new("builtins:TimeoutError", "peer request deadline exceeded")
}

/// The object of a value.
async fn itself<'a>(near: &Live<'a>, value: Value) -> Done<Live<'a>> {
    near.other("operator:getitem")
        .part_of("", (json!([value]), 0))
        .await
}

/// The place of a request. Only so many requests wait at the same time, and one for each gateway. The search for an
/// address cannot stop early, so a late one keeps its place until it ends.
struct Place(Target);

type Target = (String, Option<u16>);

const MOST_PLACES: usize = 4;
static PLACES: Mutex<BTreeSet<Target>> = Mutex::new(BTreeSet::new());

impl Place {
    fn take(target: Target) -> Option<Self> {
        let mut places = PLACES.lock().unwrap_or_else(PoisonError::into_inner);
        (places.len() < MOST_PLACES && places.insert(target.clone())).then(|| Self(target))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut places = PLACES.lock().unwrap_or_else(PoisonError::into_inner);
        places.remove(&self.0);
    }
}

/// The search for the address of a gateway.
struct Search(Arc<Place>);

impl Guard for Search {
    fn addresses<'a>(
        &'a self,
        _scheme: &'a str,
        host: &'a str,
        port: u16,
    ) -> BoxFuture<'a, Result<Vec<IpAddr>, Refusal>> {
        let (place, host) = (Arc::clone(&self.0), host.to_owned());
        Box::pin(async move {
            let search = spawn_blocking(move || {
                let found = (host, port).to_socket_addrs();
                drop(place);
                found
            });
            Ok(search.await??.map(|address| address.ip()).collect())
        })
    }
}

/// Asks the other gateway, and reads its answer to the end. A refusal is an error with the answer in it. It never goes
/// on to another address, because the request has a secret.
async fn open_url<'a>(call: &'a Call, timeout: f64) -> Done<Live<'a>> {
    let request = Live::argument(call, "request");
    let limit = Duration::try_from_secs_f64(timeout).map_err(|_| late())?;
    let address: String = request.field("full_url").await?;
    let url = Url::parse(&address).map_err(|error| wrong(&error))?;
    let host = url.host_str().unwrap_or_default().to_owned();
    let Some(place) = Place::take((host, url.port_or_known_default())) else {
        let text = "peer request capacity reached; retry later";
        return Err(HermesError::new("builtins:TimeoutError", text));
    };
    let place = Arc::new(place);
    let method: String = request.call("get_method", ()).await?;
    let method = Method::from_str(&method).map_err(|error| wrong(&error))?;
    let headers: Dictionary = request.field("headers").await?;
    let options = Options {
        timeouts: Timeouts::total(limit),
        lookup: Lookup::Guarded(Arc::new(Search(Arc::clone(&place)))),
        ..Options::new(Library::Httpx)
    };
    let mut question = options
        .build()
        .request(method, &address)
        .header("Accept-Encoding", "identity")
        .header("Connection", "close");
    for (name, value) in &headers.0 {
        question = question.header(&str_of(name), &str_of(value));
    }
    if let Some(Bytes(body)) = request.field("data").await? {
        question = question.body(Body::Bytes(body.into()));
    }
    let mut reply = match question.send().await {
        Ok(reply) => reply,
        Err(error) => return Err(unreachable(&request, &error).await?),
    };
    let code = reply.status();
    let most: usize = if code >= 300 {
        request.other(http!("MAX_PEER_ERROR_RESPONSE_BYTES"))
    } else {
        request.other(http!("MAX_PEER_RESPONSE_BYTES"))
    }
    .field("")
    .await?;
    let said = new(&request, "email.message:Message").await?;
    for (name, value) in reply.headers() {
        let value = String::from_utf8_lossy(value.as_bytes());
        said.put("", name.as_str(), value).await?;
    }
    let body = match reply.bytes_up_to(most).await {
        Ok(body) => made("io:BytesIO", &[Bytes(body.into())]),
        Err(error) if error.kind() == ErrorKind::TooLarge => {
            return Err(error_of(&request, http!("_PeerResponseTooLarge"), ()).await?);
        }
        Err(error) => return Err(unreachable(&request, &error).await?),
    };
    if code >= 300 {
        let refusal = (address, code, "peer request refused", said, body);
        return Err(error_of(&request, "urllib.error:HTTPError", refusal).await?);
    }
    let answer = request.other("urllib.response:addinfourl");
    answer.part_of("", (body, said, address, code)).await
}

fn wrong(error: &dyn std::error::Error) -> HermesError {
    HermesError::new("builtins:ValueError", error.to_string())
}

/// The error of `urllib` for a request without an answer. The caller looks at its reason: when there was no connection,
/// the other gateway does not know the request.
async fn unreachable(near: &Live<'_>, error: &WebError) -> Done<HermesError> {
    if error.kind().is_timeout() {
        return Ok(late());
    }
    let text = error.to_string();
    let reason = match error.number() {
        _ if matches!(error.kind(), ErrorKind::Resolve | ErrorKind::Blocked) => {
            made("socket:gaierror", &[text])
        }
        Some(number) => made("builtins:OSError", &[json!(number), json!(text)]),
        None => text.into(),
    };
    error_of(near, "urllib.error:URLError", [reason]).await
}

/// Gives the connection behind an answer the rest of the time.
async fn limit_reads(response: &Live<'_>, left: f64) -> Done<()> {
    let mut row = vec![itself(response, json!(response)).await?];
    let mut seen = Vec::<Value>::new();
    for _ in 0..5 {
        let mut next = Vec::new();
        for value in row {
            let id: Value = response.function("builtins:id", [&value]).await?;
            if seen.contains(&id) {
                continue;
            }
            seen.push(id);
            if let Some(limit) = value.child("settimeout").await? {
                let set = limit.make("", [left.max(0.001)]).await;
                return match set {
                    Err(error)
                        if is_a(
                            response,
                            &error,
                            &["builtins:OSError", "builtins:ValueError"],
                        )
                        .await? =>
                    {
                        Ok(())
                    }
                    set => set.map(drop),
                };
            }
            for name in ["fp", "raw", "_sock"] {
                next.extend(value.child(name).await?);
            }
        }
        row = next;
    }
    Ok(())
}

/// Reads an answer that has a largest size and a time limit.
async fn read_all(response: &Live<'_>, most: usize, deadline: f64) -> Done<Vec<u8>> {
    const PIECE: usize = 64 * 1024;
    let too_large = async || error_of(response, http!("_PeerResponseTooLarge"), ()).await;
    let too_late = async || error_of(response, http!("_PeerResponseDeadlineExceeded"), ()).await;
    let size = async {
        let size: Value = response.call("headers.get", ["Content-Length"]).await?;
        response.function::<i64>("builtins:int", [size]).await
    };
    // An answer without its size is right.
    let size = except(size.await)?.unwrap_or(-1);
    if usize::try_from(size).is_ok_and(|size| size > most) {
        return Err(too_large().await?);
    }
    let read = match response.child("read1").await? {
        Some(read) => read,
        None => response.part("read").await?,
    };
    let clock = async || response.function::<f64>(http!("time.monotonic"), ()).await;
    let mut body = Vec::new();
    while body.len() <= most {
        let left = deadline - clock().await?;
        if left <= 0.0 {
            return Err(too_late().await?);
        }
        let limit = http!("_set_response_socket_timeout");
        response.function::<()>(limit, (response, left)).await?;
        let piece = match except(read.part_of("", [PIECE.min(most + 1 - body.len())]).await)? {
            Err(error) if clock().await? >= deadline => {
                return Err(too_late().await?.because(&error));
            }
            piece => piece?,
        };
        if !piece.is_true().await? {
            return Ok(body);
        }
        if !piece
            .is_one_of(&["builtins:bytes", "builtins:bytearray"])
            .await?
        {
            let text = "peer returned a non-byte response";
            return Err(HermesError::new("builtins:ValueError", text));
        }
        let Bytes(piece) = response.function("builtins:bytes", [&piece]).await?;
        body.extend(piece);
    }
    Err(too_large().await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gateway_has_one_place_and_all_have_four() {
        let target = |port: u16| ("192.0.2.1".to_owned(), Some(port));
        let first = Place::take(target(1)).unwrap();
        assert!(Place::take(target(1)).is_none());
        let others: Vec<_> = (2..=4)
            .filter_map(|port| Place::take(target(port)))
            .collect();
        assert_eq!(others.len(), 3);
        assert!(Place::take(target(5)).is_none());
        drop(first);
        assert!(Place::take(target(5)).is_some());
        assert!(Place::take(target(1)).is_some());
    }
}
