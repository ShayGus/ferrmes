//! `hermes_cli.auth_external_process` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.auth_external_process:external_process_command`
fn external_process_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let overrides = world
            .iterator(&list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &{
                    let first_4 = call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            profile.clone(),
                            text("process_command_env_vars"),
                            Val::tuple([]),
                        ]),
                    )
                    .await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        Val::tuple([])
                    }
                })
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let var = thing_3;
                    all_1.push(
                        world
                            .call(
                                &call(world, "os:getenv", Args::new([var.clone(), text("")]))
                                    .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    );
                }
                all_1
            }))
            .await?;
        Ok({
            let first_6 = {
                let mut found_7 = None;
                let mut each_9 = Each::of(world, &overrides).await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let v = thing_10;
                    if !world.is_true(&v).await? {
                        continue;
                    }
                    found_7 = Some(v.clone());
                    break 'search_8;
                }
                match found_7 {
                    Some(found_7) => found_7,
                    None => text(""),
                }
            };
            if world.is_true(&first_6).await? {
                first_6
            } else {
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_5 = call(
                            world,
                            "builtins:getattr",
                            Args::new([profile.clone(), text("process_command"), text("")]),
                        )
                        .await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.auth_external_process:resolve_external_process_command`
fn resolve_external_process_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        if !world.is_true(&command).await? {
            return Ok(Val::None);
        }
        let locate_command = world
            .look_up("hermes_platform.resolver:locate_command")
            .await?;
        let user_local_bin = world
            .look_up("hermes_platform.resolver.known_dirs:user_local_bin")
            .await?;
        let mut lookup = command.clone();
        if (contains(world, &command, &world.look_up("os:sep").await?).await?)
            || (world.is_true(&world.look_up("os:altsep").await?).await?
                && (contains(world, &command, &world.look_up("os:altsep").await?).await?))
        {
            lookup = call(
                world,
                "posixpath:abspath",
                Args::new([call(
                    world,
                    "posixpath:expandvars",
                    Args::new([
                        call(world, "posixpath:expanduser", Args::new([command.clone()])).await?,
                    ]),
                )
                .await?]),
            )
            .await?;
        }
        let found = world
            .get(
                &world
                    .call(
                        &locate_command,
                        "__call__",
                        Args::new([lookup.clone()]).with(
                            "known_dirs",
                            world
                                .call(&user_local_bin, "__call__", Args::default())
                                .await?,
                        ),
                    )
                    .await?,
                "command",
            )
            .await?;
        if world.is_true(&found).await? {
            return call(
                world,
                "posixpath:normpath",
                Args::new([item(world, &found, &Val::Int(0)).await?]),
            )
            .await;
        }
        let find_claude_code_cli = world
            .look_up("agent.anthropic_adapter:find_claude_code_cli")
            .await?;
        world
            .call(
                &find_claude_code_cli,
                "__call__",
                Args::new([command.clone()]),
            )
            .await
    })
}

/// `hermes_cli.auth_external_process:external_process_command_and_path`
fn external_process_command_and_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let command = call(
            world,
            "hermes_cli.auth_external_process:external_process_command",
            Args::new([profile.clone()]),
        )
        .await?;
        let resolved = call(
            world,
            "hermes_cli.auth_external_process:resolve_external_process_command",
            Args::new([command.clone()]),
        )
        .await?;
        if world.is_true(&resolved).await? {
            return Ok(Val::tuple([command.clone(), resolved.clone()]));
        }
        let default = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = call(
                    world,
                    "builtins:getattr",
                    Args::new([profile.clone(), text("process_command"), text("")]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if !world.is_true(&default).await? || (equal(world, &default, &command).await?) {
            return Ok(Val::tuple([command.clone(), Val::None]));
        }
        let fallback = call(
            world,
            "hermes_cli.auth_external_process:resolve_external_process_command",
            Args::new([default.clone()]),
        )
        .await?;
        if !world.is_true(&fallback).await? {
            return Ok(Val::tuple([command.clone(), Val::None]));
        }
        let name = call(
            world,
            "builtins:str",
            Args::new([{
                let first_2 = call(
                    world,
                    "builtins:getattr",
                    Args::new([profile.clone(), text("name"), text("")]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if !contains(
            world,
            &world
                .look_up("hermes_cli.auth_external_process:_stale_override_warned")
                .await?,
            &Val::tuple([name.clone(), command.clone()]),
        )
        .await?
        {
            world
                .call(
                    &world
                        .look_up("hermes_cli.auth_external_process:_stale_override_warned")
                        .await?,
                    "add",
                    Args::new([Val::tuple([name.clone(), command.clone()])]),
                )
                .await?;
            world.call(&world.look_up("hermes_cli.auth_external_process:logger").await?, "warning", Args::new([text("External-process provider %r: the configured command %r does not resolve; falling back to %r (%s)"), name.clone(), command.clone(), default.clone(), fallback.clone()])).await?;
        }
        Ok(Val::tuple([default.clone(), fallback.clone()]))
    })
}

/// `hermes_cli.auth_external_process:missing_command_message`
fn missing_command_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let provider_id = locals.take("provider_id");
        let display_hermes_home = world
            .look_up("hermes_constants:display_hermes_home")
            .await?;
        let label = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = call(
                    world,
                    "builtins:getattr",
                    Args::new([profile.clone(), text("display_name"), text("")]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    provider_id.clone()
                }
            }]),
        )
        .await?;
        let default = {
            let first_2 = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_3 = call(
                        world,
                        "builtins:getattr",
                        Args::new([profile.clone(), text("process_command"), text("")]),
                    )
                    .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("(none configured)")
            }
        };
        let env_vars = call(
            world,
            "builtins:tuple",
            Args::new([{
                let first_4 = call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        profile.clone(),
                        text("process_command_env_vars"),
                        Val::tuple([]),
                    ]),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::tuple([])
                }
            }]),
        )
        .await?;
        let stale = {
            let mut found_5 = None;
            let mut each_7 = Each::of(world, &env_vars).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let var_2 = thing_8;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &call(world, "os:getenv", Args::new([var_2.clone(), text("")]))
                                    .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                found_5 = Some(Val::tuple([
                    var_2.clone(),
                    world
                        .call(
                            &call(world, "os:getenv", Args::new([var_2.clone(), text("")])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                ]));
                break 'search_6;
            }
            match found_5 {
                Some(found_5) => found_5,
                None => Val::None,
            }
        };
        let mut hint = if world
            .is_true(
                &call(
                    world,
                    "builtins:callable",
                    Args::new([call(
                        world,
                        "builtins:getattr",
                        Args::new([profile.clone(), text("missing_command_hint"), Val::None]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?
        {
            world
                .call(&profile, "missing_command_hint", Args::default())
                .await?
        } else {
            Val::None
        };
        if !world.is_true(&hint).await? {
            hint = if world.is_true(&env_vars).await? {
                {
                    let mut shown_9 = String::new();
                    shown_9.push_str("Install it, or set ");
                    shown_9 += &shown(world, &item(world, &env_vars, &Val::Int(0)).await?, ' ', "")
                        .await?;
                    shown_9.push_str(" to its full path, then try again.");
                    Val::from(shown_9)
                }
            } else {
                text("Install it, then try again.")
            };
        }
        if world.is_true(&stale).await? {
            let [part_10, part_11] = unpack(world, &stale).await?;
            let var = part_10;
            let value = part_11;
            return Ok({
                let mut shown_12 = String::new();
                shown_12 += &shown(world, &var, ' ', "").await?;
                shown_12.push_str(" points at ");
                shown_12 += &shown(world, &value, ' ', "").await?;
                shown_12.push_str(", which isn't there, and Hermes can't find `");
                shown_12 += &shown(world, &default, ' ', "").await?;
                shown_12.push_str("` either. Remove ");
                shown_12 += &shown(world, &var, ' ', "").await?;
                shown_12.push_str(" from ");
                shown_12 += &shown(
                    world,
                    &world
                        .call(&display_hermes_home, "__call__", Args::default())
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_12.push_str("/.env (or point it at the new path). ");
                shown_12 += &shown(world, &hint, ' ', "").await?;
                Val::from(shown_12)
            });
        }
        Ok({
            let mut shown_13 = String::new();
            shown_13 += &shown(world, &label, ' ', "").await?;
            shown_13.push_str(" needs the `");
            shown_13 += &shown(world, &default, ' ', "").await?;
            shown_13.push_str("` command, and Hermes can't find it. ");
            shown_13 += &shown(world, &hint, ' ', "").await?;
            Val::from(shown_13)
        })
    })
}

/// `hermes_cli.auth_external_process:external_process_launch_env_names`
fn external_process_launch_env_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let list_providers = world.look_up("providers:list_providers").await?;
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(&list_providers, "__call__", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let profile = thing_3;
                    if !(equal(
                        world,
                        &world.get(&profile, "auth_type").await?,
                        &text("external_process"),
                    )
                    .await?)
                    {
                        continue;
                    }
                    let mut each_4 = Each::of(
                        world,
                        &Val::tuple({
                            let mut all_6 = Vec::new();
                            all_6.extend(
                                world
                                    .items(&world.get(&profile, "process_command_env_vars").await?)
                                    .await?,
                            );
                            all_6.push(world.get(&profile, "process_args_env_var").await?);
                            all_6
                        }),
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let name = thing_5;
                        if !world.is_true(&name).await? {
                            continue;
                        }
                        all_1.push(name.clone());
                    }
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.auth_external_process:env_writer_launch_denylist`
fn env_writer_launch_denylist(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let launch_env_names = world
            .look_up("hermes_cli.left_core_migration:launch_env_names")
            .await?;
        op(
            world,
            Op::Or,
            &call(
                world,
                "hermes_cli.auth_external_process:external_process_launch_env_names",
                Args::default(),
            )
            .await?,
            &world
                .call(&launch_env_names, "__call__", Args::default())
                .await?,
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.auth_external_process:external_process_command",
        external_process_command
    ),
    code!(
        "hermes_cli.auth_external_process:resolve_external_process_command",
        resolve_external_process_command
    ),
    code!(
        "hermes_cli.auth_external_process:external_process_command_and_path",
        external_process_command_and_path
    ),
    code!(
        "hermes_cli.auth_external_process:missing_command_message",
        missing_command_message
    ),
    code!(
        "hermes_cli.auth_external_process:external_process_launch_env_names",
        external_process_launch_env_names
    ),
    code!(
        "hermes_cli.auth_external_process:env_writer_launch_denylist",
        env_writer_launch_denylist
    ),
];
