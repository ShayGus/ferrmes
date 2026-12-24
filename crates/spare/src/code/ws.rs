//! `tui_gateway.ws` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `tui_gateway.ws:WSTransport.write`
fn wstransport_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let obj = locals.take("obj");
        let encoded = locals.take("encoded");
        if world.is_true(&world.get(&this, "_closed").await?).await? {
            return Ok(Val::Bool(false));
        }
        let line = {
            let first_1 = encoded.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "tui_gateway.ws:serialize_frame",
                    Args::new([
                        obj.clone(),
                        world.get(&this, "_peer").await?,
                        world.look_up("tui_gateway.ws:_log").await?,
                    ]),
                )
                .await?
            }
        };
        let on_loop = world.call(&this, "_on_loop", Args::default()).await?;
        let params = if world
            .is_instance(&obj, &world.name("builtins:dict")?)
            .await?
        {
            world.call(&obj, "get", Args::new([text("params")])).await?
        } else {
            Val::None
        };
        if world
            .is_instance(&params, &world.name("builtins:dict")?)
            .await?
            && (contains(
                world,
                &world
                    .look_up("tui_gateway.ws:STREAMING_EVENT_TYPES")
                    .await?,
                &world
                    .call(&params, "get", Args::new([text("type")]))
                    .await?,
            )
            .await?)
        {
            let scope_2 = world.get(&this, "_token_lock").await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                world
                    .call(
                        &world.get(&this, "_pending_tokens").await?,
                        "append",
                        Args::new([line.clone()]),
                    )
                    .await?;
                if !(world
                    .is_true(&world.get(&this, "_token_flush_armed").await?)
                    .await?)
                {
                    world
                        .set(&this, "_token_flush_armed", Val::Bool(true))
                        .await?;
                    let quiet = Val::Bool(
                        ordered(
                            world,
                            &op(
                                world,
                                Op::Sub,
                                &call(world, "time:monotonic", Args::default()).await?,
                                &world.get(&this, "_last_token_flush").await?,
                            )
                            .await?,
                            &world.look_up("tui_gateway.ws:_TOKEN_COALESCE_S").await?,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?,
                    );
                    world
                        .call(
                            &world.get(&this, "_loop").await?,
                            "call_soon_threadsafe",
                            Args::new([
                                world.get(&this, "_arm_token_flush").await?,
                                if world.is_true(&quiet).await? {
                                    Val::Float(0.0)
                                } else {
                                    world.look_up("tui_gateway.ws:_TOKEN_COALESCE_S").await?
                                },
                            ]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            return Ok(Val::Bool(
                !(world.is_true(&world.get(&this, "_closed").await?).await?),
            ));
        }
        let safe_schedule_threadsafe = world
            .look_up("agent.async_utils:safe_schedule_threadsafe")
            .await?;
        let mut fut = Val::None;
        let scope_4 = world.get(&this, "_token_lock").await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            world
                .call(
                    &world.get(&this, "_pending_tokens").await?,
                    "append",
                    Args::new([line.clone()]),
                )
                .await?;
            let [part_6, part_7] = unpack(
                world,
                &Val::tuple([world.get(&this, "_pending_tokens").await?, list(vec![])]),
            )
            .await?;
            let batch = part_6;
            world.set(&this, "_pending_tokens", part_7).await?;
            if world.is_true(&on_loop).await? {
                world
                    .call(
                        &world.get(&this, "_loop").await?,
                        "create_task",
                        Args::new([world
                            .call(&this, "_safe_send_many", Args::new([batch.clone()]))
                            .await?]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::Bool(true)));
            }
            fut = world
                .call(
                    &safe_schedule_threadsafe,
                    "__call__",
                    Args::new([
                        world
                            .call(&this, "_safe_send_many", Args::new([batch.clone()]))
                            .await?,
                        world.get(&this, "_loop").await?,
                    ]),
                )
                .await?;
            if fut.is_none() {
                world.set(&this, "_closed", Val::Bool(true)).await?;
                return Ok(Flow::Return(Val::Bool(false)));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_8 = block(async {
            world
                .call(
                    &fut,
                    "result",
                    Args::default().with(
                        "timeout",
                        world.look_up("tui_gateway.ws:_WS_WRITE_TIMEOUT_S").await?,
                    ),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(
                !(world.is_true(&world.get(&this, "_closed").await?).await?),
            )));
        })
        .await;
        if let Err(error_9) = &done_8 {
            let error_9 = error_9.clone();
            if takes(
                world,
                &error_9,
                &world.look_up("concurrent.futures:TimeoutError").await?,
            )
            .await?
            {
                done_8 = block(async {
world.call(&world.look_up("tui_gateway.ws:_log").await?, "warning", Args::new([text("ws write slow (loop stalled >%ss) peer=%s — frame left in flight"), world.look_up("tui_gateway.ws:_WS_WRITE_TIMEOUT_S").await?, world.get(&this, "_peer").await?])).await?;
return Ok(Flow::Return(Val::Bool(!(world.is_true(&world.get(&this, "_closed").await?).await?))));
}).await;
            } else if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_9.clone());
                done_8 = block(async {
                    world.set(&this, "_closed", Val::Bool(true)).await?;
                    world
                        .call(
                            &world.look_up("tui_gateway.ws:_log").await?,
                            "warning",
                            Args::new([
                                text("ws write failed peer=%s error_type=%s error=%s"),
                                world.get(&this, "_peer").await?,
                                world
                                    .get(
                                        &call(world, "builtins:type", Args::new([exc.clone()]))
                                            .await?,
                                        "__name__",
                                    )
                                    .await?,
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `tui_gateway.ws:WSTransport._safe_send_many`
fn wstransport_safe_send_many(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let lines = locals.take("lines");
        let is_current = locals.take("is_current");
        let unguarded_prefix = locals.take("unguarded_prefix");
        let scope_1 = world.get(&this, "_send_lock").await?;
        enter_async(world, &scope_1).await?;
        let done_2 = block(async {
if world.is_true(&world.get(&this, "_closed").await?).await? {
return Ok(Flow::Return(Val::None));
}
let mut exc = Val::None;
let mut each_3 = Each::of(world, &call(world, "builtins:enumerate", Args::new([lines.clone()])).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let [part_5, part_6] = unpack(world, &thing_4).await?;
let index = part_5;
let line = part_6;
if world.is_true(&world.get(&this, "_closed").await?).await? {
return Ok(Flow::Return(Val::None));
}
if !is_current.is_none() && (ordered(world, &index, &unguarded_prefix, std::cmp::Ordering::is_ge).await?) && !(world.is_true(&world.call(&is_current, "__call__", Args::default()).await?).await?) {
return Ok(Flow::Return(Val::None));
}
let payload = call(world, "tui_gateway.ws:_sanitize_ws_text", Args::new([line.clone()])).await?;
let mut done_7 = block(async {
world.wait(call(world, "asyncio:wait_for", Args::new([world.call(&world.get(&this, "_ws").await?, "send_text", Args::new([payload.clone()])).await?]).with("timeout", world.look_up("tui_gateway.ws:_WS_SEND_DEADLINE_S").await?)).await?).await?;
Ok(Flow::Next)
}).await;
if let Err(error_8) = &done_7 {
let error_8 = error_8.clone();
if takes(world, &error_8, &world.name("builtins:TimeoutError")?).await? {
done_7 = block(async {
world.set(&this, "_closed", Val::Bool(true)).await?;
world.call(&world.look_up("tui_gateway.ws:_log").await?, "warning", Args::new([text("ws send deadline exceeded (socket stalled, loop responsive) peer=%s deadline=%ss — closing"), world.get(&this, "_peer").await?, world.look_up("tui_gateway.ws:_WS_SEND_DEADLINE_S").await?])).await?;
world.call(&world.get(&this, "_loop").await?, "create_task", Args::new([world.call(&this, "_close_socket", Args::new([Val::Int(1011), text("send deadline")])).await?])).await?;
return Ok(Flow::Return(Val::None));
}).await;
} else if takes(world, &error_8, &world.name("builtins:UnicodeEncodeError")?).await? {
exc = Val::from(error_8.clone());
done_7 = block(async {
world.call(&world.look_up("tui_gateway.ws:_log").await?, "warning", Args::new([text("ws send skipped invalid utf-8 frame peer=%s error=%s"), world.get(&this, "_peer").await?, exc.clone()])).await?;
return Ok(Flow::Continue);
}).await;
} else if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
exc = Val::from(error_8.clone());
done_7 = block(async {
world.set(&this, "_closed", Val::Bool(true)).await?;
world.call(&world.look_up("tui_gateway.ws:_log").await?, "warning", Args::new([text("ws send failed peer=%s error_type=%s error=%s"), world.get(&this, "_peer").await?, world.get(&call(world, "builtins:type", Args::new([exc.clone()])).await?, "__name__").await?, exc.clone()])).await?;
return Ok(Flow::Return(Val::None));
}).await;
}
}
match done_7? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
Flow::Break => break,
Flow::Continue => continue,
}
}
Ok(Flow::Next)
}).await;
        match leave_async(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("tui_gateway.ws:WSTransport.write", wstransport_write),
    code!(
        "tui_gateway.ws:WSTransport._safe_send_many",
        wstransport_safe_send_many
    ),
];
