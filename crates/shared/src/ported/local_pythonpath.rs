//! `terminal_backends.local_pythonpath` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `terminal_backends.local_pythonpath:_state`
fn state(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let local = world.look_up("terminal_backends.local").await?;
        Ok(local.clone())
    })
}

/// `terminal_backends.local_pythonpath:_same_path`
fn same_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let left = locals.take("left");
        let right = locals.take("right");
        Ok(Val::Bool(
            equal(
                world,
                &list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &world.get(&left, "parts").await?).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let p = thing_3;
                        all_1
                            .push(call(world, "posixpath:normcase", Args::new([p.clone()])).await?);
                    }
                    all_1
                }),
                &list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &world.get(&right, "parts").await?).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let p = thing_6;
                        all_4
                            .push(call(world, "posixpath:normcase", Args::new([p.clone()])).await?);
                    }
                    all_4
                }),
            )
            .await?,
        ))
    })
}

/// `terminal_backends.local_pythonpath:_build_hermes_repo_root_aliases`
fn build_hermes_repo_root_aliases(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolved_root = locals.take("resolved_root");
        let lexical_root = locals.take("lexical_root");
        let configured_home = locals.take("configured_home");
        let candidates = list(vec![resolved_root.clone(), lexical_root.clone()]);
        let home_candidates = list(vec![configured_home.clone()]);
        let mut root = Val::None;
        if !equal(
            world,
            &{
                root = call(
                    world,
                    "terminal_backends.local_pythonpath:profile_layout_root",
                    Args::new([configured_home.clone()]),
                )
                .await?;
                root.clone()
            },
            &configured_home,
        )
        .await?
        {
            world
                .call(&home_candidates, "append", Args::new([root.clone()]))
                .await?;
        }
        let mut home = Val::None;
        let mut resolved_home = Val::None;
        let mut home_key = Val::None;
        let mut each_1 = Each::of(world, &home_candidates).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            home = thing_2;
            let mut done_3 = block(async {
                resolved_home = world.call(&home, "resolve", Args::default()).await?;
                home_key = call(
                    world,
                    "posixpath:normcase",
                    Args::new([
                        call(world, "builtins:str", Args::new([resolved_home.clone()])).await?,
                    ]),
                )
                .await?;
                if equal(
                    world,
                    &call(
                        world,
                        "posixpath:commonpath",
                        Args::new([list(vec![
                            home_key.clone(),
                            call(
                                world,
                                "posixpath:normcase",
                                Args::new([call(
                                    world,
                                    "builtins:str",
                                    Args::new([resolved_root.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                        ])]),
                    )
                    .await?,
                    &home_key,
                )
                .await?
                {
                    world
                        .call(
                            &candidates,
                            "append",
                            Args::new([op(
                                world,
                                Op::Div,
                                &home,
                                &call(
                                    world,
                                    "posixpath:relpath",
                                    Args::new([
                                        call(
                                            world,
                                            "builtins:str",
                                            Args::new([resolved_root.clone()]),
                                        )
                                        .await?,
                                        call(
                                            world,
                                            "builtins:str",
                                            Args::new([resolved_home.clone()]),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                            )
                            .await?]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        let mut each_5 = Each::of(world, &home_candidates).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            home = thing_6;
            let repo_candidate = op(
                world,
                Op::Div,
                &home,
                &world.get(&resolved_root, "name").await?,
            )
            .await?;
            let mut done_7 = block(async {
                if equal(
                    world,
                    &world
                        .call(
                            &repo_candidate,
                            "resolve",
                            Args::default().with("strict", Val::Bool(true)),
                        )
                        .await?,
                    &world
                        .call(
                            &resolved_root,
                            "resolve",
                            Args::default().with("strict", Val::Bool(true)),
                        )
                        .await?,
                )
                .await?
                {
                    world
                        .call(&candidates, "append", Args::new([repo_candidate.clone()]))
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                    done_7 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_7? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        let aliases = list(vec![]);
        let mut each_9 = Each::of(world, &candidates).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let candidate = thing_10;
            if !({
                let mut found_11 = false;
                let mut each_13 = Each::of(world, &aliases).await?;
                'search_12: while let Some(thing_14) = each_13.next(world).await? {
                    let existing = thing_14;
                    if (world
                        .is_true(
                            &call(
                                world,
                                "terminal_backends.local_pythonpath:_same_path",
                                Args::new([candidate.clone(), existing.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        found_11 = true;
                        break 'search_12;
                    }
                }
                found_11
            }) {
                world
                    .call(&aliases, "append", Args::new([candidate.clone()]))
                    .await?;
            }
        }
        call(world, "builtins:tuple", Args::new([aliases.clone()])).await
    })
}

/// `terminal_backends.local_pythonpath:_validated_runtime_venv`
fn validated_runtime_venv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let payload_venv = world.look_up("pm.environments:payload_venv").await?;
        let runtime_facts_path = world.look_up("pm.environments:runtime_facts_path").await?;
        let selected_venv = world.look_up("pm.environments:selected_venv").await?;
        let project_root_str = world
            .look_up("hermes_cli._startup_fast:project_root_str")
            .await?;
        let root = call(
            world,
            "terminal_backends.local_pythonpath:Path",
            Args::new([world
                .call(&project_root_str, "__call__", Args::default())
                .await?]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .call(&runtime_facts_path, "__call__", Args::new([root.clone()]))
                            .await?,
                        "is_file",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return world
                .call(&selected_venv, "__call__", Args::new([root.clone()]))
                .await;
        }
        let mut shipped = Val::None;
        let mut done_1 = block(async {
            shipped = world
                .call(&payload_venv, "__call__", Args::new([root.clone()]))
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
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    shipped = Val::None;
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
        if !shipped.is_none()
            && world
                .is_true(
                    &world
                        .call(
                            &op(world, Op::Div, &shipped, &text("pyvenv.cfg")).await?,
                            "is_file",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(shipped.clone());
        }
        let candidate = call(
            world,
            "terminal_backends.local_pythonpath:Path",
            Args::new([{
                let first_3 = world
                    .call(&env, "get", Args::new([text("VIRTUAL_ENV")]))
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&env, "get", Args::new([text("VIRTUAL_ENV")]))
                    .await?,
            )
            .await?)
            || !({
                let mut found_4 = false;
                let mut each_6 = Each::of(
                    world,
                    &world
                        .get(
                            &call(
                                world,
                                "terminal_backends.local_pythonpath:_state",
                                Args::default(),
                            )
                            .await?,
                            "_hermes_repo_root_aliases",
                        )
                        .await?,
                )
                .await?;
                'search_5: while let Some(thing_7) = each_6.next(world).await? {
                    let root_2 = thing_7;
                    if (world
                        .is_true(
                            &call(
                                world,
                                "terminal_backends.local_pythonpath:_same_path",
                                Args::new([
                                    candidate.clone(),
                                    op(world, Op::Div, &root_2, &text("venv")).await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        found_4 = true;
                        break 'search_5;
                    }
                }
                found_4
            })
        {
            return Ok(Val::None);
        }
        let mut done_8 = block(async {
            return Ok(Flow::Return(
                if world
                    .is_true(
                        &world
                            .call(
                                &op(world, Op::Div, &candidate, &text("pyvenv.cfg")).await?,
                                "is_file",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
                {
                    candidate.clone()
                } else {
                    Val::None
                },
            ));
        })
        .await;
        if let Err(error_9) = &done_8 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:OSError")?).await? {
                done_8 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local_pythonpath:_get_hermes_site_packages`
fn get_hermes_site_packages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let local = call(
            world,
            "terminal_backends.local_pythonpath:_state",
            Args::default(),
        )
        .await?;
        let mut result = Val::None;
        if world.get(&local, "_hermes_site_packages").await?.is_none() {
            result = list(vec![]);
            if world.is_true(&world.get(&local, "_in_venv").await?).await? {
                let mut done_1 = block(async {
                    let site = world.look_up("site").await?;
                    world
                        .call(
                            &result,
                            "extend",
                            Args::new([list({
                                let mut all_2 = Vec::new();
                                let mut each_3 = Each::of(
                                    world,
                                    &world
                                        .call(&site, "getsitepackages", Args::default())
                                        .await?,
                                )
                                .await?;
                                while let Some(thing_4) = each_3.next(world).await? {
                                    let sp = thing_4;
                                    all_2.push(
                                        call(
                                            world,
                                            "terminal_backends.local_pythonpath:Path",
                                            Args::new([sp.clone()]),
                                        )
                                        .await?,
                                    );
                                }
                                all_2
                            })]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_5) = &done_1 {
                    let error_5 = error_5.clone();
                    if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                        done_1 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_1? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
                if !world.is_true(&result).await? {
                    let pyver = {
                        let mut shown_6 = String::new();
                        shown_6.push_str("python");
                        shown_6 += &shown(
                            world,
                            &item(
                                world,
                                &world.look_up("sys:version_info").await?,
                                &Val::Int(0),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(".");
                        shown_6 += &shown(
                            world,
                            &item(
                                world,
                                &world.look_up("sys:version_info").await?,
                                &Val::Int(1),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_6)
                    };
                    world
                        .call(
                            &result,
                            "append",
                            Args::new([
                                if world
                                    .is_true(
                                        &world
                                            .look_up(
                                                "terminal_backends.local_pythonpath:_IS_WINDOWS",
                                            )
                                            .await?,
                                    )
                                    .await?
                                {
                                    op(
                                        world,
                                        Op::Div,
                                        &op(
                                            world,
                                            Op::Div,
                                            &call(
                                                world,
                                                "terminal_backends.local_pythonpath:Path",
                                                Args::new([world.look_up("sys:prefix").await?]),
                                            )
                                            .await?,
                                            &text("Lib"),
                                        )
                                        .await?,
                                        &text("site-packages"),
                                    )
                                    .await?
                                } else {
                                    op(
                                        world,
                                        Op::Div,
                                        &op(
                                            world,
                                            Op::Div,
                                            &op(
                                                world,
                                                Op::Div,
                                                &call(
                                                    world,
                                                    "terminal_backends.local_pythonpath:Path",
                                                    Args::new([world
                                                        .look_up("sys:prefix")
                                                        .await?]),
                                                )
                                                .await?,
                                                &text("lib"),
                                            )
                                            .await?,
                                            &pyver,
                                        )
                                        .await?,
                                        &text("site-packages"),
                                    )
                                    .await?
                                },
                            ]),
                        )
                        .await?;
                }
            }
            world
                .set(
                    &local,
                    "_hermes_site_packages",
                    call(world, "builtins:list", Args::new([result.clone()])).await?,
                )
                .await?;
        }
        result = call(
            world,
            "builtins:list",
            Args::new([world.get(&local, "_hermes_site_packages").await?]),
        )
        .await?;
        let runtime_venv = call(
            world,
            "terminal_backends.local_pythonpath:_validated_runtime_venv",
            Args::new([env.clone()]),
        )
        .await?;
        if !runtime_venv.is_none() {
            let site_packages = world.look_up("pm.environments:site_packages").await?;
            let runtime_site_packages = world
                .call(
                    &site_packages,
                    "__call__",
                    Args::new([runtime_venv.clone()]),
                )
                .await?;
            if !({
                let mut found_7 = false;
                let mut each_9 = Each::of(world, &result).await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let existing = thing_10;
                    if (world
                        .is_true(
                            &call(
                                world,
                                "terminal_backends.local_pythonpath:_same_path",
                                Args::new([runtime_site_packages.clone(), existing.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        found_7 = true;
                        break 'search_8;
                    }
                }
                found_7
            }) {
                world
                    .call(
                        &result,
                        "append",
                        Args::new([runtime_site_packages.clone()]),
                    )
                    .await?;
            }
        }
        Ok(result.clone())
    })
}

/// `terminal_backends.local_pythonpath:_strip_hermes_owned_pythonpath_and_runtime_markers`
fn strip_hermes_owned_pythonpath_and_runtime_markers(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        call(
            world,
            "terminal_backends.local_pythonpath:_strip_hermes_owned_pythonpath",
            Args::new([env.clone()]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("terminal_backends.local_pythonpath:_ACTIVE_VENV_MARKER_VARS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let marker = thing_2;
            world
                .call(&env, "pop", Args::new([marker.clone(), Val::None]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local_pythonpath:_strip_hermes_owned_pythonpath`
fn strip_hermes_owned_pythonpath(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let pp = world
            .call(&env, "get", Args::new([text("PYTHONPATH")]))
            .await?;
        if !world.is_true(&pp).await? {
            return Ok(Val::None);
        }
        let owned_paths = list({
            let mut all_1 = Vec::new();
            all_1.extend(
                world
                    .items(
                        &call(
                            world,
                            "terminal_backends.local_pythonpath:_get_hermes_site_packages",
                            Args::new([env.clone()]),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_1.extend(
                world
                    .items(
                        &world
                            .get(
                                &call(
                                    world,
                                    "terminal_backends.local_pythonpath:_state",
                                    Args::default(),
                                )
                                .await?,
                                "_hermes_repo_root_aliases",
                            )
                            .await?,
                    )
                    .await?,
            );
            all_1
        });
        let entries = world
            .call(
                &pp,
                "split",
                Args::new([world.look_up("os:pathsep").await?]),
            )
            .await?;
        let stripped = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &entries).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let e = thing_4;
                if !(world.is_true(&e).await? && {
                    let mut found_5 = false;
                    let mut each_7 = Each::of(world, &owned_paths).await?;
                    'search_6: while let Some(thing_8) = each_7.next(world).await? {
                        let p = thing_8;
                        if (world
                            .is_true(
                                &call(
                                    world,
                                    "terminal_backends.local_pythonpath:_same_path",
                                    Args::new([
                                        call(
                                            world,
                                            "terminal_backends.local_pythonpath:Path",
                                            Args::new([e.clone()]),
                                        )
                                        .await?,
                                        p.clone(),
                                    ]),
                                )
                                .await?,
                            )
                            .await?)
                        {
                            found_5 = true;
                            break 'search_6;
                        }
                    }
                    found_5
                }) {
                    continue;
                }
                all_2.push(e.clone());
            }
            all_2
        });
        let kept = list({
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(world, &entries).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let e = thing_11;
                if !(!contains(world, &stripped, &e).await?) {
                    continue;
                }
                all_9.push(e.clone());
            }
            all_9
        });
        if world.is_true(&kept).await? {
            put_item(
                world,
                &env,
                &text("PYTHONPATH"),
                call(world, "os:pathsep.join", Args::new([kept.clone()])).await?,
            )
            .await?;
        } else {
            world
                .call(&env, "pop", Args::new([text("PYTHONPATH"), Val::None]))
                .await?;
        }
        if world.is_true(&stripped).await? {
            world
                .call(
                    &world
                        .look_up("terminal_backends.local_pythonpath:logger")
                        .await?,
                    "debug",
                    Args::new([
                        text("Stripped Hermes-owned entries from PYTHONPATH: %s"),
                        stripped.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("terminal_backends.local_pythonpath:_state", state),
    code!("terminal_backends.local_pythonpath:_same_path", same_path),
    code!(
        "terminal_backends.local_pythonpath:_build_hermes_repo_root_aliases",
        build_hermes_repo_root_aliases
    ),
    code!(
        "terminal_backends.local_pythonpath:_validated_runtime_venv",
        validated_runtime_venv
    ),
    code!(
        "terminal_backends.local_pythonpath:_get_hermes_site_packages",
        get_hermes_site_packages
    ),
    code!(
        "terminal_backends.local_pythonpath:_strip_hermes_owned_pythonpath_and_runtime_markers",
        strip_hermes_owned_pythonpath_and_runtime_markers
    ),
    code!(
        "terminal_backends.local_pythonpath:_strip_hermes_owned_pythonpath",
        strip_hermes_owned_pythonpath
    ),
];
