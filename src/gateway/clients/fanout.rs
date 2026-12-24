//! The events of one chat for more than one client. Each client has a list of the lines that it did not get yet, and a
//! thread of its own that sends them. So a slow client stops neither the turn nor the other clients. A client that is
//! too slow loses its place. It must connect again and read what it missed.

use serde_json::{Value, json};

use super::wire::{LINE, line_for};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    busy::{NONE, fields, made},
    commands::step::{Step, except},
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, inner},
        values::Tuple,
    },
    turn::tools::set_all,
};

const IS_CURRENT: &str = "tui_gateway.transport:FanoutTransport._drain.<locals>.is_current";

pub(super) const RULES: &[Rule] = &[
    flow!("tui_gateway.transport:FanoutBatch.__iter__", |call| async {
        let batch = Live::argument(call, "self");
        let read = batch.other("json:loads");
        let lines = batch.part("lines").await?;
        batch.made_by("builtins:map", (read, lines)).await
    }),
    flow!(
        "tui_gateway.transport:FanoutTransport.__init__",
        |call| async {
            let all = Live::argument(call, "self");
            let lock = made("threading:Lock", &NONE);
            set_all(&all, &[("_lock", lock), ("_peers", json!([]))]).await?;
            for client in all.given("transports").items().await? {
                all.call::<Value>("attach", [client]).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "tui_gateway.transport:FanoutTransport.attach",
        |call| async {
            let all = Live::argument(call, "self");
            let Some(client) = Live::optional(call, "transport") else {
                return Ok(false);
            };
            if client.same(&all).await? {
                return Ok(false);
            }
            all.hold("_lock", attach(&all, &client)).await
        }
    ),
    flow!(
        "tui_gateway.transport:FanoutTransport._remove",
        |call| async {
            let all = Live::argument(call, "self");
            remove(&all, &all.given("peer")).await
        }
    ),
    flow!(
        "tui_gateway.transport:FanoutTransport.detach",
        |call| async {
            let all = Live::argument(call, "self");
            let client = all.given("transport");
            let work = async {
                let Some(place) = place_of(&all, &client).await? else {
                    return Ok(false);
                };
                let was_there: bool = place.field("attached").await?;
                remove(&all, &place).await?;
                Ok(was_there)
            };
            all.hold("_lock", work).await
        }
    ),
    flow!(
        "tui_gateway.transport:FanoutTransport.contains",
        |call| async {
            let all = Live::argument(call, "self");
            let client = all.given("transport");
            let work = async {
                for place in all.part("_peers").await?.items().await? {
                    if place.field("attached").await?
                        && place.part("transport").await?.same(&client).await?
                    {
                        return Ok(true);
                    }
                }
                Ok(false)
            };
            all.hold("_lock", work).await
        }
    ),
    flow!(
        "tui_gateway.transport:FanoutTransport.transports",
        |call| async {
            let all = Live::argument(call, "self");
            all.hold("_lock", clients(&all)).await
        }
    ),
    flow!(
        "tui_gateway.transport:FanoutTransport.has_transports",
        |call| async {
            let all = Live::argument(call, "self");
            let not = all.given_or_none("excluding");
            for client in all.part_of("transports", NONE).await?.items().await? {
                let is_other = match &not {
                    Some(not) => !client.same(not).await?,
                    None => true,
                };
                if is_other {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    ),
    flow!(
        "tui_gateway.transport:FanoutTransport._is_current",
        |call, generation: i64| async {
            let all = Live::argument(call, "self");
            let place = all.given("peer");
            let now = all.hold("_lock", place.field::<i64>("generation"));
            Ok(now.await? == generation)
        }
    ),
    flow!(
        "tui_gateway.transport:FanoutTransport._drain",
        |call| async {
            let all = Live::argument(call, "self");
            send_all(&all, &all.given("peer")).await
        }
    ),
    inner!(IS_CURRENT, |call, generation: i64| async {
        let all = Live::argument(call, "all");
        all.call::<Value>("_is_current", (all.given("place"), generation))
            .await
    }),
    flow!(
        "tui_gateway.transport:FanoutTransport._signal_overflow_detach",
        |call| async {
            let client = Live::argument(call, "transport");
            let close = async {
                let abort = client.known_field::<Value>("abort").await?;
                let has_abort = abort.as_ref().is_some_and(is_true);
                let close = if has_abort { "abort" } else { "close" };
                client.call::<Value>(close, NONE).await
            };
            if except(close.await)?.is_err() {
                tracing::debug!("fanout overflow close failed; membership already dropped");
            }
            Ok(())
        }
    ),
    flow!(
        "tui_gateway.transport:FanoutTransport.write",
        |call| async {
            let all = Live::argument(call, "self");
            // The line is ready here, so a later change of the event does not change it.
            let line = line_for(&all, "fanout", LINE).await?;
            let size = size_of(&all, &line).await?;
            let work = give(&all, &line, size);
            let (is_there, lost) = all.hold("_lock", work).await?;
            for client in lost {
                all.call::<Value>("_signal_overflow_detach", [client])
                    .await?;
            }
            Ok(is_there)
        }
    )
    .keeps(&["obj", "encoded"]),
    flow!(
        "tui_gateway.transport:FanoutTransport.close",
        |call| async {
            let all = Live::argument(call, "self");
            let work = async {
                for place in all.part("_peers").await?.items().await? {
                    remove(&all, &place).await?;
                }
                Ok(())
            };
            all.hold("_lock", work).await
        }
    ),
];

/// The place of a client in the list, also of one that left while its thread still sends.
async fn place_of<'a>(all: &Live<'a>, client: &Live<'_>) -> Step<Option<Live<'a>>> {
    for place in all.part("_peers").await?.items().await? {
        if place.part("transport").await?.same(client).await? {
            return Ok(Some(place));
        }
    }
    Ok(None)
}

async fn clients<'a>(all: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let mut clients = Vec::new();
    for place in all.part("_peers").await?.items().await? {
        if place.field("attached").await? {
            clients.push(place.part("transport").await?);
        }
    }
    Ok(clients)
}

async fn attach(all: &Live<'_>, client: &Live<'_>) -> Step<bool> {
    let Some(place) = place_of(all, client).await? else {
        let place = all.other("tui_gateway.transport:_FanoutPeer");
        let place = place.part_of("", [client]).await?;
        all.call::<()>("_peers.append", [place]).await?;
        return Ok(true);
    };
    if place.field("attached").await? {
        return Ok(false);
    }
    // The client came back while its thread still sends. The same thread goes on, so no line overtakes another one.
    empty(&place).await?;
    let generation: i64 = place.field("generation").await?;
    let rows = [
        ("attached", json!(true)),
        ("generation", json!(generation + 1)),
    ];
    set_all(&place, &rows).await?;
    Ok(true)
}

async fn empty(place: &Live<'_>) -> Step<()> {
    place.call::<()>("pending.clear", NONE).await?;
    place.set("pending_bytes", 0).await
}

/// Takes a client out of the list. The lines that its thread has already are old then, too. A client whose thread still
/// sends stays in the list until the thread ends.
async fn remove(all: &Live<'_>, place: &Live<'_>) -> Step<()> {
    let (generation, is_writing): (i64, bool) = fields(place, &["generation", "writing"]).await?;
    let rows = [
        ("attached", json!(false)),
        ("generation", json!(generation + 1)),
    ];
    set_all(place, &rows).await?;
    empty(place).await?;
    if !is_writing && all.call::<bool>("_peers.__contains__", [place]).await? {
        all.call::<()>("_peers.remove", [place]).await?;
    }
    Ok(())
}

/// The number of the bytes of a line. A line with half of an emoji is still in Python.
async fn size_of(any: &Live<'_>, line: &Value) -> Step<usize> {
    if let Some(line) = line.as_str() {
        return Ok(line.len());
    }
    let named = json!({"errors": "surrogatepass"});
    let encode = json!({
        (NEW.as_str()): "operator:methodcaller", "args": ["encode", "utf-8"], "named": named,
    });
    let bytes = made("operator:call", &(encode, line));
    any.function("builtins:len", [bytes]).await
}

/// Puts the line in the list of each client. The result says whether a client is still there, and which ones lost their
/// place without a message about it.
async fn give<'a>(all: &Live<'a>, line: &Value, size: usize) -> Step<(bool, Vec<Live<'a>>)> {
    let (most, most_bytes): (usize, usize) =
        fields(all, &["_MAX_PENDING_FRAMES", "_MAX_PENDING_BYTES"]).await?;
    let mut lost = Vec::new();
    for place in all.part("_peers").await?.items().await? {
        let known = ["attached", "pending_bytes", "writing"];
        let (is_there, bytes, is_writing): (bool, usize, bool) = fields(&place, &known).await?;
        if !is_there {
            continue;
        }
        let waiting: usize = place.call("pending.__len__", NONE).await?;
        if waiting < most && bytes + size <= most_bytes {
            place.call::<()>("pending.append", [line]).await?;
            place.set("pending_bytes", bytes + size).await?;
        } else {
            tracing::warn!("fanout subscriber backlog full; detaching peer");
            remove(all, &place).await?;
            let client = place.part("transport").await?;
            let notice = match all.given_or_none("overflow") {
                Some(overflow) => overflow.make("", [&client]).await?,
                None => None,
            };
            let Some(notice) = notice else {
                lost.push(client);
                continue;
            };
            // The last line of this client says that it must read the chat again.
            let write = "tui_gateway.transport:serialize_frame";
            let log = all.other("tui_gateway.transport:logger");
            let end: Value = all.function(write, (notice, "fanout", log)).await?;
            place.call::<()>("pending.append", [end]).await?;
            if !all.call::<bool>("_peers.__contains__", [&place]).await? {
                all.call::<()>("_peers.append", [&place]).await?;
            }
        }
        if !is_writing {
            place.set("writing", true).await?;
            start(all, &place).await?;
        }
    }
    let is_there = !clients(all).await?.is_empty();
    Ok((is_there, lost))
}

/// Starts the thread that sends the lines of a client.
async fn start(all: &Live<'_>, place: &Live<'_>) -> Step<()> {
    let args = Tuple { items: [place] };
    let named = json!({
        "target": all.part("_drain").await?, "args": args, "name": "tui-fanout", "daemon": true,
    });
    let thread = all.other("threading:Thread");
    let thread = thread.part_of_named("", NONE, named).await?;
    thread.call("start", NONE).await
}

/// The work of the thread of a client. It ends when all lines are sent, or when the client is gone.
async fn send_all(all: &Live<'_>, place: &Live<'_>) -> Step<()> {
    loop {
        let take = async {
            if place.call::<usize>("pending.__len__", NONE).await? == 0 {
                place.set("writing", false).await?;
                if !place.field::<bool>("attached").await? {
                    remove(all, place).await?;
                }
                return Ok(None);
            }
            let generation: i64 = place.field("generation").await?;
            // All lines go at once. One round for each line would be slower than the agent writes.
            let lines = made("builtins:list", &[place.part("pending").await?]);
            let batch = all.other("tui_gateway.transport:FanoutBatch");
            let batch = batch.part_of("", [lines]).await?;
            empty(place).await?;
            Ok(Some((generation, batch)))
        };
        let Some((generation, batch)) = all.hold("_lock", take).await? else {
            return Ok(());
        };
        match except(send(all, place, generation, &batch).await)? {
            Ok(Some(true) | None) => continue,
            Ok(Some(false)) => {}
            Err(_) => tracing::debug!("fanout write failed; pruning peer"),
        }
        let end = async {
            if place.field::<i64>("generation").await? != generation {
                return Ok(false);
            }
            place.set("writing", false).await?;
            remove(all, place).await?;
            Ok(true)
        };
        if all.hold("_lock", end).await? {
            return Ok(());
        }
    }
}

/// Sends the lines and waits until they are out. The result is `None` if the lines are old.
async fn send(
    all: &Live<'_>,
    place: &Live<'_>,
    generation: i64,
    batch: &Live<'_>,
) -> Step<Option<bool>> {
    let client = place.part("transport").await?;
    let method = async |name: &str| {
        let method = client.child(name).await?;
        Ok::<_, HermesError>(match method {
            Some(method) if method.is_true().await? => Some(method),
            _ => None,
        })
    };
    let current = method("write_many_if_current_async").await?;
    let many = match &current {
        Some(_) => None,
        None => client.child("write_many_async").await?,
    };
    let event_loop = client.child("_loop").await?;
    let is_current = async || {
        let known = (place, generation);
        all.call::<Value>("_is_current", known)
            .await
            .map(|is| is_true(&is))
    };
    if let (Some(write), Some(event_loop)) = (current.as_ref().or(many.as_ref()), event_loop) {
        let work = if current.is_some() {
            let known = json!({"all": all, "place": place, "generation": generation});
            let check = all.callback(IS_CURRENT, known, &[]).await?;
            write.later("", (batch, check)).await?
        } else if is_current().await? {
            let lines = made("builtins:list", &[batch]);
            write.later("", [lines]).await?
        } else {
            return Ok(None);
        };
        let work = work.ok_or_else(for_python)?;
        let start = all.other("agent.async_utils:safe_schedule_threadsafe");
        let Some(sent) = start.later("", (work, event_loop)).await? else {
            return Ok(Some(false));
        };
        let is_sent: Value = sent.call("result", NONE).await?;
        return Ok(Some(is_true(&is_sent)));
    }
    let frames = made("builtins:iter", &[batch]);
    let frames = all.other("builtins:list").part_of("", [frames]).await?;
    for index in 0..frames.length().await? {
        if is_current().await? {
            let frame = frames.item(index).await?;
            if !is_true(&client.call("write", [frame]).await?) {
                return Ok(Some(false));
            }
        }
    }
    Ok(Some(true))
}
