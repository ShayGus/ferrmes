//! `utils.text` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `utils.text:strip_ansi`
fn strip_ansi(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        if !world.is_true(&text_).await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &world.look_up("utils.text:_HAS_ESCAPE").await?,
                            "search",
                            Args::new([text_.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(text_.clone());
        }
        world
            .call(
                &world.look_up("utils.text:_ANSI_ESCAPE_RE").await?,
                "sub",
                Args::new([text(""), text_.clone()]),
            )
            .await
    })
}

/// `utils.text:sanitize_display_text`
fn sanitize_display_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        if !world.is_true(&text_).await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &world.look_up("utils.text:_HAS_CONTROL").await?,
                            "search",
                            Args::new([text_.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(text_.clone());
        }
        text_ = call(world, "utils.text:strip_ansi", Args::new([text_.clone()])).await?;
        if contains(world, &text_, &text("\r")).await? {
            text_ = world
                .call(
                    &world
                        .call(&text_, "replace", Args::new([text("\r\n"), text("\n")]))
                        .await?,
                    "replace",
                    Args::new([text("\r"), text("\n")]),
                )
                .await?;
        }
        world
            .call(
                &world.look_up("utils.text:_CONTROL_CHARS_RE").await?,
                "sub",
                Args::new([text(""), text_.clone()]),
            )
            .await
    })
}

/// `utils.text:strip_unicode_tags`
fn strip_unicode_tags(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        if !world.is_true(&text_).await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &world.look_up("utils.text:_HAS_UNICODE_TAG").await?,
                            "search",
                            Args::new([text_.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(text_.clone());
        }
        world
            .call(
                &world.look_up("utils.text:_UNICODE_TAG_SUB_RE").await?,
                "sub",
                Args::new([
                    world.closure(
                        "utils.text:strip_unicode_tags.<locals>.<lambda>",
                        &[],
                        strip_unicode_tags_lambda,
                        vec![Param {
                            name: "m",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                    text_.clone(),
                ]),
            )
            .await
    })
}

/// `utils.text:strip_unicode_tags.<locals>.<lambda>`
fn strip_unicode_tags_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok({
            let first_1 = world.call(&m, "group", Args::new([Val::Int(1)])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        })
    })
}

/// `utils.text:strip_tool_metadata_text`
fn strip_tool_metadata_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        text_ = call(
            world,
            "utils.text:strip_unicode_tags",
            Args::new([text_.clone()]),
        )
        .await?;
        if !world.is_true(&text_).await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &world.look_up("utils.text:_BIDI_CONTROL_RE").await?,
                            "search",
                            Args::new([text_.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(text_.clone());
        }
        world
            .call(
                &world.look_up("utils.text:_BIDI_CONTROL_RE").await?,
                "sub",
                Args::new([text(""), text_.clone()]),
            )
            .await
    })
}

/// `utils.text:strip_unicode_tags_deep`
fn strip_unicode_tags_deep(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            return call(
                world,
                "utils.text:strip_unicode_tags",
                Args::new([value.clone()]),
            )
            .await;
        }
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            return Ok({
                let new_1 = NewDict::default();
                let mut each_2 =
                    Each::of(world, &world.call(&value, "items", Args::default()).await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let k = part_4;
                    let v = part_5;
                    new_1.put(
                        if world.is_instance(&k, &world.name("builtins:str")?).await? {
                            call(
                                world,
                                "utils.text:strip_unicode_tags_deep",
                                Args::new([k.clone()]),
                            )
                            .await?
                        } else {
                            k.clone()
                        },
                        call(
                            world,
                            "utils.text:strip_unicode_tags_deep",
                            Args::new([v.clone()]),
                        )
                        .await?,
                    );
                }
                new_1.done()
            });
        }
        if world
            .is_instance(
                &value,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            return world
                .call(
                    &call(world, "builtins:type", Args::new([value.clone()])).await?,
                    "__call__",
                    Args::new([list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(world, &value).await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let v = thing_8;
                            all_6.push(
                                call(
                                    world,
                                    "utils.text:strip_unicode_tags_deep",
                                    Args::new([v.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_6
                    })]),
                )
                .await;
        }
        Ok(value.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("utils.text:strip_ansi", strip_ansi),
    code!("utils.text:sanitize_display_text", sanitize_display_text),
    code!("utils.text:strip_unicode_tags", strip_unicode_tags),
    code!(
        "utils.text:strip_unicode_tags.<locals>.<lambda>",
        strip_unicode_tags_lambda
    ),
    code!(
        "utils.text:strip_tool_metadata_text",
        strip_tool_metadata_text
    ),
    code!(
        "utils.text:strip_unicode_tags_deep",
        strip_unicode_tags_deep
    ),
];
