//! `agent.redact` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.redact:_assignment_sub`
fn assignment_sub(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let render = locals.shared("render");
        let check_keyword = locals.shared("check_keyword");
        let sub = world.closure(
            "agent.redact:_assignment_sub.<locals>._sub",
            &[],
            assignment_sub_sub,
            vec![Param {
                name: "m",
                kind: "",
                default: None,
            }],
            &[("check_keyword", &check_keyword), ("render", &render)],
        );
        Ok(sub.clone())
    })
}

/// `agent.redact:_assignment_sub.<locals>._sub`
fn assignment_sub_sub(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let check_keyword = locals.shared("check_keyword");
        let render = locals.shared("render");
        let groups = world.call(&m, "groups", Args::default()).await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.redact:_should_redact_assignment",
                    Args::new([
                        item(world, &groups, &Val::Int(0)).await?,
                        item(world, &groups, &Val::Int(-1)).await?,
                    ])
                    .with("check_keyword", check_keyword.get()),
                )
                .await?,
            )
            .await?)
        {
            return world.call(&m, "group", Args::new([Val::Int(0)])).await;
        }
        world
            .call(&render.get(), "__call__", Args::new([groups.clone()]))
            .await
    })
}

/// `agent.redact:_redact_json_affixed_key`
fn redact_json_affixed_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let mask = locals.take("mask");
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.redact:_json_affixed_key_secret",
                    Args::new([
                        world.call(&m, "group", Args::new([Val::Int(2)])).await?,
                        world.call(&m, "group", Args::new([Val::Int(3)])).await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return world.call(&m, "group", Args::new([Val::Int(0)])).await;
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(": \"");
            shown_1 += &shown(
                world,
                &world
                    .call(
                        &mask,
                        "__call__",
                        Args::new([world.call(&m, "group", Args::new([Val::Int(3)])).await?]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("\"");
            Val::from(shown_1)
        })
    })
}

/// `agent.redact:_redact_json_affixed_key_escaped`
fn redact_json_affixed_key_escaped(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let mask = locals.take("mask");
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.redact:_json_affixed_key_secret",
                    Args::new([
                        world.call(&m, "group", Args::new([Val::Int(3)])).await?,
                        world.call(&m, "group", Args::new([Val::Int(4)])).await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return world.call(&m, "group", Args::new([Val::Int(0)])).await;
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(": ");
            shown_1 += &shown(
                world,
                &world.call(&m, "group", Args::new([Val::Int(2)])).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("\"");
            shown_1 += &shown(
                world,
                &world
                    .call(
                        &mask,
                        "__call__",
                        Args::new([world.call(&m, "group", Args::new([Val::Int(4)])).await?]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world.call(&m, "group", Args::new([Val::Int(2)])).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("\"");
            Val::from(shown_1)
        })
    })
}

/// `agent.redact:_redact_credential_store_lines`
fn redact_credential_store_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let mask_nonreusable = locals.take("mask_nonreusable");
        let mask = if world.is_true(&mask_nonreusable).await? {
            world
                .look_up("agent.redact:_mask_token_nonreusable")
                .await?
        } else {
            world.look_up("agent.redact:_mask_token").await?
        };
        call(
            world,
            "agent.redact:redact_credential_store_lines",
            Args::new([
                text_.clone(),
                mask.clone(),
                world.closure(
                    "agent.redact:_redact_credential_store_lines.<locals>.<lambda>",
                    &[],
                    redact_credential_store_lines_lambda,
                    vec![
                        Param {
                            name: "k",
                            kind: "",
                            default: None,
                        },
                        Param {
                            name: "v",
                            kind: "",
                            default: None,
                        },
                    ],
                    &[],
                ),
            ]),
        )
        .await
    })
}

/// `agent.redact:_redact_credential_store_lines.<locals>.<lambda>`
fn redact_credential_store_lines_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let k = locals.take("k");
        let v = locals.take("v");
        Ok(call(
            world,
            "agent.redact:_should_redact_assignment",
            Args::new([k.clone(), v.clone()]).with("check_keyword", Val::Bool(true)),
        )
        .await?)
    })
}

/// `agent.redact:_mask_env_dump_line`
fn mask_env_dump_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let mask_env = locals.take("mask_env");
        let [part_1, part_2, part_3] =
            unpack(world, &world.call(&m, "groups", Args::default()).await?).await?;
        let prefix = part_1;
        let key = part_2;
        let value = part_3;
        let quote = if (ordered(
            world,
            &call(world, "builtins:len", Args::new([value.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && (contains(
                world,
                &text("'\""),
                &item(world, &value, &Val::Int(0)).await?,
            )
            .await?)
            && (equal(
                world,
                &item(world, &value, &Val::Int(-1)).await?,
                &item(world, &value, &Val::Int(0)).await?,
            )
            .await?)
        {
            item(world, &value, &Val::Int(0)).await?
        } else {
            text("")
        };
        let inner = if world.is_true(&quote).await? {
            item(
                world,
                &value,
                &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
            )
            .await?
        } else {
            value.clone()
        };
        if world
            .is_true(
                &call(
                    world,
                    "agent.redact:_should_redact_assignment",
                    Args::new([key.clone(), inner.clone()]).with("check_keyword", Val::Bool(true)),
                )
                .await?,
            )
            .await?
        {
            return Ok({
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &prefix, ' ', "").await?;
                shown_4 += &shown(world, &key, ' ', "").await?;
                shown_4.push_str("=");
                shown_4 += &shown(world, &quote, ' ', "").await?;
                shown_4 += &shown(
                    world,
                    &call(
                        world,
                        "agent.redact:_mask_token",
                        Args::new([inner.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4 += &shown(world, &quote, ' ', "").await?;
                Val::from(shown_4)
            });
        }
        world
            .call(
                &world.look_up("agent.redact:_ENV_ASSIGN_RE").await?,
                "sub",
                Args::new([
                    mask_env.clone(),
                    world.call(&m, "group", Args::new([Val::Int(0)])).await?,
                ]),
            )
            .await
    })
}

/// `agent.redact:_has_top_level_alternation`
fn has_top_level_alternation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pattern = locals.take("pattern");
        item(
            world,
            &call(
                world,
                "agent.redact:_pattern_structure",
                Args::new([pattern.clone()]),
            )
            .await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `agent.redact:<lambda>:1915`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pattern = locals.take("pattern");
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([call(
                        world,
                        "agent.redact:_extract_literal_prefix",
                        Args::new([pattern.clone()]),
                    )
                    .await?]),
                )
                .await?,
                &Val::Int(2),
                std::cmp::Ordering::is_lt,
            )
            .await?,
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.redact:_assignment_sub", assignment_sub),
    code!(
        "agent.redact:_assignment_sub.<locals>._sub",
        assignment_sub_sub
    ),
    code!(
        "agent.redact:_redact_json_affixed_key",
        redact_json_affixed_key
    ),
    code!(
        "agent.redact:_redact_json_affixed_key_escaped",
        redact_json_affixed_key_escaped
    ),
    code!(
        "agent.redact:_redact_credential_store_lines",
        redact_credential_store_lines
    ),
    code!(
        "agent.redact:_redact_credential_store_lines.<locals>.<lambda>",
        redact_credential_store_lines_lambda
    ),
    code!("agent.redact:_mask_env_dump_line", mask_env_dump_line),
    code!(
        "agent.redact:_has_top_level_alternation",
        has_top_level_alternation
    ),
    code!("agent.redact:<lambda>:1915", lambda),
];
