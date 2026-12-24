//! The scopes of a profile: what Hermes sets before it works for a profile, and takes back after the work. The keys of
//! a profile stay in Python.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, is_a, must, things},
    busy::{NONE, made},
    python::is_true,
    rules::{
        Call, Rule,
        live::{Live, Scope},
        macros::flow,
        values::{Object, Tuple},
    },
    turn::tools::{fields, give, give_this, give_with, given, inside, refusal, set_variables},
};

macro_rules! prefetch {
    ($name:literal) => {
        concat!("gateway.profile_scope_prefetch:", $name)
    };
}

macro_rules! owners {
    ($name:literal) => {
        concat!("gateway.session_authorities:", $name)
    };
}

macro_rules! ingress {
    ($name:literal) => {
        concat!("gateway.platforms.webhook_ingress:", $name)
    };
}

/// The settings and the keys of a profile, for the work of the caller.
const RUNTIME: &str = "gateway.run:_profile_runtime_scope";
/// The settings and the keys that another thread read before.
const REMEMBER: &str = prefetch!("remember_prepared");
const PREPARE: &str = prefetch!("prepare_profile_scope");
const LISTEN: &str = "gateway.webapp_listener:_LISTEN_OVERRIDE";
const ITEM: &str = "operator:getitem";
const PATH: &str = "pathlib:Path";
/// The errors of a profile whose settings cannot be read. The second one is a `SystemExit`.
const UNREADABLE: &[&str] = &[
    "builtins:Exception",
    "hermes_cli.config_backend:ConfigBackendUnavailable",
];

pub(super) const RULES: &[Rule] = &[
    flow!(
        prefetch!("authorization_scope"),
        |call, hydrate_secrets: bool, snapshot: bool| check(call, hydrate_secrets, snapshot)
    ),
    flow!(prefetch!("prepared_profile_runtime_scope"), |call| async {
        let home = Live::argument(call, "profile_home");
        let prepared = home.other(PREPARE).part_of("", [&home]).await?;
        let part = |place: usize| made(ITEM, &(&prepared, place));
        let work = async {
            let pair = json!(Tuple {
                items: (part(0), part(1))
            });
            let remember = home.other(REMEMBER);
            remember
                .within("", (&home, pair, part(2)), give(call))
                .await
        };
        let args = (made(PATH, &[&home]), part(0));
        let named = json!({"prepared_terminal_scope": part(1)});
        home.other(RUNTIME)
            .within_named("", args, named, work)
            .await
    }),
    flow!(
        prefetch!("prefetched_profile_scopes"),
        |call, launch: bool, fresh: bool| async {
            let mut open = Vec::new();
            let work = async {
                prefetch(call, launch, fresh, &mut open).await?;
                give(call).await
            };
            let mut done = work.await;
            while let Some(scope) = open.pop() {
                done = scope.leave(done).await;
            }
            done
        }
    ),
    Rule::plain(owners!("SessionAuthorities.__init__"), &[], |_| {
        let launch = made(owners!("hermes_home_key"), &[given("launch_home")]);
        fields(&[
            ("launch_key", launch),
            ("_by_key", json!({})),
            ("_names", json!({})),
            // One event for each profile whose owner is not ready yet. It is set when the owner is there, or when its
            // start failed.
            ("_starting", json!({})),
            // A gateway that served a second profile once keeps its rule: a home without an owner has none.
            (
                "multiplexed",
                made("builtins:bool", &[given("multiplexed")]),
            ),
        ])
    }),
    flow!(owners!("async_owner_scope"), |call| of_owner(call)),
    flow!(ingress!("producer_scope"), |call| of_webhook(call)),
    flow!(ingress!("_delivery_turn"), |call| async {
        let key = Live::argument(call, "key");
        // Without an id from the other side, no second delivery can be the same.
        if !key
            .function("builtins:bool", [made(ITEM, &(&key, 2))])
            .await?
        {
            return give(call).await;
        }
        let turns = Object::name(ingress!("_deliveries"));
        let turn = key.other("gateway.session_authority:keyed_turn");
        turn.within("", (turns, &key), give(call)).await
    }),
    flow!("gateway.user_device_bridge:owner_draining", |call| async {
        let is_ending = made("builtins:bool", &[given("draining")]);
        give_with(
            call,
            &[("gateway.user_device_bridge:_owner_draining", is_ending)],
        )
        .await
    }),
    flow!(
        "gateway.webapp_listener:scoped_listen_override",
        |call| async {
            let Some(listen) = Live::optional(call, "listen") else {
                return give(call).await;
            };
            let read = listen.other("gateway.webapp_listener:parse_listen_address");
            let address = read.part_of("", [&listen]).await?;
            let set = set_variables(call, &[(LISTEN, json!(address))]).await?;
            let done = give_this(call, &address).await;
            set.back().await?;
            done
        }
    ),
    Rule::plain(
        "gateway.run_platform_reconcile:PlatformChangeLedger.__init__",
        &[],
        |_| {
            fields(&[
                ("_lock", made("threading:Lock", &NONE)),
                ("_lists", json!({})),
                ("_latest", json!({})),
            ])
        },
    ),
    flow!(
        "gateway.run_platform_reconcile:GatewayPlatformReconcileMixin._install_turn",
        |call| async {
            // An app that has nothing to install never waits for the installation of another one.
            let this = Live::argument(call, "self");
            let ask = Object::name("gateway.platform_registry:platform_registry.needs_install");
            let app = given("platform.value");
            if !this
                .call("_run_in_executor_with_context", (ask, app))
                .await?
            {
                return give(call).await;
            }
            this.within("_deferred_install_serial", (), give(call))
                .await
        }
    ),
    flow!(
        "gateway.platforms.api_server:_reserve_pending_api_work",
        |call| async {
            let adapter = Live::argument(call, "adapter");
            let place = json!({"active": true, "detached": false});
            let place = adapter.other("builtins:dict").part_of("", [place]).await?;
            let count: u64 = adapter.field("_pending_agent_requests").await?;
            adapter.set("_pending_agent_requests", count + 1).await?;
            let done = give_this(call, &place).await;
            // The caller can give its place to a task. Then the end of the task gives it back.
            if !place.call("__getitem__", ["detached"]).await? {
                let release = "gateway.platforms.api_server:_release_pending_api_work";
                adapter.made_by(release, (&adapter, &place)).await?;
            }
            done
        }
    ),
    Rule::plain(
        "gateway.run_adapters:_UnresolvedProfileHome.__repr__",
        &[],
        |_| Some("<unresolved profile home>".into()),
    ),
];

/// The scope for the check of a person. In the event loop, a profile whose keys are not there yet gets the last ones
/// that were read, and another thread reads the new ones.
async fn check(call: &Call, with_keys: bool, may_be_old: bool) -> Done<()> {
    let given = Live::argument(call, "profile_home");
    let home = given.other(PATH).part_of("", [&given]).await?;
    let key: Value = home.function(prefetch!("hermes_home_key"), [&home]).await?;
    let lock = home.other(prefetch!("_LAST_LOCK"));
    let epochs = home.other(prefetch!("_LAST_EPOCH"));
    let epoch = async || epochs.call::<i64>("get", (&key, 0)).await;
    let first = lock.hold("", epoch()).await?;
    let is_ready: bool = home
        .function(prefetch!("authorization_scope_ready"), [&home])
        .await?;
    let last = if is_ready || !may_be_old {
        None
    } else {
        home.made_by(prefetch!("_last_prepared"), [&home]).await?
    };
    let [keys, terminal] = match &last {
        Some(last) => {
            home.made_by(prefetch!("_refresh_off_loop"), [&home])
                .await?;
            [0, 1].map(|place| made(ITEM, &(last, place)))
        }
        None => [Value::Null, Value::Null],
    };
    let reads = with_keys || !(is_ready || may_be_old);
    let is_new = last.is_none() && (is_ready || reads);
    let work = async {
        if is_new && home.function(prefetch!("_on_loop"), ()).await? {
            let now = home.other("hermes_scope:current_state").part_of("", ());
            let now = now.await?;
            if let Some(keys) = now.child("secrets").await? {
                let saved = json!(Tuple {
                    items: (
                        made("builtins:dict", &[inside(&keys, "mapping")]),
                        inside(&now, "terminal")
                    )
                });
                let save = async {
                    // A change of the profile in between makes these values old.
                    if epoch().await? == first {
                        home.other(prefetch!("_LAST_PREPARED"))
                            .put("", &key, saved)
                            .await?;
                    }
                    Ok(())
                };
                lock.hold("", save).await?;
            }
        }
        give(call).await
    };
    let named = json!({"hydrate_secrets": reads, "prepared_terminal_scope": terminal});
    home.other(RUNTIME)
        .within_named("", (&home, keys), named, work)
        .await
}

/// Reads the settings and the keys of these profiles, and remembers them for the work of the caller. An error is only a
/// line in the log here: the work meets it again at a place that can handle it.
async fn prefetch<'a>(
    call: &'a Call,
    with_launch: bool,
    is_fresh: bool,
    open: &mut Vec<Scope<'a>>,
) -> Done<()> {
    let near = Live::name(call, REMEMBER);
    let remember = async |args: Vec<Value>| near.open("", args, json!({})).await;
    let homes = made("builtins:dict.fromkeys", &[given("profile_homes")]);
    for home in things(&near, homes).await? {
        let prepare = home.other(PREPARE);
        let args = [made(PATH, &[&home])];
        let prepared = prepare
            .part_of_named("", args, json!({"fresh": is_fresh}))
            .await;
        match prepared {
            Ok(prepared) => open.push(remember(remembered(&home, &prepared)).await?),
            Err(error) if is_a(&home, &error, UNREADABLE).await? => {
                home.made_by(prefetch!("_clear_last_prepared"), [&home])
                    .await?;
                tracing::debug!("the scope of a profile is not ready: {}", error.text());
                if is_fresh {
                    // The older values that this read replaces must not answer for it.
                    let now = made(prefetch!("scope_generation"), &NONE);
                    open.push(remember(vec![json!(home), Value::Null, now]).await?);
                }
            }
            Err(error) => return Err(error),
        }
    }
    if !with_launch {
        return Ok(());
    }
    let prepare = "tui_gateway.launch_profile_policy:prepare_launch_profile_scope";
    match near.made_by(prepare, ()).await {
        Ok(Some(launch)) => {
            let part = |place: usize| made(ITEM, &(&launch, place));
            let args = vec![part(0), part(1), part(2), "launch".into()];
            open.push(remember(args).await?);
            Ok(())
        }
        Ok(None) => Ok(()),
        Err(error) if is_a(&near, &error, UNREADABLE).await? => {
            tracing::debug!(
                "the scope of the first profile is not ready: {}",
                error.text()
            );
            Ok(())
        }
        Err(error) => Err(error),
    }
}

fn remembered(home: &Live<'_>, prepared: &Live<'_>) -> Vec<Value> {
    let pair = made("builtins:slice", &(0, 2));
    vec![
        json!(home),
        made(ITEM, &(prepared, pair)),
        made(ITEM, &(prepared, 2)),
    ]
}

/// The scope of the profile that this owner serves. A client asks for its lists each second, so a worker thread reads
/// the files of the profile and the event loop goes on.
async fn of_owner(call: &Call) -> Done<()> {
    let owner = Live::argument(call, "authority");
    let has_more: Option<Value> = match owner.child("runner").await? {
        Some(runner) => runner.known_field("config.multiplex_profiles").await?,
        None => None,
    };
    if !has_more.is_some_and(|has_more| is_true(&has_more)) {
        let launch = "tui_gateway.launch_profile_policy:async_launch_profile_scope_if_multiplexed";
        return owner.other(launch).within("", (), give(call)).await;
    }
    let home = made("builtins:str", &[inside(&owner, "profile_id")]);
    let home = owner.other(PATH).part_of("", [home]).await?;
    if !home.call("is_absolute", ()).await? {
        return give(call).await;
    }
    let prepare = owner.other("asyncio:to_thread");
    let read = Object::name(owners!("_prepare_owner_scope"));
    let Some(prepared) = prepare.make("", (read, &home)).await? else {
        return give(call).await;
    };
    let part = |place: usize| made(ITEM, &(&prepared, place));
    let named = json!({"prepared_terminal_scope": part(1)});
    home.other(RUNTIME)
        .within_named("", (&home, part(0)), named, give(call))
        .await
}

/// The owner that takes a delivery of a webhook, in the scope of its profile. A delivery for a profile that this gateway
/// does not serve is refused.
async fn of_webhook(call: &Call) -> Done<()> {
    let (adapter, event) = (
        Live::argument(call, "adapter"),
        Live::argument(call, "event"),
    );
    let runner = adapter.child("_message_handler.__self__").await?;
    let Some(runner) = runner else {
        return Err(refusal("not_found"));
    };
    if runner.child("session_authority").await?.is_none() {
        return Err(refusal("not_found"));
    }
    let own = runner
        .part_of("_owning_profile", (&adapter, inside(&adapter, "platform")))
        .await?;
    let (is_registered, profile): (bool, Value) = (own.value(0).await?, own.value(1).await?);
    let home = match runner.child("_native_transport_homes").await? {
        Some(homes) => homes.make("get", [&profile]).await?,
        None => None,
    };
    let Some(home) = home.filter(|_| is_registered) else {
        return Err(refusal("profile_mismatch"));
    };
    let source = event.part("source").await?;
    let refuse = runner.other(ingress!("_refuse_parked"));
    let refuse = async |profile: Value| refuse.make("", (&runner, profile)).await;
    let has_profile = is_true(&profile);
    // The gateway has one place that says which bot and which profile a message belongs to.
    let place = if has_profile {
        let named = json!({"transport_profile": profile});
        runner.make_named("_canonicalize", [&source], named).await?;
        let own: Value = source.field("profile").await?;
        if is_true(&own) {
            let find = "_resolve_profile_home_for_source";
            must(runner.make(find, [&source]).await?)?
        } else {
            home.clone()
        }
    } else {
        let place = runner.make("_admit_primary_source", (&source, &home));
        if let Some(place) = place.await? {
            place
        } else {
            let rejected = source.known_field("_rejected_route_profile").await?;
            refuse(rejected.unwrap_or_default()).await?;
            source.set("profile_route_rejected", true).await?;
            home.clone()
        }
    };
    source.set("_authorization_profile_home", &home).await?;
    // An owner that ends still has the turn that it works on, and it takes nothing new.
    let owner = runner
        .made_by(owners!("authority_for_home"), (&runner, &place))
        .await?;
    let is_ending = match &owner {
        Some(owner) => owner
            .known_field::<Value>("retiring")
            .await?
            .is_some_and(|value| is_true(&value)),
        None => true,
    };
    if is_ending {
        let named: Option<Value> = source.known_field("profile").await?;
        let named = named.filter(is_true);
        refuse(named.unwrap_or(profile.clone())).await?;
    }
    let Some(owner) = owner else {
        return Err(refusal("profile_mismatch"));
    };
    let work = async {
        let scope = runner.other("gateway.run:_async_profile_runtime_scope");
        scope.within("", [&place], give_this(call, &owner)).await
    };
    let callback = runner.other("gateway.session_ingress_context:native_callback");
    callback
        .within("", (&runner, &event, &home, &profile), work)
        .await
}
