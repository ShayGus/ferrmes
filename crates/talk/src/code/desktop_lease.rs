//! `bots.desktop.lease` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `bots.desktop.lease:Lease.as_dict`
fn lease_as_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "bots.desktop.lease:asdict",
            Args::new([this.clone()]),
        )
        .await
    })
}

/// `bots.desktop.lease:_private_dir`
fn private_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        world
            .call(
                &world.get(&path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        call(
            world,
            "bots.desktop.lease:secure_parent_dir",
            Args::new([path.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `bots.desktop.lease:_open_private`
fn open_private(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let flags = locals.take("flags");
        call(
            world,
            "os:open",
            Args::new([path.clone(), flags.clone(), Val::Int(384)]),
        )
        .await
    })
}

/// `bots.desktop.lease:_write`
fn write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let lease = locals.take("lease");
        call(
            world,
            "bots.desktop.lease:_private_dir",
            Args::new([path.clone()]),
        )
        .await?;
        let tmp = world
            .call(&path, "with_suffix", Args::new([text(".json.tmp")]))
            .await?;
        let scope_1 = call(
            world,
            "builtins:open",
            Args::new([tmp.clone(), text("w")])
                .with("encoding", text("utf-8"))
                .with(
                    "opener",
                    world.look_up("bots.desktop.lease:_open_private").await?,
                ),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let fh = entered_3;
            world
                .call(
                    &fh,
                    "write",
                    Args::new([call(
                        world,
                        "json:dumps",
                        Args::new([world.call(&lease, "as_dict", Args::default()).await?]),
                    )
                    .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "os:replace", Args::new([tmp.clone(), path.clone()])).await?;
        Ok(Val::None)
    })
}

/// `bots.desktop.lease:_locked.__init__`
fn locked_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let path = locals.take("path");
        world
            .set(
                &this,
                "_lockfile",
                world
                    .call(&path, "with_suffix", Args::new([text(".lock")]))
                    .await?,
            )
            .await?;
        world.set(&this, "_fh", Val::None).await?;
        Ok(Val::None)
    })
}

/// `bots.desktop.lease:_locked.__enter__`
fn locked_enter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.look_up("fcntl").await?.is_none() {
            return Ok(this.clone());
        }
        call(
            world,
            "bots.desktop.lease:_private_dir",
            Args::new([world.get(&this, "_lockfile").await?]),
        )
        .await?;
        world
            .set(
                &this,
                "_fh",
                call(
                    world,
                    "builtins:open",
                    Args::new([world.get(&this, "_lockfile").await?, text("a+")])
                        .with("encoding", text("utf-8"))
                        .with(
                            "opener",
                            world.look_up("bots.desktop.lease:_open_private").await?,
                        ),
                )
                .await?,
            )
            .await?;
        call(
            world,
            "fcntl:flock",
            Args::new([
                world
                    .call(&world.get(&this, "_fh").await?, "fileno", Args::default())
                    .await?,
                world.look_up("fcntl:LOCK_EX").await?,
            ]),
        )
        .await?;
        Ok(this.clone())
    })
}

/// `bots.desktop.lease:_locked.__exit__`
fn locked_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "_fh").await?.is_none() {
            return Ok(Val::None);
        }
        call(
            world,
            "fcntl:flock",
            Args::new([
                world
                    .call(&world.get(&this, "_fh").await?, "fileno", Args::default())
                    .await?,
                world.look_up("fcntl:LOCK_UN").await?,
            ]),
        )
        .await?;
        world
            .call(&world.get(&this, "_fh").await?, "close", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `bots.desktop.lease:_notify`
fn notify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let lease = locals.take("lease");
        let mut listeners = Val::None;
        let scope_1 = world.look_up("bots.desktop.lease:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            listeners = call(
                world,
                "builtins:list",
                Args::new([world.look_up("bots.desktop.lease:_listeners").await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_3 = Each::of(world, &listeners).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let cb = thing_4;
            let mut done_5 = block(async {
                world
                    .call(&cb, "__call__", Args::new([key.clone(), lease.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `bots.desktop.lease:_transition`
fn transition(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_key = locals.take("profile_key");
        let mutate = locals.take("mutate");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                if world.is_true(&profile_key).await? {
                    call(
                        world,
                        "bots.desktop.lease:hermes_home_key",
                        Args::new([profile_key.clone()]),
                    )
                    .await?
                } else {
                    call(world, "bots.desktop.lease:hermes_home_key", Args::default()).await?
                },
                call(
                    world,
                    "bots.desktop.lease:_path",
                    Args::new([profile_key.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let key = part_1;
        let path = part_2;
        let mut lease = Val::None;
        let scope_3 = call(
            world,
            "bots.desktop.lease:_locked",
            Args::new([path.clone()]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            lease = call(world, "bots.desktop.lease:_read", Args::new([path.clone()])).await?;
            if !(world
                .is_true(
                    &world
                        .call(&mutate, "__call__", Args::new([lease.clone()]))
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(lease.clone()));
            }
            let own_5 = lease.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_5, "epoch").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_5, "epoch", new).await?;
            call(
                world,
                "bots.desktop.lease:_write",
                Args::new([path.clone(), lease.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_6 = world.look_up("bots.desktop.lease:_lock").await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
            world
                .call(
                    &world.look_up("bots.desktop.lease:_lock").await?,
                    "notify_all",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "bots.desktop.lease:_notify",
            Args::new([key.clone(), lease.clone()]),
        )
        .await?;
        Ok(lease.clone())
    })
}

/// `bots.desktop.lease:human_holds`
fn human_holds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_key = locals.take("profile_key");
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .get(
                        &call(
                            world,
                            "bots.desktop.lease:get",
                            Args::new([profile_key.clone()]),
                        )
                        .await?,
                        "holder",
                    )
                    .await?,
                &world.look_up("bots.desktop.lease:HUMAN").await?,
            )
            .await?,
        ))
    })
}

/// `bots.desktop.lease:viewer_may_send_input`
fn viewer_may_send_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let viewer_id = locals.take("viewer_id");
        let profile_key = locals.take("profile_key");
        let lease = call(
            world,
            "bots.desktop.lease:get",
            Args::new([profile_key.clone()]),
        )
        .await?;
        Ok(Val::Bool(
            (equal(
                world,
                &world.get(&lease, "holder").await?,
                &world.look_up("bots.desktop.lease:HUMAN").await?,
            )
            .await?)
                && (equal(world, &world.get(&lease, "viewer_id").await?, &viewer_id).await?),
        ))
    })
}

/// `bots.desktop.lease:assert_agent_may_act`
fn assert_agent_may_act(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_key = locals.take("profile_key");
        let lease = call(
            world,
            "bots.desktop.lease:get",
            Args::new([profile_key.clone()]),
        )
        .await?;
        if equal(
            world,
            &world.get(&lease, "holder").await?,
            &world.look_up("bots.desktop.lease:HUMAN").await?,
        )
        .await?
        {
            return Err(raised(world, &call(world, "bots.desktop.lease:HumanHasControl", Args::new([text("A human has taken over this desktop (they may be entering a credential). Screen actions and captures are refused until they hand control back. Tell the user what you need in your reply.")])).await?).await);
        }
        Ok(lease.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("bots.desktop.lease:Lease.as_dict", lease_as_dict),
    code!("bots.desktop.lease:_private_dir", private_dir),
    code!("bots.desktop.lease:_open_private", open_private),
    code!("bots.desktop.lease:_write", write),
    code!("bots.desktop.lease:_locked.__init__", locked_init),
    code!("bots.desktop.lease:_locked.__enter__", locked_enter),
    code!("bots.desktop.lease:_locked.__exit__", locked_exit),
    code!("bots.desktop.lease:_notify", notify),
    code!("bots.desktop.lease:_transition", transition),
    code!("bots.desktop.lease:human_holds", human_holds),
    code!(
        "bots.desktop.lease:viewer_may_send_input",
        viewer_may_send_input
    ),
    code!(
        "bots.desktop.lease:assert_agent_may_act",
        assert_agent_may_act
    ),
];
