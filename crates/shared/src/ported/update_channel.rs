//! `hermes_cli.update_channel` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.update_channel:published_canary_timestamp`
fn published_canary_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        if !(world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let match_ = {
            let first_1 = world
                .call(
                    &world
                        .look_up("hermes_cli.update_channel:_CANARY_TAG_RE")
                        .await?,
                    "fullmatch",
                    Args::new([world.call(&tag, "strip", Args::default()).await?]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &world
                            .look_up("hermes_cli.update_channel:_LEGACY_CANARY_TAG_RE")
                            .await?,
                        "fullmatch",
                        Args::new([world.call(&tag, "strip", Args::default()).await?]),
                    )
                    .await?
            }
        };
        Ok(if world.is_true(&match_).await? {
            item(world, &match_, &text("stamp")).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.update_channel:published_release_version`
fn published_release_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        let mut version = call(
            world,
            "hermes_cli.update_channel:release_version",
            Args::new([tag.clone()]),
        )
        .await?;
        if version.is_none()
            && world
                .is_instance(&tag, &world.name("builtins:str")?)
                .await?
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.update_channel:_LEGACY_CANARY_TAG_RE")
                                .await?,
                            "fullmatch",
                            Args::new([world.call(&tag, "strip", Args::default()).await?]),
                        )
                        .await?,
                )
                .await?
        {
            version = item(
                world,
                &world.call(&tag, "strip", Args::default()).await?,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?;
        }
        Ok(version.clone())
    })
}

/// `hermes_cli.update_channel:is_canary_tag`
fn is_canary_tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        if !(world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &world
                        .look_up("hermes_cli.update_channel:_CANARY_TAG_RE")
                        .await?,
                    "fullmatch",
                    Args::new([world.call(&tag, "strip", Args::default()).await?]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.update_channel:canary_timestamp`
fn canary_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        let match_ = if world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?
        {
            world
                .call(
                    &world
                        .look_up("hermes_cli.update_channel:_CANARY_TAG_RE")
                        .await?,
                    "fullmatch",
                    Args::new([world.call(&tag, "strip", Args::default()).await?]),
                )
                .await?
        } else {
            Val::None
        };
        Ok(if world.is_true(&match_).await? {
            item(world, &match_, &text("stamp")).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.update_channel:is_commit_tag`
fn is_commit_tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        if !(world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &world
                        .look_up("hermes_cli.update_channel:_COMMIT_TAG_RE")
                        .await?,
                    "fullmatch",
                    Args::new([world.call(&tag, "strip", Args::default()).await?]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.update_channel:commit_timestamp`
fn commit_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        let match_ = if world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?
        {
            world
                .call(
                    &world
                        .look_up("hermes_cli.update_channel:_COMMIT_TAG_RE")
                        .await?,
                    "fullmatch",
                    Args::new([world.call(&tag, "strip", Args::default()).await?]),
                )
                .await?
        } else {
            Val::None
        };
        Ok(if world.is_true(&match_).await? {
            item(world, &match_, &text("stamp")).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.update_channel:tag_kind`
fn tag_kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        if !(world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let value = world.call(&tag, "strip", Args::default()).await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.update_channel:STABLE_TAG_RE")
                            .await?,
                        "fullmatch",
                        Args::new([value.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(text("stable"));
        }
        let match_ = world
            .call(
                &world
                    .look_up("hermes_cli.update_channel:_KIND_TAG_RE")
                    .await?,
                "fullmatch",
                Args::new([value.clone()]),
            )
            .await?;
        Ok(if world.is_true(&match_).await? {
            item(world, &match_, &text("kind")).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.update_channel:tag_core`
fn tag_core(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        if !(world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let value = world.call(&tag, "strip", Args::default()).await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.update_channel:STABLE_TAG_RE")
                            .await?,
                        "fullmatch",
                        Args::new([value.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return item(
                world,
                &value,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await;
        }
        let match_ = world
            .call(
                &world
                    .look_up("hermes_cli.update_channel:_KIND_TAG_RE")
                    .await?,
                "fullmatch",
                Args::new([value.clone()]),
            )
            .await?;
        Ok(if world.is_true(&match_).await? {
            item(world, &match_, &text("core")).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.update_channel:release_version`
fn release_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        if !(world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let value = world.call(&tag, "strip", Args::default()).await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.update_channel:STABLE_TAG_RE")
                            .await?,
                        "fullmatch",
                        Args::new([value.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return item(
                world,
                &value,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await;
        }
        let match_ = world
            .call(
                &world
                    .look_up("hermes_cli.update_channel:_KIND_TAG_RE")
                    .await?,
                "fullmatch",
                Args::new([value.clone()]),
            )
            .await?;
        Ok(if world.is_true(&match_).await? {
            {
                let mut shown_1 = String::new();
                shown_1 +=
                    &shown(world, &item(world, &match_, &text("core")).await?, ' ', "").await?;
                shown_1.push_str("+");
                shown_1 +=
                    &shown(world, &item(world, &match_, &text("kind")).await?, ' ', "").await?;
                shown_1.push_str(".");
                shown_1 +=
                    &shown(world, &item(world, &match_, &text("stamp")).await?, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.update_channel:artifact_version`
fn artifact_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let version = locals.take("version");
        world
            .call(&version, "replace", Args::new([text("+"), text("_")]))
            .await
    })
}

/// `hermes_cli.update_channel:canary_tag_for_date`
fn canary_tag_for_date(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let version = locals.take("version");
        let date_utc = locals.take("date_utc");
        let core = world
            .call(&version, "removeprefix", Args::new([text("v")]))
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.update_channel:STABLE_TAG_RE")
                            .await?,
                        "fullmatch",
                        Args::new([op(world, Op::Add, &text("v"), &core).await?]),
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
                        shown_1.push_str("invalid stable version for canary: ");
                        shown_1 += &shown(world, &version, 'r', "").await?;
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
                    "re:fullmatch",
                    Args::new([text("20\\d{6}T\\d{6}Z"), date_utc.clone()]),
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
                        let mut shown_2 = String::new();
                        shown_2.push_str("invalid canary UTC timestamp: ");
                        shown_2 += &shown(world, &date_utc, 'r', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let mut shown_3 = String::new();
            shown_3.push_str("canary.");
            shown_3 += &shown(world, &date_utc, ' ', "").await?;
            shown_3.push_str("-v");
            shown_3 += &shown(world, &core, ' ', "").await?;
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli.update_channel:commit_tag_for_date`
fn commit_tag_for_date(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let version = locals.take("version");
        let date_utc = locals.take("date_utc");
        let core = world
            .call(&version, "removeprefix", Args::new([text("v")]))
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.update_channel:STABLE_TAG_RE")
                            .await?,
                        "fullmatch",
                        Args::new([op(world, Op::Add, &text("v"), &core).await?]),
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
                        shown_1.push_str("invalid version for a commit build: ");
                        shown_1 += &shown(world, &version, 'r', "").await?;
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
                    "re:fullmatch",
                    Args::new([text("20\\d{6}T\\d{6}Z"), date_utc.clone()]),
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
                        let mut shown_2 = String::new();
                        shown_2.push_str("invalid commit build UTC timestamp: ");
                        shown_2 += &shown(world, &date_utc, 'r', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let mut shown_3 = String::new();
            shown_3.push_str("commit.");
            shown_3 += &shown(world, &date_utc, ' ', "").await?;
            shown_3.push_str("-v");
            shown_3 += &shown(world, &core, ' ', "").await?;
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli.update_channel:install_id`
fn install_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut project_root = locals.take("project_root");
        if project_root.is_none() {
            project_root = call(
                world,
                "hermes_cli.update_channel:install_root",
                Args::default(),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.update_channel:install_key",
            Args::new([call(
                world,
                "hermes_cli.update_channel:Path",
                Args::new([project_root.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.update_channel:channel_config_path`
fn channel_config_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let effective = if !home.is_none() {
            call(
                world,
                "hermes_cli.update_channel:Path",
                Args::new([home.clone()]),
            )
            .await?
        } else {
            world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?
        };
        op(
            world,
            Op::Div,
            &world
                .call(
                    &get_default_hermes_root,
                    "__call__",
                    Args::default().with("home", effective.clone()),
                )
                .await?,
            &text("config.yaml"),
        )
        .await
    })
}

/// `hermes_cli.update_channel:read_channel_config`
fn read_channel_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let require_readable_config_before_write = world
            .look_up("hermes_cli.config:require_readable_config_before_write")
            .await?;
        world
            .call(
                &require_readable_config_before_write,
                "__call__",
                Args::new([call(
                    world,
                    "hermes_cli.update_channel:channel_config_path",
                    Args::new([home.clone()]),
                )
                .await?]),
            )
            .await
    })
}

/// `hermes_cli.update_channel:_read_stamp`
fn read_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let read_install_stamp = world
            .look_up("hermes_cli.steward:read_install_stamp")
            .await?;
        world
            .call(&read_install_stamp, "__call__", Args::new([root.clone()]))
            .await
    })
}

/// `hermes_cli.update_channel:_install_records`
fn install_records(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        if !(world
            .is_instance(&config, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(NewDict::default().done());
        }
        let update_cfg = world
            .call(&config, "get", Args::new([text("update")]))
            .await?;
        if !(world
            .is_instance(&update_cfg, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(NewDict::default().done());
        }
        let installs = world
            .call(&update_cfg, "get", Args::new([text("installs")]))
            .await?;
        Ok(
            if world
                .is_instance(&installs, &world.name("builtins:dict")?)
                .await?
            {
                installs.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.update_channel:channel_record`
fn channel_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let project_root = locals.take("project_root");
        let record = world
            .call(
                &call(
                    world,
                    "hermes_cli.update_channel:_install_records",
                    Args::new([config.clone()]),
                )
                .await?,
                "get",
                Args::new([call(
                    world,
                    "hermes_cli.update_channel:install_id",
                    Args::new([project_root.clone()]),
                )
                .await?]),
            )
            .await?;
        Ok(
            if world
                .is_instance(&record, &world.name("builtins:dict")?)
                .await?
            {
                record.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.update_channel:_package_channel`
fn package_channel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stamp = locals.take("stamp");
        Ok(Val::Bool(
            (contains(
                world,
                &Val::tuple([text("bundled"), text("light"), text("runtime")]),
                &world
                    .call(&stamp, "get", Args::new([text("payload")]))
                    .await?,
            )
            .await?)
                || (contains(
                    world,
                    &world
                        .look_up("hermes_cli.update_channel:_DESKTOP_PACKAGE_MECHANISMS")
                        .await?,
                    &world
                        .call(&stamp, "get", Args::new([text("updateMechanism")]))
                        .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.update_channel:_is_packaged_desktop`
fn is_packaged_desktop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stamp = locals.take("stamp");
        let distribution = world
            .call(&stamp, "get", Args::new([text("distribution")]))
            .await?;
        if !distribution.is_none()
            && (!equal(world, &distribution, &text("")).await?)
            && (!equal(
                world,
                &distribution,
                &world
                    .look_up("hermes_cli.update_channel:_STEWARD_DESKTOP")
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let payload = world
            .call(&stamp, "get", Args::new([text("payload")]))
            .await?;
        let mechanism = world
            .call(&stamp, "get", Args::new([text("updateMechanism")]))
            .await?;
        if contains(
            world,
            &world
                .look_up("hermes_cli.update_channel:_DESKTOP_PACKAGE_MECHANISMS")
                .await?,
            &mechanism,
        )
        .await?
        {
            return Ok(Val::Bool(
                payload.is_none() || (equal(world, &payload, &text("bundled")).await?),
            ));
        }
        Ok(Val::Bool(
            (equal(world, &mechanism, &text("external")).await?)
                && (equal(world, &payload, &text("bundled")).await?),
        ))
    })
}

/// `hermes_cli.update_channel:_packaged_channel_from_stamp`
fn packaged_channel_from_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stamp = locals.take("stamp");
        let source = world
            .call(&stamp, "get", Args::new([text("source")]))
            .await?;
        if !source.is_none()
            && !(world
                .is_instance(&source, &world.name("builtins:str")?)
                .await?)
        {
            return Ok(Val::None);
        }
        let tag = world.call(&stamp, "get", Args::new([text("tag")])).await?;
        if !tag.is_none()
            && !(world
                .is_instance(&tag, &world.name("builtins:str")?)
                .await?)
        {
            return Ok(Val::None);
        }
        if equal(world, &source, &text("channel-build")).await? {
            let request = world
                .call(&stamp, "get", Args::new([text("channelBuild")]))
                .await?;
            let raw = if world
                .is_instance(&request, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&request, "get", Args::new([text("channel")]))
                    .await?
            } else {
                Val::None
            };
            if !(world
                .is_instance(&raw, &world.name("builtins:str")?)
                .await?)
            {
                return Ok(Val::None);
            }
            let mut done_1 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.update_channel:validate_name",
                        Args::new([raw.clone()]),
                    )
                    .await?,
                ));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if tag.is_none() {
            return world
                .look_up("hermes_cli.update_channel:CHANNEL_STABLE")
                .await;
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.update_channel:is_canary_tag",
                    Args::new([tag.clone()]),
                )
                .await?,
            )
            .await?
        {
            return world
                .look_up("hermes_cli.update_channel:CHANNEL_CANARY")
                .await;
        }
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.update_channel:STABLE_TAG_RE")
                            .await?,
                        "fullmatch",
                        Args::new([world.call(&tag, "strip", Args::default()).await?]),
                    )
                    .await?,
            )
            .await?
        {
            return world
                .look_up("hermes_cli.update_channel:CHANNEL_STABLE")
                .await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.update_channel:_channel_build_branding`
fn channel_build_branding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stamp = locals.take("stamp");
        let request = world
            .call(&stamp, "get", Args::new([text("channelBuild")]))
            .await?;
        let identity = if world
            .is_instance(&request, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&request, "get", Args::new([text("identity")]))
                .await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&identity, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(text("unknown"));
        }
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.update_channel:_STABLE_DESKTOP_IDENTITY_MARKERS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let key = part_5;
                let value = part_6;
                if (equal(
                    world,
                    &world
                        .call(&identity, "get", Args::new([key.clone()]))
                        .await?,
                    &value,
                )
                .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(text("stable"));
        }
        if {
            let mut found_7 = true;
            let mut each_9 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.update_channel:_STABLE_DESKTOP_IDENTITY_MARKERS")
                    .await?,
            )
            .await?;
            'search_8: while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                let key = part_11;
                let _unused = part_12;
                if !(world
                    .is_instance(
                        &world
                            .call(&identity, "get", Args::new([key.clone()]))
                            .await?,
                        &world.name("builtins:str")?,
                    )
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(&identity, "get", Args::new([key.clone()]))
                                .await?,
                        )
                        .await?)
                {
                    found_7 = false;
                    break 'search_8;
                }
            }
            found_7
        } {
            return Ok(text("separate"));
        }
        Ok(text("unknown"))
    })
}

/// `hermes_cli.update_channel:_packaged_channel_refusal_hint`
fn packaged_channel_refusal_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stamp = locals.take("stamp");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.update_channel:_is_packaged_desktop",
                    Args::new([stamp.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let packaged_channel = call(
            world,
            "hermes_cli.update_channel:_packaged_channel_from_stamp",
            Args::new([stamp.clone()]),
        )
        .await?;
        if packaged_channel.is_none() {
            return Ok(Val::None);
        }
        if equal(
            world,
            &packaged_channel,
            &world
                .look_up("hermes_cli.update_channel:CHANNEL_STABLE")
                .await?,
        )
        .await?
        {
            if equal(
                world,
                &world
                    .call(&stamp, "get", Args::new([text("updateMechanism")]))
                    .await?,
                &text("microsoft-store"),
            )
            .await?
            {
                return Ok({
                    let mut shown_1 = String::new();
                    shown_1.push_str("Microsoft Store manages updates for this Stable build. Canary (nightly preview builds) is a separate app (Hermes Agent Canary / hermes-canary) you can install side by side.\nLearn more:\n  ");
                    shown_1 += &shown(
                        world,
                        &world
                            .look_up("hermes_cli.update_channel:_DESKTOP_STORE_CANARY_DOCS_URL")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                });
            }
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("Packaged channels are separate side-by-side apps (Hermes Agent vs Hermes Agent Canary / hermes-canary).\nTo try Canary (nightly preview builds), install it side by side from:\n  ");
                shown_2 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.update_channel:_DESKTOP_CANARY_DOWNLOADS_URL")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            });
        }
        if equal(
            world,
            &packaged_channel,
            &world
                .look_up("hermes_cli.update_channel:CHANNEL_CANARY")
                .await?,
        )
        .await?
        {
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("This package follows Canary (nightly preview builds) as a separate side-by-side app (Hermes Agent Canary / hermes-canary).\nTo also use Stable releases, install Hermes Agent side by side on macOS/Windows (or see Linux install options; Stable Linux AppImages are not always published):\n  ");
                shown_3 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.update_channel:_DESKTOP_STABLE_DOWNLOADS_URL")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            });
        }
        let branding = call(
            world,
            "hermes_cli.update_channel:_channel_build_branding",
            Args::new([stamp.clone()]),
        )
        .await?;
        if equal(world, &branding, &text("separate")).await? {
            return Ok({
                let mut shown_4 = String::new();
                shown_4.push_str("This package is built for the ");
                shown_4 += &shown(world, &packaged_channel, ' ', "").await?;
                shown_4.push_str(" channel as a separate side-by-side app.\nTo also use Stable releases, install Hermes Agent side by side on macOS/Windows (or see Linux install options; Stable Linux AppImages are not always published):\n  ");
                shown_4 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.update_channel:_DESKTOP_STABLE_DOWNLOADS_URL")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            });
        }
        if equal(world, &branding, &text("stable")).await? {
            return Ok({
                let mut shown_5 = String::new();
                shown_5.push_str("This package is built for the ");
                shown_5 += &shown(world, &packaged_channel, ' ', "").await?;
                shown_5.push_str(" channel and shares the Stable Hermes Agent app identity.\nTo switch to regular Stable releases, install Hermes Agent on macOS/Windows (or see Linux install options):\n  ");
                shown_5 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.update_channel:_DESKTOP_STABLE_DOWNLOADS_URL")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_5)
            });
        }
        Ok({
            let mut shown_6 = String::new();
            shown_6.push_str("This package is built for the ");
            shown_6 += &shown(world, &packaged_channel, ' ', "").await?;
            shown_6.push_str(" channel.\nTo use regular Stable releases, install Hermes Agent on macOS/Windows (or see Linux install options):\n  ");
            shown_6 += &shown(
                world,
                &world
                    .look_up("hermes_cli.update_channel:_DESKTOP_STABLE_DOWNLOADS_URL")
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_6)
        })
    })
}

/// `hermes_cli.update_channel:default_channel`
fn default_channel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let root = if !project_root.is_none() {
            call(
                world,
                "hermes_cli.update_channel:Path",
                Args::new([project_root.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "hermes_cli.update_channel:install_root",
                Args::default(),
            )
            .await?
        };
        let stamp = call(
            world,
            "hermes_cli.update_channel:_read_stamp",
            Args::new([root.clone()]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.update_channel:_package_channel",
                    Args::new([stamp.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.update_channel:_tracks_official_origin",
                            Args::new([root.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world
                        .look_up("hermes_cli.update_channel:CHANNEL_STABLE")
                        .await?
                } else {
                    world
                        .look_up("hermes_cli.update_channel:CHANNEL_MAIN")
                        .await?
                },
            );
        }
        if equal(
            world,
            &world
                .call(&stamp, "get", Args::new([text("source")]))
                .await?,
            &text("channel-build"),
        )
        .await?
        {
            let request = world
                .call(&stamp, "get", Args::new([text("channelBuild")]))
                .await?;
            if !(world
                .is_instance(&request, &world.name("builtins:dict")?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("Channel bundle has no baked subscription")]),
                    )
                    .await?,
                )
                .await);
            }
            return call(
                world,
                "hermes_cli.update_channel:validate_name",
                Args::new([world
                    .call(&request, "get", Args::new([text("channel")]))
                    .await?]),
            )
            .await;
        }
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.update_channel:is_canary_tag",
                        Args::new([world.call(&stamp, "get", Args::new([text("tag")])).await?]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .look_up("hermes_cli.update_channel:CHANNEL_CANARY")
                    .await?
            } else {
                world
                    .look_up("hermes_cli.update_channel:CHANNEL_STABLE")
                    .await?
            },
        )
    })
}

/// `hermes_cli.update_channel:_tracks_official_origin`
fn tracks_official_origin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let github_origin = world
            .look_up("hermes_cli.source_releases:_GITHUB_ORIGIN")
            .await?;
        let official_repository = world
            .look_up("hermes_cli.source_releases:OFFICIAL_REPOSITORY")
            .await?;
        let git_common_dir = world
            .look_up("hermes_cli.update_lock:_git_common_dir")
            .await?;
        let common = world
            .call(&git_common_dir, "__call__", Args::new([root.clone()]))
            .await?;
        let mut lines = Val::None;
        let mut done_1 = block(async {
            lines = if world.is_true(&common).await? {
                world
                    .call(
                        &world
                            .call(
                                &op(world, Op::Div, &common, &text("config")).await?,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?,
                        "splitlines",
                        Args::default(),
                    )
                    .await?
            } else {
                list(vec![])
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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
        let mut in_origin = Val::Bool(false);
        let mut match_ = Val::None;
        let mut each_3 = Each::of(world, &lines).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let line = thing_4;
            let text_ = world.call(&line, "strip", Args::default()).await?;
            if world
                .is_true(
                    &world
                        .call(&text_, "startswith", Args::new([text("[")]))
                        .await?,
                )
                .await?
            {
                in_origin = Val::Bool(equal(world, &text_, &text("[remote \"origin\"]")).await?);
            } else if world.is_true(&in_origin).await?
                && (equal(
                    world,
                    &world
                        .call(
                            &item(
                                world,
                                &world
                                    .call(&text_, "partition", Args::new([text("=")]))
                                    .await?,
                                &Val::Int(0),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    &text("url"),
                )
                .await?)
            {
                match_ = world
                    .call(
                        &github_origin,
                        "fullmatch",
                        Args::new([world
                            .call(
                                &item(
                                    world,
                                    &world
                                        .call(&text_, "partition", Args::new([text("=")]))
                                        .await?,
                                    &Val::Int(2),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?;
                return Ok({
                    let first_5 = call(world, "builtins:bool", Args::new([match_.clone()])).await?;
                    if world.is_true(&first_5).await? {
                        Val::Bool(
                            equal(
                                world,
                                &world
                                    .call(
                                        &item(world, &match_, &Val::Int(1)).await?,
                                        "lower",
                                        Args::default(),
                                    )
                                    .await?,
                                &world
                                    .call(&official_repository, "lower", Args::default())
                                    .await?,
                            )
                            .await?,
                        )
                    } else {
                        first_5
                    }
                });
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.update_channel:rides_default_channel`
fn rides_default_channel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let channel = locals.take("channel");
        let project_root = locals.take("project_root");
        Ok(Val::Bool(
            (world
                .call(&record, "get", Args::new([text("channel")]))
                .await?
                .is_none())
                && (equal(
                    world,
                    &channel,
                    &call(
                        world,
                        "hermes_cli.update_channel:default_channel",
                        Args::new([project_root.clone()]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.update_channel:resolve_update_channel`
fn resolve_update_channel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let project_root = locals.take("project_root");
        let root = if !project_root.is_none() {
            call(
                world,
                "hermes_cli.update_channel:Path",
                Args::new([project_root.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "hermes_cli.update_channel:install_root",
                Args::default(),
            )
            .await?
        };
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.update_channel:_package_channel",
                    Args::new([call(
                        world,
                        "hermes_cli.update_channel:_read_stamp",
                        Args::new([root.clone()]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "hermes_cli.update_channel:default_channel",
                Args::new([root.clone()]),
            )
            .await;
        }
        let configured = world
            .call(
                &call(
                    world,
                    "hermes_cli.update_channel:channel_record",
                    Args::new([config.clone(), root.clone()]),
                )
                .await?,
                "get",
                Args::new([text("channel")]),
            )
            .await?;
        if !configured.is_none() {
            return call(
                world,
                "hermes_cli.update_channel:validate_name",
                Args::new([configured.clone()]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.update_channel:default_channel",
            Args::new([root.clone()]),
        )
        .await
    })
}

/// `hermes_cli.update_channel:set_install_channel`
fn set_install_channel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut channel = locals.take("channel");
        let project_root = locals.take("project_root");
        let commit_build_update_message = world
            .look_up("hermes_cli.update_contract:COMMIT_BUILD_UPDATE_MESSAGE")
            .await?;
        let is_commit_build = world
            .look_up("hermes_cli.update_contract:is_commit_build")
            .await?;
        let root = if !project_root.is_none() {
            call(
                world,
                "hermes_cli.update_channel:Path",
                Args::new([project_root.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "hermes_cli.update_channel:install_root",
                Args::default(),
            )
            .await?
        };
        if world
            .is_true(
                &world
                    .call(&is_commit_build, "__call__", Args::new([root.clone()]))
                    .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([commit_build_update_message.clone()]),
                )
                .await?,
            )
            .await);
        }
        channel = call(
            world,
            "hermes_cli.update_channel:validate_name",
            Args::new([channel.clone()]),
        )
        .await?;
        let stamp = call(
            world,
            "hermes_cli.update_channel:_read_stamp",
            Args::new([root.clone()]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.update_channel:_package_channel",
                    Args::new([stamp.clone()]),
                )
                .await?,
            )
            .await?
            || (equal(
                world,
                &world
                    .call(&stamp, "get", Args::new([text("updateMechanism")]))
                    .await?,
                &text("external"),
            )
            .await?)
        {
            let distribution = {
                let first_1 = world
                    .call(&stamp, "get", Args::new([text("distribution")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("an external steward")
                }
            };
            let message = {
                let mut shown_2 = String::new();
                shown_2.push_str("channels don't apply here; updates are owned by ");
                shown_2 += &shown(world, &distribution, ' ', "").await?;
                Val::from(shown_2)
            };
            let hint = call(
                world,
                "hermes_cli.update_channel:_packaged_channel_refusal_hint",
                Args::new([stamp.clone()]),
            )
            .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([if world.is_true(&hint).await? {
                        {
                            let mut shown_3 = String::new();
                            shown_3 += &shown(world, &message, ' ', "").await?;
                            shown_3.push_str("\n");
                            shown_3 += &shown(world, &hint, ' ', "").await?;
                            Val::from(shown_3)
                        }
                    } else {
                        message.clone()
                    }]),
                )
                .await?,
            )
            .await);
        }
        let sha16 = call(
            world,
            "hermes_cli.update_channel:install_id",
            Args::new([root.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.update_channel:_write_channel_record",
            Args::new([
                sha16.clone(),
                call(world, "builtins:str", Args::new([root.clone()])).await?,
                channel.clone(),
            ]),
        )
        .await?;
        Ok(sha16.clone())
    })
}

/// `hermes_cli.update_channel:handle_metadata_args`
fn handle_metadata_args(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let project_root = locals.take("project_root");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("install_id"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.update_channel:install_id",
                    Args::new([project_root.clone()]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::Bool(true));
        }
        let channel = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("set_channel"), Val::None]),
        )
        .await?;
        if channel.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut key = Val::None;
        let mut done_1 = block(async {
            key = call(
                world,
                "hermes_cli.update_channel:set_install_channel",
                Args::new([channel.clone(), project_root.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([call(world, "builtins:str", Args::new([exc.clone()])).await?]),
                    )
                    .await?;
                    return Err(raised_from(
                        world,
                        &call(world, "builtins:SystemExit", Args::new([Val::Int(2)])).await?,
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
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_3 = String::new();
                shown_3.push_str("Update channel for ");
                shown_3 += &shown(world, &key, ' ', "").await?;
                shown_3.push_str(": ");
                shown_3 += &shown(world, &channel, ' ', "").await?;
                Val::from(shown_3)
            }]),
        )
        .await?;
        if equal(
            world,
            &channel,
            &world
                .look_up("hermes_cli.update_channel:CHANNEL_CANARY")
                .await?,
        )
        .await?
        {
            call(world, "builtins:print", Args::new([text("Canary builds can write forward-incompatible state. Back up your data before switching.")])).await?;
        } else if equal(
            world,
            &channel,
            &world
                .look_up("hermes_cli.update_channel:CHANNEL_STABLE")
                .await?,
        )
        .await?
        {
            call(world, "builtins:print", Args::new([text("Switching to an older stable release may not read state written by canary. Back up your data first.")])).await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.update_channel:_channel_write_lock`
fn channel_write_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let config_lock = world.look_up("hermes_cli.config:_CONFIG_LOCK").await?;
        world
            .call(
                &world.get(&config_path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let scope_1 = config_lock.clone();
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(
                    &world
                        .call(
                            &config_path,
                            "with_suffix",
                            Args::new([text(".channels.lock")]),
                        )
                        .await?,
                    "open",
                    Args::new([text("a+b")]),
                )
                .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let lock = entered_5;
                let mut msvcrt = Val::None;
                let mut fcntl = Val::None;
                if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
                    msvcrt = world.look_up("msvcrt").await?;
                    world
                        .call(&lock, "write", Args::new([Val::from(vec![0])]))
                        .await?;
                    world.call(&lock, "flush", Args::default()).await?;
                    world.call(&lock, "seek", Args::new([Val::Int(0)])).await?;
                    world
                        .call(
                            &msvcrt,
                            "locking",
                            Args::new([
                                world.call(&lock, "fileno", Args::default()).await?,
                                world.get(&msvcrt, "LK_LOCK").await?,
                                Val::Int(1),
                            ]),
                        )
                        .await?;
                } else {
                    fcntl = world.look_up("fcntl").await?;
                    world
                        .call(
                            &fcntl,
                            "flock",
                            Args::new([
                                world.call(&lock, "fileno", Args::default()).await?,
                                world.get(&fcntl, "LOCK_EX").await?,
                            ]),
                        )
                        .await?;
                }
                let done_6 = block(async {
                    locals.give(Val::None).await?;
                    Ok(Flow::Next)
                })
                .await;
                let end_7 = block(async {
                    if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
                        world.call(&lock, "seek", Args::new([Val::Int(0)])).await?;
                        world
                            .call(
                                &msvcrt,
                                "locking",
                                Args::new([
                                    world.call(&lock, "fileno", Args::default()).await?,
                                    world.get(&msvcrt, "LK_UNLCK").await?,
                                    Val::Int(1),
                                ]),
                            )
                            .await?;
                    } else {
                        world
                            .call(
                                &fcntl,
                                "flock",
                                Args::new([
                                    world.call(&lock, "fileno", Args::default()).await?,
                                    world.get(&fcntl, "LOCK_UN").await?,
                                ]),
                            )
                            .await?;
                    }
                    Ok(Flow::Next)
                })
                .await?;
                match end_7 {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                match done_6? {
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
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.update_channel:adopt_retired_channel`
fn adopt_retired_channel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let request = locals.take("request");
        let retirement = world
            .call(&request, "get", Args::new([text("channel_retirement")]))
            .await?;
        if retirement.is_none() {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli.update_channel:_write_channel_record",
            Args::new([
                call(
                    world,
                    "hermes_cli.update_channel:install_id",
                    Args::new([call(
                        world,
                        "hermes_cli.update_channel:Path",
                        Args::new([item(world, &request, &text("source")).await?]),
                    )
                    .await?]),
                )
                .await?,
                item(world, &request, &text("source")).await?,
                call(
                    world,
                    "hermes_cli.update_channel:validate_name",
                    Args::new([item(world, &retirement, &text("destination")).await?]),
                )
                .await?,
            ])
            .with(
                "expected",
                item(world, &retirement, &text("original")).await?,
            )
            .with(
                "config_path",
                call(
                    world,
                    "hermes_cli.update_channel:channel_config_path",
                    Args::new([call(
                        world,
                        "hermes_cli.update_channel:Path",
                        Args::new([item(world, &request, &text("home")).await?]),
                    )
                    .await?]),
                )
                .await?,
            ),
        )
        .await
    })
}

/// `hermes_cli.update_channel:_write_channel_record`
fn write_channel_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sha16 = locals.take("sha16");
        let path = locals.take("path");
        let channel = locals.take("channel");
        let expected = locals.take("expected");
        let mut config_path = locals.take("config_path");
        config_path = if !config_path.is_none() {
            config_path.clone()
        } else {
            call(
                world,
                "hermes_cli.update_channel:channel_config_path",
                Args::default(),
            )
            .await?
        };
        let scope_1 = call(
            world,
            "hermes_cli.update_channel:_channel_write_lock",
            Args::new([config_path.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.update_channel:_write_channel_record_locked",
                    Args::new([
                        sha16.clone(),
                        path.clone(),
                        channel.clone(),
                        expected.clone(),
                        config_path.clone(),
                    ]),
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

/// `hermes_cli.update_channel:_write_channel_record_locked`
fn write_channel_record_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sha16 = locals.take("sha16");
        let path = locals.take("path");
        let channel = locals.take("channel");
        let expected = locals.take("expected");
        let config_path = locals.take("config_path");
        let write_config_key = world
            .look_up("hermes_cli.config_backend:write_config_key")
            .await?;
        let require_readable_config_before_write = world
            .look_up("hermes_cli.config:require_readable_config_before_write")
            .await?;
        let existing = world
            .call(
                &require_readable_config_before_write,
                "__call__",
                Args::new([config_path.clone()]),
            )
            .await?;
        let update_cfg = world
            .call(&existing, "get", Args::new([text("update")]))
            .await?;
        if !update_cfg.is_none()
            && !(world
                .is_instance(&update_cfg, &world.name("builtins:dict")?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("config key 'update' is not a mapping")]),
                )
                .await?,
            )
            .await);
        }
        let installs = if world
            .is_instance(&update_cfg, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&update_cfg, "get", Args::new([text("installs")]))
                .await?
        } else {
            Val::None
        };
        if !installs.is_none()
            && !(world
                .is_instance(&installs, &world.name("builtins:dict")?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("config key 'update.installs' is not a mapping")]),
                )
                .await?,
            )
            .await);
        }
        let record = if world
            .is_instance(&installs, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&installs, "get", Args::new([sha16.clone()]))
                .await?
        } else {
            Val::None
        };
        if !expected.is_none()
            && (!equal(
                world,
                &{
                    let first_1 = record.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                &expected,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let new_record = if world
            .is_instance(&record, &world.name("builtins:dict")?)
            .await?
        {
            call(world, "builtins:dict", Args::new([record.clone()])).await?
        } else {
            NewDict::default().done()
        };
        put_item(world, &new_record, &text("path"), path.clone()).await?;
        put_item(world, &new_record, &text("channel"), channel.clone()).await?;
        world
            .call(
                &write_config_key,
                "__call__",
                Args::new([
                    config_path.clone(),
                    {
                        let mut shown_2 = String::new();
                        shown_2.push_str("update.installs.");
                        shown_2 += &shown(world, &sha16, ' ', "").await?;
                        Val::from(shown_2)
                    },
                    new_record.clone(),
                ]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.update_channel:stale_channel_records`
fn stale_channel_records(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let stale = list(vec![]);
        let mut path = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &call(
                        world,
                        "hermes_cli.update_channel:_install_records",
                        Args::new([config.clone()]),
                    )
                    .await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let sha16 = part_3;
            let record = part_4;
            if !(world
                .is_instance(&record, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            let mut recorded_path = world
                .call(&record, "get", Args::new([text("path")]))
                .await?;
            if !(world
                .is_instance(&recorded_path, &world.name("builtins:str")?)
                .await?)
                || !world.is_true(&recorded_path).await?
            {
                recorded_path = Val::None;
            }
            if !recorded_path.is_none() {
                path = call(
                    world,
                    "hermes_cli.update_channel:Path",
                    Args::new([recorded_path.clone()]),
                )
                .await?;
                if !(world
                    .is_true(&world.call(&path, "exists", Args::default()).await?)
                    .await?)
                {
                    world
                        .call(
                            &stale,
                            "append",
                            Args::new([Val::tuple([
                                sha16.clone(),
                                record.clone(),
                                text("missing"),
                            ])]),
                        )
                        .await?;
                    continue;
                }
                if !equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.update_channel:install_key",
                        Args::new([path.clone()]),
                    )
                    .await?,
                    &sha16,
                )
                .await?
                {
                    world
                        .call(
                            &stale,
                            "append",
                            Args::new([Val::tuple([
                                sha16.clone(),
                                record.clone(),
                                text("replaced"),
                            ])]),
                        )
                        .await?;
                    continue;
                }
            }
            let mut done_5 = block(async {
                if !(world
                    .is_true(
                        &world
                            .call(
                                &op(
                                    world,
                                    Op::Div,
                                    &op(
                                        world,
                                        Op::Div,
                                        &call(
                                            world,
                                            "hermes_cli.update_channel:installs_root",
                                            Args::default(),
                                        )
                                        .await?,
                                        &sha16,
                                    )
                                    .await?,
                                    &text("facts.json"),
                                )
                                .await?,
                                "is_file",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                {
                    world
                        .call(
                            &stale,
                            "append",
                            Args::new([Val::tuple([
                                sha16.clone(),
                                record.clone(),
                                text("unclaimed"),
                            ])]),
                        )
                        .await?;
                }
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
                                &world.look_up("hermes_cli.update_channel:logger").await?,
                                "debug",
                                Args::new([text("installs root unavailable: %s"), exc.clone()]),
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
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(stale.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.update_channel:published_canary_timestamp",
        published_canary_timestamp
    ),
    code!(
        "hermes_cli.update_channel:published_release_version",
        published_release_version
    ),
    code!("hermes_cli.update_channel:is_canary_tag", is_canary_tag),
    code!(
        "hermes_cli.update_channel:canary_timestamp",
        canary_timestamp
    ),
    code!("hermes_cli.update_channel:is_commit_tag", is_commit_tag),
    code!(
        "hermes_cli.update_channel:commit_timestamp",
        commit_timestamp
    ),
    code!("hermes_cli.update_channel:tag_kind", tag_kind),
    code!("hermes_cli.update_channel:tag_core", tag_core),
    code!("hermes_cli.update_channel:release_version", release_version),
    code!(
        "hermes_cli.update_channel:artifact_version",
        artifact_version
    ),
    code!(
        "hermes_cli.update_channel:canary_tag_for_date",
        canary_tag_for_date
    ),
    code!(
        "hermes_cli.update_channel:commit_tag_for_date",
        commit_tag_for_date
    ),
    code!("hermes_cli.update_channel:install_id", install_id),
    code!(
        "hermes_cli.update_channel:channel_config_path",
        channel_config_path
    ),
    code!(
        "hermes_cli.update_channel:read_channel_config",
        read_channel_config
    ),
    code!("hermes_cli.update_channel:_read_stamp", read_stamp),
    code!(
        "hermes_cli.update_channel:_install_records",
        install_records
    ),
    code!("hermes_cli.update_channel:channel_record", channel_record),
    code!(
        "hermes_cli.update_channel:_package_channel",
        package_channel
    ),
    code!(
        "hermes_cli.update_channel:_is_packaged_desktop",
        is_packaged_desktop
    ),
    code!(
        "hermes_cli.update_channel:_packaged_channel_from_stamp",
        packaged_channel_from_stamp
    ),
    code!(
        "hermes_cli.update_channel:_channel_build_branding",
        channel_build_branding
    ),
    code!(
        "hermes_cli.update_channel:_packaged_channel_refusal_hint",
        packaged_channel_refusal_hint
    ),
    code!("hermes_cli.update_channel:default_channel", default_channel),
    code!(
        "hermes_cli.update_channel:_tracks_official_origin",
        tracks_official_origin
    ),
    code!(
        "hermes_cli.update_channel:rides_default_channel",
        rides_default_channel
    ),
    code!(
        "hermes_cli.update_channel:resolve_update_channel",
        resolve_update_channel
    ),
    code!(
        "hermes_cli.update_channel:set_install_channel",
        set_install_channel
    ),
    code!(
        "hermes_cli.update_channel:handle_metadata_args",
        handle_metadata_args
    ),
    code!(
        "hermes_cli.update_channel:_channel_write_lock",
        channel_write_lock
    ),
    code!(
        "hermes_cli.update_channel:adopt_retired_channel",
        adopt_retired_channel
    ),
    code!(
        "hermes_cli.update_channel:_write_channel_record",
        write_channel_record
    ),
    code!(
        "hermes_cli.update_channel:_write_channel_record_locked",
        write_channel_record_locked
    ),
    code!(
        "hermes_cli.update_channel:stale_channel_records",
        stale_channel_records
    ),
];
