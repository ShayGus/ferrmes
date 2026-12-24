//! `hermes_cli.kanban_workflow` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_workflow:Workflow.__iter__`
fn workflow_iter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:iter",
            Args::new([world.get(&this, "columns").await?]),
        )
        .await
    })
}

/// `hermes_cli.kanban_workflow:Workflow.keys`
fn workflow_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &world.get(&this, "columns").await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let c = thing_3;
                    all_1.push(world.get(&c, "key").await?);
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.kanban_workflow:Workflow.column`
fn workflow_column(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &world.get(&this, "columns").await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let c = thing_4;
                if !(equal(world, &world.get(&c, "key").await?, &key).await?) {
                    continue;
                }
                found_1 = Some(c.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `hermes_cli.kanban_workflow:Workflow._require`
fn workflow_require(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let col = world
            .call(&this, "column", Args::new([key.clone()]))
            .await?;
        if col.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("unknown kanban workflow column ");
                        shown_1 += &shown(world, &key, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(col.clone())
    })
}

/// `hermes_cli.kanban_workflow:Workflow.can_move`
fn workflow_can_move(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let src = locals.take("src");
        let dst = locals.take("dst");
        if !equal(
            world,
            &src,
            &world.look_up("hermes_cli.kanban_workflow:ARCHIVED").await?,
        )
        .await?
        {
            world
                .call(&this, "_require", Args::new([src.clone()]))
                .await?;
        }
        if equal(world, &src, &dst).await? {
            return Ok(Val::Bool(false));
        }
        if equal(
            world,
            &dst,
            &world.look_up("hermes_cli.kanban_workflow:ARCHIVED").await?,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        world
            .call(&this, "_require", Args::new([dst.clone()]))
            .await?;
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .call(
                        &world.get(&this, "manual").await?,
                        "get",
                        Args::new([
                            src.clone(),
                            call(world, "builtins:frozenset", Args::default()).await?,
                        ]),
                    )
                    .await?,
                &dst,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.kanban_workflow:Workflow.to_dict`
fn workflow_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("columns"),
                list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(world, &world.get(&this, "columns").await?).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let c = thing_4;
                        all_2.push({
                            let new_5 = NewDict::default();
                            new_5.put(text("key"), world.get(&c, "key").await?);
                            new_5.put(text("label"), world.get(&c, "label").await?);
                            new_5.put(text("icon"), world.get(&c, "icon").await?);
                            new_5.put(text("drag_target"), world.get(&c, "drag_target").await?);
                            new_5.done()
                        });
                    }
                    all_2
                }),
            );
            new_1.put(text("manual"), {
                let new_6 = NewDict::default();
                let mut each_7 = Each::of(
                    world,
                    &world
                        .call(&world.get(&this, "manual").await?, "items", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let [part_9, part_10] = unpack(world, &thing_8).await?;
                    let src = part_9;
                    let dsts = part_10;
                    new_6.put(
                        src.clone(),
                        call(world, "builtins:sorted", Args::new([dsts.clone()])).await?,
                    );
                }
                new_6.done()
            });
            new_1.put(
                text("archived"),
                world.look_up("hermes_cli.kanban_workflow:ARCHIVED").await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.kanban_workflow:Workflow.validate`
fn workflow_validate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let keys = world.call(&this, "keys", Args::default()).await?;
        if !equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([call(world, "builtins:set", Args::new([keys.clone()])).await?]),
            )
            .await?,
            &call(world, "builtins:len", Args::new([keys.clone()])).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("duplicate column keys: ");
                        shown_1 += &shown(world, &keys, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if contains(
            world,
            &keys,
            &world.look_up("hermes_cli.kanban_workflow:ARCHIVED").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(
                            world,
                            &world.look_up("hermes_cli.kanban_workflow:ARCHIVED").await?,
                            'r',
                            "",
                        )
                        .await?;
                        shown_2.push_str(" is reserved and cannot be a column");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let known = call(world, "builtins:set", Args::new([keys.clone()])).await?;
        let mut each_3 = Each::of(
            world,
            &world
                .call(&world.get(&this, "manual").await?, "items", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let src = part_5;
            let dsts = part_6;
            if (!contains(
                world,
                &op(
                    world,
                    Op::Or,
                    &known,
                    &set(
                        world,
                        vec![world.look_up("hermes_cli.kanban_workflow:ARCHIVED").await?],
                    )
                    .await?,
                )
                .await?,
                &src,
            )
            .await?)
                || !(ordered(
                    world,
                    &call(world, "builtins:set", Args::new([dsts.clone()])).await?,
                    &known,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("manual moves from ");
                            shown_7 += &shown(world, &src, 'r', "").await?;
                            shown_7.push_str(" reference unknown columns");
                            Val::from(shown_7)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_workflow:_frozen_manual`
fn frozen_manual(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let table = locals.take("table");
        call(
            world,
            "hermes_cli.kanban_workflow:MappingProxyType",
            Args::new([{
                let new_1 = NewDict::default();
                let mut each_2 =
                    Each::of(world, &world.call(&table, "items", Args::default()).await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let src = part_4;
                    let dsts = part_5;
                    new_1.put(
                        src.clone(),
                        call(world, "builtins:frozenset", Args::new([dsts.clone()])).await?,
                    );
                }
                new_1.done()
            }]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_workflow:Workflow.__iter__",
        workflow_iter
    ),
    code!("hermes_cli.kanban_workflow:Workflow.keys", workflow_keys),
    code!(
        "hermes_cli.kanban_workflow:Workflow.column",
        workflow_column
    ),
    code!(
        "hermes_cli.kanban_workflow:Workflow._require",
        workflow_require
    ),
    code!(
        "hermes_cli.kanban_workflow:Workflow.can_move",
        workflow_can_move
    ),
    code!(
        "hermes_cli.kanban_workflow:Workflow.to_dict",
        workflow_to_dict
    ),
    code!(
        "hermes_cli.kanban_workflow:Workflow.validate",
        workflow_validate
    ),
    code!("hermes_cli.kanban_workflow:_frozen_manual", frozen_manual),
];
