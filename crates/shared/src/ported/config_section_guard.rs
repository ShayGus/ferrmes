//! `hermes_cli.config_section_guard` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_section_guard:_guard_section_overwrite`
fn guard_section_overwrite(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        let user_config = locals.take("user_config");
        let force = locals.take("force");
        let exit_invalid = world.look_up("hermes_cli.config:_exit_invalid").await?;
        let existing = world
            .call(&user_config, "get", Args::new([key.clone()]))
            .await?;
        let kind = if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            text("mapping")
        } else {
            text("list")
        };
        if (equal(world, &key, &text("model")).await?)
            && !world.is_true(&force).await?
            && (world
                .is_instance(&value, &world.name("builtins:list")?)
                .await?
                || (world
                    .is_instance(&value, &world.name("builtins:dict")?)
                    .await?
                    && world
                        .is_instance(&existing, &world.name("builtins:dict")?)
                        .await?))
        {
            world.call(&exit_invalid, "__call__", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("✗ Cannot set 'model' to a ");
shown_1 += &shown(world, &kind, ' ', "").await?;
shown_1.push_str(" — the bare 'model' shorthand takes a model id, and a container value has no slot there.\n  Set the section's keys individually instead:\n    hermes config set model.provider <provider>\n    hermes config set model.default <model-id>\n  Or replace the whole section deliberately:\n    hermes config set --force model '{provider: <provider>, default: <model-id>}'");
Val::from(shown_1) }])).await?;
        }
        if (contains(world, &key, &text(".")).await?)
            || !(world
                .is_instance(&existing, &world.name("builtins:dict")?)
                .await?)
        {
            return Ok(key.clone());
        }
        if equal(world, &key, &text("model")).await? {
            if world.is_true(&force).await? {
                let what = if world
                    .is_instance(
                        &value,
                        &Val::tuple([world.name("builtins:dict")?, world.name("builtins:list")?]),
                    )
                    .await?
                {
                    {
                        let mut shown_2 = String::new();
                        shown_2.push_str("the given ");
                        shown_2 += &shown(world, &kind, ' ', "").await?;
                        Val::from(shown_2)
                    }
                } else {
                    text("a scalar")
                };
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("⚠ Replacing entire 'model' section with ");
                        shown_3 += &shown(world, &what, ' ', "").await?;
                        shown_3.push_str(" (discarding ");
                        shown_3 += &shown(
                            world,
                            &call(world, "builtins:len", Args::new([existing.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_3.push_str(" existing sub-key(s))");
                        Val::from(shown_3)
                    }]),
                )
                .await?;
                return Ok(key.clone());
            }
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("✓ Redirecting bare 'model' to 'model.default' (preserving ");
                    shown_4 += &shown(
                        world,
                        &call(world, "builtins:len", Args::new([existing.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_4.push_str(" existing model sub-key(s))");
                    Val::from(shown_4)
                }]),
            )
            .await?;
            return Ok(text("model.default"));
        }
        if world.is_true(&force).await? {
            return Ok(key.clone());
        }
        let sub = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &existing).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let k = thing_7;
                if !(world.is_instance(&k, &world.name("builtins:str")?).await?) {
                    continue;
                }
                all_5.push(k.clone());
            }
            all_5
        });
        let mut err = list(vec![{
            let mut shown_8 = String::new();
            shown_8.push_str("✗ Cannot set '");
            shown_8 += &shown(world, &key, ' ', "").await?;
            shown_8.push_str("' to a scalar — '");
            shown_8 += &shown(world, &key, ' ', "").await?;
            shown_8.push_str("' is a configuration section with ");
            shown_8 += &shown(
                world,
                &call(world, "builtins:len", Args::new([sub.clone()])).await?,
                ' ',
                "",
            )
            .await?;
            shown_8.push_str(" sub-key(s).");
            Val::from(shown_8)
        }]);
        if world.is_true(&sub).await? {
            world
                .call(
                    &err,
                    "append",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("  Sub-keys: ");
                        shown_9 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([item(
                                        world,
                                        &sub,
                                        &slice(world, Val::None, Val::Int(8), Val::None).await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_9)
                    }]),
                )
                .await?;
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([sub.clone()])).await?,
                &Val::Int(8),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world
                    .call(
                        &err,
                        "append",
                        Args::new([{
                            let mut shown_10 = String::new();
                            shown_10.push_str("  ... and ");
                            shown_10 += &shown(
                                world,
                                &op(
                                    world,
                                    Op::Sub,
                                    &call(world, "builtins:len", Args::new([sub.clone()])).await?,
                                    &Val::Int(8),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_10.push_str(" more");
                            Val::from(shown_10)
                        }]),
                    )
                    .await?;
            }
        }
        err = change(
            world,
            Op::Add,
            &err,
            &list(vec![
                text("  Use a dotted path to set a specific leaf key:"),
                {
                    let mut shown_11 = String::new();
                    shown_11.push_str("    hermes config set ");
                    shown_11 += &shown(world, &key, ' ', "").await?;
                    shown_11.push_str(".<sub-key> <value>");
                    Val::from(shown_11)
                },
                text("  Or use --force to replace the entire section:"),
                {
                    let mut shown_12 = String::new();
                    shown_12.push_str("    hermes config set --force ");
                    shown_12 += &shown(world, &key, ' ', "").await?;
                    shown_12.push_str(" ");
                    shown_12 += &shown(world, &value, 'r', "").await?;
                    Val::from(shown_12)
                },
            ]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([world
                .call(&text("\n"), "join", Args::new([err.clone()]))
                .await?])
            .with("file", world.look_up("sys:stderr").await?),
        )
        .await?;
        call(world, "sys:exit", Args::new([Val::Int(1)])).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "hermes_cli.config_section_guard:_guard_section_overwrite",
    guard_section_overwrite
)];
