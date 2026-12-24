//! `gateway.turn_lease` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.turn_lease:TurnLeaseTimeoutError.__init__`
fn turn_lease_timeout_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let owner_key = locals.take("owner_key");
        let generation = locals.take("generation");
        let wait_seconds = locals.take("wait_seconds");
        let [part_1, part_2] =
            unpack(world, &Val::tuple([session_id.clone(), owner_key.clone()])).await?;
        world.set(&this, "session_id", part_1).await?;
        world.set(&this, "owner_key", part_2).await?;
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([generation.clone(), wait_seconds.clone()]),
        )
        .await?;
        world.set(&this, "generation", part_3).await?;
        world.set(&this, "wait_seconds", part_4).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("gateway.turn_lease:TurnLeaseTimeoutError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("turn lease wait timed out after ");
                    shown_5 += &shown(world, &wait_seconds, ' ', ".0f").await?;
                    shown_5.push_str("s on session ");
                    shown_5 += &shown(world, &session_id, ' ', "").await?;
                    shown_5.push_str(" for routing key ");
                    shown_5 += &shown(world, &owner_key, ' ', "").await?;
                    shown_5.push_str(" (gen ");
                    shown_5 += &shown(world, &generation, ' ', "").await?;
                    shown_5.push_str(")");
                    Val::from(shown_5)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.turn_lease:TurnLeaseToken.__repr__`
fn turn_lease_token_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("TurnLeaseToken(session_id=");
            shown_1 += &shown(world, &world.get(&this, "session_id").await?, 'r', "").await?;
            shown_1.push_str(", owner_key=");
            shown_1 += &shown(world, &world.get(&this, "owner_key").await?, 'r', "").await?;
            shown_1.push_str(", generation=");
            shown_1 += &shown(world, &world.get(&this, "generation").await?, ' ', "").await?;
            shown_1.push_str(", released=");
            shown_1 += &shown(world, &world.get(&this, "released").await?, ' ', "").await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `gateway.turn_lease:_SessionLease.idle`
fn session_lease_idle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            (world.get(&this, "holder").await?.is_none())
                && !(world
                    .is_true(
                        &world
                            .call(&world.get(&this, "lock").await?, "locked", Args::default())
                            .await?,
                    )
                    .await?)
                && (equal(
                    world,
                    &world.get(&this, "pending_acquires").await?,
                    &Val::Int(0),
                )
                .await?),
        ))
    })
}

/// `gateway.turn_lease:SessionTurnLeaseRegistry._get_or_create`
fn session_turn_lease_registry_get_or_create(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let mut lease = Val::None;
        if {
            lease = world
                .call(
                    &world.get(&this, "_leases").await?,
                    "get",
                    Args::new([session_id.clone()]),
                )
                .await?;
            lease.clone()
        }
        .is_none()
        {
            world.call(&this, "_evict_idle", Args::default()).await?;
            let value_1 = call(world, "gateway.turn_lease:_SessionLease", Args::default()).await?;
            lease = value_1.clone();
            let new_2 = value_1.clone();
            put_item(
                world,
                &world.get(&this, "_leases").await?,
                &session_id,
                new_2,
            )
            .await?;
        }
        world
            .set(
                &lease,
                "last_used",
                call(world, "time:time", Args::default()).await?,
            )
            .await?;
        Ok(lease.clone())
    })
}

/// `gateway.turn_lease:SessionTurnLeaseRegistry._evict_idle`
fn session_turn_lease_registry_evict_idle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let mut overflow = Val::None;
        if ordered(
            world,
            &{
                overflow = op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Sub,
                        &call(
                            world,
                            "builtins:len",
                            Args::new([world.get(&this.get(), "_leases").await?]),
                        )
                        .await?,
                        &world.get(&this.get(), "_max_entries").await?,
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?;
                overflow.clone()
            },
            &Val::Int(0),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let idle = call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &world.get(&this.get(), "_leases").await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let sid_2 = part_4;
                    let l = part_5;
                    if !(world.is_true(&world.get(&l, "idle").await?).await?) {
                        continue;
                    }
                    all_1.push(sid_2.clone());
                }
                all_1
            })])
            .with(
                "key",
                world.closure(
                    "gateway.turn_lease:SessionTurnLeaseRegistry._evict_idle.<locals>.<lambda>",
                    &[],
                    session_turn_lease_registry_evict_idle_lambda,
                    vec![Param {
                        name: "sid",
                        kind: "",
                        default: None,
                    }],
                    &[("self", &this)],
                ),
            ),
        )
        .await?;
        let mut each_6 = Each::of(
            world,
            &item(
                world,
                &idle,
                &slice(world, Val::None, overflow.clone(), Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let sid = thing_7;
            world
                .call(
                    &world.get(&this.get(), "_leases").await?,
                    "pop",
                    Args::new([sid.clone(), Val::None]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.turn_lease:SessionTurnLeaseRegistry._evict_idle.<locals>.<lambda>`
fn session_turn_lease_registry_evict_idle_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sid = locals.take("sid");
        let this = locals.shared("self");
        Ok(world
            .get(
                &item(world, &world.get(&this.get(), "_leases").await?, &sid).await?,
                "last_used",
            )
            .await?)
    })
}

/// `gateway.turn_lease:SessionTurnLeaseRegistry.acquire`
fn session_turn_lease_registry_acquire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let owner_key = locals.take("owner_key");
        let generation = locals.take("generation");
        let timeout = locals.take("timeout");
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        let wait = if world.is_true(&timeout).await?
            && (ordered(world, &timeout, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
        {
            call(world, "builtins:float", Args::new([timeout.clone()])).await?
        } else {
            world
                .look_up("gateway.turn_lease:DEFAULT_LEASE_WAIT")
                .await?
        };
        let lease = world
            .call(&this, "_get_or_create", Args::new([session_id.clone()]))
            .await?;
        let token = call(
            world,
            "gateway.turn_lease:TurnLeaseToken",
            Args::new([
                session_id.clone(),
                owner_key.clone(),
                call(world, "builtins:int", Args::new([generation.clone()])).await?,
            ])
            .with("lease", lease.clone()),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&world.get(&lease, "lock").await?, "locked", Args::default())
                    .await?,
            )
            .await?
        {
            world.call(&world.look_up("gateway.turn_lease:logger").await?, "warning", Args::new([text("turn lease contention on session %s: routing key %s (gen %s) waiting behind in-flight turn held by routing key %s (gen %s, held %.0fs) — two routing keys are mapped to one session_id (#64934); serializing this turn behind the previous turn's flush"), session_id.clone(), owner_key.clone(), generation.clone()]).all(&call(world, "gateway.turn_lease:_holder_desc", Args::new([world.get(&lease, "holder").await?])).await?, world).await?.and(if world.is_true(&world.get(&lease, "acquired_at").await?).await? { op(world, Op::Sub, &call(world, "time:time", Args::default()).await?, &world.get(&lease, "acquired_at").await?).await? } else { Val::Float(-1.0) })).await?;
        }
        let own_1 = lease.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_1, "pending_acquires").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "pending_acquires", new).await?;
        let mut done_2 = block(async {
            world
                .wait(
                    call(
                        world,
                        "asyncio:wait_for",
                        Args::new([world
                            .call(
                                &world.get(&lease, "lock").await?,
                                "acquire",
                                Args::default(),
                            )
                            .await?])
                        .with("timeout", wait.clone()),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:TimeoutError")?).await? {
                done_2 = block(async {
world.call(&world.look_up("gateway.turn_lease:logger").await?, "error", Args::new([text("turn lease wait timed out after %.0fs on session %s (waiter: routing key %s gen %s; holder: routing key %s gen %s) — failing closed: refusing to run this turn UNSERIALIZED against the still-held lease"), wait.clone(), session_id.clone(), owner_key.clone(), generation.clone()]).all(&call(world, "gateway.turn_lease:_holder_desc", Args::new([world.get(&lease, "holder").await?])).await?, world).await?).await?;
return Err(raised_from(world, &call(world, "gateway.turn_lease:TurnLeaseTimeoutError", Args::new([session_id.clone()]).with("owner_key", owner_key.clone()).with("generation", generation.clone()).with("wait_seconds", wait.clone())).await?, &Val::None).await);
}).await;
            }
        }
        let end_4 = block(async {
            let own_5 = lease.clone();
            let new = change(
                world,
                Op::Sub,
                &world.get(&own_5, "pending_acquires").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_5, "pending_acquires", new).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_4 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.set(&lease, "holder", token.clone()).await?;
        let value_6 = call(world, "time:time", Args::default()).await?;
        world.set(&lease, "acquired_at", value_6.clone()).await?;
        world.set(&lease, "last_used", value_6.clone()).await?;
        Ok(token.clone())
    })
}

/// `gateway.turn_lease:SessionTurnLeaseRegistry.rebind`
fn session_turn_lease_registry_rebind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = locals.take("token");
        let new_session_id = locals.take("new_session_id");
        if token.is_none()
            || world.is_true(&world.get(&token, "released").await?).await?
            || !world.is_true(&new_session_id).await?
            || (equal(
                world,
                &new_session_id,
                &world.get(&token, "session_id").await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let lease = world.get(&token, "lease").await?;
        if !is_same(&world.get(&lease, "holder").await?, &token) {
            return Ok(Val::Bool(false));
        }
        let existing = world
            .call(
                &world.get(&this, "_leases").await?,
                "get",
                Args::new([new_session_id.clone()]),
            )
            .await?;
        if !existing.is_none()
            && (!is_same(&existing, &lease))
            && !(world.is_true(&world.get(&existing, "idle").await?).await?)
        {
            world.call(&world.look_up("gateway.turn_lease:logger").await?, "warning", Args::new([text("turn lease rebind blocked: session %s rotated to %s mid-turn (holder: routing key %s gen %s) but the target session's lease is already live (holder: routing key %s gen %s) — keeping the lease on the old id; transcript writes on %s may interleave (#64934 rotation-alias edge)"), world.get(&token, "session_id").await?, new_session_id.clone(), world.get(&token, "owner_key").await?, world.get(&token, "generation").await?]).all(&call(world, "gateway.turn_lease:_holder_desc", Args::new([world.get(&existing, "holder").await?])).await?, world).await?.and(new_session_id.clone())).await?;
            return Ok(Val::Bool(false));
        }
        let new_1 = lease.clone();
        put_item(
            world,
            &world.get(&this, "_leases").await?,
            &new_session_id,
            new_1,
        )
        .await?;
        world
            .set(
                &lease,
                "last_used",
                call(world, "time:time", Args::default()).await?,
            )
            .await?;
        world
            .set(&token, "session_id", new_session_id.clone())
            .await?;
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.turn_lease:TurnLeaseTimeoutError.__init__",
        turn_lease_timeout_error_init
    ),
    code!(
        "gateway.turn_lease:TurnLeaseToken.__repr__",
        turn_lease_token_repr
    ),
    code!("gateway.turn_lease:_SessionLease.idle", session_lease_idle),
    code!(
        "gateway.turn_lease:SessionTurnLeaseRegistry._get_or_create",
        session_turn_lease_registry_get_or_create
    ),
    code!(
        "gateway.turn_lease:SessionTurnLeaseRegistry._evict_idle",
        session_turn_lease_registry_evict_idle
    ),
    code!(
        "gateway.turn_lease:SessionTurnLeaseRegistry.acquire",
        session_turn_lease_registry_acquire
    ),
    code!(
        "gateway.turn_lease:SessionTurnLeaseRegistry.rebind",
        session_turn_lease_registry_rebind
    ),
];
