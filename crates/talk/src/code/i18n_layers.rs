//! `agent.i18n_layers` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.i18n_layers:_reset_facade`
fn reset_facade(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reset_language_cache = world.look_up("agent.i18n:reset_language_cache").await?;
        world
            .call(&reset_language_cache, "__call__", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `agent.i18n_layers:register_pack`
fn register_pack(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lang = locals.take("lang");
        let surface = locals.take("surface");
        let messages = locals.take("messages");
        let source = locals.take("source");
        let endonym = locals.take("endonym");
        let rtl = locals.take("rtl");
        let lang_id = call(
            world,
            "agent.i18n_layers:normalize_language_id",
            Args::new([lang.clone()]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.i18n_layers:is_language_id",
                    Args::new([lang_id.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("invalid language id ");
                        shown_1 += &shown(world, &lang, 'r', "").await?;
                        shown_1.push_str(" (expected e.g. 'pl', 'pt-br', 'zh-hant')");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !contains(
            world,
            &world.look_up("agent.i18n_layers:SURFACES").await?,
            &surface,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("unknown locale surface ");
                        shown_2 += &shown(world, &surface, 'r', "").await?;
                        shown_2.push_str(" (expected one of ");
                        shown_2 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([world
                                        .look_up("agent.i18n_layers:SURFACES")
                                        .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str(")");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let entry = call(
            world,
            "agent.i18n_layers:PackEntry",
            Args::new([
                lang_id.clone(),
                surface.clone(),
                call(world, "builtins:dict", Args::new([messages.clone()])).await?,
                source.clone(),
                {
                    let first_3 = endonym.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        Val::None
                    }
                },
                call(world, "builtins:bool", Args::new([rtl.clone()])).await?,
                call(
                    world,
                    "builtins:next",
                    Args::new([world.look_up("agent.i18n_layers:_tokens").await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let scope_4 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            world
                .call(
                    &world.look_up("agent.i18n_layers:_packs").await?,
                    "append",
                    Args::new([entry.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_4, done_5).await?;
        call(world, "agent.i18n_layers:_reset_facade", Args::default()).await?;
        world
            .call(
                &world.look_up("agent.i18n_layers:logger").await?,
                "debug",
                Args::new([
                    text("i18n pack registered: %s/%s from %s (%d keys)"),
                    lang_id.clone(),
                    surface.clone(),
                    source.clone(),
                    call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&entry, "messages").await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        Ok(entry.clone())
    })
}

/// `agent.i18n_layers:unregister_pack`
fn unregister_pack(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let scope_1 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut done_3 = block(async {
                world
                    .call(
                        &world.look_up("agent.i18n_layers:_packs").await?,
                        "remove",
                        Args::new([entry.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                }
            }
            match done_3? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        call(world, "agent.i18n_layers:_reset_facade", Args::default()).await?;
        Ok(Val::Bool(true))
    })
}

/// `agent.i18n_layers:_reset_registry_for_tests`
fn reset_registry_for_tests(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("agent.i18n_layers:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.look_up("agent.i18n_layers:_packs").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(world, "agent.i18n_layers:clear_cache", Args::default()).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.i18n_layers:_reset_facade", reset_facade),
    code!("agent.i18n_layers:register_pack", register_pack),
    code!("agent.i18n_layers:unregister_pack", unregister_pack),
    code!(
        "agent.i18n_layers:_reset_registry_for_tests",
        reset_registry_for_tests
    ),
];
