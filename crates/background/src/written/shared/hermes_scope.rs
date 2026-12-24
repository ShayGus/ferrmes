//! `hermes_scope` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_scope:Principal.__post_init__`
fn principal_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_instance(&world.get(&this, "id").await?, &world.name("builtins:str")?)
            .await?)
            || !(world.is_true(&world.get(&this, "id").await?).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Principal.id must be a non-empty string")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_scope:System.__post_init__`
fn system_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_instance(
                &world.get(&this, "reason").await?,
                &world.name("builtins:str")?,
            )
            .await?)
            || !(world.is_true(&world.get(&this, "reason").await?).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("System.reason must be a non-empty string")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_scope:Group.__post_init__`
fn group_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_instance(&world.get(&this, "id").await?, &world.name("builtins:str")?)
            .await?)
            || !(world.is_true(&world.get(&this, "id").await?).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Group.id must be a non-empty string")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_scope:_positive_int`
fn positive_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let what = locals.take("what");
        if (!is_same(
            &call(world, "builtins:type", Args::new([value.clone()])).await?,
            &world.name("builtins:int")?,
        )) || (ordered(world, &value, &Val::Int(1), std::cmp::Ordering::is_lt).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &what, ' ', "").await?;
                        shown_1.push_str(" must be a positive int");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_scope:_fold`
fn fold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut node = locals.take("node");
        let chain = list(vec![]);
        while !node.is_none() {
            world
                .call(&chain, "append", Args::new([node.clone()]))
                .await?;
            node = world.get(&node, "parent").await?;
        }
        let mut rebuilt = Val::None;
        let mut folded = Val::Bool(false);
        let mut merged = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:reversed", Args::new([chain.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let current = thing_2;
            let below = rebuilt.clone();
            if !below.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(
                                &world.get(&current, "change").await?,
                                "resettable",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                && !(world
                    .is_true(
                        &world
                            .call(
                                &world.get(&below, "change").await?,
                                "resettable",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                && (is_same(
                    &world.get(&current, "change.owner").await?,
                    &world.get(&below, "change.owner").await?,
                ))
            {
                merged = call(
                    world,
                    "hermes_scope:_Change",
                    Args::new([
                        {
                            let new_3 = NewDict::default();
                            new_3
                                .all(&world.get(&below, "change.fields").await?, world)
                                .await?;
                            new_3
                                .all(&world.get(&current, "change.fields").await?, world)
                                .await?;
                            new_3.done()
                        },
                        world.get(&current, "change.owner").await?,
                    ]),
                )
                .await?;
                let [part_4, part_5] = unpack(
                    world,
                    &Val::tuple([
                        call(
                            world,
                            "hermes_scope:_Node",
                            Args::new([
                                world.get(&current, "state").await?,
                                merged.clone(),
                                world.get(&below, "parent").await?,
                            ]),
                        )
                        .await?,
                        Val::Bool(true),
                    ]),
                )
                .await?;
                rebuilt = part_4;
                folded = part_5;
            } else {
                rebuilt = if !world.is_true(&folded).await? {
                    current.clone()
                } else {
                    call(
                        world,
                        "hermes_scope:_Node",
                        Args::new([
                            world.get(&current, "state").await?,
                            world.get(&current, "change").await?,
                            below.clone(),
                        ]),
                    )
                    .await?
                };
            }
        }
        Ok(rebuilt.clone())
    })
}

/// `hermes_scope:_agent`
fn agent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.take("scope");
        Ok(if scope.is_none() {
            Val::None
        } else {
            Val::tuple([
                world.get(&scope, "tenant").await?,
                world.get(&scope, "agent").await?,
            ])
        })
    })
}

/// `hermes_scope:carry`
fn carry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.shared("fn");
        let captured = Shared::of(call(world, "hermes_scope:copy_context", Args::default()).await?);
        let run = world.closure(
            "hermes_scope:carry.<locals>._run",
            &[],
            carry_run,
            vec![
                Param {
                    name: "args",
                    kind: "*",
                    default: None,
                },
                Param {
                    name: "kwargs",
                    kind: "**",
                    default: None,
                },
            ],
            &[("captured", &captured), ("fn", &fn_)],
        );
        Ok(run.clone())
    })
}

/// `hermes_scope:carry.<locals>._run`
fn carry_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let captured = locals.shared("captured");
        let fn_ = locals.shared("fn");
        world
            .call(
                &world.call(&captured.get(), "copy", Args::default()).await?,
                "run",
                Args::new([fn_.get()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_scope:Principal.__post_init__", principal_post_init),
    code!("hermes_scope:System.__post_init__", system_post_init),
    code!("hermes_scope:Group.__post_init__", group_post_init),
    code!("hermes_scope:_positive_int", positive_int),
    code!("hermes_scope:_fold", fold),
    code!("hermes_scope:_agent", agent),
    code!("hermes_scope:carry", carry),
    code!("hermes_scope:carry.<locals>._run", carry_run),
];
