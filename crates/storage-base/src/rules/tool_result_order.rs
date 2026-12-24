//! `session_rules.tool_result_order` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.tool_result_order:_call_slots`
fn call_slots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let assistant = locals.take("assistant");
        let run = locals.take("run");
        let tool_call_id_variants = world
            .look_up("session_rules.turns:tool_call_id_variants")
            .await?;
        let tool_result_id_variants = world
            .look_up("session_rules.turns:tool_result_id_variants")
            .await?;
        let owners = NewDict::default().done();
        let mut variant = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([{
                    let first_5 = world
                        .call(&assistant, "get", Args::new([text("tool_calls")]))
                        .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        Val::tuple([])
                    }
                }]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let index = part_3;
            let call_ = part_4;
            let mut each_6 = Each::of(
                world,
                &world
                    .call(
                        &tool_call_id_variants,
                        "__call__",
                        Args::new([call_.clone()]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                variant = thing_7;
                world
                    .call(
                        &world
                            .call(
                                &owners,
                                "setdefault",
                                Args::new([
                                    variant.clone(),
                                    call(world, "builtins:set", Args::default()).await?,
                                ]),
                            )
                            .await?,
                        "add",
                        Args::new([index.clone()]),
                    )
                    .await?;
            }
        }
        let slots = list(vec![]);
        let mut each_8 = Each::of(world, &run).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let result = thing_9;
            let hits = world
                .call(
                    &call(world, "builtins:set", Args::default()).await?,
                    "union",
                    Args::default()
                        .all(
                            &world
                                .iterator(&list({
                                    let mut all_10 = Vec::new();
                                    let mut each_11 = Each::of(
                                        world,
                                        &world
                                            .call(
                                                &tool_result_id_variants,
                                                "__call__",
                                                Args::new([world
                                                    .call(
                                                        &result,
                                                        "get",
                                                        Args::new([text("tool_call_id")]),
                                                    )
                                                    .await?]),
                                            )
                                            .await?,
                                    )
                                    .await?;
                                    while let Some(thing_12) = each_11.next(world).await? {
                                        let v = thing_12;
                                        all_10.push(
                                            world
                                                .call(
                                                    &owners,
                                                    "get",
                                                    Args::new([v.clone(), Val::tuple([])]),
                                                )
                                                .await?,
                                        );
                                    }
                                    all_10
                                }))
                                .await?,
                            world,
                        )
                        .await?,
                )
                .await?;
            if !equal(
                world,
                &call(world, "builtins:len", Args::new([hits.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                return Ok(Val::None);
            }
            world
                .call(
                    &slots,
                    "append",
                    Args::new([world.call(&hits, "pop", Args::default()).await?]),
                )
                .await?;
        }
        Ok(
            if equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([call(world, "builtins:set", Args::new([slots.clone()])).await?]),
                )
                .await?,
                &call(world, "builtins:len", Args::new([slots.clone()])).await?,
            )
            .await?
            {
                slots.clone()
            } else {
                Val::None
            },
        )
    })
}

pub(super) static NAMES: Names = &[code!(
    "session_rules.tool_result_order:_call_slots",
    call_slots
)];
