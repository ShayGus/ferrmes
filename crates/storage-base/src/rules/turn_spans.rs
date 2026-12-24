//! `session_rules.turn_spans` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.turn_spans:_span_texts`
fn span_texts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let content = locals.take("content");
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                world
                    .call(
                        &message,
                        "get",
                        Args::new([world
                            .look_up("session_rules.turn_spans:MERGED_TURN_SPANS")
                            .await?]),
                    )
                    .await?,
                list(vec![]),
                Val::Int(0),
            ]),
        )
        .await?;
        let spans = part_1;
        let texts = part_2;
        let mut pos = part_3;
        if !(world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?
            && world
                .is_instance(&spans, &world.name("builtins:list")?)
                .await?
            && world.is_true(&spans).await?)
        {
            return Ok(Val::None);
        }
        let mut each_4 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([spans.clone()])).await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let i = part_6;
            let span = part_7;
            if !(world
                .is_instance(&span, &world.name("builtins:list")?)
                .await?
                && (equal(
                    world,
                    &call(world, "builtins:len", Args::new([span.clone()])).await?,
                    &Val::Int(2),
                )
                .await?)
                && ((item(world, &span, &Val::Int(0)).await?.is_none())
                    || world
                        .is_instance(
                            &item(world, &span, &Val::Int(0)).await?,
                            &world.name("builtins:str")?,
                        )
                        .await?)
                && (is_same(
                    &call(
                        world,
                        "builtins:type",
                        Args::new([item(world, &span, &Val::Int(1)).await?]),
                    )
                    .await?,
                    &world.name("builtins:int")?,
                ))
                && (ordered(
                    world,
                    &item(world, &span, &Val::Int(1)).await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_ge,
                )
                .await?))
                || (world.is_true(&i).await?
                    && (!equal(
                        world,
                        &item(
                            world,
                            &content,
                            &slice(
                                world,
                                pos.clone(),
                                op(world, Op::Add, &pos, &Val::Int(2)).await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                        &text("\n\n"),
                    )
                    .await?))
            {
                return Ok(Val::None);
            }
            pos = change(
                world,
                Op::Add,
                &pos,
                &if world.is_true(&i).await? {
                    Val::Int(2)
                } else {
                    Val::Int(0)
                },
            )
            .await?;
            world
                .call(
                    &texts,
                    "append",
                    Args::new([item(
                        world,
                        &content,
                        &slice(
                            world,
                            pos.clone(),
                            op(
                                world,
                                Op::Add,
                                &pos,
                                &item(world, &span, &Val::Int(1)).await?,
                            )
                            .await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?]),
                )
                .await?;
            pos = change(
                world,
                Op::Add,
                &pos,
                &item(world, &span, &Val::Int(1)).await?,
            )
            .await?;
        }
        Ok(
            if equal(
                world,
                &pos,
                &call(world, "builtins:len", Args::new([content.clone()])).await?,
            )
            .await?
            {
                texts.clone()
            } else {
                Val::None
            },
        )
    })
}

pub(super) static NAMES: Names = &[code!("session_rules.turn_spans:_span_texts", span_texts)];
