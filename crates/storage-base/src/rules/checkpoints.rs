//! `session_rules.checkpoints` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.checkpoints:is_compaction_item`
fn is_compaction_item(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&item_, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &world.call(&item_, "get", Args::new([text("type")])).await?,
                        &text("compaction"),
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `session_rules.checkpoints:is_usable_checkpoint`
fn is_usable_checkpoint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        let payload = if world
            .is_true(
                &call(
                    world,
                    "session_rules.checkpoints:is_compaction_item",
                    Args::new([item_.clone()]),
                )
                .await?,
            )
            .await?
        {
            world
                .call(&item_, "get", Args::new([text("encrypted_content")]))
                .await?
        } else {
            Val::None
        };
        Ok({
            let first_2 = Val::Bool(
                world
                    .is_instance(&payload, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 =
                        call(world, "builtins:bool", Args::new([payload.clone()])).await?;
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            !(world
                                .is_true(&world.call(&payload, "isspace", Args::default()).await?)
                                .await?),
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `session_rules.checkpoints:has_compaction_checkpoint`
fn has_compaction_checkpoint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        Ok({
            let first_5 = Val::Bool(
                world
                    .is_instance(&items, &world.name("builtins:list")?)
                    .await?,
            );
            if world.is_true(&first_5).await? {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(world, &items).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let item_ = thing_4;
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "session_rules.checkpoints:is_usable_checkpoint",
                                    Args::new([item_.clone()]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            } else {
                first_5
            }
        })
    })
}

/// `session_rules.checkpoints:without_checkpoints`
fn without_checkpoints(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        if !(world
            .is_instance(&items, &world.name("builtins:list")?)
            .await?)
            || !({
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &items).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let item_ = thing_4;
                    if world
                        .is_true(
                            &call(
                                world,
                                "session_rules.checkpoints:is_compaction_item",
                                Args::new([item_.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            })
        {
            return Ok(Val::None);
        }
        Ok(list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &items).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let item_ = thing_7;
                if !(!(world
                    .is_true(
                        &call(
                            world,
                            "session_rules.checkpoints:is_compaction_item",
                            Args::new([item_.clone()]),
                        )
                        .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_5.push(item_.clone());
            }
            all_5
        }))
    })
}

/// `session_rules.checkpoints:newest_checkpoint_carrier`
fn newest_checkpoint_carrier(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let key = locals.take("key");
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([messages.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                    Val::Int(-1),
                    Val::Int(-1),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let i = thing_2;
            let msg = item(world, &messages, &i).await?;
            if world
                .is_instance(&msg, &world.name("builtins:dict")?)
                .await?
                && (equal(
                    world,
                    &world.call(&msg, "get", Args::new([text("role")])).await?,
                    &text("assistant"),
                )
                .await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "session_rules.checkpoints:has_compaction_checkpoint",
                            Args::new([world.call(&msg, "get", Args::new([key.clone()])).await?]),
                        )
                        .await?,
                    )
                    .await?
            {
                return Ok(i.clone());
            }
        }
        Ok(Val::Int(-1))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "session_rules.checkpoints:is_compaction_item",
        is_compaction_item
    ),
    code!(
        "session_rules.checkpoints:is_usable_checkpoint",
        is_usable_checkpoint
    ),
    code!(
        "session_rules.checkpoints:has_compaction_checkpoint",
        has_compaction_checkpoint
    ),
    code!(
        "session_rules.checkpoints:without_checkpoints",
        without_checkpoints
    ),
    code!(
        "session_rules.checkpoints:newest_checkpoint_carrier",
        newest_checkpoint_carrier
    ),
];
