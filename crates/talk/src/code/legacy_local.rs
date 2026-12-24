//! `session_rules.legacy_local` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.legacy_local:_owner_login`
fn owner_login(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let user = locals.take("user");
        let rule = locals.take("rule");
        if equal(world, &provider, &text("local")).await? {
            return Ok(Val::Bool(
                equal(
                    world,
                    &world.call(&user, "strip", Args::default()).await?,
                    &world.get(&rule, "host_subject").await?,
                )
                .await?,
            ));
        }
        Ok(Val::Bool(
            contains(
                world,
                &world.get(&rule, "login_providers").await?,
                &provider,
            )
            .await?,
        ))
    })
}

/// `session_rules.legacy_local:_login_stamp`
fn login_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let rule = locals.take("rule");
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(&value, "partition", Args::new([text(":")]))
                .await?,
        )
        .await?;
        let provider = part_1;
        let sep = part_2;
        let user = part_3;
        Ok({
            let first_5 = call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_6 = sep.clone();
                    if world.is_true(&first_6).await? {
                        world.call(&user, "strip", Args::default()).await?
                    } else {
                        first_6
                    }
                }]),
            )
            .await?;
            if world.is_true(&first_5).await? {
                {
                    let first_4 = Val::Bool(!equal(world, &provider, &text("nous")).await?);
                    if world.is_true(&first_4).await? {
                        call(
                            world,
                            "session_rules.legacy_local:_owner_login",
                            Args::new([provider.clone(), user.clone(), rule.clone()]),
                        )
                        .await?
                    } else {
                        first_4
                    }
                }
            } else {
                first_5
            }
        })
    })
}

/// `session_rules.legacy_local:_login_subject`
fn login_subject(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let rule = locals.take("rule");
        let parts = call(
            world,
            "session_rules.legacy_local:parse_authenticated_subject",
            Args::new([value.clone()]),
        )
        .await?;
        Ok({
            let first_2 = Val::Bool(!parts.is_none());
            if world.is_true(&first_2).await? {
                {
                    let first_1 = call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &item(world, &parts, &Val::Int(2)).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        call(
                            world,
                            "session_rules.legacy_local:_owner_login",
                            Args::new([
                                item(world, &parts, &Val::Int(0)).await?,
                                item(world, &parts, &Val::Int(2)).await?,
                                rule.clone(),
                            ]),
                        )
                        .await?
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

/// `session_rules.legacy_local:_binding_owner`
fn binding_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let saved = locals.take("saved");
        let mut profile = Val::None;
        let mut subject = Val::None;
        let mut done_1 = block(async {
            let [part_2, part_3] = unpack(
                world,
                &call(world, "json:loads", Args::new([saved.clone()])).await?,
            )
            .await?;
            profile = part_2;
            subject = part_3;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_instance(&profile, &world.name("builtins:str")?)
                .await?
            {
                subject.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `session_rules.legacy_local:not_client_labels`
fn not_client_labels(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rule = locals.take("rule");
        op(
            world,
            Op::Or,
            &op(
                world,
                Op::Or,
                &world
                    .look_up("session_rules.legacy_local:LEGACY_LOCAL_SOURCES")
                    .await?,
                &world
                    .look_up("session_rules.legacy_local:NOT_CLIENT_LABELS")
                    .await?,
            )
            .await?,
            &world.get(&rule, "messaging_labels").await?,
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("session_rules.legacy_local:_owner_login", owner_login),
    code!("session_rules.legacy_local:_login_stamp", login_stamp),
    code!("session_rules.legacy_local:_login_subject", login_subject),
    code!("session_rules.legacy_local:_binding_owner", binding_owner),
    code!(
        "session_rules.legacy_local:not_client_labels",
        not_client_labels
    ),
];
