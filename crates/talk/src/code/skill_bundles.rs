//! `agent.skill_bundles` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.skill_bundles:reload_bundles`
fn reload_bundles(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let before = call(
            world,
            "agent.skill_bundles:command_snapshot",
            Args::new([world.look_up("agent.skill_bundles:_bundles_cache").await?]),
        )
        .await?;
        call(
            world,
            "agent.skill_bundles:diff_command_snapshots",
            Args::new([
                before.clone(),
                call(
                    world,
                    "agent.skill_bundles:command_snapshot",
                    Args::new([
                        call(world, "agent.skill_bundles:scan_bundles", Args::default()).await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.skill_bundles:list_bundles`
fn list_bundles(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:sorted",
            Args::new([world
                .call(
                    &call(
                        world,
                        "agent.skill_bundles:get_skill_bundles",
                        Args::default(),
                    )
                    .await?,
                    "values",
                    Args::default(),
                )
                .await?])
            .with(
                "key",
                world.closure(
                    "agent.skill_bundles:list_bundles.<locals>.<lambda>",
                    &[],
                    list_bundles_lambda,
                    vec![Param {
                        name: "b",
                        kind: "",
                        default: None,
                    }],
                    &[],
                ),
            ),
        )
        .await
    })
}

/// `agent.skill_bundles:list_bundles.<locals>.<lambda>`
fn list_bundles_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let b = locals.take("b");
        Ok(item(world, &b, &text("slug")).await?)
    })
}

/// `agent.skill_bundles:bundle_path_for`
fn bundle_path_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let slug = call(
            world,
            "agent.skill_bundles:_slugify",
            Args::new([name.clone()]),
        )
        .await?;
        if !world.is_true(&slug).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Bundle name ");
                        shown_1 += &shown(world, &name, 'r', "").await?;
                        shown_1.push_str(" normalizes to an empty slug");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        op(
            world,
            Op::Div,
            &call(world, "agent.skill_bundles:_bundles_dir", Args::default()).await?,
            &{
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &slug, ' ', "").await?;
                shown_2.push_str(".yaml");
                Val::from(shown_2)
            },
        )
        .await
    })
}

/// `agent.skill_bundles:save_bundle`
fn save_bundle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut name = locals.take("name");
        let skills = locals.take("skills");
        let description = locals.take("description");
        let instruction = locals.take("instruction");
        let overwrite = locals.take("overwrite");
        name = world
            .call(
                &{
                    let first_1 = name.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&name).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Bundle name is required")]),
                )
                .await?,
            )
            .await);
        }
        let cleaned_skills = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &skills).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let s = thing_4;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &call(world, "builtins:str", Args::new([s.clone()])).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_2.push(
                    world
                        .call(
                            &call(world, "builtins:str", Args::new([s.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                );
            }
            all_2
        });
        if !world.is_true(&cleaned_skills).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Bundle must reference at least one skill")]),
                )
                .await?,
            )
            .await);
        }
        let path = call(
            world,
            "agent.skill_bundles:bundle_path_for",
            Args::new([name.clone()]),
        )
        .await?;
        if world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?
            && !world.is_true(&overwrite).await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:FileExistsError",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("Bundle already exists at ");
                        shown_5 += &shown(world, &path, ' ', "").await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &world.get(&path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let payload = {
            let new_6 = NewDict::default();
            new_6.put(text("name"), name.clone());
            new_6.put(text("skills"), cleaned_skills.clone());
            new_6.done()
        };
        world
            .call(
                &payload,
                "update",
                Args::new([{
                    let new_7 = NewDict::default();
                    let mut each_8 = Each::of(
                        world,
                        &Val::tuple([
                            Val::tuple([text("description"), description.clone()]),
                            Val::tuple([text("instruction"), instruction.clone()]),
                        ]),
                    )
                    .await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let [part_10, part_11] = unpack(world, &thing_9).await?;
                        let k = part_10;
                        let v = part_11;
                        if !world.is_true(&v).await? {
                            continue;
                        }
                        new_7.put(k.clone(), v.clone());
                    }
                    new_7.done()
                }]),
            )
            .await?;
        call(
            world,
            "agent.skill_bundles:atomic_write_text",
            Args::new([
                path.clone(),
                world
                    .call(
                        &world.look_up("agent.skill_bundles:yaml").await?,
                        "safe_dump",
                        Args::new([payload.clone()])
                            .with("sort_keys", Val::Bool(false))
                            .with("allow_unicode", Val::Bool(true)),
                    )
                    .await?,
            ])
            .with("preserve_mode", Val::Bool(true)),
        )
        .await?;
        call(world, "agent.skill_bundles:scan_bundles", Args::default()).await?;
        Ok(path.clone())
    })
}

/// `agent.skill_bundles:delete_bundle`
fn delete_bundle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let path = call(
            world,
            "agent.skill_bundles:bundle_path_for",
            Args::new([name.clone()]),
        )
        .await?;
        if !(world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:FileNotFoundError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("No bundle at ");
                        shown_1 += &shown(world, &path, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        world.call(&path, "unlink", Args::default()).await?;
        call(world, "agent.skill_bundles:scan_bundles", Args::default()).await?;
        Ok(path.clone())
    })
}

/// `agent.skill_bundles:get_bundle`
fn get_bundle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        world
            .call(
                &call(
                    world,
                    "agent.skill_bundles:get_skill_bundles",
                    Args::default(),
                )
                .await?,
                "get",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("/");
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "agent.skill_bundles:_slugify",
                            Args::new([name.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                }]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.skill_bundles:reload_bundles", reload_bundles),
    code!("agent.skill_bundles:list_bundles", list_bundles),
    code!(
        "agent.skill_bundles:list_bundles.<locals>.<lambda>",
        list_bundles_lambda
    ),
    code!("agent.skill_bundles:bundle_path_for", bundle_path_for),
    code!("agent.skill_bundles:save_bundle", save_bundle),
    code!("agent.skill_bundles:delete_bundle", delete_bundle),
    code!("agent.skill_bundles:get_bundle", get_bundle),
];
