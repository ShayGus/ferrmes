//! The memory of a chat stays open between two requests. The interface makes a new agent for each request, and that one
//! gets the memory back from here.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, except, must, things},
    busy::{NONE, made},
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Truth, Tuple},
    },
    turn::tools::{attributes, fields, given, inside, or_nothing, quiet, tell},
};

macro_rules! memories {
    ($name:literal) => {
        concat!(
            "gateway.platforms.api_server_memory_sessions:ApiServerMemorySessions.",
            $name
        )
    };
}

pub(in crate::profiles) const RULES: &[Rule] = &[
    Rule::plain(memories!("__init__"), &[], |_| {
        fields(&[
            // For each home and chat: the memory, its home, and the time of its last use on two clocks.
            ("_entries", made("collections:OrderedDict", &NONE)),
            ("_lock", made("threading:Lock", &NONE)),
            ("_max_size", given("max_size")),
            ("_idle_ttl_secs", given("idle_ttl_secs")),
            ("_closed", false.into()),
            ("_evictions", made("builtins:set", &NONE)),
        ])
    }),
    flow!(memories!("_bounds"), |call| async {
        let items = bounds(&Live::argument(call, "self")).await?;
        Ok::<_, HermesError>(Tuple { items })
    }),
    flow!(memories!("_owner_home"), |call| async {
        let near = Live::name(call, "hermes_constants:get_hermes_home");
        let home = made(
            "pathlib:Path",
            &[made("hermes_constants:get_hermes_home", &NONE)],
        );
        let home = near.other("builtins:tuple").part_of("", [[home]]).await?;
        let home = json!(home.item(0).await?);
        let key = made("hermes_constants:hermes_home_key", &[&home]);
        Ok::<_, HermesError>(Tuple { items: (key, home) })
    }),
    flow!(memories!("checkout"), |call, session_id: Value| async {
        take(&Live::argument(call, "self"), &session_id).await
    }),
    flow!(memories!("checkin"), |call| async {
        give_back(&Live::argument(call, "self")).await
    }),
    flow!(memories!("close_all"), |call, timeout: Option<f64>| async {
        close(&Live::argument(call, "self"), timeout).await
    }),
    flow!(memories!("_shutdown_async"), |call| async {
        end_later(&Live::argument(call, "self")).await
    }),
    flow!(memories!("_evict"), |call| async {
        let this = Live::argument(call, "self");
        let done = tell(&this, "_shutdown", (given("manager"), given("owner"))).await;
        this.hold("_lock", tell(&this, "_evictions.discard", [given("done")]))
            .await?;
        tell(&this.given("done"), "set", ()).await?;
        done
    }),
    flow!(memories!("_shutdown"), |call| async {
        let manager = Live::argument(call, "manager");
        if let Err(error) = except(end(&manager).await)? {
            tracing::debug!("api_server memory manager shutdown failed: {error}");
        }
        Ok::<_, HermesError>(())
    }),
    flow!(memories!("parked"), |call| async {
        let this = Live::argument(call, "self");
        let read = async {
            let first = made("operator:itemgetter", &[0]);
            let entries = made("operator:call", &[inside(&this, "_entries.values")]);
            let memories = made("builtins:map", &(first, entries));
            let all = made("builtins:zip", &(inside(&this, "_entries"), memories));
            this.made_by("builtins:dict", [all]).await
        };
        this.hold("_lock", read).await
    }),
];

/// How many memories stay open, and for how many seconds.
async fn bounds(this: &Live<'_>) -> Done<(Value, Value)> {
    const NAMES: [&str; 2] = ["max_size", "idle_ttl_secs"];
    const FIELDS: [&str; 2] = ["_max_size", "_idle_ttl_secs"];
    const USUAL: [&str; 2] = [
        "gateway.run:_AGENT_CACHE_MAX_SIZE",
        "gateway.run:_AGENT_CACHE_IDLE_TTL_SECS",
    ];
    let mut own = attributes(this, FIELDS).await?;
    if own.iter().any(Value::is_null) {
        let config = made("gateway.run:_load_gateway_config", &NONE);
        let read = "gateway.agent_cache_pressure:resolve_agent_cache_bounds";
        let set = quiet(this.made_by(read, [config]).await)?.flatten();
        let set = match &set {
            Some(set) => attributes(set, NAMES).await?,
            None => Default::default(),
        };
        for (((own, field), set), usual) in own.iter_mut().zip(FIELDS).zip(set).zip(USUAL) {
            if own.is_null() {
                *own = if is_true(&set) {
                    set
                } else {
                    this.other(usual).field("").await?
                };
                this.set(field, &*own).await?;
            }
        }
    }
    let [most, longest] = own;
    Ok((most, longest))
}

/// The name of the home of this request, and the home itself.
async fn home_of<'a>(this: &Live<'a>) -> Done<(String, Option<Live<'a>>)> {
    let home = this.part_of("_owner_home", ()).await?;
    Ok((home.value(0).await?, home.item(1).await?))
}

/// The memory that an earlier request of this chat gave back. After a long time the name of a chat can belong to a new
/// one, and the new one must not see the memory of the old one.
async fn take<'a>(this: &Live<'a>, chat: &Value) -> Done<Option<Live<'a>>> {
    if !is_true(chat) {
        return Ok(None);
    }
    let (home, _) = home_of(this).await?;
    let find = async {
        if this.field("_closed").await? {
            return Ok(None);
        }
        let key = Tuple {
            items: (home, chat),
        };
        this.make("_entries.pop", (key, Value::Null)).await
    };
    let Some(entry) = this.hold("_lock", find).await? else {
        return Ok(None);
    };
    let longest = this.other("persistence.authority.vocabulary:RETRY_HORIZON_S");
    let (now, longest): (f64, f64) = (
        this.function("time:time", ()).await?,
        longest.field("").await?,
    );
    let memory = entry.item(0).await?;
    if now - entry.value::<f64>(3).await? > longest {
        tell(this, "_shutdown_async", (memory, entry.item(1).await?)).await?;
        return Ok(None);
    }
    Ok(memory)
}

/// Keeps the memory of an agent for the next request of the chat, and ends the ones that nobody used for long.
async fn give_back(this: &Live<'_>) -> Done<()> {
    let agent = this.given("agent");
    let Some(memory) = agent.child("_memory_manager").await? else {
        return Ok(());
    };
    let [chat] = attributes(&agent, ["session_id"]).await?;
    let chat = or_nothing(&chat);
    if chat.is_empty() {
        return Ok(());
    }
    let (home_key, home) = home_of(this).await?;
    let bounds: Tuple<(f64, f64)> = this.call("_bounds", ()).await?;
    let (most, longest) = bounds.items;
    let now: f64 = this.function("time:monotonic", ()).await?;
    let key = Tuple {
        items: (&home_key, &chat),
    };
    let mut old = Vec::new();
    let work = async {
        if this.field("_closed").await? {
            return Ok(true);
        }
        let entries = this.part("_entries").await?;
        if let Some(entry) = entries.make("pop", (&key, Value::Null)).await?
            && let Some(other) = entry.item(0).await?
            && !other.same(&memory).await?
        {
            old.push((other, entry.item(1).await?));
        }
        let entry = Tuple {
            items: (&memory, &home, now, made("time:time", &NONE)),
        };
        entries.put("", &key, entry).await?;
        let keys: Vec<Value> = this.function("builtins:list", [&entries]).await?;
        for key in keys {
            let entry = entries.part_of("__getitem__", [&key]).await?;
            let Some(other) = entry.item(0).await? else {
                continue;
            };
            if other.same(&memory).await? {
                continue;
            }
            let is_old = now - entry.value::<f64>(2).await? > longest;
            #[expect(clippy::cast_precision_loss, reason = "it counts open chats")]
            let count = entries.length().await? as f64;
            if is_old || count > most {
                let home = entry.item(1).await?;
                tell(&entries, "__delitem__", [&key]).await?;
                old.push((other, home));
            }
        }
        Ok(false)
    };
    if this.hold("_lock", work).await? {
        // The interface ended already, and no later step would find the memory. So it ends here.
        return tell(this, "_shutdown", (memory, home)).await;
    }
    for (memory, home) in old {
        tell(this, "_shutdown_async", (memory, home)).await?;
    }
    Ok(())
}

/// The end of the interface. All memories end now, and then this waits for those that end in other threads.
async fn close(this: &Live<'_>, seconds: Option<f64>) -> Done<bool> {
    let list = |what: &str| made("builtins:list", &[inside(this, what)]);
    let take = async {
        this.set("_closed", true).await?;
        let entries = made("operator:call", &[inside(this, "_entries.values")]);
        let entries = things(this, entries).await?;
        tell(this, "_entries.clear", ()).await?;
        Ok(entries)
    };
    for entry in this.hold("_lock", take).await? {
        tell(
            this,
            "_shutdown",
            (entry.item(0).await?, entry.item(1).await?),
        )
        .await?;
    }
    let waiting = this.hold("_lock", things(this, list("_evictions"))).await?;
    let start = std::time::Instant::now();
    for done in &waiting {
        let left = seconds.map(|seconds| (seconds - start.elapsed().as_secs_f64()).max(0.0));
        tell(done, "wait", [left]).await?;
    }
    for done in &waiting {
        if !done.call::<bool>("is_set", ()).await? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Ends a memory in a thread of its own. The request that finds an old memory does not wait for it.
async fn end_later(this: &Live<'_>) -> Done<()> {
    let done = this.other("threading:Event").part_of("", ()).await?;
    let begin = async {
        if this.field("_closed").await? {
            return Ok(true);
        }
        tell(this, "_evictions.add", [&done]).await?; // before the start, because `close_all` waits for it
        Ok(false)
    };
    let (memory, home) = (given("manager"), given("owner"));
    if this.hold("_lock", begin).await? {
        return tell(this, "_shutdown", (memory, home)).await;
    }
    let named =
        json!({"args": Tuple { items: (memory, home, &done) }, "name": "api-server-memory-evict"});
    let start = async {
        let thread = this.other("agent.memory_provider:spawn_context_thread");
        let thread = thread
            .part_of_named("", [given("self._evict")], named)
            .await?;
        tell(&thread, "start", ()).await
    };
    let started = start.await;
    if started.is_err() {
        this.hold("_lock", tell(this, "_evictions.discard", [&done]))
            .await?;
        tell(&done, "set", ()).await?;
    }
    started
}

/// Writes what waits, at most 10 seconds, and ends the memory. The service of the memory reads its home and its login
/// now, so this needs the profile of the memory and not the one of the request.
async fn end(manager: &Live<'_>) -> Done<()> {
    let owner = manager.given_or_none("owner");
    let scope = async {
        let is_many = manager.other("agent.secret_scope:is_multiplex_active");
        match &owner {
            Some(owner) if is_many.call::<Truth>("", ()).await?.0 => {
                manager
                    .made_by("gateway.run:_profile_runtime_scope", [owner])
                    .await
            }
            _ => Ok(None),
        }
    };
    let scope = match quiet(scope.await)?.flatten() {
        Some(scope) => scope,
        None => must(manager.made_by("contextlib:nullcontext", ()).await?)?,
    };
    scope
        .hold("", async {
            quiet(
                manager
                    .call_named::<()>("flush_pending", (), json!({"timeout": 10}))
                    .await,
            )?;
            tell(manager, "shutdown_all", ()).await
        })
        .await
}
