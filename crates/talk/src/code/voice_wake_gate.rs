//! `speech.voice.wake_gate` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `speech.voice.wake_gate:normalize_wake_names`
fn normalize_wake_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let names = locals.take("names");
        let out = list(vec![]);
        let seen = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(world, &{
            let first_3 = names.clone();
            if world.is_true(&first_3).await? {
                first_3
            } else {
                list(vec![])
            }
        })
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let raw = thing_2;
            let parts = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_4 = raw.clone();
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "split",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&parts).await? {
                continue;
            }
            let label = world
                .call(
                    &text(" "),
                    "join",
                    Args::new([item(
                        world,
                        &parts,
                        &slice(world, Val::None, Val::Int(2), Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
            let key = world.call(&label, "casefold", Args::default()).await?;
            if contains(world, &seen, &key).await? {
                continue;
            }
            world.call(&seen, "add", Args::new([key.clone()])).await?;
            world
                .call(&out, "append", Args::new([label.clone()]))
                .await?;
        }
        world
            .call(
                &out,
                "sort",
                Args::default().with(
                    "key",
                    world.closure(
                        "speech.voice.wake_gate:normalize_wake_names.<locals>.<lambda>",
                        &[],
                        normalize_wake_names_lambda,
                        vec![Param {
                            name: "s",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                ),
            )
            .await?;
        Ok(out.clone())
    })
}

/// `speech.voice.wake_gate:normalize_wake_names.<locals>.<lambda>`
fn normalize_wake_names_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::tuple([
            negative(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.call(&s, "split", Args::default()).await?]),
                )
                .await?,
            )
            .await?,
            negative(
                world,
                &call(world, "builtins:len", Args::new([s.clone()])).await?,
            )
            .await?,
            world.call(&s, "casefold", Args::default()).await?,
        ]))
    })
}

/// `speech.voice.wake_gate:default_wake_names`
fn default_wake_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let extra = locals.take("extra");
        let names = list(vec![]);
        let mut each_1 = Each::of(world, &extra).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let item_ = thing_2;
            if world.is_true(&item_).await? {
                world
                    .call(&names, "append", Args::new([item_.clone()]))
                    .await?;
            }
        }
        world
            .call(
                &names,
                "append",
                Args::new([world
                    .look_up("speech.voice.wake_gate:_DEFAULT_WAKE")
                    .await?]),
            )
            .await?;
        call(
            world,
            "speech.voice.wake_gate:normalize_wake_names",
            Args::new([names.clone()]),
        )
        .await
    })
}

/// `speech.voice.wake_gate:wake_gate_active`
fn wake_gate_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let policy = locals.take("policy");
        let human_count = locals.take("human_count");
        let p = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = policy.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("auto")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if contains(
            world,
            &Val::tuple([
                text("false"),
                text("never"),
                text("off"),
                text("0"),
                text("no"),
            ]),
            &p,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if contains(
            world,
            &Val::tuple([
                text("true"),
                text("always"),
                text("on"),
                text("1"),
                text("yes"),
            ]),
            &p,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        let mut n = Val::None;
        let mut done_2 = block(async {
            n = call(world, "builtins:int", Args::new([human_count.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_2 = block(async {
                    n = Val::Int(0);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(
            ordered(world, &n, &Val::Int(2), std::cmp::Ordering::is_ge).await?,
        ))
    })
}

/// `speech.voice.wake_gate:apply_wake_gate`
fn apply_wake_gate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let policy = locals.take("policy");
        let human_count = locals.take("human_count");
        let names = locals.take("names");
        let cleaned = world
            .call(
                &{
                    let first_1 = text_.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&cleaned).await? {
            return Ok(Val::tuple([Val::Bool(false), text("")]));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "speech.voice.wake_gate:wake_gate_active",
                    Args::new([policy.clone(), human_count.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([Val::Bool(true), cleaned.clone()]));
        }
        let mut labels = call(
            world,
            "speech.voice.wake_gate:normalize_wake_names",
            Args::new([names.clone()]),
        )
        .await?;
        if !world.is_true(&labels).await? {
            labels = list(vec![
                world
                    .look_up("speech.voice.wake_gate:_DEFAULT_WAKE")
                    .await?,
            ]);
        }
        let alt = world
            .call(
                &text("|"),
                "join",
                Args::new([list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(world, &labels).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let n = thing_4;
                        all_2.push(call(world, "re:escape", Args::new([n.clone()])).await?);
                    }
                    all_2
                })]),
            )
            .await?;
        let start = call(
            world,
            "re:compile",
            Args::new([
                {
                    let mut shown_5 = String::new();
                    shown_5.push_str("^(?:");
                    shown_5 += &shown(
                        world,
                        &world
                            .look_up("speech.voice.wake_gate:_LEADING_SOFT")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_5.push_str(")?(?:");
                    shown_5 += &shown(world, &alt, ' ', "").await?;
                    shown_5.push_str(")\\b[\\s,.:;!\\-]*");
                    Val::from(shown_5)
                },
                world.look_up("re:IGNORECASE").await?,
            ]),
        )
        .await?;
        let mut m = world
            .call(&start, "match", Args::new([cleaned.clone()]))
            .await?;
        if world.is_true(&m).await? {
            return Ok(Val::tuple([
                Val::Bool(true),
                world
                    .call(
                        &item(
                            world,
                            &cleaned,
                            &slice(
                                world,
                                world.call(&m, "end", Args::default()).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            ]));
        }
        let end = call(
            world,
            "re:compile",
            Args::new([
                {
                    let mut shown_6 = String::new();
                    shown_6.push_str("[\\s,.:;!\\-]+(?:");
                    shown_6 += &shown(world, &alt, ' ', "").await?;
                    shown_6.push_str(")[\\s,.:;!?]*$");
                    Val::from(shown_6)
                },
                world.look_up("re:IGNORECASE").await?,
            ]),
        )
        .await?;
        m = world
            .call(&end, "search", Args::new([cleaned.clone()]))
            .await?;
        if world.is_true(&m).await? {
            return Ok(Val::tuple([
                Val::Bool(true),
                world
                    .call(
                        &item(
                            world,
                            &cleaned,
                            &slice(
                                world,
                                Val::None,
                                world.call(&m, "start", Args::default()).await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            ]));
        }
        Ok(Val::tuple([Val::Bool(false), cleaned.clone()]))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "speech.voice.wake_gate:normalize_wake_names",
        normalize_wake_names
    ),
    code!(
        "speech.voice.wake_gate:default_wake_names",
        default_wake_names
    ),
    code!("speech.voice.wake_gate:wake_gate_active", wake_gate_active),
    code!("speech.voice.wake_gate:apply_wake_gate", apply_wake_gate),
];
