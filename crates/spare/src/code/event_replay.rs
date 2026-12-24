//! `tui_gateway.event_replay` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `tui_gateway.event_replay:_stamp_event`
fn stamp_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let obj = locals.take("obj");
        let replay_key = locals.take("replay_key");
        if !equal(
            world,
            &world.call(&obj, "get", Args::new([text("method")])).await?,
            &text("event"),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let params = world.call(&obj, "get", Args::new([text("params")])).await?;
        if !(world
            .is_instance(&params, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let sid = {
            let first_2 = replay_key.clone();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = world
                        .call(&params, "get", Args::new([text("session_id")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }
            }
        };
        if !world.is_true(&sid).await? {
            return Ok(Val::None);
        }
        world
            .call(&params, "pop", Args::new([text("seq"), Val::None]))
            .await?;
        let frozen = call(
            world,
            "json:dumps",
            Args::new([params.clone()])
                .with("ensure_ascii", Val::Bool(false))
                .with("separators", Val::tuple([text(","), text(":")])),
        )
        .await?;
        call(
            world,
            "tui_gateway.event_replay:_record_event",
            Args::new([
                sid.clone(),
                params.clone(),
                world
                    .call(
                        &frozen,
                        "encode",
                        Args::new([text("utf-8")]).with("errors", text("surrogatepass")),
                    )
                    .await?,
            ]),
        )
        .await?;
        if (equal(
            world,
            &call(world, "builtins:len", Args::new([obj.clone()])).await?,
            &Val::Int(3),
        )
        .await?)
            && (equal(
                world,
                &world
                    .call(&obj, "get", Args::new([text("jsonrpc")]))
                    .await?,
                &text("2.0"),
            )
            .await?)
        {
            return op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &text("{\"jsonrpc\":\"2.0\",\"method\":\"event\",\"params\":"),
                            &item(
                                world,
                                &frozen,
                                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                            )
                            .await?,
                        )
                        .await?,
                        &text(",\"seq\":"),
                    )
                    .await?,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &params, &text("seq")).await?]),
                    )
                    .await?,
                )
                .await?,
                &text("}}"),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `tui_gateway.event_replay:events_since`
fn events_since(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sid = locals.take("sid");
        let last_seen = locals.take("last_seen");
        let mut snapshots = Val::None;
        let scope_1 = world
            .look_up("tui_gateway.event_replay:_replay_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let buf = world
                .call(
                    &world
                        .look_up("tui_gateway.event_replay:_replay_buffers")
                        .await?,
                    "get",
                    Args::new([{
                        let first_3 = sid.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?;
            snapshots = if world.is_true(&buf).await? {
                list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &buf).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let [part_7, part_8, part_9] = unpack(world, &thing_6).await?;
                        let seq = part_7;
                        let payload = part_8;
                        let _size = part_9;
                        if !(ordered(world, &seq, &last_seen, std::cmp::Ordering::is_gt).await?) {
                            continue;
                        }
                        all_4.push(Val::tuple([seq.clone(), payload.clone()]));
                    }
                    all_4
                })
            } else {
                list(vec![])
            };
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(list({
            let mut all_10 = Vec::new();
            let mut each_11 = Each::of(world, &snapshots).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let [part_13, part_14] = unpack(world, &thing_12).await?;
                let seq = part_13;
                let payload = part_14;
                all_10.push(
                    call(
                        world,
                        "tui_gateway.event_replay:_thaw_params",
                        Args::new([payload.clone(), seq.clone()]),
                    )
                    .await?,
                );
            }
            all_10
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!("tui_gateway.event_replay:_stamp_event", stamp_event),
    code!("tui_gateway.event_replay:events_since", events_since),
];
