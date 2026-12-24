//! `hermes_platform.declaration` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_platform.declaration:AppSpec.for_os`
fn app_spec_for_os(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let os_family = locals.take("os_family");
        world
            .call(
                &world.get(&this, "per_os").await?,
                "get",
                Args::new([os_family.clone()]),
            )
            .await
    })
}

/// `hermes_platform.declaration:Declaration.requires_app`
fn declaration_requires_app(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "requires.app").await
    })
}

/// `hermes_platform.declaration:Declaration.min_version`
fn declaration_min_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "requires.min_version").await
    })
}

/// `hermes_platform.declaration:Declaration.required_gpu`
fn declaration_required_gpu(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "requires.gpu").await
    })
}

/// `hermes_platform.declaration:Declaration.app_for`
fn declaration_app_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let os_family = locals.take("os_family");
        Ok(if world.is_true(&world.get(&this, "app").await?).await? {
            world
                .call(
                    &world.get(&this, "app").await?,
                    "for_os",
                    Args::new([os_family.clone()]),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_platform.declaration:gpu_label`
fn gpu_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gpu = locals.take("gpu");
        world
            .call(
                &world
                    .look_up("hermes_platform.declaration:GPU_LABELS")
                    .await?,
                "get",
                Args::new([
                    {
                        let first_1 = gpu.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    },
                    text("a supported GPU"),
                ]),
            )
            .await
    })
}

/// `hermes_platform.declaration:_require_mapping`
fn require_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let where_ = locals.take("where");
        let key = locals.take("key");
        let raw = locals.take("raw");
        if !(world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &where_, ' ', "").await?;
                        shown_1.push_str(": '");
                        shown_1 += &shown(world, &key, ' ', "").await?;
                        shown_1.push_str("' must be a mapping");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(raw.clone())
    })
}

/// `hermes_platform.declaration:location_is_rooted`
fn location_is_rooted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let location = locals.take("location");
        let osf = locals.take("osf");
        if (contains(
            world,
            &world
                .call(
                    &world
                        .call(&location, "replace", Args::new([text("\\"), text("/")]))
                        .await?,
                    "split",
                    Args::new([text("/")]),
                )
                .await?,
            &text(".."),
        )
        .await?)
            || (contains(world, &location, &text("://")).await?)
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(
                        &location,
                        "startswith",
                        Args::new([Val::tuple([text("~"), text("%"), text("$")])]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if equal(world, &osf, &text("win32")).await? {
            return call(
                world,
                "builtins:bool",
                Args::new([call(
                    world,
                    "re:match",
                    Args::new([text("^[A-Za-z]:[\\\\/]"), location.clone()]),
                )
                .await?]),
            )
            .await;
        }
        world
            .call(&location, "startswith", Args::new([text("/")]))
            .await
    })
}

/// `hermes_platform.declaration:_is_relative_name`
fn is_relative_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let allow_dirs = locals.take("allow_dirs");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&value, "strip", Args::default()).await?)
                .await?)
            || (contains(world, &value, &text("://")).await?)
        {
            return Ok(Val::Bool(false));
        }
        let parts = world
            .call(
                &world
                    .call(
                        &world.call(&value, "strip", Args::default()).await?,
                        "replace",
                        Args::new([text("\\"), text("/")]),
                    )
                    .await?,
                "split",
                Args::new([text("/")]),
            )
            .await?;
        Ok({
            let first_4 = Val::Bool(!contains(world, &parts, &text("..")).await?);
            if world.is_true(&first_4).await? {
                {
                    let first_3 = Val::Bool(!contains(world, &parts, &text("")).await?);
                    if world.is_true(&first_3).await? {
                        {
                            let first_1 = {
                                let first_2 = allow_dirs.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    Val::Bool(
                                        equal(
                                            world,
                                            &call(
                                                world,
                                                "builtins:len",
                                                Args::new([parts.clone()]),
                                            )
                                            .await?,
                                            &Val::Int(1),
                                        )
                                        .await?,
                                    )
                                }
                            };
                            if world.is_true(&first_1).await? {
                                Val::Bool(
                                    !contains(
                                        world,
                                        &item(world, &parts, &Val::Int(0)).await?,
                                        &text(":"),
                                    )
                                    .await?,
                                )
                            } else {
                                first_1
                            }
                        }
                    } else {
                        first_3
                    }
                }
            } else {
                first_4
            }
        })
    })
}

/// `hermes_platform.declaration:_parse_location`
fn parse_location(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let where_ = locals.take("where");
        let osf = locals.take("osf");
        let presence = locals.take("presence");
        let label = locals.take("label");
        let raw = locals.take("raw");
        if world
            .is_instance(&raw, &world.name("builtins:str")?)
            .await?
        {
            let path = world.call(&raw, "strip", Args::default()).await?;
            if !world.is_true(&path).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_platform.declaration:DeclarationError",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1 += &shown(world, &where_, ' ', "").await?;
                            shown_1.push_str(": ");
                            shown_1 += &shown(world, &label, ' ', "").await?;
                            shown_1.push_str(" is required");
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
                        "hermes_platform.declaration:location_is_rooted",
                        Args::new([path.clone(), osf.clone()]),
                    )
                    .await?,
                )
                .await?)
                || (contains(world, &path, &text("**")).await?)
            {
                return Err(raised(world, &call(world, "hermes_platform.declaration:DeclarationError", Args::new([{ let mut shown_2 = String::new();
shown_2 += &shown(world, &where_, ' ', "").await?;
shown_2.push_str(": ");
shown_2 += &shown(world, &label, ' ', "").await?;
shown_2.push_str(" must be absolute or start with ~ / %VAR% / $VAR, without '..', '**' or a URL scheme");
Val::from(shown_2) }])).await?).await);
            }
            return call(
                world,
                "hermes_platform.declaration:AppLocation",
                Args::new([text("path"), path.clone()]),
            )
            .await;
        }
        if !(world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?)
            || !(world
                .is_instance(
                    &world.call(&raw, "get", Args::new([text("kind")])).await?,
                    &world.name("builtins:str")?,
                )
                .await?)
            || (!contains(
                world,
                &world
                    .look_up("hermes_platform.declaration:LOCATION_KINDS")
                    .await?,
                &item(world, &raw, &text("kind")).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3 += &shown(world, &where_, ' ', "").await?;
                        shown_3.push_str(": ");
                        shown_3 += &shown(world, &label, ' ', "").await?;
                        shown_3.push_str(" must be a path or a mapping with kind one of ");
                        shown_3 += &shown(
                            world,
                            &call(
                                world,
                                "builtins:sorted",
                                Args::new([world
                                    .look_up("hermes_platform.declaration:LOCATION_KINDS")
                                    .await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let kind = item(world, &raw, &text("kind")).await?;
        let spec = item(
            world,
            &world
                .look_up("hermes_platform.declaration:LOCATION_KINDS")
                .await?,
            &kind,
        )
        .await?;
        if world.is_true(&world.get(&spec, "only_on").await?).await?
            && (!equal(world, &world.get(&spec, "only_on").await?, &osf).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4 += &shown(world, &where_, ' ', "").await?;
                        shown_4.push_str(": ");
                        shown_4 += &shown(world, &label, ' ', "").await?;
                        shown_4.push_str(" kind ");
                        shown_4 += &shown(world, &kind, 'r', "").await?;
                        shown_4.push_str(" is only valid under app.");
                        shown_4 +=
                            &shown(world, &world.get(&spec, "only_on").await?, ' ', "").await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !equal(world, &world.get(&spec, "yields").await?, &presence).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5 += &shown(world, &where_, ' ', "").await?;
                        shown_5.push_str(": ");
                        shown_5 += &shown(world, &label, ' ', "").await?;
                        shown_5.push_str(" kind ");
                        shown_5 += &shown(world, &kind, 'r', "").await?;
                        shown_5.push_str(" needs app.");
                        shown_5 += &shown(world, &osf, ' ', "").await?;
                        shown_5.push_str(".presence ");
                        shown_5 +=
                            &shown(world, &world.get(&spec, "yields").await?, ' ', "").await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let value = world
            .call(&raw, "get", Args::new([world.get(&spec, "key").await?]))
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_platform.declaration:_is_relative_name",
                    Args::new([value.clone()]).with("allow_dirs", Val::Bool(false)),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6 += &shown(world, &where_, ' ', "").await?;
                        shown_6.push_str(": ");
                        shown_6 += &shown(world, &label, ' ', "").await?;
                        shown_6.push_str(".");
                        shown_6 += &shown(world, &world.get(&spec, "key").await?, ' ', "").await?;
                        shown_6.push_str(" must be a bare name");
                        Val::from(shown_6)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let file = world
            .call(&raw, "get", Args::new([text("file"), text("")]))
            .await?;
        if world
            .is_true(&world.get(&spec, "needs_file").await?)
            .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_platform.declaration:_is_relative_name",
                        Args::new([file.clone()]).with("allow_dirs", Val::Bool(true)),
                    )
                    .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7 += &shown(world, &where_, ' ', "").await?;
                        shown_7.push_str(": ");
                        shown_7 += &shown(world, &label, ' ', "").await?;
                        shown_7.push_str(".file must be a relative path inside the install folder");
                        Val::from(shown_7)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "hermes_platform.declaration:AppLocation",
            Args::new([
                kind.clone(),
                world.call(&value, "strip", Args::default()).await?,
                world
                    .call(
                        &call(world, "builtins:str", Args::new([file.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_platform.declaration:_parse_app_os`
fn parse_app_os(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let where_ = locals.take("where");
        let name = locals.take("name");
        let osf = locals.take("osf");
        let raw = locals.take("raw");
        call(
            world,
            "hermes_platform.declaration:_require_mapping",
            Args::new([
                where_.clone(),
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("app.");
                    shown_1 += &shown(world, &osf, ' ', "").await?;
                    Val::from(shown_1)
                },
                raw.clone(),
            ]),
        )
        .await?;
        let presence = world
            .call(&raw, "get", Args::new([text("presence")]))
            .await?;
        if !contains(
            world,
            &world
                .look_up("hermes_platform.declaration:_APP_PRESENCE")
                .await?,
            &presence,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(world, &where_, ' ', "").await?;
                        shown_2.push_str(": app.");
                        shown_2 += &shown(world, &osf, ' ', "").await?;
                        shown_2.push_str(".presence must be one of ");
                        shown_2 += &shown(
                            world,
                            &world
                                .look_up("hermes_platform.declaration:_APP_PRESENCE")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let location = world
            .call(&raw, "get", Args::new([text("location")]))
            .await?;
        let mut locations = Val::None;
        if world
            .is_instance(&location, &world.name("builtins:list")?)
            .await?
        {
            if !world.is_true(&location).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_platform.declaration:DeclarationError",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3 += &shown(world, &where_, ' ', "").await?;
                            shown_3.push_str(": app.");
                            shown_3 += &shown(world, &osf, ' ', "").await?;
                            shown_3.push_str(".location is required");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            locations = call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(
                        world,
                        &call(world, "builtins:enumerate", Args::new([location.clone()])).await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let [part_7, part_8] = unpack(world, &thing_6).await?;
                        let i = part_7;
                        let item_ = part_8;
                        all_4.push(
                            call(
                                world,
                                "hermes_platform.declaration:_parse_location",
                                Args::new([
                                    where_.clone(),
                                    osf.clone(),
                                    presence.clone(),
                                    {
                                        let mut shown_9 = String::new();
                                        shown_9.push_str("app.");
                                        shown_9 += &shown(world, &osf, ' ', "").await?;
                                        shown_9.push_str(".location[");
                                        shown_9 += &shown(world, &i, ' ', "").await?;
                                        shown_9.push_str("]");
                                        Val::from(shown_9)
                                    },
                                    item_.clone(),
                                ]),
                            )
                            .await?,
                        );
                    }
                    all_4
                })]),
            )
            .await?;
        } else if world
            .is_instance(&location, &world.name("builtins:str")?)
            .await?
        {
            locations = Val::tuple([call(
                world,
                "hermes_platform.declaration:_parse_location",
                Args::new([
                    where_.clone(),
                    osf.clone(),
                    presence.clone(),
                    {
                        let mut shown_10 = String::new();
                        shown_10.push_str("app.");
                        shown_10 += &shown(world, &osf, ' ', "").await?;
                        shown_10.push_str(".location");
                        Val::from(shown_10)
                    },
                    location.clone(),
                ]),
            )
            .await?]);
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11 += &shown(world, &where_, ' ', "").await?;
                        shown_11.push_str(": app.");
                        shown_11 += &shown(world, &osf, ' ', "").await?;
                        shown_11.push_str(".location is required");
                        Val::from(shown_11)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let version = {
            let first_13 = world
                .call(&raw, "get", Args::new([text("version")]))
                .await?;
            if world.is_true(&first_13).await? {
                first_13
            } else {
                {
                    let new_12 = NewDict::default();
                    new_12.put(text("kind"), text("none"));
                    new_12.done()
                }
            }
        };
        call(
            world,
            "hermes_platform.declaration:_require_mapping",
            Args::new([
                where_.clone(),
                {
                    let mut shown_14 = String::new();
                    shown_14.push_str("app.");
                    shown_14 += &shown(world, &osf, ' ', "").await?;
                    shown_14.push_str(".version");
                    Val::from(shown_14)
                },
                version.clone(),
            ]),
        )
        .await?;
        let vkind = world
            .call(&version, "get", Args::new([text("kind"), text("none")]))
            .await?;
        if !contains(
            world,
            &world
                .look_up("hermes_platform.declaration:_APP_VERSION_KINDS")
                .await?,
            &vkind,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_15 = String::new();
                        shown_15 += &shown(world, &where_, ' ', "").await?;
                        shown_15.push_str(": app.");
                        shown_15 += &shown(world, &osf, ' ', "").await?;
                        shown_15.push_str(".version.kind must be one of ");
                        shown_15 += &shown(
                            world,
                            &call(
                                world,
                                "builtins:sorted",
                                Args::new([world
                                    .look_up("hermes_platform.declaration:_APP_VERSION_KINDS")
                                    .await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_15)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let only_on = item(
            world,
            &world
                .look_up("hermes_platform.declaration:_APP_VERSION_KINDS")
                .await?,
            &vkind,
        )
        .await?;
        if world.is_true(&only_on).await? && (!equal(world, &only_on, &osf).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_16 = String::new();
                        shown_16 += &shown(world, &where_, ' ', "").await?;
                        shown_16.push_str(": app.");
                        shown_16 += &shown(world, &osf, ' ', "").await?;
                        shown_16.push_str(".version.kind ");
                        shown_16 += &shown(world, &vkind, 'r', "").await?;
                        shown_16.push_str(" is only valid under app.");
                        shown_16 += &shown(world, &only_on, ' ', "").await?;
                        Val::from(shown_16)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let varg = call(
            world,
            "builtins:str",
            Args::new([{
                let first_17 = world
                    .call(&version, "get", Args::new([text("display_name_prefix")]))
                    .await?;
                if world.is_true(&first_17).await? {
                    first_17
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if (equal(world, &vkind, &text("uninstall_registry")).await?)
            && !world.is_true(&varg).await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_18 = String::new();
                        shown_18 += &shown(world, &where_, ' ', "").await?;
                        shown_18.push_str(": app.");
                        shown_18 += &shown(world, &osf, ' ', "").await?;
                        shown_18.push_str(
                            ".version.display_name_prefix is required for uninstall_registry",
                        );
                        Val::from(shown_18)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let liveness = {
            let first_20 = world
                .call(&raw, "get", Args::new([text("liveness")]))
                .await?;
            if world.is_true(&first_20).await? {
                first_20
            } else {
                {
                    let new_19 = NewDict::default();
                    new_19.put(text("kind"), text("none"));
                    new_19.done()
                }
            }
        };
        call(
            world,
            "hermes_platform.declaration:_require_mapping",
            Args::new([
                where_.clone(),
                {
                    let mut shown_21 = String::new();
                    shown_21.push_str("app.");
                    shown_21 += &shown(world, &osf, ' ', "").await?;
                    shown_21.push_str(".liveness");
                    Val::from(shown_21)
                },
                liveness.clone(),
            ]),
        )
        .await?;
        let lkind = world
            .call(&liveness, "get", Args::new([text("kind"), text("none")]))
            .await?;
        if !contains(
            world,
            &world
                .look_up("hermes_platform.declaration:_APP_LIVENESS_KINDS")
                .await?,
            &lkind,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_22 = String::new();
                        shown_22 += &shown(world, &where_, ' ', "").await?;
                        shown_22.push_str(": app.");
                        shown_22 += &shown(world, &osf, ' ', "").await?;
                        shown_22.push_str(".liveness.kind must be one of ");
                        shown_22 += &shown(
                            world,
                            &world
                                .look_up("hermes_platform.declaration:_APP_LIVENESS_KINDS")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_22)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let lpath = call(
            world,
            "builtins:str",
            Args::new([{
                let first_23 = world
                    .call(&liveness, "get", Args::new([text("path")]))
                    .await?;
                if world.is_true(&first_23).await? {
                    first_23
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if equal(world, &lkind, &text("server_json")).await? {
            if !world.is_true(&lpath).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_platform.declaration:DeclarationError",
                        Args::new([{
                            let mut shown_24 = String::new();
                            shown_24 += &shown(world, &where_, ' ', "").await?;
                            shown_24.push_str(": app.");
                            shown_24 += &shown(world, &osf, ' ', "").await?;
                            shown_24.push_str(".liveness.path is required for server_json");
                            Val::from(shown_24)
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
                        "hermes_platform.declaration:location_is_rooted",
                        Args::new([
                            world.call(&lpath, "strip", Args::default()).await?,
                            osf.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(world, &call(world, "hermes_platform.declaration:DeclarationError", Args::new([{ let mut shown_25 = String::new();
shown_25 += &shown(world, &where_, ' ', "").await?;
shown_25.push_str(": app.");
shown_25 += &shown(world, &osf, ' ', "").await?;
shown_25.push_str(".liveness.path must be absolute or start with ~ / %VAR% / $VAR, without '..' or a URL scheme");
Val::from(shown_25) }])).await?).await);
            }
        }
        let epath = call(
            world,
            "builtins:str",
            Args::new([{
                let first_26 = world
                    .call(&liveness, "get", Args::new([text("endpoint_path")]))
                    .await?;
                if world.is_true(&first_26).await? {
                    first_26
                } else {
                    text("/mcp")
                }
            }]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_platform.declaration:ENDPOINT_PATH_RE")
                            .await?,
                        "fullmatch",
                        Args::new([epath.clone()]),
                    )
                    .await?,
            )
            .await?)
            || (contains(
                world,
                &world.call(&epath, "split", Args::new([text("/")])).await?,
                &text(".."),
            )
            .await?)
        {
            return Err(raised(world, &call(world, "hermes_platform.declaration:DeclarationError", Args::new([{ let mut shown_27 = String::new();
shown_27 += &shown(world, &where_, ' ', "").await?;
shown_27.push_str(": app.");
shown_27 += &shown(world, &osf, ' ', "").await?;
shown_27.push_str(".liveness.endpoint_path must be a plain path starting with '/' (no userinfo, query, scheme, or whitespace)");
Val::from(shown_27) }])).await?).await);
        }
        let mut each_28 = Each::of(
            world,
            &Val::tuple([text("pid_key"), text("url_key"), text("token_key")]),
        )
        .await?;
        while let Some(thing_29) = each_28.next(world).await? {
            let key_name = thing_29;
            let key_val = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_30 = world
                        .call(&liveness, "get", Args::new([key_name.clone()]))
                        .await?;
                    if world.is_true(&first_30).await? {
                        first_30
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            if world.is_true(&key_val).await?
                && !(world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("hermes_platform.declaration:KEY_NAME_RE")
                                    .await?,
                                "fullmatch",
                                Args::new([key_val.clone()]),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_platform.declaration:DeclarationError",
                        Args::new([{
                            let mut shown_31 = String::new();
                            shown_31 += &shown(world, &where_, ' ', "").await?;
                            shown_31.push_str(": app.");
                            shown_31 += &shown(world, &osf, ' ', "").await?;
                            shown_31.push_str(".liveness.");
                            shown_31 += &shown(world, &key_name, ' ', "").await?;
                            shown_31.push_str(" must be a simple key name");
                            Val::from(shown_31)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        call(
            world,
            "hermes_platform.declaration:AppDef",
            Args::default()
                .with("app_id", name.clone())
                .with("os_family", osf.clone())
                .with("presence", presence.clone())
                .with("locations", locations.clone())
                .with("version_kind", vkind.clone())
                .with("version_arg", varg.clone())
                .with("liveness_kind", lkind.clone())
                .with(
                    "liveness_path",
                    world.call(&lpath, "strip", Args::default()).await?,
                )
                .with(
                    "liveness_pid_key",
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_32 = world
                                .call(&liveness, "get", Args::new([text("pid_key")]))
                                .await?;
                            if world.is_true(&first_32).await? {
                                first_32
                            } else {
                                text("pid")
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "liveness_url_key",
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_33 = world
                                .call(&liveness, "get", Args::new([text("url_key")]))
                                .await?;
                            if world.is_true(&first_33).await? {
                                first_33
                            } else {
                                text("http")
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "liveness_token_key",
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_34 = world
                                .call(&liveness, "get", Args::new([text("token_key")]))
                                .await?;
                            if world.is_true(&first_34).await? {
                                first_34
                            } else {
                                text("token")
                            }
                        }]),
                    )
                    .await?,
                )
                .with("endpoint_path", epath.clone()),
        )
        .await
    })
}

/// `hermes_platform.declaration:parse_app`
fn parse_app(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let name = locals.take("name");
        let where_ = locals.take("where");
        if raw.is_none() {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_platform.declaration:_require_mapping",
            Args::new([where_.clone(), text("app"), raw.clone()]),
        )
        .await?;
        let unknown = op(
            world,
            Op::Sub,
            &call(world, "builtins:set", Args::new([raw.clone()])).await?,
            &call(
                world,
                "builtins:set",
                Args::new([world
                    .look_up("hermes_platform.declaration:_APP_OS_FAMILIES")
                    .await?]),
            )
            .await?,
        )
        .await?;
        if world.is_true(&unknown).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &where_, ' ', "").await?;
                        shown_1.push_str(": app has unknown OS keys ");
                        shown_1 += &shown(
                            world,
                            &call(world, "builtins:sorted", Args::new([unknown.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str("; use ");
                        shown_1 += &shown(
                            world,
                            &world
                                .look_up("hermes_platform.declaration:_APP_OS_FAMILIES")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !world.is_true(&raw).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(world, &where_, ' ', "").await?;
                        shown_2.push_str(": app needs at least one OS block");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "hermes_platform.declaration:AppSpec",
            Args::default().with("per_os", {
                let new_3 = NewDict::default();
                let mut each_4 = Each::of(world, &raw).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let osf = thing_5;
                    new_3.put(
                        osf.clone(),
                        call(
                            world,
                            "hermes_platform.declaration:_parse_app_os",
                            Args::new([
                                where_.clone(),
                                name.clone(),
                                osf.clone(),
                                item(world, &raw, &osf).await?,
                            ]),
                        )
                        .await?,
                    );
                }
                new_3.done()
            }),
        )
        .await
    })
}

/// `hermes_platform.declaration:parse_requires`
fn parse_requires(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let app = locals.take("app");
        let where_ = locals.take("where");
        if raw.is_none() {
            return call(
                world,
                "hermes_platform.declaration:RequiresSpec",
                Args::default(),
            )
            .await;
        }
        call(
            world,
            "hermes_platform.declaration:_require_mapping",
            Args::new([where_.clone(), text("requires"), raw.clone()]),
        )
        .await?;
        let unknown = op(
            world,
            Op::Sub,
            &call(world, "builtins:set", Args::new([raw.clone()])).await?,
            &set(world, vec![text("app"), text("min_version"), text("gpu")]).await?,
        )
        .await?;
        if world.is_true(&unknown).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &where_, ' ', "").await?;
                        shown_1.push_str(": requires has unknown keys ");
                        shown_1 += &shown(
                            world,
                            &call(world, "builtins:sorted", Args::new([unknown.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let gpu = world.call(&raw, "get", Args::new([text("gpu")])).await?;
        if !gpu.is_none()
            && (!(world
                .is_instance(&gpu, &world.name("builtins:str")?)
                .await?)
                || (!contains(
                    world,
                    &world
                        .look_up("hermes_platform.declaration:GPU_LABELS")
                        .await?,
                    &gpu,
                )
                .await?))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(world, &where_, ' ', "").await?;
                        shown_2.push_str(": requires.gpu must be one of ");
                        shown_2 += &shown(
                            world,
                            &call(
                                world,
                                "builtins:sorted",
                                Args::new([world
                                    .look_up("hermes_platform.declaration:GPU_LABELS")
                                    .await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let needs_app = world
            .call(&raw, "get", Args::new([text("app"), Val::Bool(false)]))
            .await?;
        if !(world
            .is_instance(&needs_app, &world.name("builtins:bool")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3 += &shown(world, &where_, ' ', "").await?;
                        shown_3.push_str(": requires.app must be a boolean");
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&needs_app).await? && app.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_platform.declaration:DeclarationError",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4 += &shown(world, &where_, ' ', "").await?;
                        shown_4.push_str(
                            ": requires.app is true but the declaration has no 'app' block",
                        );
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let min_version = world
            .call(&raw, "get", Args::new([text("min_version")]))
            .await?;
        if !min_version.is_none() {
            if !(world
                .is_instance(&min_version, &world.name("builtins:str")?)
                .await?)
                || !(world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("hermes_platform.declaration:_VERSION_RE")
                                    .await?,
                                "fullmatch",
                                Args::new([min_version.clone()]),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_platform.declaration:DeclarationError",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5 += &shown(world, &where_, ' ', "").await?;
                            shown_5
                                .push_str(": requires.min_version must be a dotted numeric string");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if !world.is_true(&needs_app).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_platform.declaration:DeclarationError",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6 += &shown(world, &where_, ' ', "").await?;
                            shown_6.push_str(": requires.min_version needs requires.app: true");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if !!app.is_none() {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            let unversioned = list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:sorted",
                        Args::new([world.get(&app, "per_os").await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let osf = thing_9;
                    if !((equal(
                        world,
                        &world
                            .get(
                                &item(world, &world.get(&app, "per_os").await?, &osf).await?,
                                "version_kind",
                            )
                            .await?,
                        &text("none"),
                    )
                    .await?)
                        && ((!equal(world, &osf, &text("linux")).await?)
                            || (equal(
                                world,
                                &call(
                                    world,
                                    "builtins:len",
                                    Args::new([world.get(&app, "per_os").await?]),
                                )
                                .await?,
                                &Val::Int(1),
                            )
                            .await?)))
                    {
                        continue;
                    }
                    all_7.push(osf.clone());
                }
                all_7
            });
            if world.is_true(&unversioned).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_platform.declaration:DeclarationError",
                        Args::new([{
                            let mut shown_10 = String::new();
                            shown_10 += &shown(world, &where_, ' ', "").await?;
                            shown_10.push_str(
                                ": requires.min_version needs a version source under app.",
                            );
                            shown_10 += &shown(
                                world,
                                &item(world, &unversioned, &Val::Int(0)).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_10.push_str(" (kind is none)");
                            Val::from(shown_10)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        call(
            world,
            "hermes_platform.declaration:RequiresSpec",
            Args::default()
                .with("app", needs_app.clone())
                .with("min_version", min_version.clone())
                .with("gpu", gpu.clone()),
        )
        .await
    })
}

/// `hermes_platform.declaration:parse_declaration`
fn parse_declaration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let raw_app = locals.take("raw_app");
        let raw_requires = locals.take("raw_requires");
        let where_ = locals.take("where");
        let app = call(
            world,
            "hermes_platform.declaration:parse_app",
            Args::new([raw_app.clone()])
                .with("name", name.clone())
                .with("where", where_.clone()),
        )
        .await?;
        call(
            world,
            "hermes_platform.declaration:Declaration",
            Args::default()
                .with("name", name.clone())
                .with("app", app.clone())
                .with(
                    "requires",
                    call(
                        world,
                        "hermes_platform.declaration:parse_requires",
                        Args::new([raw_requires.clone(), app.clone()])
                            .with("where", where_.clone()),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `hermes_platform.declaration:_changed`
fn changed(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !world
            .look_up("hermes_platform.declaration:on_change")
            .await?
            .is_none()
        {
            call(
                world,
                "hermes_platform.declaration:on_change",
                Args::default(),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_platform.declaration:register`
fn register(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let server_name = locals.take("server_name");
        let decl = locals.take("decl");
        let scope_1 = world
            .look_up("hermes_platform.declaration:_REGISTRY_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let new_3 = decl.clone();
            put_item(
                world,
                &world
                    .look_up("hermes_platform.declaration:_REGISTRY")
                    .await?,
                &server_name,
                new_3,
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
        call(
            world,
            "hermes_platform.declaration:_changed",
            Args::default(),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_platform.declaration:unregister`
fn unregister(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let server_name = locals.take("server_name");
        let scope_1 = world
            .look_up("hermes_platform.declaration:_REGISTRY_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_platform.declaration:_REGISTRY")
                        .await?,
                    "pop",
                    Args::new([server_name.clone(), Val::None]),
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
        call(
            world,
            "hermes_platform.declaration:_changed",
            Args::default(),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_platform.declaration:lookup`
fn lookup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let server_name = locals.take("server_name");
        let scope_1 = world
            .look_up("hermes_platform.declaration:_REGISTRY_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("hermes_platform.declaration:_REGISTRY")
                            .await?,
                        "get",
                        Args::new([server_name.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_platform.declaration:clear`
fn clear(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world
            .look_up("hermes_platform.declaration:_REGISTRY_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_platform.declaration:_REGISTRY")
                        .await?,
                    "clear",
                    Args::default(),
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
        call(
            world,
            "hermes_platform.declaration:_changed",
            Args::default(),
        )
        .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_platform.declaration:AppSpec.for_os",
        app_spec_for_os
    ),
    code!(
        "hermes_platform.declaration:Declaration.requires_app",
        declaration_requires_app
    ),
    code!(
        "hermes_platform.declaration:Declaration.min_version",
        declaration_min_version
    ),
    code!(
        "hermes_platform.declaration:Declaration.required_gpu",
        declaration_required_gpu
    ),
    code!(
        "hermes_platform.declaration:Declaration.app_for",
        declaration_app_for
    ),
    code!("hermes_platform.declaration:gpu_label", gpu_label),
    code!(
        "hermes_platform.declaration:_require_mapping",
        require_mapping
    ),
    code!(
        "hermes_platform.declaration:location_is_rooted",
        location_is_rooted
    ),
    code!(
        "hermes_platform.declaration:_is_relative_name",
        is_relative_name
    ),
    code!(
        "hermes_platform.declaration:_parse_location",
        parse_location
    ),
    code!("hermes_platform.declaration:_parse_app_os", parse_app_os),
    code!("hermes_platform.declaration:parse_app", parse_app),
    code!("hermes_platform.declaration:parse_requires", parse_requires),
    code!(
        "hermes_platform.declaration:parse_declaration",
        parse_declaration
    ),
    code!("hermes_platform.declaration:_changed", changed),
    code!("hermes_platform.declaration:register", register),
    code!("hermes_platform.declaration:unregister", unregister),
    code!("hermes_platform.declaration:lookup", lookup),
    code!("hermes_platform.declaration:clear", clear),
];
