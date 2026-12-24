//! `tui_gateway.transport` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `tui_gateway.transport:FanoutTransport._drain`
fn fanout_transport_drain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let peer = locals.shared("peer");
        let mut generation = Val::None;
        let mut batch = Val::None;
        let mut write_current = Val::None;
        let mut write_many = Val::None;
        let mut loop_ = Val::None;
        let mut safe_schedule_threadsafe = Val::None;
        let mut send = Val::None;
        let mut future = Val::None;
        let mut ok_ = Val::None;
        loop {
            let scope_1 = world.get(&this.get(), "_lock").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                if !(world
                    .is_true(&world.get(&peer.get(), "pending").await?)
                    .await?)
                {
                    let new_3 = Val::Bool(false);
                    world.set(&peer.get(), "writing", new_3).await?;
                    if !(world
                        .is_true(&world.get(&peer.get(), "attached").await?)
                        .await?)
                    {
                        world
                            .call(&this.get(), "_remove", Args::new([peer.get()]))
                            .await?;
                    }
                    return Ok(Flow::Return(Val::None));
                }
                generation = world.get(&peer.get(), "generation").await?;
                batch = call(
                    world,
                    "tui_gateway.transport:FanoutBatch",
                    Args::new([call(
                        world,
                        "builtins:list",
                        Args::new([world.get(&peer.get(), "pending").await?]),
                    )
                    .await?]),
                )
                .await?;
                world
                    .call(
                        &world.get(&peer.get(), "pending").await?,
                        "clear",
                        Args::default(),
                    )
                    .await?;
                let new_4 = Val::Int(0);
                world.set(&peer.get(), "pending_bytes", new_4).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
            let mut done_5 = block(async {
write_current = call(world, "builtins:getattr", Args::new([world.get(&peer.get(), "transport").await?, text("write_many_if_current_async"), Val::None])).await?;
write_many = { let first_6 = write_current.clone();
if world.is_true(&first_6).await? { first_6 } else { call(world, "builtins:getattr", Args::new([world.get(&peer.get(), "transport").await?, text("write_many_async"), Val::None])).await? } };
loop_ = call(world, "builtins:getattr", Args::new([world.get(&peer.get(), "transport").await?, text("_loop"), Val::None])).await?;
if !write_many.is_none() && !loop_.is_none() {
safe_schedule_threadsafe = world.look_up("agent.async_utils:safe_schedule_threadsafe").await?;
if !write_current.is_none() {
send = world.call(&write_current, "__call__", Args::new([batch.clone(), world.closure("tui_gateway.transport:FanoutTransport._drain.<locals>.<lambda>", &[], fanout_transport_drain_lambda, vec![Param { name: "generation", kind: "", default: Some(generation.clone()) }], &[("peer", &peer), ("self", &this)])])).await?;
} else if world.is_true(&world.call(&this.get(), "_is_current", Args::new([peer.get(), generation.clone()])).await?).await? {
send = world.call(&write_many, "__call__", Args::new([call(world, "builtins:list", Args::new([batch.clone()])).await?])).await?;
}
else {
return Ok(Flow::Continue);
}
future = world.call(&safe_schedule_threadsafe, "__call__", Args::new([send.clone(), loop_.clone()])).await?;
ok_ = { let first_7 = Val::Bool(!future.is_none());
if world.is_true(&first_7).await? { world.call(&future, "result", Args::default()).await? } else { first_7 } };
}
else {
ok_ = Val::Bool({ let mut found_8 = true;
let mut each_10 = Each::of(world, &batch).await?;
'search_9: while let Some(thing_11) = each_10.next(world).await? {
let frame = thing_11;
if !(!(world.is_true(&world.call(&this.get(), "_is_current", Args::new([peer.get(), generation.clone()])).await?).await?) || world.is_true(&world.call(&world.get(&peer.get(), "transport").await?, "write", Args::new([frame.clone()])).await?).await?) {
found_8 = false;
break 'search_9;
}
}
found_8 });
}
Ok(Flow::Next)
}).await;
            if let Err(error_12) = &done_5 {
                let error_12 = error_12.clone();
                if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        world
                            .call(
                                &world.look_up("tui_gateway.transport:logger").await?,
                                "debug",
                                Args::new([text("fanout write failed; pruning peer")])
                                    .with("exc_info", error_12.clone()),
                            )
                            .await?;
                        ok_ = Val::Bool(false);
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
            if !world.is_true(&ok_).await? {
                let scope_13 = world.get(&this.get(), "_lock").await?;
                enter(world, &scope_13).await?;
                let done_14 = block(async {
                    if !equal(
                        world,
                        &world.get(&peer.get(), "generation").await?,
                        &generation,
                    )
                    .await?
                    {
                        return Ok(Flow::Continue);
                    }
                    let new_15 = Val::Bool(false);
                    world.set(&peer.get(), "writing", new_15).await?;
                    world
                        .call(&this.get(), "_remove", Args::new([peer.get()]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_13, done_14).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => continue,
                }
                return Ok(Val::None);
            }
        }
    })
}

/// `tui_gateway.transport:FanoutTransport._drain.<locals>.<lambda>`
fn fanout_transport_drain_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let generation = locals.take("generation");
        let peer = locals.shared("peer");
        let this = locals.shared("self");
        Ok(world
            .call(
                &this.get(),
                "_is_current",
                Args::new([peer.get(), generation.clone()]),
            )
            .await?)
    })
}

pub(super) static NAMES: Names = &[code!(
    "tui_gateway.transport:FanoutTransport._drain",
    fanout_transport_drain
)];
