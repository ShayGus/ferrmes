//! `persistence.housekeeping.profile_identity` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.housekeeping.profile_identity:rehome_text`
fn rehome_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let pairs = locals.take("pairs");
        let live = call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &pairs).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let old = part_4;
                    let new = part_5;
                    if !(contains(world, &text_, &old).await?) {
                        continue;
                    }
                    all_1.push(Val::tuple([old.clone(), new.clone()]));
                }
                all_1
            })])
            .with(
                "key",
                world.closure(
                    "persistence.housekeeping.profile_identity:rehome_text.<locals>.<lambda>",
                    &[],
                    rehome_text_lambda,
                    vec![Param {
                        name: "pair",
                        kind: "",
                        default: None,
                    }],
                    &[],
                ),
            ),
        )
        .await?;
        if !world.is_true(&live).await? {
            return Ok(text_.clone());
        }
        let targets = Shared::of(call(world, "builtins:dict", Args::new([live.clone()])).await?);
        let pattern = call(
            world,
            "re:compile",
            Args::new([op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &world
                            .look_up("persistence.housekeeping.profile_identity:_START")
                            .await?,
                        &text("(?:"),
                    )
                    .await?,
                    &world
                        .call(
                            &text("|"),
                            "join",
                            Args::new([list({
                                let mut all_6 = Vec::new();
                                let mut each_7 = Each::of(world, &live).await?;
                                while let Some(thing_8) = each_7.next(world).await? {
                                    let [part_9, part_10] = unpack(world, &thing_8).await?;
                                    let old = part_9;
                                    let _new = part_10;
                                    all_6.push(
                                        call(world, "re:escape", Args::new([old.clone()])).await?,
                                    );
                                }
                                all_6
                            })]),
                        )
                        .await?,
                )
                .await?,
                &text(")"),
            )
            .await?]),
        )
        .await?;
        world
            .call(
                &pattern,
                "sub",
                Args::new([
                    world.closure(
                        "persistence.housekeeping.profile_identity:rehome_text.<locals>.<lambda>",
                        &[],
                        rehome_text_lambda_2,
                        vec![Param {
                            name: "match",
                            kind: "",
                            default: None,
                        }],
                        &[("targets", &targets)],
                    ),
                    text_.clone(),
                ]),
            )
            .await
    })
}

/// `persistence.housekeeping.profile_identity:rehome_text.<locals>.<lambda>`
fn rehome_text_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pair = locals.take("pair");
        Ok(negative(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([item(world, &pair, &Val::Int(0)).await?]),
            )
            .await?,
        )
        .await?)
    })
}

/// `persistence.housekeeping.profile_identity:rehome_text.<locals>.<lambda>`
fn rehome_text_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        let targets = locals.shared("targets");
        Ok(item(
            world,
            &targets.get(),
            &world
                .call(&match_, "group", Args::new([Val::Int(0)]))
                .await?,
        )
        .await?)
    })
}

/// `persistence.housekeeping.profile_identity:profile_namespace`
fn profile_namespace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let session_key_namespace = world
            .look_up("gateway.session:_session_key_namespace")
            .await?;
        op(
            world,
            Op::Add,
            &world
                .call(
                    &session_key_namespace,
                    "__call__",
                    Args::new([world
                        .call(
                            &{
                                let first_1 = profile.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            &text(":"),
        )
        .await
    })
}

/// `persistence.housekeeping.profile_identity:ProfileIdentityCollision.__init__`
fn profile_identity_collision_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let new_name = locals.take("new_name");
        let message = locals.take("message");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value(
                            "persistence.housekeeping.profile_identity:ProfileIdentityCollision",
                        ),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([text("profile"), new_name.clone()]),
            )
            .await?;
        world
            .set(&this, "args", Val::tuple([message.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.housekeeping.profile_identity:_present`
fn present(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let counts = locals.take("counts");
        let mut value = Val::None;
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "persistence.housekeeping.profile_identity:fields",
                    Args::new([counts.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let f = thing_3;
                if !(!{
                    value = call(
                        world,
                        "builtins:getattr",
                        Args::new([counts.clone(), world.get(&f, "name").await?]),
                    )
                    .await?;
                    value.clone()
                }
                .is_none())
                {
                    continue;
                }
                new_1.put(world.get(&f, "name").await?, value.clone());
            }
            new_1.done()
        })
    })
}

/// `persistence.housekeeping.profile_identity:ProfileRekeyCounts.as_dict`
fn profile_rekey_counts_as_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.housekeeping.profile_identity:_present",
            Args::new([this.clone()]),
        )
        .await
    })
}

/// `persistence.housekeeping.profile_identity:ProfilePurgeCounts.as_dict`
fn profile_purge_counts_as_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.housekeeping.profile_identity:_present",
            Args::new([this.clone()]),
        )
        .await
    })
}

/// `persistence.housekeeping.profile_identity:ProfileIdentityRepository.rekey_profile`
fn profile_identity_repository_rekey_profile(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.profile_identity:ProfileIdentityRepository.rehome_paths`
fn profile_identity_repository_rehome_paths(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.profile_identity:ProfileIdentityRepository.purge_profile`
fn profile_identity_repository_purge_profile(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.housekeeping.profile_identity:rehome_text",
        rehome_text
    ),
    code!(
        "persistence.housekeeping.profile_identity:profile_namespace",
        profile_namespace
    ),
    code!(
        "persistence.housekeeping.profile_identity:ProfileIdentityCollision.__init__",
        profile_identity_collision_init
    ),
    code!(
        "persistence.housekeeping.profile_identity:_present",
        present
    ),
    code!(
        "persistence.housekeeping.profile_identity:ProfileRekeyCounts.as_dict",
        profile_rekey_counts_as_dict
    ),
    code!(
        "persistence.housekeeping.profile_identity:ProfilePurgeCounts.as_dict",
        profile_purge_counts_as_dict
    ),
    code!(
        "persistence.housekeeping.profile_identity:ProfileIdentityRepository.rekey_profile",
        profile_identity_repository_rekey_profile
    ),
    code!(
        "persistence.housekeeping.profile_identity:ProfileIdentityRepository.rehome_paths",
        profile_identity_repository_rehome_paths
    ),
    code!(
        "persistence.housekeeping.profile_identity:ProfileIdentityRepository.purge_profile",
        profile_identity_repository_purge_profile
    ),
];
