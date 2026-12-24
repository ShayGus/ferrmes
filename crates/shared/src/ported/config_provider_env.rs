//! `hermes_cli.config_provider_env` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_provider_env:arm`
fn arm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let table = locals.take("table");
        let static_names = locals.take("static_names");
        put_global(
            world,
            "hermes_cli.config_provider_env",
            "_STATIC_NAMES",
            call(
                world,
                "builtins:frozenset",
                Args::new([static_names.clone()]),
            )
            .await?,
        )
        .await?;
        world
            .call(
                &table,
                "arm",
                Args::new([
                    world
                        .look_up("hermes_cli.config_provider_env:_provider_entries")
                        .await?,
                    world
                        .get(
                            &world
                                .look_up("hermes_cli.config_provider_env:_PROVIDER_NAMES")
                                .await?,
                            "update",
                        )
                        .await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_provider_env:_entries_for`
fn entries_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profiles = locals.take("profiles");
        let skip = locals.take("skip");
        let entries = NewDict::default().done();
        let mut var = Val::None;
        let mut is_key = Val::None;
        let mut label = Val::None;
        let mut each_1 = Each::of(world, &profiles).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let pp = thing_2;
            if !equal(world, &world.get(&pp, "auth_type").await?, &text("api_key")).await? {
                continue;
            }
            let mut each_3 = Each::of(world, &world.get(&pp, "env_vars").await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                var = thing_4;
                if (contains(world, &skip, &var).await?)
                    || (contains(world, &entries, &var).await?)
                {
                    continue;
                }
                is_key = Val::Bool(
                    !(world
                        .is_true(
                            &world
                                .call(
                                    &var,
                                    "endswith",
                                    Args::new([Val::tuple([text("_BASE_URL"), text("_URL")])]),
                                )
                                .await?,
                        )
                        .await?),
                );
                label = {
                    let first_5 = world.get(&pp, "display_name").await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        world.get(&pp, "name").await?
                    }
                };
                put_item(world, &entries, &var, {
                    let new_6 = NewDict::default();
                    new_6.put(text("description"), {
                        let mut shown_7 = String::new();
                        shown_7 += &shown(world, &label, ' ', "").await?;
                        shown_7.push_str(" ");
                        shown_7 += &shown(
                            world,
                            &if world.is_true(&is_key).await? {
                                text("API key")
                            } else {
                                text("base URL override")
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_7)
                    });
                    new_6.put(text("prompt"), {
                        let mut shown_8 = String::new();
                        shown_8 += &shown(world, &label, ' ', "").await?;
                        shown_8.push_str(" ");
                        shown_8 += &shown(
                            world,
                            &if world.is_true(&is_key).await? {
                                text("API key")
                            } else {
                                text("base URL (leave empty for default)")
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_8)
                    });
                    new_6.put(text("url"), {
                        let first_9 = world.get(&pp, "signup_url").await?;
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            Val::None
                        }
                    });
                    new_6.put(text("password"), is_key.clone());
                    new_6.put(text("category"), text("provider"));
                    new_6.put(text("advanced"), Val::Bool(true));
                    new_6.done()
                })
                .await?;
            }
        }
        Ok(entries.clone())
    })
}

/// `hermes_cli.config_provider_env:_provider_entries`
fn provider_entries(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .look_up("hermes_cli.config_provider_env:_CATALOG")
            .await?
            .is_none()
        {
            let mut profiles = Val::None;
            let mut done_1 = block(async {
                let bundled_profiles = world.look_up("providers:bundled_profiles").await?;
                profiles = world
                    .call(&bundled_profiles, "__call__", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        profiles = list(vec![]);
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            put_global(
                world,
                "hermes_cli.config_provider_env",
                "_CATALOG",
                call(
                    world,
                    "hermes_cli.config_provider_env:_entries_for",
                    Args::new([
                        profiles.clone(),
                        world
                            .look_up("hermes_cli.config_provider_env:_STATIC_NAMES")
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?;
        }
        call(
            world,
            "builtins:dict",
            Args::new([world
                .look_up("hermes_cli.config_provider_env:_CATALOG")
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.config_provider_env:sync_registered_providers`
fn sync_registered_providers(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let providers = world.look_up("providers").await?;
        let optional_env_vars = world
            .look_up("hermes_cli.config_defaults:OPTIONAL_ENV_VARS")
            .await?;
        let sources = call(
            world,
            "builtins:dict",
            Args::new([world.get(&providers, "_SOURCES").await?]),
        )
        .await?;
        let profiles = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(
                            &world.get(&providers, "_REGISTRY").await?,
                            "items",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let name = part_4;
                let p = part_5;
                if !(!equal(
                    world,
                    &world
                        .call(&sources, "get", Args::new([name.clone()]))
                        .await?,
                    &text("bundled"),
                )
                .await?)
                {
                    continue;
                }
                all_1.push(p.clone());
            }
            all_1
        });
        let entries = call(
            world,
            "hermes_cli.config_provider_env:_entries_for",
            Args::new([
                profiles.clone(),
                op(
                    world,
                    Op::Or,
                    &op(
                        world,
                        Op::Or,
                        &world
                            .look_up("hermes_cli.config_provider_env:_STATIC_NAMES")
                            .await?,
                        &world
                            .look_up("hermes_cli.config_provider_env:_PROVIDER_NAMES")
                            .await?,
                    )
                    .await?,
                    &call(
                        world,
                        "builtins:set",
                        Args::new([{
                            let first_6 = world
                                .look_up("hermes_cli.config_provider_env:_CATALOG")
                                .await?;
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                Val::tuple([])
                            }
                        }]),
                    )
                    .await?,
                )
                .await?,
            ]),
        )
        .await?;
        let mut each_7 = Each::of(
            world,
            &world.call(&entries, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let var = part_9;
            let entry = part_10;
            world
                .call(
                    &world.name("builtins:dict")?,
                    "__setitem__",
                    Args::new([optional_env_vars.clone(), var.clone(), entry.clone()]),
                )
                .await?;
        }
        world
            .call(
                &world
                    .look_up("hermes_cli.config_provider_env:_PROVIDER_NAMES")
                    .await?,
                "update",
                Args::new([entries.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.config_provider_env:arm", arm),
    code!("hermes_cli.config_provider_env:_entries_for", entries_for),
    code!(
        "hermes_cli.config_provider_env:_provider_entries",
        provider_entries
    ),
    code!(
        "hermes_cli.config_provider_env:sync_registered_providers",
        sync_registered_providers
    ),
];
