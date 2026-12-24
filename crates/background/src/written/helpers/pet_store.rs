//! `agent.pet.store` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.pet.store:InstalledPet.exists`
fn installed_pet_exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "spritesheet").await?,
                "is_file",
                Args::default(),
            )
            .await
    })
}

/// `agent.pet.store:InstalledPet.generated`
fn installed_pet_generated(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            equal(
                world,
                &world.get(&this, "created_by").await?,
                &text("generator"),
            )
            .await?,
        ))
    })
}

/// `agent.pet.store:_ensure_dir`
fn ensure_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        world
            .call(
                &path,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        Ok(path.clone())
    })
}

/// `agent.pet.store:pets_dir`
fn pets_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "agent.pet.store:_ensure_dir",
            Args::new([op(
                world,
                Op::Div,
                &call(world, "agent.pet.store:get_hermes_home", Args::default()).await?,
                &text("pets"),
            )
            .await?]),
        )
        .await
    })
}

/// `agent.pet.store:_thumb_path`
fn thumb_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        op(
            world,
            Op::Div,
            &call(
                world,
                "agent.pet.store:_ensure_dir",
                Args::new([op(
                    world,
                    Op::Div,
                    &call(world, "agent.pet.store:pets_dir", Args::default()).await?,
                    &text(".thumbs"),
                )
                .await?]),
            )
            .await?,
            &{
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &slug, ' ', "").await?;
                shown_1.push_str(".png");
                Val::from(shown_1)
            },
        )
        .await
    })
}

/// `agent.pet.store:_read_pet_json`
fn read_pet_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let pet_json = op(world, Op::Div, &directory, &text("pet.json")).await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                if world
                    .is_true(&world.call(&pet_json, "is_file", Args::default()).await?)
                    .await?
                {
                    call(
                        world,
                        "json:loads",
                        Args::new([world
                            .call(
                                &pet_json,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?]),
                    )
                    .await?
                } else {
                    NewDict::default().done()
                },
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.pet.store:logger").await?,
                            "debug",
                            Args::new([
                                text("unreadable pet.json in %s: %s"),
                                directory.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.pet.store:_write_pet_json`
fn write_pet_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let meta = locals.take("meta");
        world
            .call(
                &op(world, Op::Div, &directory, &text("pet.json")).await?,
                "write_text",
                Args::new([call(
                    world,
                    "json:dumps",
                    Args::new([meta.clone()]).with("indent", Val::Int(2)),
                )
                .await?])
                .with("encoding", text("utf-8")),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.pet.store:_resolve_spritesheet`
fn resolve_spritesheet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let meta = locals.take("meta");
        let declared = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world
                            .call(&meta, "get", Args::new([text("spritesheetPath"), text("")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let names = op(
            world,
            Op::Add,
            &if world.is_true(&declared).await? {
                list(vec![declared.clone()])
            } else {
                list(vec![])
            },
            &list(vec![
                text("spritesheet.webp"),
                text("spritesheet.png"),
                text("sprite.webp"),
                text("sprite.png"),
            ]),
        )
        .await?;
        Ok({
            let mut found_2 = None;
            let mut each_4 = Each::of(world, &names).await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let n = thing_5;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &op(world, Op::Div, &directory, &n).await?,
                                "is_file",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                found_2 = Some(op(world, Op::Div, &directory, &n).await?);
                break 'search_3;
            }
            match found_2 {
                Some(found_2) => found_2,
                None => op(world, Op::Div, &directory, &text("spritesheet.webp")).await?,
            }
        })
    })
}

/// `agent.pet.store:_safe_slug`
fn safe_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let segment = world
            .get(
                &call(
                    world,
                    "agent.pet.store:Path",
                    Args::new([world
                        .call(
                            &call(world, "builtins:str", Args::new([slug.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
                "name",
            )
            .await?;
        Ok(
            if contains(
                world,
                &Val::tuple([text(""), text("."), text("..")]),
                &segment,
            )
            .await?
            {
                text("")
            } else {
                segment.clone()
            },
        )
    })
}

/// `agent.pet.store:load_pet`
fn load_pet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut slug = locals.take("slug");
        let mut directory = Val::None;
        if !(world
            .is_true(&{
                slug = call(
                    world,
                    "agent.pet.store:_safe_slug",
                    Args::new([slug.clone()]),
                )
                .await?;
                slug.clone()
            })
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &{
                                directory = op(
                                    world,
                                    Op::Div,
                                    &call(world, "agent.pet.store:pets_dir", Args::default())
                                        .await?,
                                    &slug,
                                )
                                .await?;
                                directory.clone()
                            },
                            "is_dir",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let meta = call(
            world,
            "agent.pet.store:_read_pet_json",
            Args::new([directory.clone()]),
        )
        .await?;
        let [part_7, part_8, part_9] = unpack(
            world,
            &world
                .iterator(&list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &Val::tuple([
                            Val::tuple([text("displayName"), slug.clone()]),
                            Val::tuple([text("description"), text("")]),
                            Val::tuple([text("createdBy"), text("")]),
                        ]),
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let k = part_4;
                        let d = part_5;
                        all_1.push(
                            call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_6 = world
                                        .call(&meta, "get", Args::new([k.clone(), text("")]))
                                        .await?;
                                    if world.is_true(&first_6).await? {
                                        first_6
                                    } else {
                                        d.clone()
                                    }
                                }]),
                            )
                            .await?,
                        );
                    }
                    all_1
                }))
                .await?,
        )
        .await?;
        let name = part_7;
        let desc = part_8;
        let by = part_9;
        call(
            world,
            "agent.pet.store:InstalledPet",
            Args::new([
                slug.clone(),
                name.clone(),
                desc.clone(),
                directory.clone(),
                call(
                    world,
                    "agent.pet.store:_resolve_spritesheet",
                    Args::new([directory.clone(), meta.clone()]),
                )
                .await?,
                by.clone(),
            ]),
        )
        .await
    })
}

/// `agent.pet.store:_usable_pet`
fn usable_pet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let error = locals.take("error");
        let mut pet = Val::None;
        if world
            .is_true(&{
                pet = call(world, "agent.pet.store:load_pet", Args::new([slug.clone()])).await?;
                pet.clone()
            })
            .await?
            && world.is_true(&world.get(&pet, "exists").await?).await?
        {
            return Ok(pet.clone());
        }
        if world.is_true(&error).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "agent.pet.store:PetStoreError",
                    Args::new([error.clone()]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `agent.pet.store:installed_pets`
fn installed_pets(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut pet = Val::None;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([world
                        .call(
                            &call(world, "agent.pet.store:pets_dir", Args::default()).await?,
                            "iterdir",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let child = thing_3;
                if !(world
                    .is_true(&world.call(&child, "is_dir", Args::default()).await?)
                    .await?
                    && world
                        .is_true(&{
                            pet = call(
                                world,
                                "agent.pet.store:_usable_pet",
                                Args::new([world.get(&child, "name").await?]),
                            )
                            .await?;
                            pet.clone()
                        })
                        .await?)
                {
                    continue;
                }
                all_1.push(pet.clone());
            }
            all_1
        }))
    })
}

/// `agent.pet.store:resolve_active_pet`
fn resolve_active_pet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let configured_slug = locals.take("configured_slug");
        let mut pet = Val::None;
        if world.is_true(&configured_slug).await?
            && world
                .is_true(&{
                    pet = call(
                        world,
                        "agent.pet.store:_usable_pet",
                        Args::new([world
                            .call(&configured_slug, "strip", Args::default())
                            .await?]),
                    )
                    .await?;
                    pet.clone()
                })
                .await?
        {
            return Ok(pet.clone());
        }
        call(
            world,
            "builtins:next",
            Args::new([
                call(
                    world,
                    "builtins:iter",
                    Args::new([
                        call(world, "agent.pet.store:installed_pets", Args::default()).await?,
                    ]),
                )
                .await?,
                Val::None,
            ]),
        )
        .await
    })
}

/// `agent.pet.store:install_pet`
fn install_pet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut slug = locals.take("slug");
        let force = locals.take("force");
        let timeout = locals.take("timeout");
        let find_entry = world.look_up("agent.pet.manifest:find_entry").await?;
        slug = call(
            world,
            "agent.pet.store:_safe_slug",
            Args::new([slug.clone()]),
        )
        .await?;
        if !world.is_true(&slug).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "agent.pet.store:PetStoreError",
                    Args::new([text("invalid pet slug")]),
                )
                .await?,
            )
            .await);
        }
        let mut existing = Val::None;
        if !world.is_true(&force).await?
            && world
                .is_true(&{
                    existing = call(
                        world,
                        "agent.pet.store:_usable_pet",
                        Args::new([slug.clone()]),
                    )
                    .await?;
                    existing.clone()
                })
                .await?
        {
            return Ok(existing.clone());
        }
        let entry = world
            .call(
                &find_entry,
                "__call__",
                Args::new([slug.clone()]).with("timeout", timeout.clone()),
            )
            .await?;
        if entry.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "agent.pet.store:PetStoreError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("pet '");
                        shown_1 += &shown(world, &slug, ' ', "").await?;
                        shown_1.push_str("' is not in the petdex manifest");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.pet.store:_is_petdex_host",
                    Args::new([world.get(&entry, "spritesheet_url").await?]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "agent.pet.store:PetStoreError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("refusing non-petdex spritesheet host for '");
                        shown_2 += &shown(world, &slug, ' ', "").await?;
                        shown_2.push_str("'");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let directory = call(
            world,
            "agent.pet.store:_ensure_dir",
            Args::new([op(
                world,
                Op::Div,
                &call(world, "agent.pet.store:pets_dir", Args::default()).await?,
                &slug,
            )
            .await?]),
        )
        .await?;
        let sprite_ext = if world
            .is_true(
                &world
                    .call(
                        &item(
                            world,
                            &world
                                .call(
                                    &world
                                        .call(
                                            &world.get(&entry, "spritesheet_url").await?,
                                            "lower",
                                            Args::default(),
                                        )
                                        .await?,
                                    "split",
                                    Args::new([text("?")]),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                        "endswith",
                        Args::new([text(".png")]),
                    )
                    .await?,
            )
            .await?
        {
            text(".png")
        } else {
            text(".webp")
        };
        let sprite_path = op(world, Op::Div, &directory, &{
            let mut shown_3 = String::new();
            shown_3.push_str("spritesheet");
            shown_3 += &shown(world, &sprite_ext, ' ', "").await?;
            Val::from(shown_3)
        })
        .await?;
        call(
            world,
            "agent.pet.store:_download",
            Args::new([
                world.get(&entry, "spritesheet_url").await?,
                sprite_path.clone(),
            ])
            .with("timeout", timeout.clone()),
        )
        .await?;
        let mut meta = NewDict::default().done();
        if world
            .is_true(&world.get(&entry, "pet_json_url").await?)
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "agent.pet.store:_is_petdex_host",
                        Args::new([world.get(&entry, "pet_json_url").await?]),
                    )
                    .await?,
                )
                .await?
        {
            let mut done_4 = block(async {
                let mut data = Val::None;
                meta = if world
                    .is_instance(
                        &{
                            data = world
                                .call(
                                    &call(
                                        world,
                                        "agent.pet.store:_http_get",
                                        Args::new([
                                            world.get(&entry, "pet_json_url").await?,
                                            timeout.clone(),
                                        ]),
                                    )
                                    .await?,
                                    "json",
                                    Args::default(),
                                )
                                .await?;
                            data.clone()
                        },
                        &world.name("builtins:dict")?,
                    )
                    .await?
                {
                    data.clone()
                } else {
                    NewDict::default().done()
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_5.clone());
                    done_4 = block(async {
                        world
                            .call(
                                &world.look_up("agent.pet.store:logger").await?,
                                "debug",
                                Args::new([
                                    text("pet.json fetch failed for %s: %s"),
                                    slug.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        meta = {
            let first_7 = meta.clone();
            if world.is_true(&first_7).await? {
                first_7
            } else {
                {
                    let new_6 = NewDict::default();
                    new_6.put(text("id"), slug.clone());
                    new_6.put(
                        text("displayName"),
                        world.get(&entry, "display_name").await?,
                    );
                    new_6.put(text("description"), text(""));
                    new_6.done()
                }
            }
        };
        put_item(
            world,
            &meta,
            &text("spritesheetPath"),
            world.get(&sprite_path, "name").await?,
        )
        .await?;
        world
            .call(&meta, "setdefault", Args::new([text("id"), slug.clone()]))
            .await?;
        world
            .call(
                &meta,
                "setdefault",
                Args::new([
                    text("displayName"),
                    world.get(&entry, "display_name").await?,
                ]),
            )
            .await?;
        call(
            world,
            "agent.pet.store:_write_pet_json",
            Args::new([directory.clone(), meta.clone()]),
        )
        .await?;
        let pet = call(
            world,
            "agent.pet.store:_usable_pet",
            Args::new([slug.clone(), {
                let mut shown_8 = String::new();
                shown_8.push_str("install of '");
                shown_8 += &shown(world, &slug, ' ', "").await?;
                shown_8.push_str("' did not produce a spritesheet");
                Val::from(shown_8)
            }]),
        )
        .await?;
        if !!pet.is_none() {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        Ok(pet.clone())
    })
}

/// `agent.pet.store:slugify`
fn slugify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok({
            let first_1 = world
                .call(
                    &call(
                        world,
                        "re:sub",
                        Args::new([
                            text("[^a-z0-9]+"),
                            text("-"),
                            world
                                .call(
                                    &world
                                        .call(
                                            &{
                                                let first_2 = name.clone();
                                                if world.is_true(&first_2).await? {
                                                    first_2
                                                } else {
                                                    text("")
                                                }
                                            },
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                    "strip",
                    Args::new([text("-")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("pet")
            }
        })
    })
}

/// `agent.pet.store:unique_slug`
fn unique_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let base = call(world, "agent.pet.store:slugify", Args::new([name.clone()])).await?;
        let candidates = world
            .iterator(&list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(world, "itertools:count", Args::new([Val::Int(1)])).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let i = thing_3;
                    all_1.push(if equal(world, &i, &Val::Int(1)).await? {
                        base.clone()
                    } else {
                        {
                            let mut shown_4 = String::new();
                            shown_4 += &shown(world, &base, ' ', "").await?;
                            shown_4.push_str("-");
                            shown_4 += &shown(world, &i, ' ', "").await?;
                            Val::from(shown_4)
                        }
                    });
                }
                all_1
            }))
            .await?;
        Ok({
            let mut found_5 = None;
            let mut each_7 = Each::of(world, &candidates).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let slug = thing_8;
                if !(!(world
                    .is_true(
                        &world
                            .call(
                                &op(
                                    world,
                                    Op::Div,
                                    &call(world, "agent.pet.store:pets_dir", Args::default())
                                        .await?,
                                    &slug,
                                )
                                .await?,
                                "exists",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                found_5 = Some(slug.clone());
                break 'search_6;
            }
            match found_5 {
                Some(found_5) => found_5,
                None => return Err(Error::with_args("builtins:StopIteration", Vec::new())),
            }
        })
    })
}

/// `agent.pet.store:export_pet`
fn export_pet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let root = call(world, "agent.pet.store:pets_dir", Args::default()).await?;
        let directory = op(
            world,
            Op::Div,
            &root,
            &world.call(&slug, "strip", Args::default()).await?,
        )
        .await?;
        if (!equal(
            world,
            &world
                .get(
                    &world.call(&directory, "resolve", Args::default()).await?,
                    "parent",
                )
                .await?,
            &world.call(&root, "resolve", Args::default()).await?,
        )
        .await?)
            || !(world
                .is_true(&world.call(&directory, "is_dir", Args::default()).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "agent.pet.store:PetStoreError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("pet '");
                        shown_1 += &shown(world, &slug, ' ', "").await?;
                        shown_1.push_str("' is not installed");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let buf = call(world, "io:BytesIO", Args::default()).await?;
        let scope_2 = call(
            world,
            "zipfile:ZipFile",
            Args::new([
                buf.clone(),
                text("w"),
                world.look_up("zipfile:ZIP_DEFLATED").await?,
            ]),
        )
        .await?;
        let entered_4 = enter(world, &scope_2).await?;
        let done_3 = block(async {
            let archive = entered_4;
            let mut each_5 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([world.call(&directory, "iterdir", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let path = thing_6;
                if world
                    .is_true(&world.call(&path, "is_file", Args::default()).await?)
                    .await?
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&path, "name").await?,
                                    "startswith",
                                    Args::new([text(".")]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    world
                        .call(
                            &archive,
                            "write",
                            Args::new([path.clone(), {
                                let mut shown_7 = String::new();
                                shown_7 +=
                                    &shown(world, &world.get(&directory, "name").await?, ' ', "")
                                        .await?;
                                shown_7.push_str("/");
                                shown_7 += &shown(world, &world.get(&path, "name").await?, ' ', "")
                                    .await?;
                                Val::from(shown_7)
                            }]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            {
                let mut shown_8 = String::new();
                shown_8 += &shown(world, &world.get(&directory, "name").await?, ' ', "").await?;
                shown_8.push_str(".zip");
                Val::from(shown_8)
            },
            world.call(&buf, "getvalue", Args::default()).await?,
        ]))
    })
}

/// `agent.pet.store:_is_petdex_host`
fn is_petdex_host(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        let mut host = Val::None;
        let mut done_1 = block(async {
            host = world
                .call(
                    &{
                        let first_2 = world
                            .get(
                                &call(world, "agent.pet.store:urlparse", Args::new([url.clone()]))
                                    .await?,
                                "hostname",
                            )
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
                        }
                    },
                    "lower",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let first_4 = Val::Bool(equal(world, &host, &text("petdex.dev")).await?);
            if world.is_true(&first_4).await? {
                first_4
            } else {
                world
                    .call(&host, "endswith", Args::new([text(".petdex.dev")]))
                    .await?
            }
        })
    })
}

/// `agent.pet.store:thumbnail_png`
fn thumbnail_png(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut slug = locals.take("slug");
        let source_url = locals.take("source_url");
        let timeout = locals.take("timeout");
        if !(world
            .is_true(&{
                slug = world.call(&slug, "strip", Args::default()).await?;
                slug.clone()
            })
            .await?)
        {
            return Ok(Val::None);
        }
        let mut cache = Val::None;
        if world
            .is_true(
                &world
                    .call(
                        &{
                            cache = call(
                                world,
                                "agent.pet.store:_thumb_path",
                                Args::new([slug.clone()]),
                            )
                            .await?;
                            cache.clone()
                        },
                        "is_file",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                return Ok(Flow::Return(
                    world.call(&cache, "read_bytes", Args::default()).await?,
                ));
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut sheet_bytes = Val::None;
        let mut pet = Val::None;
        if world
            .is_true(&{
                pet = call(
                    world,
                    "agent.pet.store:_usable_pet",
                    Args::new([slug.clone()]),
                )
                .await?;
                pet.clone()
            })
            .await?
        {
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                sheet_bytes = world
                    .call(
                        &world.get(&pet, "spritesheet").await?,
                        "read_bytes",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut exc = Val::None;
        if sheet_bytes.is_none()
            && world.is_true(&source_url).await?
            && world
                .is_true(
                    &call(
                        world,
                        "agent.pet.store:_is_petdex_host",
                        Args::new([source_url.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            let mut done_5 = block(async {
                sheet_bytes = world
                    .get(
                        &call(
                            world,
                            "agent.pet.store:_http_get",
                            Args::new([source_url.clone(), timeout.clone()]),
                        )
                        .await?,
                        "content",
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_6.clone());
                    done_5 = block(async {
                        world
                            .call(
                                &world.look_up("agent.pet.store:logger").await?,
                                "debug",
                                Args::new([
                                    text("thumb fetch failed for %s: %s"),
                                    slug.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if !world.is_true(&sheet_bytes).await? {
            return Ok(Val::None);
        }
        let mut buf = Val::None;
        let mut done_7 = block(async {
            let image = world.look_up("PIL.Image").await?;
            let mut frame = Val::None;
            let scope_8 = world
                .call(
                    &image,
                    "open",
                    Args::new([call(world, "io:BytesIO", Args::new([sheet_bytes.clone()])).await?]),
                )
                .await?;
            let entered_10 = enter(world, &scope_8).await?;
            let done_9 = block(async {
                let im = entered_10;
                frame = world
                    .call(
                        &world
                            .call(&im, "convert", Args::new([text("RGBA")]))
                            .await?,
                        "crop",
                        Args::new([Val::tuple([
                            Val::Int(0),
                            Val::Int(0),
                            call(
                                world,
                                "builtins:min",
                                Args::new([
                                    world.look_up("agent.pet.store:_THUMB_FRAME_W").await?,
                                    world.get(&im, "width").await?,
                                ]),
                            )
                            .await?,
                            call(
                                world,
                                "builtins:min",
                                Args::new([
                                    world.look_up("agent.pet.store:_THUMB_FRAME_H").await?,
                                    world.get(&im, "height").await?,
                                ]),
                            )
                            .await?,
                        ])]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_8, done_9).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            frame = world
                .call(
                    &frame,
                    "resize",
                    Args::new([
                        Val::tuple([
                            world.look_up("agent.pet.store:_THUMB_W").await?,
                            call(
                                world,
                                "builtins:round",
                                Args::new([op(
                                    world,
                                    Op::Div,
                                    &op(
                                        world,
                                        Op::Mul,
                                        &world.look_up("agent.pet.store:_THUMB_W").await?,
                                        &world.look_up("agent.pet.store:_THUMB_FRAME_H").await?,
                                    )
                                    .await?,
                                    &world.look_up("agent.pet.store:_THUMB_FRAME_W").await?,
                                )
                                .await?]),
                            )
                            .await?,
                        ]),
                        world.get(&image, "NEAREST").await?,
                    ]),
                )
                .await?;
            buf = call(world, "io:BytesIO", Args::default()).await?;
            world
                .call(
                    &frame,
                    "save",
                    Args::new([buf.clone()]).with("format", text("PNG")),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_7 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_11.clone());
                done_7 = block(async {
                    world
                        .call(
                            &world.look_up("agent.pet.store:logger").await?,
                            "debug",
                            Args::new([
                                text("thumb crop failed for %s: %s"),
                                slug.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_12 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_12).await?;
        let done_13 = block(async {
            world
                .call(
                    &cache,
                    "write_bytes",
                    Args::new([world.call(&buf, "getvalue", Args::default()).await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_12, done_13).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.call(&buf, "getvalue", Args::default()).await
    })
}

/// `agent.pet.store:remove_pet`
fn remove_pet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut slug = locals.take("slug");
        slug = call(
            world,
            "agent.pet.store:_safe_slug",
            Args::new([slug.clone()]),
        )
        .await?;
        if !world.is_true(&slug).await? {
            return Ok(Val::Bool(false));
        }
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &call(
                        world,
                        "agent.pet.store:_thumb_path",
                        Args::new([slug.clone()]),
                    )
                    .await?,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut directory = Val::None;
        if !(world
            .is_true(
                &world
                    .call(
                        &{
                            directory = op(
                                world,
                                Op::Div,
                                &call(world, "agent.pet.store:pets_dir", Args::default()).await?,
                                &slug,
                            )
                            .await?;
                            directory.clone()
                        },
                        "is_dir",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "shutil:rmtree",
            Args::new([directory.clone()]).with("ignore_errors", Val::Bool(true)),
        )
        .await?;
        Ok(Val::Bool(
            !(world
                .is_true(&world.call(&directory, "exists", Args::default()).await?)
                .await?),
        ))
    })
}

/// `agent.pet.store:rename_pet`
fn rename_pet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut slug = locals.take("slug");
        let mut display_name = locals.take("display_name");
        slug = call(
            world,
            "agent.pet.store:_safe_slug",
            Args::new([slug.clone()]),
        )
        .await?;
        display_name = world
            .call(
                &{
                    let first_1 = display_name.clone();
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
        let mut directory = op(
            world,
            Op::Div,
            &call(world, "agent.pet.store:pets_dir", Args::default()).await?,
            &slug,
        )
        .await?;
        if !world.is_true(&slug).await?
            || !world.is_true(&display_name).await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &op(world, Op::Div, &directory, &text("pet.json")).await?,
                            "is_file",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let mut meta = call(
            world,
            "agent.pet.store:_read_pet_json",
            Args::new([directory.clone()]),
        )
        .await?;
        meta = if world
            .is_instance(&meta, &world.name("builtins:dict")?)
            .await?
        {
            meta.clone()
        } else {
            NewDict::default().done()
        };
        put_item(world, &meta, &text("displayName"), display_name.clone()).await?;
        let mut new_slug = slug.clone();
        let desired = call(
            world,
            "agent.pet.store:slugify",
            Args::new([display_name.clone()]),
        )
        .await?;
        if world.is_true(&desired).await?
            && (!equal(world, &desired, &slug).await?)
            && !(world
                .is_true(
                    &world
                        .call(
                            &op(
                                world,
                                Op::Div,
                                &call(world, "agent.pet.store:pets_dir", Args::default()).await?,
                                &desired,
                            )
                            .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            let scope_2 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                world
                    .call(
                        &directory,
                        "rename",
                        Args::new([op(
                            world,
                            Op::Div,
                            &call(world, "agent.pet.store:pets_dir", Args::default()).await?,
                            &desired,
                        )
                        .await?]),
                    )
                    .await?;
                let scope_4 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_4).await?;
                let done_5 = block(async {
                    world
                        .call(
                            &call(
                                world,
                                "agent.pet.store:_thumb_path",
                                Args::new([slug.clone()]),
                            )
                            .await?,
                            "rename",
                            Args::new([call(
                                world,
                                "agent.pet.store:_thumb_path",
                                Args::new([desired.clone()]),
                            )
                            .await?]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_4, done_5).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                directory = op(
                    world,
                    Op::Div,
                    &call(world, "agent.pet.store:pets_dir", Args::default()).await?,
                    &desired,
                )
                .await?;
                let value_6 = desired.clone();
                new_slug = value_6.clone();
                put_item(world, &meta, &text("id"), value_6.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut done_7 = block(async {
            call(
                world,
                "agent.pet.store:_write_pet_json",
                Args::new([directory.clone(), meta.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                done_7 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(new_slug.clone())
    })
}

/// `agent.pet.store:_http_get`
fn http_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        let timeout = locals.take("timeout");
        let create_ssrf_safe_client = world
            .look_up("utils.url_safety:create_ssrf_safe_client")
            .await?;
        let is_safe_url = world.look_up("utils.url_safety:is_safe_url").await?;
        if !(world
            .is_true(
                &world
                    .call(&is_safe_url, "__call__", Args::new([url.clone()]))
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
                        shown_1.push_str("Pet store URL failed the SSRF safety check: ");
                        shown_1 += &shown(world, &url, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut resp = Val::None;
        let scope_2 = world
            .call(
                &create_ssrf_safe_client,
                "__call__",
                Args::default()
                    .with("timeout", timeout.clone())
                    .with("follow_redirects", Val::Bool(true)),
            )
            .await?;
        let entered_4 = enter(world, &scope_2).await?;
        let done_3 = block(async {
            let client = entered_4;
            resp = world
                .call(
                    &client,
                    "get",
                    Args::new([url.clone()]).with(
                        "headers",
                        world.look_up("agent.pet.store:_HTTP_HEADERS").await?,
                    ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(&resp, "raise_for_status", Args::default())
            .await?;
        Ok(resp.clone())
    })
}

/// `agent.pet.store:_download`
fn download(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        let dest = locals.take("dest");
        let timeout = locals.take("timeout");
        let _httpx = world.look_up("httpx").await?;
        let mut done_1 = block(async {
            let create_ssrf_safe_client = world
                .look_up("utils.url_safety:create_ssrf_safe_client")
                .await?;
            let is_safe_url = world.look_up("utils.url_safety:is_safe_url").await?;
            if !(world
                .is_true(
                    &world
                        .call(&is_safe_url, "__call__", Args::new([url.clone()]))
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
                            let mut shown_2 = String::new();
                            shown_2.push_str("Pet store URL failed the SSRF safety check: ");
                            shown_2 += &shown(world, &url, ' ', "").await?;
                            Val::from(shown_2)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let scope_3 = world
                .call(
                    &create_ssrf_safe_client,
                    "__call__",
                    Args::default()
                        .with("timeout", timeout.clone())
                        .with("follow_redirects", Val::Bool(true)),
                )
                .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let client = entered_5;
                let scope_6 = world
                    .call(
                        &client,
                        "stream",
                        Args::new([text("GET"), url.clone()]).with(
                            "headers",
                            world.look_up("agent.pet.store:_HTTP_HEADERS").await?,
                        ),
                    )
                    .await?;
                let entered_8 = enter(world, &scope_6).await?;
                let done_7 = block(async {
                    let resp = entered_8;
                    world
                        .call(&resp, "raise_for_status", Args::default())
                        .await?;
                    let tmp = world
                        .call(
                            &dest,
                            "with_suffix",
                            Args::new([op(
                                world,
                                Op::Add,
                                &world.get(&dest, "suffix").await?,
                                &text(".part"),
                            )
                            .await?]),
                        )
                        .await?;
                    let scope_9 = world.call(&tmp, "open", Args::new([text("wb")])).await?;
                    let entered_11 = enter(world, &scope_9).await?;
                    let done_10 = block(async {
                        let fh = entered_11;
                        let mut each_12 = Each::of(
                            world,
                            &world.call(&resp, "iter_bytes", Args::default()).await?,
                        )
                        .await?;
                        while let Some(thing_13) = each_12.next(world).await? {
                            let chunk = thing_13;
                            world.call(&fh, "write", Args::new([chunk.clone()])).await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_9, done_10).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    world
                        .call(&tmp, "replace", Args::new([dest.clone()]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_6, done_7).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_1 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_14.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "agent.pet.store:PetStoreError",
                            Args::new([{
                                let mut shown_15 = String::new();
                                shown_15.push_str("download failed for ");
                                shown_15 += &shown(world, &url, ' ', "").await?;
                                shown_15.push_str(": ");
                                shown_15 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_15)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.pet.store:InstalledPet.exists", installed_pet_exists),
    code!(
        "agent.pet.store:InstalledPet.generated",
        installed_pet_generated
    ),
    code!("agent.pet.store:_ensure_dir", ensure_dir),
    code!("agent.pet.store:pets_dir", pets_dir),
    code!("agent.pet.store:_thumb_path", thumb_path),
    code!("agent.pet.store:_read_pet_json", read_pet_json),
    code!("agent.pet.store:_write_pet_json", write_pet_json),
    code!("agent.pet.store:_resolve_spritesheet", resolve_spritesheet),
    code!("agent.pet.store:_safe_slug", safe_slug),
    code!("agent.pet.store:load_pet", load_pet),
    code!("agent.pet.store:_usable_pet", usable_pet),
    code!("agent.pet.store:installed_pets", installed_pets),
    code!("agent.pet.store:resolve_active_pet", resolve_active_pet),
    code!("agent.pet.store:install_pet", install_pet),
    code!("agent.pet.store:slugify", slugify),
    code!("agent.pet.store:unique_slug", unique_slug),
    code!("agent.pet.store:export_pet", export_pet),
    code!("agent.pet.store:_is_petdex_host", is_petdex_host),
    code!("agent.pet.store:thumbnail_png", thumbnail_png),
    code!("agent.pet.store:remove_pet", remove_pet),
    code!("agent.pet.store:rename_pet", rename_pet),
    code!("agent.pet.store:_http_get", http_get),
    code!("agent.pet.store:_download", download),
];
