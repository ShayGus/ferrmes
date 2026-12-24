//! `_colorize` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `_colorize:ThemeSection.__post_init__`
fn theme_section_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name_to_value = NewDict::default().done();
        let mut each_1 = Each::of(world, &world.get(&this, "__dataclass_fields__").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let color_name = thing_2;
            put_item(
                world,
                &name_to_value,
                &color_name,
                call(
                    world,
                    "builtins:getattr",
                    Args::new([this.clone(), color_name.clone()]),
                )
                .await?,
            )
            .await?;
        }
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([world.class_value("_colorize:ThemeSection"), this.clone()]),
                )
                .await?,
                "__setattr__",
                Args::new([
                    text("_name_to_value"),
                    world.get(&name_to_value, "__getitem__").await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `_colorize:ThemeSection.copy_with`
fn theme_section_copy_with(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kwargs = locals.take("kwargs");
        let color_state = NewDict::default().done();
        let mut each_1 = Each::of(world, &world.get(&this, "__dataclass_fields__").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let color_name = thing_2;
            put_item(
                world,
                &color_state,
                &color_name,
                call(
                    world,
                    "builtins:getattr",
                    Args::new([this.clone(), color_name.clone()]),
                )
                .await?,
            )
            .await?;
        }
        world
            .call(&color_state, "update", Args::new([kwargs.clone()]))
            .await?;
        world
            .call(
                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                "__call__",
                Args::default().all_named(&color_state, world).await?,
            )
            .await
    })
}

/// `_colorize:ThemeSection.no_colors`
fn theme_section_no_colors(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let color_state = NewDict::default().done();
        let mut each_1 = Each::of(world, &world.get(&cls, "__dataclass_fields__").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let color_name = thing_2;
            put_item(world, &color_state, &color_name, text("")).await?;
        }
        world
            .call(
                &cls,
                "__call__",
                Args::default().all_named(&color_state, world).await?,
            )
            .await
    })
}

/// `_colorize:ThemeSection.__getitem__`
fn theme_section_getitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        world
            .call(&this, "_name_to_value", Args::new([key.clone()]))
            .await
    })
}

/// `_colorize:ThemeSection.__len__`
fn theme_section_len(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "__dataclass_fields__").await?]),
        )
        .await
    })
}

/// `_colorize:ThemeSection.__iter__`
fn theme_section_iter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:iter",
            Args::new([world.get(&this, "__dataclass_fields__").await?]),
        )
        .await
    })
}

/// `_colorize:Theme.copy_with`
fn theme_copy_with(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let argparse = locals.take("argparse");
        let syntax = locals.take("syntax");
        let traceback = locals.take("traceback");
        let unittest = locals.take("unittest");
        world
            .call(
                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                "__call__",
                Args::default()
                    .with("argparse", {
                        let first_1 = argparse.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            world.get(&this, "argparse").await?
                        }
                    })
                    .with("syntax", {
                        let first_2 = syntax.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            world.get(&this, "syntax").await?
                        }
                    })
                    .with("traceback", {
                        let first_3 = traceback.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            world.get(&this, "traceback").await?
                        }
                    })
                    .with("unittest", {
                        let first_4 = unittest.clone();
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            world.get(&this, "unittest").await?
                        }
                    }),
            )
            .await
    })
}

/// `_colorize:Theme.no_colors`
fn theme_no_colors(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with(
                        "argparse",
                        world
                            .call(
                                &world.look_up("_colorize:Argparse").await?,
                                "no_colors",
                                Args::default(),
                            )
                            .await?,
                    )
                    .with(
                        "syntax",
                        world
                            .call(
                                &world.look_up("_colorize:Syntax").await?,
                                "no_colors",
                                Args::default(),
                            )
                            .await?,
                    )
                    .with(
                        "traceback",
                        world
                            .call(
                                &world.look_up("_colorize:Traceback").await?,
                                "no_colors",
                                Args::default(),
                            )
                            .await?,
                    )
                    .with(
                        "unittest",
                        world
                            .call(
                                &world.look_up("_colorize:Unittest").await?,
                                "no_colors",
                                Args::default(),
                            )
                            .await?,
                    ),
            )
            .await
    })
}

/// `_colorize:get_colors`
fn get_colors(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let colorize = locals.take("colorize");
        let file = locals.take("file");
        if world.is_true(&colorize).await?
            || world
                .is_true(
                    &call(
                        world,
                        "_colorize:can_colorize",
                        Args::default().with("file", file.clone()),
                    )
                    .await?,
                )
                .await?
        {
            return call(world, "_colorize:ANSIColors", Args::default()).await;
        } else {
            return world.look_up("_colorize:NoColors").await;
        }
    })
}

/// `_colorize:decolor`
fn decolor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        let mut each_1 = Each::of(world, &world.look_up("_colorize:ColorCodes").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let code_ = thing_2;
            text_ = world
                .call(&text_, "replace", Args::new([code_.clone(), text("")]))
                .await?;
        }
        Ok(text_.clone())
    })
}

/// `_colorize:can_colorize`
fn can_colorize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut file = locals.take("file");
        let safe_getenv = world.closure(
            "_colorize:can_colorize.<locals>._safe_getenv",
            &[],
            can_colorize_safe_getenv,
            vec![
                Param {
                    name: "k",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "fallback",
                    kind: "",
                    default: Some(Val::None),
                },
            ],
            &[],
        );
        if file.is_none() {
            file = world.look_up("sys:stdout").await?;
        }
        if !(world
            .is_true(&world.look_up("sys:flags.ignore_environment").await?)
            .await?)
        {
            if equal(
                world,
                &world
                    .call(&safe_getenv, "__call__", Args::new([text("PYTHON_COLORS")]))
                    .await?,
                &text("0"),
            )
            .await?
            {
                return Ok(Val::Bool(false));
            }
            if equal(
                world,
                &world
                    .call(&safe_getenv, "__call__", Args::new([text("PYTHON_COLORS")]))
                    .await?,
                &text("1"),
            )
            .await?
            {
                return Ok(Val::Bool(true));
            }
        }
        if world
            .is_true(
                &world
                    .call(&safe_getenv, "__call__", Args::new([text("NO_COLOR")]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(&world.look_up("_colorize:COLORIZE").await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(&safe_getenv, "__call__", Args::new([text("FORCE_COLOR")]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if equal(
            world,
            &world
                .call(&safe_getenv, "__call__", Args::new([text("TERM")]))
                .await?,
            &text("dumb"),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([file.clone(), text("fileno")]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let mut done_1 = block(async {
                let nt = world.look_up("nt").await?;
                if !(world
                    .is_true(
                        &world
                            .call(&nt, "_supports_virtual_terminal", Args::default())
                            .await?,
                    )
                    .await?)
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &Val::tuple([
                        world.name("builtins:ImportError")?,
                        world.name("builtins:AttributeError")?,
                    ]),
                )
                .await?
                {
                    done_1 = block(async {
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        let mut done_3 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "os:isatty",
                    Args::new([world.call(&file, "fileno", Args::default()).await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return({
                        let first_5 = call(
                            world,
                            "builtins:hasattr",
                            Args::new([file.clone(), text("isatty")]),
                        )
                        .await?;
                        if world.is_true(&first_5).await? {
                            world.call(&file, "isatty", Args::default()).await?
                        } else {
                            first_5
                        }
                    }));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `_colorize:can_colorize.<locals>._safe_getenv`
fn can_colorize_safe_getenv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let k = locals.take("k");
        let fallback = locals.take("fallback");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "os:environ.get",
                    Args::new([k.clone(), fallback.clone()]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(fallback.clone()));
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

/// `_colorize:get_theme`
fn get_theme(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tty_file = locals.take("tty_file");
        let force_color = locals.take("force_color");
        let force_no_color = locals.take("force_no_color");
        if world.is_true(&force_color).await?
            || (!world.is_true(&force_no_color).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "_colorize:can_colorize",
                            Args::default().with("file", tty_file.clone()),
                        )
                        .await?,
                    )
                    .await?)
        {
            return world.look_up("_colorize:_theme").await;
        }
        world.look_up("_colorize:theme_no_color").await
    })
}

/// `_colorize:set_theme`
fn set_theme(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.take("t");
        if !(world
            .is_instance(&t, &world.look_up("_colorize:Theme").await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Expected Theme object, found ");
                        shown_1 += &shown(world, &t, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        put_global(world, "_colorize", "_theme", t.clone()).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "_colorize:ThemeSection.__post_init__",
        theme_section_post_init
    ),
    code!("_colorize:ThemeSection.copy_with", theme_section_copy_with),
    code!("_colorize:ThemeSection.no_colors", theme_section_no_colors),
    code!("_colorize:ThemeSection.__getitem__", theme_section_getitem),
    code!("_colorize:ThemeSection.__len__", theme_section_len),
    code!("_colorize:ThemeSection.__iter__", theme_section_iter),
    code!("_colorize:Theme.copy_with", theme_copy_with),
    code!("_colorize:Theme.no_colors", theme_no_colors),
    code!("_colorize:get_colors", get_colors),
    code!("_colorize:decolor", decolor),
    code!("_colorize:can_colorize", can_colorize),
    code!(
        "_colorize:can_colorize.<locals>._safe_getenv",
        can_colorize_safe_getenv
    ),
    code!("_colorize:get_theme", get_theme),
    code!("_colorize:set_theme", set_theme),
];
