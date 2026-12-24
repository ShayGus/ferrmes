//! `hermes_cli.debug_redaction` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.debug_redaction:_redact_secret_assignments`
fn redact_secret_assignments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let sub = world.closure(
            "hermes_cli.debug_redaction:_redact_secret_assignments.<locals>._sub",
            &[],
            redact_secret_assignments_sub,
            vec![Param {
                name: "match",
                kind: "",
                default: None,
            }],
            &[],
        );
        world
            .call(
                &world
                    .look_up("hermes_cli.debug_redaction:_SECRET_ASSIGN_RE")
                    .await?,
                "sub",
                Args::new([sub.clone(), text_.clone()]),
            )
            .await
    })
}

/// `hermes_cli.debug_redaction:_redact_secret_assignments.<locals>._sub`
fn redact_secret_assignments_sub(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        let quoted = Val::Bool(
            !world
                .call(&match_, "group", Args::new([text("vq")]))
                .await?
                .is_none(),
        );
        let value = if world.is_true(&quoted).await? {
            world
                .call(&match_, "group", Args::new([text("qvalue")]))
                .await?
        } else {
            world
                .call(&match_, "group", Args::new([text("value")]))
                .await?
        };
        if !world.is_true(&value).await?
            || world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.debug_redaction:_NOT_A_SECRET_VALUE_RE")
                                .await?,
                            "match",
                            Args::new([value.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return world.call(&match_, "group", Args::new([Val::Int(0)])).await;
        }
        if (equal(
            world,
            &world
                .call(
                    &world
                        .call(&match_, "group", Args::new([text("key")]))
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            &text("pwd"),
        )
        .await?)
            && (contains(
                world,
                &text("/~"),
                &item(
                    world,
                    &value,
                    &slice(world, Val::None, Val::Int(1), Val::None).await?,
                )
                .await?,
            )
            .await?)
        {
            return world.call(&match_, "group", Args::new([Val::Int(0)])).await;
        }
        let q = {
            let first_1 = world
                .call(&match_, "group", Args::new([text("vq")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("kq")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("key")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("kq")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("sep")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2 += &shown(world, &q, ' ', "").await?;
            shown_2 += &shown(
                world,
                &world
                    .look_up("hermes_cli.debug_redaction:_REDACTED")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2 += &shown(world, &q, ' ', "").await?;
            Val::from(shown_2)
        })
    })
}

/// `hermes_cli.debug_redaction:_decoded_compact_name`
fn decoded_compact_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &call(
                            world,
                            "hermes_cli.debug_redaction:_canonical_url_param_name",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_4 = value.clone();
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let ch = thing_3;
                        if !(world
                            .is_true(&world.call(&ch, "isalnum", Args::default()).await?)
                            .await?)
                        {
                            continue;
                        }
                        all_1.push(ch.clone());
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `hermes_cli.debug_redaction:_redact_url_params`
fn redact_url_params(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        let raw_sub = world.closure(
            "hermes_cli.debug_redaction:_redact_url_params.<locals>._raw_sub",
            &[],
            redact_url_params_raw_sub,
            vec![Param {
                name: "match",
                kind: "",
                default: None,
            }],
            &[],
        );
        let encoded_sub = world.closure(
            "hermes_cli.debug_redaction:_redact_url_params.<locals>._encoded_sub",
            &[],
            redact_url_params_encoded_sub,
            vec![Param {
                name: "match",
                kind: "",
                default: None,
            }],
            &[],
        );
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(4)])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            let redacted = world
                .call(
                    &world
                        .look_up("hermes_cli.debug_redaction:_ENCODED_URL_PARAM_RE")
                        .await?,
                    "sub",
                    Args::new([
                        encoded_sub.clone(),
                        world
                            .call(
                                &world
                                    .look_up("hermes_cli.debug_redaction:_RAW_URL_PARAM_RE")
                                    .await?,
                                "sub",
                                Args::new([raw_sub.clone(), text_.clone()]),
                            )
                            .await?,
                    ]),
                )
                .await?;
            if equal(world, &redacted, &text_).await? {
                break;
            }
            text_ = redacted.clone();
        }
        Ok(text_.clone())
    })
}

/// `hermes_cli.debug_redaction:_redact_url_params.<locals>._raw_sub`
fn redact_url_params_raw_sub(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        if !contains(
            world,
            &world
                .look_up("hermes_cli.debug_redaction:_SENSITIVE_URL_PARAM_NAMES")
                .await?,
            &call(
                world,
                "hermes_cli.debug_redaction:_decoded_compact_name",
                Args::new([world
                    .call(&match_, "group", Args::new([text("key")]))
                    .await?]),
            )
            .await?,
        )
        .await?
        {
            return world.call(&match_, "group", Args::new([Val::Int(0)])).await;
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("sep")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("key")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("=***");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.debug_redaction:_redact_url_params.<locals>._encoded_sub`
fn redact_url_params_encoded_sub(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        if !contains(
            world,
            &world
                .look_up("hermes_cli.debug_redaction:_SENSITIVE_URL_PARAM_NAMES")
                .await?,
            &call(
                world,
                "hermes_cli.debug_redaction:_decoded_compact_name",
                Args::new([world
                    .call(&match_, "group", Args::new([text("key")]))
                    .await?]),
            )
            .await?,
        )
        .await?
        {
            return world.call(&match_, "group", Args::new([Val::Int(0)])).await;
        }
        let eq = world
            .call(&match_, "group", Args::new([text("eq")]))
            .await?;
        let star = if !equal(world, &eq, &text("=")).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &item(
                        world,
                        &eq,
                        &slice(world, Val::None, Val::Int(-2), Val::None).await?,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("2A");
                Val::from(shown_1)
            }
        } else {
            text("*")
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("sep")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("key")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2 += &shown(world, &eq, ' ', "").await?;
            shown_2 += &shown(
                world,
                &op(world, Op::Mul, &star, &Val::Int(3)).await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_2)
        })
    })
}

/// `hermes_cli.debug_redaction:_redact_headers_and_argv`
fn redact_headers_and_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        text_ = world
            .call(
                &world
                    .look_up("hermes_cli.debug_redaction:_QUOTED_HEADER_RE")
                    .await?,
                "sub",
                Args::new([
                    world.closure(
                        "hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>",
                        &[],
                        redact_headers_and_argv_lambda,
                        vec![Param {
                            name: "match",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                    text_.clone(),
                ]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("hermes_cli.debug_redaction:_BARE_HEADER_RE")
                    .await?,
                "sub",
                Args::new([
                    world.closure(
                        "hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>",
                        &[],
                        redact_headers_and_argv_lambda_2,
                        vec![Param {
                            name: "match",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                    text_.clone(),
                ]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("hermes_cli.debug_redaction:_HEADER_ARGV_RE")
                    .await?,
                "sub",
                Args::new([
                    world.closure(
                        "hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>",
                        &[],
                        redact_headers_and_argv_lambda_3,
                        vec![Param {
                            name: "match",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                    text_.clone(),
                ]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("hermes_cli.debug_redaction:_QUOTED_ARGV_RE")
                    .await?,
                "sub",
                Args::new([
                    world.closure(
                        "hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>",
                        &[],
                        redact_headers_and_argv_lambda_4,
                        vec![Param {
                            name: "match",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                    text_.clone(),
                ]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("hermes_cli.debug_redaction:_ARG_EQUALS_RE")
                    .await?,
                "sub",
                Args::new([
                    world.closure(
                        "hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>",
                        &[],
                        redact_headers_and_argv_lambda_5,
                        vec![Param {
                            name: "match",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                    text_.clone(),
                ]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("hermes_cli.debug_redaction:_ARG_OPERAND_RE")
                    .await?,
                "sub",
                Args::new([
                    world.closure(
                        "hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>",
                        &[],
                        redact_headers_and_argv_lambda_6,
                        vec![Param {
                            name: "match",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                    text_.clone(),
                ]),
            )
            .await?;
        text_ = world
            .call(
                &world
                    .look_up("hermes_cli.debug_redaction:_PLAIN_HEADER_ARG_RE")
                    .await?,
                "sub",
                Args::new([
                    world.closure(
                        "hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>",
                        &[],
                        redact_headers_and_argv_lambda_7,
                        vec![Param {
                            name: "match",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                    text_.clone(),
                ]),
            )
            .await?;
        world
            .call(
                &world
                    .look_up("hermes_cli.debug_redaction:_SUPPORT_BEARER_RE")
                    .await?,
                "sub",
                Args::new([
                    world.closure(
                        "hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>",
                        &[],
                        redact_headers_and_argv_lambda_8,
                        vec![Param {
                            name: "match",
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

/// `hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>`
fn redact_headers_and_argv_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("prefix")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("quote")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.debug_redaction:_REDACTED")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("quote")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>`
fn redact_headers_and_argv_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("prefix")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.debug_redaction:_REDACTED")
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>`
fn redact_headers_and_argv_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        Ok(op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &world
                            .call(&match_, "group", Args::new([text("head_quote")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("--header");
                    shown_1 += &shown(
                        world,
                        &world
                            .call(&match_, "group", Args::new([text("head_quote")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(", ");
                    shown_1 += &shown(
                        world,
                        &world
                            .call(&match_, "group", Args::new([text("name_quote")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1 += &shown(
                        world,
                        &world
                            .call(&match_, "group", Args::new([text("name")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1 += &shown(
                        world,
                        &world
                            .call(&match_, "group", Args::new([text("name_quote")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(", ");
                    Val::from(shown_1)
                },
                &if world
                    .is_true(
                        &world
                            .call(&match_, "group", Args::new([text("scheme")]))
                            .await?,
                    )
                    .await?
                {
                    {
                        let mut shown_2 = String::new();
                        shown_2 += &shown(
                            world,
                            &world
                                .call(&match_, "group", Args::new([text("scheme_quote")]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2 += &shown(
                            world,
                            &world
                                .call(&match_, "group", Args::new([text("scheme")]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2 += &shown(
                            world,
                            &world
                                .call(&match_, "group", Args::new([text("scheme_quote")]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str(", ");
                        Val::from(shown_2)
                    }
                } else {
                    text("")
                },
            )
            .await?,
            &{
                let mut shown_3 = String::new();
                shown_3 += &shown(
                    world,
                    &world
                        .call(&match_, "group", Args::new([text("value_quote")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.debug_redaction:_REDACTED")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3 += &shown(
                    world,
                    &world
                        .call(&match_, "group", Args::new([text("value_quote")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            },
        )
        .await?)
    })
}

/// `hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>`
fn redact_headers_and_argv_lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("flag_quote")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("flag")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("flag_quote")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("sep")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("value_quote")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.debug_redaction:_REDACTED")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("value_quote")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>`
fn redact_headers_and_argv_lambda_5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("flag")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("sep")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("quote")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.debug_redaction:_REDACTED")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("quote")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>`
fn redact_headers_and_argv_lambda_6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("flag")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("sep")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("quote")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.debug_redaction:_REDACTED")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("quote")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>`
fn redact_headers_and_argv_lambda_7(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("prefix")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.debug_redaction:_REDACTED")
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.debug_redaction:_redact_headers_and_argv.<locals>.<lambda>`
fn redact_headers_and_argv_lambda_8(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .call(&match_, "group", Args::new([text("prefix")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.debug_redaction:_REDACTED")
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.debug_redaction:redact_debug_support_text`
fn redact_debug_support_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let max_chars = locals.take("max_chars");
        let mut text_ = if value.is_none() {
            text("")
        } else {
            call(world, "builtins:str", Args::new([value.clone()])).await?
        };
        if !world.is_true(&text_).await? {
            return Ok(text_.clone());
        }
        let mut done_1 = block(async {
            text_ = call(
                world,
                "hermes_cli.debug_redaction:redact_sensitive_text",
                Args::new([text_.clone()])
                    .with("force", Val::Bool(true))
                    .with("redact_url_credentials", Val::Bool(true)),
            )
            .await?;
            text_ = call(
                world,
                "hermes_cli.debug_redaction:_redact_url_params",
                Args::new([text_.clone()]),
            )
            .await?;
            text_ = call(
                world,
                "hermes_cli.debug_redaction:_redact_headers_and_argv",
                Args::new([text_.clone()]),
            )
            .await?;
            text_ = call(
                world,
                "hermes_cli.debug_redaction:_redact_secret_assignments",
                Args::new([text_.clone()]),
            )
            .await?;
            text_ = world
                .call(
                    &world
                        .look_up("hermes_cli.debug_redaction:_EMAIL_ADDRESS_RE")
                        .await?,
                    "sub",
                    Args::new([text("[REDACTED_EMAIL]"), text_.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .look_up("hermes_cli.debug_redaction:REDACTION_UNAVAILABLE")
                            .await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(if !max_chars.is_none() {
            item(
                world,
                &text_,
                &slice(world, Val::None, max_chars.clone(), Val::None).await?,
            )
            .await?
        } else {
            text_.clone()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.debug_redaction:_redact_secret_assignments",
        redact_secret_assignments
    ),
    code!(
        "hermes_cli.debug_redaction:_redact_secret_assignments.<locals>._sub",
        redact_secret_assignments_sub
    ),
    code!(
        "hermes_cli.debug_redaction:_decoded_compact_name",
        decoded_compact_name
    ),
    code!(
        "hermes_cli.debug_redaction:_redact_url_params",
        redact_url_params
    ),
    code!(
        "hermes_cli.debug_redaction:_redact_url_params.<locals>._raw_sub",
        redact_url_params_raw_sub
    ),
    code!(
        "hermes_cli.debug_redaction:_redact_url_params.<locals>._encoded_sub",
        redact_url_params_encoded_sub
    ),
    code!(
        "hermes_cli.debug_redaction:_redact_headers_and_argv",
        redact_headers_and_argv
    ),
    code!(
        "hermes_cli.debug_redaction:redact_debug_support_text",
        redact_debug_support_text
    ),
];
