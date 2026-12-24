//! `plugins.platforms.signal.adapter` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.signal.adapter:_render_mentions`
fn render_mentions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        let mentions = locals.take("mentions");
        if !world.is_true(&mentions).await? || (!contains(world, &text_, &text("￼")).await?) {
            return Ok(text_.clone());
        }
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([mentions.clone()])
                    .with(
                        "key",
                        world.closure(
                            "plugins.platforms.signal.adapter:_render_mentions.<locals>.<lambda>",
                            &[],
                            render_mentions_lambda,
                            vec![Param {
                                name: "m",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    )
                    .with("reverse", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mention = thing_2;
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(&mention, "get", Args::new([text("start"), Val::Int(0)]))
                        .await?,
                    world
                        .call(&mention, "get", Args::new([text("length"), Val::Int(1)]))
                        .await?,
                ]),
            )
            .await?;
            let start = part_3;
            let length = part_4;
            let identifier = {
                let first_6 = world
                    .call(&mention, "get", Args::new([text("number")]))
                    .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    {
                        let first_5 = world
                            .call(&mention, "get", Args::new([text("uuid")]))
                            .await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("user")
                        }
                    }
                }
            };
            text_ = op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &text_,
                        &slice(world, Val::None, start.clone(), Val::None).await?,
                    )
                    .await?,
                    &{
                        let mut shown_7 = String::new();
                        shown_7.push_str("@");
                        shown_7 += &shown(world, &identifier, ' ', "").await?;
                        Val::from(shown_7)
                    },
                )
                .await?,
                &item(
                    world,
                    &text_,
                    &slice(
                        world,
                        op(world, Op::Add, &start, &length).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
        }
        Ok(text_.clone())
    })
}

/// `plugins.platforms.signal.adapter:_render_mentions.<locals>.<lambda>`
fn render_mentions_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok(world
            .call(&m, "get", Args::new([text("start"), Val::Int(0)]))
            .await?)
    })
}

/// `plugins.platforms.signal.adapter:SignalAdapter._validate_send_result`
fn signal_adapter_validate_send_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        let results = if world
            .is_instance(&result, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&result, "get", Args::new([text("results")]))
                .await?
        } else {
            Val::None
        };
        let mut each_1 = Each::of(
            world,
            &if world
                .is_instance(&results, &world.name("builtins:list")?)
                .await?
            {
                results.clone()
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let r = thing_2;
            if !(world.is_instance(&r, &world.name("builtins:dict")?).await?) {
                continue;
            }
            let rtype = world.call(&r, "get", Args::new([text("type")])).await?;
            if world.is_true(&rtype).await? && (!equal(world, &rtype, &text("SUCCESS")).await?) {
                return Ok(Val::tuple([
                    Val::Bool(false),
                    call(world, "builtins:str", Args::new([rtype.clone()])).await?,
                ]));
            }
            if (contains(world, &r, &text("success")).await?)
                && !(world
                    .is_true(&world.call(&r, "get", Args::new([text("success")])).await?)
                    .await?)
            {
                return Ok(Val::tuple([
                    Val::Bool(false),
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_3 =
                                world.call(&r, "get", Args::new([text("failure")])).await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("Recipient delivery failed")
                            }
                        }]),
                    )
                    .await?,
                ]));
            }
        }
        Ok(Val::tuple([Val::Bool(true), Val::None]))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.signal.adapter:_render_mentions",
        render_mentions
    ),
    code!(
        "plugins.platforms.signal.adapter:SignalAdapter._validate_send_result",
        signal_adapter_validate_send_result
    ),
];
