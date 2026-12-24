//! `plugins.platforms.whatsapp_cloud.setup_wizard` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_rules_validator`
fn rules_validator(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.shared("label");
        let rules = locals.shared("rules");
        let validate = world.closure(
            "plugins.platforms.whatsapp_cloud.setup_wizard:_rules_validator.<locals>.validate",
            &[],
            rules_validator_validate,
            vec![Param {
                name: "value",
                kind: "",
                default: None,
            }],
            &[("label", &label), ("rules", &rules)],
        );
        Ok(validate.clone())
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_rules_validator.<locals>.validate`
fn rules_validator_validate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let label = locals.shared("label");
        let rules = locals.shared("rules");
        if !world.is_true(&value).await? {
            return Ok(Val::tuple([Val::Bool(false), {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &label.get(), ' ', "").await?;
                shown_1.push_str(" is required");
                Val::from(shown_1)
            }]));
        }
        let s = world.call(&value, "strip", Args::default()).await?;
        let mut each_2 = Each::of(world, &rules.get()).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let fails = part_4;
            let reason = part_5;
            if world
                .is_true(
                    &world
                        .call(&fails, "__call__", Args::new([s.clone()]))
                        .await?,
                )
                .await?
            {
                return Ok(Val::tuple([
                    Val::Bool(false),
                    if world
                        .is_true(
                            &call(world, "builtins:callable", Args::new([reason.clone()])).await?,
                        )
                        .await?
                    {
                        world
                            .call(&reason, "__call__", Args::new([s.clone()]))
                            .await?
                    } else {
                        reason.clone()
                    },
                ]));
            }
        }
        Ok(Val::tuple([Val::Bool(true), Val::None]))
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_numeric_id_validator`
fn numeric_id_validator(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        let lo = locals.shared("lo");
        let hi = locals.shared("hi");
        let expected = locals.take("expected");
        call(world, "plugins.platforms.whatsapp_cloud.setup_wizard:_rules_validator", Args::new([label.clone(), Val::tuple([Val::tuple([world.closure("plugins.platforms.whatsapp_cloud.setup_wizard:_numeric_id_validator.<locals>.<lambda>", &[], numeric_id_validator_lambda, vec![Param { name: "s", kind: "", default: None }], &[]), { let mut shown_1 = String::new();
shown_1 += &shown(world, &label, ' ', "").await?;
shown_1.push_str(" must be numeric");
Val::from(shown_1) }]), Val::tuple([world.closure("plugins.platforms.whatsapp_cloud.setup_wizard:_numeric_id_validator.<locals>.<lambda>", &[], numeric_id_validator_lambda_2, vec![Param { name: "s", kind: "", default: None }], &[("hi", &hi), ("lo", &lo)]), { let mut shown_2 = String::new();
shown_2 += &shown(world, &label, ' ', "").await?;
shown_2.push_str(" looks wrong (expected ");
shown_2 += &shown(world, &expected, ' ', "").await?;
shown_2.push_str(")");
Val::from(shown_2) }])])])).await
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_numeric_id_validator.<locals>.<lambda>`
fn numeric_id_validator_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(
            !(world
                .is_true(&world.call(&s, "isdigit", Args::default()).await?)
                .await?),
        ))
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_numeric_id_validator.<locals>.<lambda>`
fn numeric_id_validator_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        let hi = locals.shared("hi");
        let lo = locals.shared("lo");
        Ok(Val::Bool(
            (ordered(
                world,
                &call(world, "builtins:len", Args::new([s.clone()])).await?,
                &lo.get(),
                std::cmp::Ordering::is_lt,
            )
            .await?)
                || (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([s.clone()])).await?,
                    &hi.get(),
                    std::cmp::Ordering::is_gt,
                )
                .await?),
        ))
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:45`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(
            !(world
                .is_true(&world.call(&s, "isdigit", Args::default()).await?)
                .await?),
        ))
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:46`
fn lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool('compare: {
            let side_3 = Val::Int(10);
            let side_1 = call(world, "builtins:len", Args::new([s.clone()])).await?;
            if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_2 = Val::Int(12);
            if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }))
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:51`
fn lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(
            ordered(
                world,
                &call(world, "builtins:len", Args::new([s.clone()])).await?,
                &Val::Int(13),
                std::cmp::Ordering::is_lt,
            )
            .await?,
        ))
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:52`
fn lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(
            ordered(
                world,
                &call(world, "builtins:len", Args::new([s.clone()])).await?,
                &Val::Int(20),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:58`
fn lambda_5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "re:fullmatch",
                        Args::new([
                            text("[0-9a-f]+"),
                            world.call(&s, "lower", Args::default()).await?,
                        ]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:62`
fn lambda_6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(
            !equal(
                world,
                &call(world, "builtins:len", Args::new([s.clone()])).await?,
                &Val::Int(32),
            )
            .await?,
        ))
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:62:2`
fn lambda_7(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("App Secret should be exactly 32 hex characters (got ");
            shown_1 += &shown(
                world,
                &call(world, "builtins:len", Args::new([s.clone()])).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_not_meta_token_reason`
fn not_meta_token_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("plugins.platforms.whatsapp_cloud.setup_wizard:_FOREIGN_TOKEN_PREFIXES")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let prefixes = part_3;
            let reason = part_4;
            if world
                .is_true(
                    &world
                        .call(&s, "startswith", Args::new([prefixes.clone()]))
                        .await?,
                )
                .await?
            {
                return Ok(reason.clone());
            }
        }
        Ok(text(
            "Meta WhatsApp access tokens start with 'EAA'. Check that you're copying from the right place (API Setup → 'Generate access token', or Business Settings → System Users → 'Generate token' for a permanent one).",
        ))
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:86`
fn lambda_8(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(&s, "startswith", Args::new([text("EAA")]))
                        .await?,
                )
                .await?),
        ))
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:87`
fn lambda_9(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(
            ordered(
                world,
                &call(world, "builtins:len", Args::new([s.clone()])).await?,
                &Val::Int(100),
                std::cmp::Ordering::is_lt,
            )
            .await?,
        ))
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:87:2`
fn lambda_10(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Access token looks too short (");
            shown_1 += &shown(
                world,
                &call(world, "builtins:len", Args::new([s.clone()])).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" chars, expected 100+)");
            Val::from(shown_1)
        })
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_prompt`
fn prompt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let default = locals.take("default");
        let secret = locals.take("secret");
        let mut done_1 = block(async {
            let suffix = if world.is_true(&default).await? {
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str(" [");
                    shown_2 += &shown(world, &default, ' ', "").await?;
                    shown_2.push_str("]");
                    Val::from(shown_2)
                }
            } else {
                text("")
            };
            if world.is_true(&secret).await?
                && world
                    .is_true(&call(world, "sys:stdin.isatty", Args::default()).await?)
                    .await?
            {
                let getpass = world.look_up("getpass").await?;
                return Ok(Flow::Return(
                    world
                        .call(
                            &world
                                .call(
                                    &getpass,
                                    "getpass",
                                    Args::new([{
                                        let mut shown_3 = String::new();
                                        shown_3 += &shown(world, &message, ' ', "").await?;
                                        shown_3 += &shown(world, &suffix, ' ', "").await?;
                                        shown_3.push_str(" (input hidden): ");
                                        Val::from(shown_3)
                                    }]),
                                )
                                .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                ));
            }
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "plugins.platforms.whatsapp_cloud.setup_wizard:line_input",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4 += &shown(world, &message, ' ', "").await?;
                                shown_4 += &shown(world, &suffix, ' ', "").await?;
                                shown_4.push_str(": ");
                                Val::from(shown_4)
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:EOFError")?,
                    world.name("builtins:KeyboardInterrupt")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    call(world, "builtins:print", Args::default()).await?;
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_prompt_validated`
fn prompt_validated(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let validator = locals.take("validator");
        let current = locals.take("current");
        let help_text = locals.take("help_text");
        let secret = locals.take("secret");
        if world.is_true(&help_text).await? {
            let mut each_1 = Each::of(
                world,
                &world
                    .call(
                        &world.call(&help_text, "strip", Args::default()).await?,
                        "splitlines",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let line = thing_2;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("  ");
                        shown_3 += &shown(world, &line, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?;
            }
        }
        let mut attempts = Val::Int(0);
        loop {
            attempts = change(world, Op::Add, &attempts, &Val::Int(1)).await?;
            let value = call(
                world,
                "plugins.platforms.whatsapp_cloud.setup_wizard:_prompt",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("  → ");
                    shown_4 += &shown(world, &message, ' ', "").await?;
                    Val::from(shown_4)
                }])
                .with("default", current.clone())
                .with("secret", secret.clone()),
            )
            .await?;
            if !world.is_true(&value).await? {
                return Ok(Val::None);
            }
            let [part_5, part_6] = unpack(
                world,
                &world
                    .call(&validator, "__call__", Args::new([value.clone()]))
                    .await?,
            )
            .await?;
            let ok_ = part_5;
            let reason = part_6;
            if world.is_true(&ok_).await? {
                return world.call(&value, "strip", Args::default()).await;
            }
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_7 = String::new();
                    shown_7.push_str("    ✗ ");
                    shown_7 += &shown(world, &reason, ' ', "").await?;
                    Val::from(shown_7)
                }]),
            )
            .await?;
            if ordered(world, &attempts, &Val::Int(3), std::cmp::Ordering::is_ge).await? {
                let mut done_8 = block(async {
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "builtins:input",
                                        Args::new([text(
                                            "    Try again, or press Enter to skip: ",
                                        )]),
                                    )
                                    .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        return Ok(Flow::Return(Val::None));
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_9) = &done_8 {
                    let error_9 = error_9.clone();
                    if takes(
                        world,
                        &error_9,
                        &Val::tuple([
                            world.name("builtins:EOFError")?,
                            world.name("builtins:KeyboardInterrupt")?,
                        ]),
                    )
                    .await?
                    {
                        done_8 = block(async {
                            return Ok(Flow::Return(Val::None));
                        })
                        .await;
                    }
                }
                match done_8? {
                    Flow::Return(value) => return Ok(value),
                    Flow::Next | Flow::Break | Flow::Continue => {}
                }
                attempts = Val::Int(0);
            }
        }
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_header`
fn header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let title = locals.take("title");
        call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_lines",
            Args::new([
                op(world, Op::Mul, &text("─"), &Val::Int(50)).await?,
                title.clone(),
                op(world, Op::Mul, &text("─"), &Val::Int(50)).await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_lines`
fn lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let mut each_1 = Each::of(world, &lines).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            call(world, "builtins:print", Args::new([line.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_persist`
fn persist(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_var = locals.take("env_var");
        let value = locals.take("value");
        let current = locals.take("current");
        let saved = locals.take("saved");
        let kept = locals.take("kept");
        let save_env_value = world.look_up("hermes_cli.config:save_env_value").await?;
        if world.is_true(&value).await? {
            world
                .call(
                    &save_env_value,
                    "__call__",
                    Args::new([env_var.clone(), value.clone()]),
                )
                .await?;
            call(
                world,
                "builtins:print",
                Args::new([world
                    .call(&saved, "format", Args::default().with("v", value.clone()))
                    .await?]),
            )
            .await?;
            return Ok(value.clone());
        }
        if world.is_true(&current).await? {
            call(
                world,
                "builtins:print",
                Args::new([world
                    .call(&kept, "format", Args::default().with("v", current.clone()))
                    .await?]),
            )
            .await?;
        }
        Ok({
            let first_1 = current.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        })
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_credential_step`
fn credential_step(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let step = locals.take("step");
        let get_env_value = world.look_up("hermes_cli.config:get_env_value").await?;
        let [
            part_1,
            part_2,
            part_3,
            part_4,
            part_5,
            part_6,
            part_7,
            part_8,
            part_9,
            part_10,
            part_11,
        ] = unpack(world, &step).await?;
        let title = part_1;
        let env_var = part_2;
        let label = part_3;
        let validator = part_4;
        let secret = part_5;
        let preview = part_6;
        let saved = part_7;
        let kept = part_8;
        let missing = part_9;
        let required = part_10;
        let help_text = part_11;
        call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_header",
            Args::new([title.clone()]),
        )
        .await?;
        let current = {
            let first_12 = world
                .call(&get_env_value, "__call__", Args::new([env_var.clone()]))
                .await?;
            if world.is_true(&first_12).await? {
                first_12
            } else {
                Val::None
            }
        };
        let shown_ = if world.is_true(&preview).await? && world.is_true(&current).await? {
            op(
                world,
                Op::Add,
                &item(
                    world,
                    &current,
                    &slice(world, Val::None, preview.clone(), Val::None).await?,
                )
                .await?,
                &text("..."),
            )
            .await?
        } else {
            current.clone()
        };
        let value = call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_prompt_validated",
            Args::new([label.clone(), validator.clone()])
                .with("current", shown_.clone())
                .with("secret", secret.clone())
                .with("help_text", help_text.clone()),
        )
        .await?;
        if call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_persist",
            Args::new([
                env_var.clone(),
                value.clone(),
                current.clone(),
                saved.clone(),
                kept.clone(),
            ]),
        )
        .await?
        .is_none()
        {
            call(
                world,
                "plugins.platforms.whatsapp_cloud.setup_wizard:_lines",
                Args::default().all(&missing, world).await?,
            )
            .await?;
            if world.is_true(&required).await? {
                return Ok(Val::Bool(true));
            }
        }
        call(world, "builtins:print", Args::default()).await?;
        Ok(Val::Bool(false))
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_step_optional_ids`
fn step_optional_ids(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_env_value = world.look_up("hermes_cli.config:get_env_value").await?;
        call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_header",
            Args::new([text(
                "STEP 4 — App ID & WABA ID (optional; WABA ID binds inbound webhooks)",
            )]),
        )
        .await?;
        let ids = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("plugins.platforms.whatsapp_cloud.setup_wizard:_OPTIONAL_ID_STEPS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5, part_6] = unpack(world, &thing_2).await?;
            let label = part_3;
            let env_var = part_4;
            let validator = part_5;
            let help_text = part_6;
            let current = {
                let first_7 = world
                    .call(&get_env_value, "__call__", Args::new([env_var.clone()]))
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    Val::None
                }
            };
            let value = call(
                world,
                "plugins.platforms.whatsapp_cloud.setup_wizard:_prompt_validated",
                Args::new([label.clone(), validator.clone()])
                    .with("current", current.clone())
                    .with("help_text", help_text.clone()),
            )
            .await?;
            put_item(
                world,
                &ids,
                &env_var,
                call(
                    world,
                    "plugins.platforms.whatsapp_cloud.setup_wizard:_persist",
                    Args::new([env_var.clone(), value.clone(), current.clone()]),
                )
                .await?,
            )
            .await?;
        }
        call(world, "builtins:print", Args::default()).await?;
        Ok(ids.clone())
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_step_verify_token`
fn step_verify_token(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_env_value = world.look_up("hermes_cli.config:get_env_value").await?;
        let save_env_value = world.look_up("hermes_cli.config:save_env_value").await?;
        call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_header",
            Args::new([text("STEP 5 — Verify Token (auto-generated)")]),
        )
        .await?;
        let mut verify_token = {
            let first_1 = world
                .call(
                    &get_env_value,
                    "__call__",
                    Args::new([text("WHATSAPP_CLOUD_VERIFY_TOKEN")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        };
        let mut regen = text("y");
        if world.is_true(&verify_token).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2.push_str("  An existing verify token is already set (");
                    shown_2 += &shown(
                        world,
                        &item(
                            world,
                            &verify_token,
                            &slice(world, Val::None, Val::Int(8), Val::None).await?,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str("...).");
                    Val::from(shown_2)
                }]),
            )
            .await?;
            let mut done_3 = block(async {
                regen = world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:input",
                                    Args::new([text("  Generate a new one? [y/N]: ")]),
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
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.name("builtins:EOFError")?,
                        world.name("builtins:KeyboardInterrupt")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async {
                        regen = text("n");
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_3?;
        }
        if contains(
            world,
            &set(world, vec![text("y"), text("yes")]).await?,
            &regen,
        )
        .await?
        {
            let label = if world.is_true(&verify_token).await? {
                text("New verify token")
            } else {
                text("Generated")
            };
            verify_token = call(world, "secrets:token_urlsafe", Args::new([Val::Int(32)])).await?;
            world
                .call(
                    &save_env_value,
                    "__call__",
                    Args::new([text("WHATSAPP_CLOUD_VERIFY_TOKEN"), verify_token.clone()]),
                )
                .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("  ✓ ");
                    shown_5 += &shown(world, &label, ' ', "").await?;
                    shown_5.push_str(": ");
                    shown_5 += &shown(world, &verify_token, ' ', "").await?;
                    Val::from(shown_5)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([text("  ✓ Keeping existing verify token")]),
            )
            .await?;
        }
        call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_lines",
            Args::new([
                text(""),
                text("  → COPY THIS TOKEN NOW. You'll paste it into Meta's webhook"),
                text("    configuration dialog (next step)."),
                text(""),
            ]),
        )
        .await?;
        Ok({
            let first_6 = verify_token.clone();
            if world.is_true(&first_6).await? {
                first_6
            } else {
                text("")
            }
        })
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:_step_allowlist`
fn step_allowlist(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_env_value = world.look_up("hermes_cli.config:get_env_value").await?;
        let save_env_value = world.look_up("hermes_cli.config:save_env_value").await?;
        call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_header",
            Args::new([text("STEP 6 — Recipient Allowlist")]),
        )
        .await?;
        call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_lines",
            Args::new([
                text(""),
                text("  Who is allowed to message the bot? (Comma-separated phone"),
                text("  numbers with country code, no '+' / spaces / dashes. Use '*'"),
                text("  to allow anyone — only safe if you've also configured Meta's"),
                text("  recipient whitelist for app-development mode.)"),
                text(""),
            ]),
        )
        .await?;
        let allow_default = {
            let first_1 = world
                .call(
                    &get_env_value,
                    "__call__",
                    Args::new([text("WHATSAPP_CLOUD_ALLOWED_USERS")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        };
        let mut allowed = Val::None;
        let mut done_2 = block(async {
            allowed = {
                let first_4 = world
                    .call(
                        &call(
                            world,
                            "plugins.platforms.whatsapp_cloud.setup_wizard:line_input",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str("  → Allowed users");
                                shown_5 += &shown(
                                    world,
                                    &if world.is_true(&allow_default).await? {
                                        op(
                                            world,
                                            Op::Add,
                                            &op(world, Op::Add, &text(" ["), &allow_default)
                                                .await?,
                                            &text("]"),
                                        )
                                        .await?
                                    } else {
                                        text("")
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_5.push_str(": ");
                                Val::from(shown_5)
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    {
                        let first_3 = allow_default.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    }
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple([
                    world.name("builtins:EOFError")?,
                    world.name("builtins:KeyboardInterrupt")?,
                ]),
            )
            .await?
            {
                done_2 = block(async {
                    allowed = text("");
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_2?;
        if world.is_true(&allowed).await? {
            allowed = world
                .call(
                    &text(","),
                    "join",
                    Args::new([list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(
                            world,
                            &world
                                .call(&allowed, "split", Args::new([text(",")]))
                                .await?,
                        )
                        .await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let part = thing_9;
                            if !(world
                                .is_true(&world.call(&part, "strip", Args::default()).await?)
                                .await?)
                            {
                                continue;
                            }
                            all_7.push(
                                call(
                                    world,
                                    "re:sub",
                                    Args::new([text("[\\s\\-+]"), text(""), part.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_7
                    })]),
                )
                .await?;
            world
                .call(
                    &save_env_value,
                    "__call__",
                    Args::new([text("WHATSAPP_CLOUD_ALLOWED_USERS"), allowed.clone()]),
                )
                .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_10 = String::new();
                    shown_10.push_str("  ✓ Saved: ");
                    shown_10 += &shown(world, &allowed, ' ', "").await?;
                    Val::from(shown_10)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "plugins.platforms.whatsapp_cloud.setup_wizard:_lines",
                Args::new([
                    text("  ⚠ No allowlist — every inbound message will be denied."),
                    text("    Re-run this wizard or set WHATSAPP_CLOUD_ALLOWED_USERS manually."),
                ]),
            )
            .await?;
        }
        call(world, "builtins:print", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.whatsapp_cloud.setup_wizard:run_whatsapp_cloud_setup`
fn run_whatsapp_cloud_setup(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_lines",
            Args::new([
                text(""),
                text("☤ WhatsApp Business Cloud API Setup"),
                op(world, Op::Mul, &text("="), &Val::Int(50)).await?,
                text(""),
                text("This wizard configures Hermes to talk to WhatsApp via Meta's"),
                text("official Cloud API. It's the production-grade path:"),
                text(""),
                text("  • No QR codes, no Node.js bridge subprocess"),
                text("  • Stable connection — no account-ban risk"),
                text("  • Business account required (not personal WhatsApp)"),
                text("  • Public webhook URL required (Cloudflare Tunnel, ngrok,"),
                text("    or your own reverse proxy with TLS)"),
                text(""),
                text("If you don't have a Meta app set up yet, follow these steps"),
                text("FIRST, then come back and re-run this wizard:"),
                text(""),
                text("  1. https://developers.facebook.com/apps → Create App"),
                text("     → 'Connect with customers through WhatsApp'"),
                text("  2. App Dashboard → WhatsApp → API Setup"),
                text("  3. Click 'Generate access token' (temp 24h token is fine to"),
                text("     start; switch to a System User permanent token later)"),
                text(""),
            ]),
        )
        .await?;
        let mut done_1 = block(async {
            call(
                world,
                "builtins:input",
                Args::new([text("Press Enter to continue, or Ctrl+C to abort... ")]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:EOFError")?,
                    world.name("builtins:KeyboardInterrupt")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([text("\nSetup cancelled.")]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Int(1)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        call(world, "builtins:print", Args::default()).await?;
        if {
            let mut found_3 = false;
            let mut each_5 = Each::of(
                world,
                &world
                    .look_up("plugins.platforms.whatsapp_cloud.setup_wizard:_CREDENTIAL_STEPS")
                    .await?,
            )
            .await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let step = thing_6;
                if world
                    .is_true(
                        &call(
                            world,
                            "plugins.platforms.whatsapp_cloud.setup_wizard:_credential_step",
                            Args::new([step.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        } {
            return Ok(Val::Int(1));
        }
        let effective_waba = item(
            world,
            &call(
                world,
                "plugins.platforms.whatsapp_cloud.setup_wizard:_step_optional_ids",
                Args::default(),
            )
            .await?,
            &text("WHATSAPP_CLOUD_WABA_ID"),
        )
        .await?;
        let verify_token = call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_step_verify_token",
            Args::default(),
        )
        .await?;
        call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_step_allowlist",
            Args::default(),
        )
        .await?;
        call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_header",
            Args::new([text("SETUP COMPLETE — Next steps")]),
        )
        .await?;
        call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_lines",
            Args::new([
                text(""),
                text("  Hermes needs a public HTTPS URL to receive WhatsApp messages."),
                text("  The recommended path is Cloudflare Tunnel (free, no port"),
                text("  forwarding, no DNS setup)."),
                text(""),
                text("    1. Install cloudflared (one-time, if you don't have it):"),
                text("         Windows:  winget install Cloudflare.cloudflared"),
                text("         macOS:    brew install cloudflared"),
                text("         Linux:    https://github.com/cloudflare/cloudflared/releases"),
                text(""),
                text("       Alternatives: ngrok, or your own domain + reverse proxy"),
                text("       with TLS."),
                text(""),
                text("    2. Start the tunnel in a separate terminal:"),
                text("         cloudflared tunnel --url http://localhost:8090"),
                text("       Note the printed https://<random>.trycloudflare.com URL."),
                text(""),
                text("    3. Start the Hermes gateway in another terminal:"),
                text("         hermes gateway"),
                text(""),
                text("    4. Verify your local config is reachable. From a third"),
                text("       terminal, with the tunnel URL substituted:"),
                text(""),
                text("         curl 'https://YOUR-TUNNEL.trycloudflare.com/whatsapp/webhook?\\"),
                {
                    let mut shown_7 = String::new();
                    shown_7.push_str("               hub.mode=subscribe&hub.verify_token=");
                    shown_7 += &shown(world, &verify_token, ' ', "").await?;
                    shown_7.push_str("&\\");
                    Val::from(shown_7)
                },
                text("               hub.challenge=hello'"),
                text(""),
                text("       Expected: HTTP 200 with body 'hello'."),
                text("       Also try: curl https://YOUR-TUNNEL.trycloudflare.com/health"),
                text("       (should return JSON with verify_token_configured: true)."),
                text(""),
                text("    5. Configure Meta to point at your tunnel:"),
                text("         App Dashboard → WhatsApp → Configuration → Edit webhook"),
                text("         Callback URL: <tunnel-url>/whatsapp/webhook"),
                {
                    let mut shown_8 = String::new();
                    shown_8.push_str("         Verify Token: ");
                    shown_8 += &shown(world, &verify_token, ' ', "").await?;
                    Val::from(shown_8)
                },
                text("         → Click 'Verify and save'"),
                text("         → Then 'Manage' webhook fields → subscribe to 'messages'"),
                text(""),
                text("    6. Add your phone to Meta's recipient list:"),
                text("         App Dashboard → WhatsApp → API Setup → 'To' →"),
                text("         'Manage phone number list'"),
                text(""),
                text("    7. DM the bot's test number from your phone."),
                text(""),
            ]),
        )
        .await?;
        call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_header",
            Args::new([text("Optional: polish your bot's WhatsApp profile")]),
        )
        .await?;
        call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_lines",
            Args::new([
                text(""),
                text("  WhatsApp shows a display name and profile picture for your bot"),
                text("  in every chat header and contact list. These are set in Meta's"),
                text("  Business Manager, not via this wizard — but here's where to do"),
                text("  it once you're up and running:"),
                text(""),
                text("    • Display name + profile picture:"),
                op(
                    world,
                    Op::Add,
                    &text("        https://business.facebook.com/wa/manage/phone-numbers/"),
                    &if world.is_true(&effective_waba).await? {
                        {
                            let mut shown_9 = String::new();
                            shown_9.push_str("?waba_id=");
                            shown_9 += &shown(world, &effective_waba, ' ', "").await?;
                            Val::from(shown_9)
                        }
                    } else {
                        text("")
                    },
                )
                .await?,
            ]),
        )
        .await?;
        if !world.is_true(&effective_waba).await? {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "        (select your WhatsApp Business Account on that page)",
                )]),
            )
            .await?;
        }
        call(
            world,
            "plugins.platforms.whatsapp_cloud.setup_wizard:_lines",
            Args::new([
                text("        Display-name changes go through a ~24-48h Meta review."),
                text(""),
                text("    • About, description, website, hours, business category:"),
                text("        Same page → click your phone number → 'Edit profile'."),
                text(""),
                text("    • Verified badge (the green check):"),
                text("        Requires Meta's business verification process —"),
                text("        Business Manager → Security Center → Start Verification."),
                text(""),
                text("  Docs: https://hermes-agent.nousresearch.com/docs/user-guide/"),
                text("        messaging/whatsapp-cloud"),
                text(""),
            ]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_rules_validator",
        rules_validator
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_rules_validator.<locals>.validate",
        rules_validator_validate
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_numeric_id_validator",
        numeric_id_validator
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_numeric_id_validator.<locals>.<lambda>:37",
        numeric_id_validator_lambda
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_numeric_id_validator.<locals>.<lambda>:38",
        numeric_id_validator_lambda_2
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:45",
        lambda
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:46",
        lambda_2
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:51",
        lambda_3
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:52",
        lambda_4
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:58",
        lambda_5
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:62",
        lambda_6
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:62:2",
        lambda_7
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_not_meta_token_reason",
        not_meta_token_reason
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:86",
        lambda_8
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:87",
        lambda_9
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:<lambda>:87:2",
        lambda_10
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_prompt",
        prompt
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_prompt_validated",
        prompt_validated
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_header",
        header
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_lines",
        lines
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_persist",
        persist
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_credential_step",
        credential_step
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_step_optional_ids",
        step_optional_ids
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_step_verify_token",
        step_verify_token
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:_step_allowlist",
        step_allowlist
    ),
    code!(
        "plugins.platforms.whatsapp_cloud.setup_wizard:run_whatsapp_cloud_setup",
        run_whatsapp_cloud_setup
    ),
];
