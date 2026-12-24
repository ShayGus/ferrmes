//! `hermes_cli.profiles` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.profiles:_non_exportable_entries`
fn non_exportable_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let contents = locals.take("contents");
        let ignored = call(world, "builtins:set", Args::default()).await?;
        let mut mode = Val::None;
        let mut each_1 = Each::of(world, &contents).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            if (equal(world, &entry, &text("__pycache__")).await?)
                || world
                    .is_true(
                        &world
                            .call(
                                &entry,
                                "endswith",
                                Args::new([Val::tuple([
                                    text(".sock"),
                                    text(".tmp"),
                                    text(".pyc"),
                                    text(".pyo"),
                                ])]),
                            )
                            .await?,
                    )
                    .await?
            {
                world
                    .call(&ignored, "add", Args::new([entry.clone()]))
                    .await?;
                continue;
            }
            let mut done_3 = block(async {
                mode = world
                    .get(
                        &call(
                            world,
                            "os:lstat",
                            Args::new([call(
                                world,
                                "posixpath:join",
                                Args::new([directory.clone(), entry.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                        "st_mode",
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async {
                        world
                            .call(&ignored, "add", Args::new([entry.clone()]))
                            .await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if !(world
                .is_true(&call(world, "stat:S_ISREG", Args::new([mode.clone()])).await?)
                .await?
                || world
                    .is_true(&call(world, "stat:S_ISDIR", Args::new([mode.clone()])).await?)
                    .await?
                || world
                    .is_true(&call(world, "stat:S_ISLNK", Args::new([mode.clone()])).await?)
                    .await?)
            {
                world
                    .call(&ignored, "add", Args::new([entry.clone()]))
                    .await?;
            }
        }
        Ok(ignored.clone())
    })
}

/// `hermes_cli.profiles:_clone_all_copytree_ignore`
fn clone_all_copytree_ignore(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_dir = locals.shared("source_dir");
        let source_resolved = Shared::of(
            world
                .call(&source_dir.get(), "resolve", Args::default())
                .await?,
        );
        let root_exclude = Shared::of(
            call(
                world,
                "builtins:set",
                Args::new([world
                    .look_up("hermes_cli.profiles:_CLONE_ALL_HISTORY_EXCLUDE_ROOT")
                    .await?]),
            )
            .await?,
        );
        if equal(
            world,
            &source_resolved.get(),
            &world
                .call(
                    &call(
                        world,
                        "hermes_cli.profiles:_get_default_hermes_home",
                        Args::default(),
                    )
                    .await?,
                    "resolve",
                    Args::default(),
                )
                .await?,
        )
        .await?
        {
            root_exclude.set(
                change(
                    world,
                    Op::Or,
                    &root_exclude.get(),
                    &world
                        .look_up("hermes_cli.profiles:_CLONE_ALL_DEFAULT_EXCLUDE_ROOT")
                        .await?,
                )
                .await?,
            );
        }
        let ignore = world.closure(
            "hermes_cli.profiles:_clone_all_copytree_ignore.<locals>._ignore",
            &[],
            clone_all_copytree_ignore_ignore,
            vec![
                Param {
                    name: "directory",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "names",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("root_exclude", &root_exclude),
                ("source_dir", &source_dir),
                ("source_resolved", &source_resolved),
            ],
        );
        Ok(ignore.clone())
    })
}

/// `hermes_cli.profiles:_clone_all_copytree_ignore.<locals>._ignore`
fn clone_all_copytree_ignore_ignore(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let names = locals.take("names");
        let root_exclude = locals.shared("root_exclude");
        let source_dir = locals.shared("source_dir");
        let source_resolved = locals.shared("source_resolved");
        let mut at_root = Val::None;
        let mut done_1 = block(async {
            at_root = Val::Bool(
                equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.profiles:Path",
                                Args::new([directory.clone()]),
                            )
                            .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?,
                    &source_resolved.get(),
                )
                .await?,
            );
            Ok(Flow::Next)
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
                done_1 = block(async {
                    at_root = Val::Bool(false);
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
        let ignored = op(
            world,
            Op::Or,
            &call(
                world,
                "hermes_cli.profiles:_non_exportable_entries",
                Args::new([directory.clone(), names.clone()]),
            )
            .await?,
            &call(
                world,
                "hermes_cli.profiles:provider_plugin_snapshot_dir",
                Args::new([directory.clone(), names.clone(), source_dir.get()]),
            )
            .await?,
        )
        .await?;
        if world.is_true(&at_root).await? {
            world
                .call(
                    &ignored,
                    "update",
                    Args::new([op(
                        world,
                        Op::And,
                        &root_exclude.get(),
                        &call(world, "builtins:set", Args::new([names.clone()])).await?,
                    )
                    .await?]),
                )
                .await?;
            world.call(&ignored, "update", Args::new([list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &names).await?;
while let Some(thing_5) = each_4.next(world).await? {
let n = thing_5;
if !(world.is_true(&world.call(&world.look_up("hermes_cli.profiles:_GATEWAY_CONNECTION_STORE_RE").await?, "fullmatch", Args::new([world.call(&n, "casefold", Args::default()).await?])).await?).await? || world.is_true(&call(world, "hermes_cli.profiles:is_proxy_token_path", Args::new([Val::tuple([n.clone()])])).await?).await?) { continue; }
all_3.push(n.clone());
}
all_3 })])).await?;
        }
        Ok(ignored.clone())
    })
}

/// `hermes_cli.profiles:_fold`
fn fold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &parts).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let part = thing_3;
                    all_1.push(world.call(&part, "casefold", Args::default()).await?);
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.profiles:profile_path_is_private`
fn profile_path_is_private(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        let folded = call(
            world,
            "hermes_cli.profiles:_fold",
            Args::new([parts.clone()]),
        )
        .await?;
        if (equal(
            world,
            &call(world, "builtins:len", Args::new([folded.clone()])).await?,
            &Val::Int(1),
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &world.look_up("hermes_cli.profiles:_STORE_COPY_RE").await?,
                            "fullmatch",
                            Args::new([item(world, &folded, &Val::Int(0)).await?]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.profiles:_CREDENTIAL_PATH_PARTS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let store = thing_4;
                if (equal(
                    world,
                    &item(
                        world,
                        &folded,
                        &slice(
                            world,
                            Val::None,
                            call(world, "builtins:len", Args::new([store.clone()])).await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    &store,
                )
                .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `hermes_cli.profiles:profile_path_contains_private_store`
fn profile_path_contains_private_store(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        let folded = call(
            world,
            "hermes_cli.profiles:_fold",
            Args::new([parts.clone()]),
        )
        .await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.profiles:_CREDENTIAL_PATH_PARTS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let store = thing_4;
                if ((ordered(
                    world,
                    &call(world, "builtins:len", Args::new([store.clone()])).await?,
                    &call(world, "builtins:len", Args::new([folded.clone()])).await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                    && (equal(
                        world,
                        &item(
                            world,
                            &store,
                            &slice(
                                world,
                                Val::None,
                                call(world, "builtins:len", Args::new([folded.clone()])).await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                        &folded,
                    )
                    .await?))
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `hermes_cli.profiles:_get_profiles_root`
fn get_profiles_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.profiles:_get_default_hermes_home",
                Args::default(),
            )
            .await?,
            &text("profiles"),
        )
        .await
    })
}

/// `hermes_cli.profiles:_get_default_hermes_home`
fn get_default_hermes_home(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        world
            .call(&get_default_hermes_root, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.profiles:_get_active_profile_path`
fn get_active_profile_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.profiles:_get_default_hermes_home",
                Args::default(),
            )
            .await?,
            &text("active_profile"),
        )
        .await
    })
}

/// `hermes_cli.profiles:_get_wrapper_dir`
fn get_wrapper_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(
                        &world.look_up("hermes_cli.profiles:Path").await?,
                        "home",
                        Args::default(),
                    )
                    .await?,
                &text(".local"),
            )
            .await?,
            &text("bin"),
        )
        .await
    })
}

/// `hermes_cli.profiles:_wrapper_path`
fn wrapper_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.profiles:_get_wrapper_dir",
                Args::default(),
            )
            .await?,
            &if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &alias, ' ', "").await?;
                    shown_1.push_str(".bat");
                    Val::from(shown_1)
                }
            } else {
                alias.clone()
            },
        )
        .await
    })
}

/// `hermes_cli.profiles:_find_our_wrapper`
fn find_our_wrapper(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        let candidates =
            if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                list(vec![
                    call(
                        world,
                        "hermes_cli.profiles:_wrapper_path",
                        Args::new([alias.clone()]),
                    )
                    .await?,
                    op(
                        world,
                        Op::Div,
                        &call(
                            world,
                            "hermes_cli.profiles:_get_wrapper_dir",
                            Args::default(),
                        )
                        .await?,
                        &alias,
                    )
                    .await?,
                ])
            } else {
                list(vec![
                    call(
                        world,
                        "hermes_cli.profiles:_wrapper_path",
                        Args::new([alias.clone()]),
                    )
                    .await?,
                ])
            };
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &candidates).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let p = thing_4;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.profiles:_is_our_wrapper",
                            Args::new([p.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                found_1 = Some(p.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `hermes_cli.profiles:_is_our_wrapper`
fn is_our_wrapper(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([path.clone()]).with("encoding", text("utf-8-sig")),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let f = entered_4;
                return Ok(Flow::Return(Val::Bool(
                    contains(
                        world,
                        &world
                            .call(
                                &f,
                                "read",
                                Args::new([world
                                    .look_up("hermes_cli.profiles:_WRAPPER_READ_LIMIT")
                                    .await?]),
                            )
                            .await?,
                        &text("hermes -p"),
                    )
                    .await?,
                )));
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_missing_profile_error`
fn missing_profile_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canon = locals.take("canon");
        let profile_dir = locals.take("profile_dir");
        let missing = {
            let mut shown_1 = String::new();
            shown_1.push_str("Profile '");
            shown_1 += &shown(world, &canon, ' ', "").await?;
            shown_1.push_str("' does not exist. Create it with: hermes profile create ");
            shown_1 += &shown(world, &canon, ' ', "").await?;
            Val::from(shown_1)
        };
        call(
            world,
            "builtins:FileNotFoundError",
            Args::new([{
                let first_2 = call(
                    world,
                    "hermes_cli.profiles:delete_incomplete_message",
                    Args::new([canon.clone(), profile_dir.clone()]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    missing.clone()
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.profiles:_unknown_profile_error`
fn unknown_profile_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canon = locals.take("canon");
        call(
            world,
            "builtins:FileNotFoundError",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("No profile named '");
                shown_1 += &shown(world, &canon, ' ', "").await?;
                shown_1.push_str("'. See your profiles with: hermes profile list");
                Val::from(shown_1)
            }]),
        )
        .await
    })
}

/// `hermes_cli.profiles:_profile_exists_error`
fn profile_exists_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canon = locals.take("canon");
        let profile_dir = locals.take("profile_dir");
        call(world, "builtins:FileExistsError", Args::new([{ let first_2 = call(world, "hermes_cli.profiles:delete_incomplete_message", Args::new([canon.clone(), profile_dir.clone()])).await?;
if world.is_true(&first_2).await? { first_2 } else { { let mut shown_1 = String::new();
shown_1.push_str("A profile named '");
shown_1 += &shown(world, &canon, ' ', "").await?;
shown_1.push_str("' already exists. Switch to it with `hermes profile use ");
shown_1 += &shown(world, &canon, ' ', "").await?;
shown_1.push_str("`, see all profiles with `hermes profile list`, or choose a different name.");
Val::from(shown_1) } } }])).await
    })
}

/// `hermes_cli.profiles:_suggest_profile_name`
fn suggest_profile_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let candidate = item(
            world,
            &world
                .call(
                    &call(
                        world,
                        "re:sub",
                        Args::new([
                            text("[^a-z0-9_-]+"),
                            text("-"),
                            world
                                .call(
                                    &world.call(&name, "strip", Args::default()).await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                    "strip",
                    Args::new([text("-_")]),
                )
                .await?,
            &slice(world, Val::None, Val::Int(64), Val::None).await?,
        )
        .await?;
        Ok(
            if world
                .is_true(
                    &world
                        .call(
                            &world.look_up("hermes_cli.profiles:_PROFILE_ID_RE").await?,
                            "match",
                            Args::new([candidate.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                candidate.clone()
            } else {
                text("my-work")
            },
        )
    })
}

/// `hermes_cli.profiles:_invalid_profile_name_error`
fn invalid_profile_name_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let suggestion = call(
            world,
            "hermes_cli.profiles:_suggest_profile_name",
            Args::new([name.clone()]),
        )
        .await?;
        call(
            world,
            "builtins:ValueError",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &name, 'r', "").await?;
                shown_1.push_str(" is not a valid profile name. ");
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.profiles:_PROFILE_NAME_RULE")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" (for example: ");
                shown_1 += &shown(world, &suggestion, ' ', "").await?;
                shown_1.push_str("). Then run `hermes profile create ");
                shown_1 += &shown(world, &suggestion, ' ', "").await?;
                shown_1.push_str("`.");
                Val::from(shown_1)
            }]),
        )
        .await
    })
}

/// `hermes_cli.profiles:normalize_profile_name`
fn normalize_profile_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        if !(world
            .is_instance(&name, &world.name("builtins:str")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("profile name must be a string, got ");
                        shown_1 += &shown(
                            world,
                            &world
                                .get(
                                    &call(world, "builtins:type", Args::new([name.clone()]))
                                        .await?,
                                    "__name__",
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(": ");
                        shown_1 += &shown(world, &name, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let stripped = world.call(&name, "strip", Args::default()).await?;
        if !world.is_true(&stripped).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("profile name cannot be empty")]),
                )
                .await?,
            )
            .await);
        }
        if equal(
            world,
            &world.call(&stripped, "casefold", Args::default()).await?,
            &text("default"),
        )
        .await?
        {
            return Ok(text("default"));
        }
        world.call(&stripped, "lower", Args::default()).await
    })
}

/// `hermes_cli.profiles:validate_profile_name`
fn validate_profile_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        if equal(world, &name, &text("default")).await? {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.profiles:_PROFILE_ID_RE").await?,
                        "match",
                        Args::new([name.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.profiles:_invalid_profile_name_error",
                    Args::new([name.clone()]),
                )
                .await?,
            )
            .await);
        }
        if contains(
            world,
            &world.look_up("hermes_cli.profiles:_RESERVED_NAMES").await?,
            &name,
        )
        .await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Profile name ");
shown_1 += &shown(world, &name, 'r', "").await?;
shown_1.push_str(" is reserved — it collides with either the Hermes installation itself or a common system binary.  Pick a different name.");
Val::from(shown_1) }])).await?).await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:validate_alias_name`
fn validate_alias_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.profiles:_PROFILE_ID_RE").await?,
                        "match",
                        Args::new([name.clone()]),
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
                        shown_1.push_str("Invalid alias name ");
                        shown_1 += &shown(world, &name, 'r', "").await?;
                        shown_1.push_str(". ");
                        shown_1 += &shown(
                            world,
                            &world
                                .look_up("hermes_cli.profiles:_PROFILE_NAME_RULE")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(".");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_canon_valid`
fn canon_valid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let canon = call(
            world,
            "hermes_cli.profiles:normalize_profile_name",
            Args::new([name.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.profiles:validate_profile_name",
            Args::new([canon.clone()]),
        )
        .await?;
        Ok(canon.clone())
    })
}

/// `hermes_cli.profiles:_existing_profile_dir`
fn existing_profile_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let canon = call(
            world,
            "hermes_cli.profiles:_canon_valid",
            Args::new([name.clone()]),
        )
        .await?;
        let profile_dir = call(
            world,
            "hermes_cli.profiles:get_profile_dir",
            Args::new([canon.clone()]),
        )
        .await?;
        if !(world
            .is_true(&world.call(&profile_dir, "is_dir", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.profiles:_unknown_profile_error",
                    Args::new([canon.clone()]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([canon.clone(), profile_dir.clone()]))
    })
}

/// `hermes_cli.profiles:get_profile_dir`
fn get_profile_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let canon = call(
            world,
            "hermes_cli.profiles:normalize_profile_name",
            Args::new([name.clone()]),
        )
        .await?;
        if equal(world, &canon, &text("default")).await? {
            return call(
                world,
                "hermes_cli.profiles:_get_default_hermes_home",
                Args::default(),
            )
            .await;
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.profiles:_PROFILE_ID_RE").await?,
                        "match",
                        Args::new([canon.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.profiles:_invalid_profile_name_error",
                    Args::new([canon.clone()]),
                )
                .await?,
            )
            .await);
        }
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.profiles:_get_profiles_root",
                Args::default(),
            )
            .await?,
            &canon,
        )
        .await
    })
}

/// `hermes_cli.profiles:profile_exists`
fn profile_exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mut canon = Val::None;
        let mut profile_dir = Val::None;
        let mut done_1 = block(async {
            canon = call(
                world,
                "hermes_cli.profiles:normalize_profile_name",
                Args::new([name.clone()]),
            )
            .await?;
            profile_dir = call(
                world,
                "hermes_cli.profiles:get_profile_dir",
                Args::new([canon.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        if equal(world, &canon, &text("default")).await? {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "hermes_cli.profiles:named_profile_is_live",
            Args::new([profile_dir.clone()]),
        )
        .await
    })
}

/// `hermes_cli.profiles:profile_matches_home`
fn profile_matches_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mut home = locals.take("home");
        let mut done_1 = block(async {
            let target = call(
                world,
                "hermes_cli.profiles:get_profile_dir",
                Args::new([name.clone()]),
            )
            .await?;
            if home.is_none() {
                let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
                home = world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?;
            }
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.profiles:Path",
                                        Args::new([target.clone()]),
                                    )
                                    .await?,
                                    "expanduser",
                                    Args::default(),
                                )
                                .await?,
                            "resolve",
                            Args::default().with("strict", Val::Bool(false)),
                        )
                        .await?,
                    &world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.profiles:Path",
                                        Args::new([home.clone()]),
                                    )
                                    .await?,
                                    "expanduser",
                                    Args::default(),
                                )
                                .await?,
                            "resolve",
                            Args::default().with("strict", Val::Bool(false)),
                        )
                        .await?,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_iter_named_profile_dirs`
fn iter_named_profile_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let incomplete_only = locals.take("incomplete_only");
        let eligible = if world.is_true(&incomplete_only).await? {
            world
                .look_up("hermes_cli.profiles:named_profile_delete_incomplete")
                .await?
        } else {
            world
                .look_up("hermes_cli.profiles:named_profile_is_live")
                .await?
        };
        let profiles_root = call(
            world,
            "hermes_cli.profiles:_get_profiles_root",
            Args::default(),
        )
        .await?;
        let mut entries = Val::None;
        let mut done_1 = block(async {
            if !(world
                .is_true(
                    &world
                        .call(&profiles_root, "is_dir", Args::default())
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(list(vec![])));
            }
            entries = call(
                world,
                "builtins:sorted",
                Args::new([world
                    .call(&profiles_root, "iterdir", Args::default())
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:PermissionError")?).await? {
                let denied = Val::from(error_2.clone());
                done_1 = block(async {
                    let own = call(
                        world,
                        "hermes_cli.profiles:own_profile_dir_when_unlistable",
                        Args::new([profiles_root.clone(), denied.clone()])
                            .with("live_only", Val::Bool(true)),
                    )
                    .await?;
                    return Ok(Flow::Return(if world.is_true(&incomplete_only).await? {
                        list(vec![])
                    } else {
                        own.clone()
                    }));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &entries).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let entry = thing_5;
                if !((!equal(world, &world.get(&entry, "name").await?, &text("default")).await?)
                    && world
                        .is_true(
                            &world
                                .call(
                                    &world.look_up("hermes_cli.profiles:_PROFILE_ID_RE").await?,
                                    "match",
                                    Args::new([world.get(&entry, "name").await?]),
                                )
                                .await?,
                        )
                        .await?
                    && world
                        .is_true(
                            &world
                                .call(&eligible, "__call__", Args::new([entry.clone()]))
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_3.push(entry.clone());
            }
            all_3
        }))
    })
}

/// `hermes_cli.profiles:list_profile_names`
fn list_profile_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let names = list(vec![text("default")]);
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
                    &names,
                    "extend",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &call(
                                world,
                                "hermes_cli.profiles:_iter_named_profile_dirs",
                                Args::default(),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let entry = thing_5;
                            all_3.push(world.get(&entry, "name").await?);
                        }
                        all_3
                    })]),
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
        Ok(names.clone())
    })
}

/// `hermes_cli.profiles:check_alias_collision`
fn check_alias_collision(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let canon = call(
            world,
            "hermes_cli.profiles:normalize_profile_name",
            Args::new([name.clone()]),
        )
        .await?;
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.profiles:validate_alias_name",
                Args::new([canon.clone()]),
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
                    return Ok(Flow::Return(
                        call(world, "builtins:str", Args::new([exc.clone()])).await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if contains(
            world,
            &world.look_up("hermes_cli.profiles:_RESERVED_NAMES").await?,
            &canon,
        )
        .await?
        {
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("'");
                shown_3 += &shown(world, &canon, ' ', "").await?;
                shown_3.push_str("' is a reserved name");
                Val::from(shown_3)
            });
        }
        if contains(
            world,
            &world
                .look_up("hermes_cli.profiles:_HERMES_SUBCOMMANDS")
                .await?,
            &canon,
        )
        .await?
        {
            return Ok({
                let mut shown_4 = String::new();
                shown_4.push_str("'");
                shown_4 += &shown(world, &canon, ' ', "").await?;
                shown_4.push_str("' conflicts with a hermes subcommand");
                Val::from(shown_4)
            });
        }
        let list_memory_provider_names = world
            .look_up("plugins.memory:list_memory_provider_names")
            .await?;
        if contains(
            world,
            &world
                .call(&list_memory_provider_names, "__call__", Args::default())
                .await?,
            &canon,
        )
        .await?
        {
            return Ok({
                let mut shown_5 = String::new();
                shown_5.push_str("'");
                shown_5 += &shown(world, &canon, ' ', "").await?;
                shown_5.push_str("' conflicts with the `hermes ");
                shown_5 += &shown(world, &canon, ' ', "").await?;
                shown_5.push_str("` memory provider command");
                Val::from(shown_5)
            });
        }
        let mut done_6 = block(async {
            let result = call(
                world,
                "subprocess:run",
                Args::new([list(vec![
                    if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                        text("where")
                    } else {
                        text("which")
                    },
                    canon.clone(),
                ])])
                .with("capture_output", Val::Bool(true))
                .with("text", Val::Bool(true))
                .with("encoding", text("utf-8"))
                .with("errors", text("replace"))
                .with("timeout", Val::Int(5))
                .with("check", Val::Bool(false)),
            )
            .await?;
            if equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?
            {
                let existing_path = item(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &world.get(&result, "stdout").await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            "splitlines",
                            Args::default(),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?;
                let expected = call(
                    world,
                    "hermes_cli.profiles:_wrapper_path",
                    Args::new([canon.clone()]),
                )
                .await?;
                if (equal(
                    world,
                    &existing_path,
                    &call(world, "builtins:str", Args::new([expected.clone()])).await?,
                )
                .await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.profiles:_is_our_wrapper",
                                Args::new([expected.clone()]),
                            )
                            .await?,
                        )
                        .await?
                {
                    return Ok(Flow::Return(Val::None));
                }
                return Ok(Flow::Return({
                    let mut shown_7 = String::new();
                    shown_7.push_str("'");
                    shown_7 += &shown(world, &canon, ' ', "").await?;
                    shown_7.push_str("' conflicts with an existing command (");
                    shown_7 += &shown(world, &existing_path, ' ', "").await?;
                    shown_7.push_str(")");
                    Val::from(shown_7)
                }));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_6 {
            let error_8 = error_8.clone();
            if takes(
                world,
                &error_8,
                &Val::tuple([
                    world.name("builtins:FileNotFoundError")?,
                    world.look_up("subprocess:TimeoutExpired").await?,
                ]),
            )
            .await?
            {
                done_6 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_is_wrapper_dir_in_path`
fn is_wrapper_dir_in_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .call(
                        &call(world, "os:environ.get", Args::new([text("PATH"), text("")])).await?,
                        "split",
                        Args::new([world.look_up("os:pathsep").await?]),
                    )
                    .await?,
                &call(
                    world,
                    "builtins:str",
                    Args::new([call(
                        world,
                        "hermes_cli.profiles:_get_wrapper_dir",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.profiles:create_wrapper_script`
fn create_wrapper_script(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let target = locals.take("target");
        let canon = call(
            world,
            "hermes_cli.profiles:normalize_profile_name",
            Args::new([name.clone()]),
        )
        .await?;
        let profile = if world.is_true(&target).await? {
            call(
                world,
                "hermes_cli.profiles:normalize_profile_name",
                Args::new([target.clone()]),
            )
            .await?
        } else {
            canon.clone()
        };
        call(
            world,
            "hermes_cli.profiles:validate_alias_name",
            Args::new([canon.clone()]),
        )
        .await?;
        let wrapper_dir = call(
            world,
            "hermes_cli.profiles:_get_wrapper_dir",
            Args::default(),
        )
        .await?;
        let mut e = Val::None;
        let mut done_1 = block(async {
            world
                .call(
                    &wrapper_dir,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                e = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("⚠ Could not create ");
                            shown_3 += &shown(world, &wrapper_dir, ' ', "").await?;
                            shown_3.push_str(": ");
                            shown_3 += &shown(world, &e, ' ', "").await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?;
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
        let wrapper_path = call(
            world,
            "hermes_cli.profiles:_wrapper_path",
            Args::new([canon.clone()]),
        )
        .await?;
        let mut done_4 = block(async {
            if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                world
                    .call(
                        &wrapper_path,
                        "write_text",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("@echo off\r\nhermes -p ");
                            shown_5 += &shown(world, &profile, ' ', "").await?;
                            shown_5.push_str(" %*\r\n");
                            Val::from(shown_5)
                        }])
                        .with("encoding", text("utf-8")),
                    )
                    .await?;
            } else {
                let hermes_exe = {
                    let first_6 = call(world, "shutil:which", Args::new([text("hermes")])).await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        text("hermes")
                    }
                };
                world
                    .call(
                        &wrapper_path,
                        "write_text",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("#!/bin/sh\nexec ");
                            shown_7 += &shown(
                                world,
                                &call(world, "shlex:quote", Args::new([hermes_exe.clone()]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_7.push_str(" -p ");
                            shown_7 += &shown(world, &profile, ' ', "").await?;
                            shown_7.push_str(" \"$@\"\n");
                            Val::from(shown_7)
                        }])
                        .with("encoding", text("utf-8")),
                    )
                    .await?;
                world
                    .call(
                        &wrapper_path,
                        "chmod",
                        Args::new([op(
                            world,
                            Op::Or,
                            &op(
                                world,
                                Op::Or,
                                &op(
                                    world,
                                    Op::Or,
                                    &world
                                        .get(
                                            &world
                                                .call(&wrapper_path, "stat", Args::default())
                                                .await?,
                                            "st_mode",
                                        )
                                        .await?,
                                    &world.look_up("stat:S_IEXEC").await?,
                                )
                                .await?,
                                &world.look_up("stat:S_IXGRP").await?,
                            )
                            .await?,
                            &world.look_up("stat:S_IXOTH").await?,
                        )
                        .await?]),
                    )
                    .await?;
            }
            return Ok(Flow::Return(wrapper_path.clone()));
        })
        .await;
        if let Err(error_8) = &done_4 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                e = Val::from(error_8.clone());
                done_4 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("⚠ Could not create wrapper at ");
                            shown_9 += &shown(world, &wrapper_path, ' ', "").await?;
                            shown_9.push_str(": ");
                            shown_9 += &shown(world, &e, ' ', "").await?;
                            Val::from(shown_9)
                        }]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:remove_wrapper_script`
fn remove_wrapper_script(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let canon = call(
            world,
            "hermes_cli.profiles:normalize_profile_name",
            Args::new([name.clone()]),
        )
        .await?;
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.profiles:validate_alias_name",
                Args::new([canon.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        let wrapper_path = call(
            world,
            "hermes_cli.profiles:_find_our_wrapper",
            Args::new([canon.clone()]),
        )
        .await?;
        if wrapper_path.is_none() {
            return Ok(Val::Bool(false));
        }
        let scope_3 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            world.call(&wrapper_path, "unlink", Args::default()).await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.profiles:find_alias_for_profile`
fn find_alias_for_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_name = locals.take("profile_name");
        world
            .call(
                &call(
                    world,
                    "hermes_cli.profiles:build_alias_map",
                    Args::default(),
                )
                .await?,
                "get",
                Args::new([call(
                    world,
                    "hermes_cli.profiles:normalize_profile_name",
                    Args::new([profile_name.clone()]),
                )
                .await?]),
            )
            .await
    })
}

/// `hermes_cli.profiles:build_alias_map`
fn build_alias_map(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wrapper_dir = call(
            world,
            "hermes_cli.profiles:_get_wrapper_dir",
            Args::default(),
        )
        .await?;
        let result = NewDict::default().done();
        if !(world
            .is_true(&world.call(&wrapper_dir, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(result.clone());
        }
        let is_windows =
            Val::Bool(equal(world, &world.look_up("sys:platform").await?, &text("win32")).await?);
        let prefix = text("hermes -p ");
        let mut f = Val::None;
        let mut content = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world.call(&wrapper_dir, "iterdir", Args::default()).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            if !(world
                .is_true(&world.call(&entry, "is_file", Args::default()).await?)
                .await?)
            {
                continue;
            }
            if world.is_true(&world.get(&entry, "suffix").await?).await?
                && !(world.is_true(&is_windows).await?
                    && (equal(world, &world.get(&entry, "suffix").await?, &text(".bat")).await?))
            {
                continue;
            }
            let mut done_3 = block(async {
                let scope_4 = call(
                    world,
                    "builtins:open",
                    Args::new([entry.clone(), text("r")])
                        .with("encoding", text("utf-8-sig"))
                        .with("errors", text("strict")),
                )
                .await?;
                let entered_6 = enter(world, &scope_4).await?;
                let done_5 = block(async {
                    f = entered_6;
                    content = world
                        .call(
                            &f,
                            "read",
                            Args::new([world
                                .look_up("hermes_cli.profiles:_WRAPPER_READ_LIMIT")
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
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_3 {
                let error_7 = error_7.clone();
                if takes(
                    world,
                    &error_7,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:UnicodeDecodeError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let idx = world
                .call(&content, "find", Args::new([prefix.clone()]))
                .await?;
            if equal(world, &idx, &Val::Int(-1)).await? {
                continue;
            }
            let rest = item(
                world,
                &content,
                &slice(
                    world,
                    op(
                        world,
                        Op::Add,
                        &idx,
                        &call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                    )
                    .await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?;
            let mut canon = if world
                .is_true(&world.call(&rest, "strip", Args::default()).await?)
                .await?
            {
                world
                    .call(
                        &item(
                            world,
                            &world
                                .call(&rest, "split", Args::new([Val::None, Val::Int(1)]))
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            };
            if !world.is_true(&canon).await? {
                continue;
            }
            canon = call(
                world,
                "hermes_cli.profiles:normalize_profile_name",
                Args::new([canon.clone()]),
            )
            .await?;
            let alias = if world.is_true(&is_windows).await? {
                world.get(&entry, "stem").await?
            } else {
                world.get(&entry, "name").await?
            };
            if equal(world, &alias, &canon).await? {
                world
                    .call(
                        &result,
                        "setdefault",
                        Args::new([canon.clone(), alias.clone()]),
                    )
                    .await?;
            } else {
                put_item(world, &result, &canon, alias.clone()).await?;
            }
        }
        Ok(result.clone())
    })
}

/// `hermes_cli.profiles:_load_yaml_dict`
fn load_yaml_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !(world
            .is_true(&world.call(&path, "is_file", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut data = Val::None;
        let mut done_1 = block(async {
            let yaml = world.look_up("hermes_yaml").await?;
            data = {
                let first_2 = world
                    .call(
                        &yaml,
                        "safe_load",
                        Args::new([world
                            .call(
                                &path,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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
        Ok(
            if world
                .is_instance(&data, &world.name("builtins:dict")?)
                .await?
            {
                data.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.profiles:_read_distribution_meta`
fn read_distribution_meta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.shared("profile_dir");
        let read = world.closure(
            "hermes_cli.profiles:_read_distribution_meta.<locals>._read",
            &[],
            read_distribution_meta_read,
            vec![],
            &[("profile_dir", &profile_dir)],
        );
        call(
            world,
            "hermes_cli.profiles:_cached_profile_read",
            Args::new([
                op(
                    world,
                    Op::Div,
                    &profile_dir.get(),
                    &text("distribution.yaml"),
                )
                .await?,
                text("distribution"),
                read.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.profiles:_read_distribution_meta.<locals>._read`
fn read_distribution_meta_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.shared("profile_dir");
        let data = call(
            world,
            "hermes_cli.profiles:_load_yaml_dict",
            Args::new([op(
                world,
                Op::Div,
                &profile_dir.get(),
                &text("distribution.yaml"),
            )
            .await?]),
        )
        .await?;
        if data.is_none() {
            return Ok(Val::tuple([Val::None, Val::None, Val::None]));
        }
        Ok(Val::tuple([
            world.call(&data, "get", Args::new([text("name")])).await?,
            world
                .call(&data, "get", Args::new([text("version")]))
                .await?,
            world
                .call(&data, "get", Args::new([text("source")]))
                .await?,
        ]))
    })
}

/// `hermes_cli.profiles:_read_config_model`
fn read_config_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let config_path = Shared::of(op(world, Op::Div, &profile_dir, &text("config.yaml")).await?);
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.profiles:config_exists",
                    Args::new([config_path.get()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        let read = world.closure(
            "hermes_cli.profiles:_read_config_model.<locals>._read",
            &[],
            read_config_model_read,
            vec![],
            &[("config_path", &config_path)],
        );
        call(
            world,
            "hermes_cli.profiles:_cached_profile_read",
            Args::new([
                config_path.get(),
                text("config-model"),
                read.clone(),
                world
                    .look_up("hermes_cli.profiles:config_cache_version_or_none")
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.profiles:_read_config_model.<locals>._read`
fn read_config_model_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.shared("config_path");
        let mut done_1 = block(async {
            let read_user_config_raw = world
                .look_up("hermes_cli.config:read_user_config_raw")
                .await?;
            let model_cfg = world
                .call(
                    &world
                        .call(
                            &read_user_config_raw,
                            "__call__",
                            Args::new([config_path.get()]),
                        )
                        .await?,
                    "get",
                    Args::new([text("model"), NewDict::default().done()]),
                )
                .await?;
            if world
                .is_instance(&model_cfg, &world.name("builtins:str")?)
                .await?
            {
                return Ok(Flow::Return(Val::tuple([model_cfg.clone(), Val::None])));
            }
            if world
                .is_instance(&model_cfg, &world.name("builtins:dict")?)
                .await?
            {
                return Ok(Flow::Return(Val::tuple([
                    {
                        let first_2 = world
                            .call(&model_cfg, "get", Args::new([text("default")]))
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            world
                                .call(&model_cfg, "get", Args::new([text("model")]))
                                .await?
                        }
                    },
                    world
                        .call(&model_cfg, "get", Args::new([text("provider")]))
                        .await?,
                ])));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([Val::None, Val::None]))
    })
}

/// `hermes_cli.profiles:_seed_model_config`
fn seed_model_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let config_path = op(world, Op::Div, &profile_dir, &text("config.yaml")).await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.profiles:config_exists",
                    Args::new([config_path.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            let atomic_config_write = world
                .look_up("hermes_cli.config:atomic_config_write")
                .await?;
            let read_user_config_raw = world
                .look_up("hermes_cli.config:read_user_config_raw")
                .await?;
            let launch_model_seed = world
                .look_up("hermes_cli.profile_model_seed:launch_model_seed")
                .await?;
            let source = op(
                world,
                Op::Div,
                &world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?,
                &text("config.yaml"),
            )
            .await?;
            let seed = if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.profiles:config_exists",
                        Args::new([source.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &launch_model_seed,
                        "__call__",
                        Args::new([world
                            .call(
                                &read_user_config_raw,
                                "__call__",
                                Args::new([source.clone()]),
                            )
                            .await?]),
                    )
                    .await?
            } else {
                NewDict::default().done()
            };
            if world.is_true(&seed).await? {
                world
                    .call(
                        &atomic_config_write,
                        "__call__",
                        Args::new([config_path.clone(), seed.clone()]),
                    )
                    .await?;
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

/// `hermes_cli.profiles:_check_gateway_running`
fn check_gateway_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let get_running_pid = Shared::of(world.look_up("gateway.status:get_running_pid").await?);
        let resolve_gateway_liveness = world
            .look_up("gateway.status:resolve_gateway_liveness")
            .await?;
        world
            .get(
                &world
                    .call(
                        &resolve_gateway_liveness,
                        "__call__",
                        Args::default()
                            .with("profile_dir", profile_dir.clone())
                            .with("use_cache", Val::Bool(false))
                            .with(
                                "pid_probe",
                                world.closure(
                                    "hermes_cli.profiles:_check_gateway_running.<locals>.<lambda>",
                                    &[],
                                    check_gateway_running_lambda,
                                    vec![Param {
                                        name: "path",
                                        kind: "",
                                        default: None,
                                    }],
                                    &[("get_running_pid", &get_running_pid)],
                                ),
                            ),
                    )
                    .await?,
                "running",
            )
            .await
    })
}

/// `hermes_cli.profiles:_check_gateway_running.<locals>.<lambda>`
fn check_gateway_running_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let get_running_pid = locals.shared("get_running_pid");
        Ok(world
            .call(
                &get_running_pid.get(),
                "__call__",
                Args::new([path.clone()]).with("cleanup_stale", Val::Bool(false)),
            )
            .await?)
    })
}

/// `hermes_cli.profiles:_served_by_running_multiplexer`
fn served_by_running_multiplexer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_name = locals.take("profile_name");
        let mut done_1 = block(async {
            let named_profile_served_by_running_multiplexer = world
                .look_up("hermes_cli.gateway:named_profile_served_by_running_multiplexer")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &named_profile_served_by_running_multiplexer,
                        "__call__",
                        Args::new([profile_name.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_skills_dir_signature`
fn skills_dir_signature(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skills_dir = locals.take("skills_dir");
        let mut sig = Val::None;
        let mut done_1 = block(async {
            sig = world
                .get(
                    &world.call(&skills_dir, "stat", Args::default()).await?,
                    "st_mtime",
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Float(0.0)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
            let scope_4 = call(world, "os:scandir", Args::new([skills_dir.clone()])).await?;
            let entered_6 = enter(world, &scope_4).await?;
            let done_5 = block(async {
                let it = entered_6;
                let mut each_7 = Each::of(world, &it).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let entry = thing_8;
                    let mut done_9 = block(async {
                        if world
                            .is_true(
                                &world
                                    .call(
                                        &entry,
                                        "is_dir",
                                        Args::default().with("follow_symlinks", Val::Bool(false)),
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            sig = call(
                                world,
                                "builtins:max",
                                Args::new([
                                    sig.clone(),
                                    world
                                        .get(
                                            &world
                                                .call(
                                                    &entry,
                                                    "stat",
                                                    Args::default()
                                                        .with("follow_symlinks", Val::Bool(false)),
                                                )
                                                .await?,
                                            "st_mtime",
                                        )
                                        .await?,
                                ]),
                            )
                            .await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_10) = &done_9 {
                        let error_10 = error_10.clone();
                        if takes(world, &error_10, &world.name("builtins:OSError")?).await? {
                            done_9 = block(async {
                                return Ok(Flow::Continue);
                            })
                            .await;
                        }
                    }
                    match done_9? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_3 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
                done_3 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(sig.clone())
    })
}

/// `hermes_cli.profiles:_walk_skill_count`
fn walk_skill_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skills_dir = locals.take("skills_dir");
        let iter_skill_index_files = world
            .look_up("agent.skill_utils:iter_skill_index_files")
            .await?;
        call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &iter_skill_index_files,
                            "__call__",
                            Args::new([skills_dir.clone(), text("SKILL.md")]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let _unused = thing_3;
                    all_1.push(Val::Int(1));
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.profiles:_count_skills`
fn count_skills(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let skills_dir = op(world, Op::Div, &profile_dir, &text("skills")).await?;
        if !(world
            .is_true(&world.call(&skills_dir, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(Val::Int(0));
        }
        let key = call(world, "builtins:str", Args::new([skills_dir.clone()])).await?;
        let mut signature = call(
            world,
            "hermes_cli.profiles:_skills_dir_signature",
            Args::new([skills_dir.clone()]),
        )
        .await?;
        let mut cached = world
            .call(
                &world
                    .look_up("hermes_cli.profiles:_SKILL_COUNT_CACHE")
                    .await?,
                "get",
                Args::new([key.clone()]),
            )
            .await?;
        if !cached.is_none()
            && (equal(
                world,
                &item(world, &cached, &Val::Int(0)).await?,
                &signature,
            )
            .await?)
            && (ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "time:time", Args::default()).await?,
                    &item(world, &cached, &Val::Int(1)).await?,
                )
                .await?,
                &world
                    .look_up("hermes_cli.profiles:_SKILL_COUNT_TTL_SECONDS")
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return item(world, &cached, &Val::Int(2)).await;
        }
        let mut scan_lock = Val::None;
        let scope_1 = world
            .look_up("hermes_cli.profiles:_SKILL_COUNT_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            scan_lock = world
                .call(
                    &world
                        .look_up("hermes_cli.profiles:_SKILL_COUNT_SCAN_LOCKS")
                        .await?,
                    "setdefault",
                    Args::new([
                        key.clone(),
                        call(world, "threading:Lock", Args::default()).await?,
                    ]),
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
        let scope_3 = scan_lock.clone();
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            signature = call(
                world,
                "hermes_cli.profiles:_skills_dir_signature",
                Args::new([skills_dir.clone()]),
            )
            .await?;
            cached = world
                .call(
                    &world
                        .look_up("hermes_cli.profiles:_SKILL_COUNT_CACHE")
                        .await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if !cached.is_none()
                && (equal(
                    world,
                    &item(world, &cached, &Val::Int(0)).await?,
                    &signature,
                )
                .await?)
                && (ordered(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "time:time", Args::default()).await?,
                        &item(world, &cached, &Val::Int(1)).await?,
                    )
                    .await?,
                    &world
                        .look_up("hermes_cli.profiles:_SKILL_COUNT_TTL_SECONDS")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                return Ok(Flow::Return(item(world, &cached, &Val::Int(2)).await?));
            }
            let count = call(
                world,
                "hermes_cli.profiles:_walk_skill_count",
                Args::new([skills_dir.clone()]),
            )
            .await?;
            let new_5 = Val::tuple([
                signature.clone(),
                call(world, "time:time", Args::default()).await?,
                count.clone(),
            ]);
            put_item(
                world,
                &world
                    .look_up("hermes_cli.profiles:_SKILL_COUNT_CACHE")
                    .await?,
                &key,
                new_5,
            )
            .await?;
            return Ok(Flow::Return(count.clone()));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_cached_skill_count`
fn cached_skill_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let key = call(
            world,
            "builtins:str",
            Args::new([op(world, Op::Div, &profile_dir, &text("skills")).await?]),
        )
        .await?;
        let now = call(world, "time:time", Args::default()).await?;
        let mut due = Val::None;
        let scope_1 = world
            .look_up("hermes_cli.profiles:_SKILL_COUNT_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            due = Val::Bool(
                ordered(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.profiles:_SKILL_COUNT_NEXT_CHECK")
                                .await?,
                            "get",
                            Args::new([key.clone(), Val::Float(0.0)]),
                        )
                        .await?,
                    &now,
                    std::cmp::Ordering::is_le,
                )
                .await?,
            );
            if world.is_true(&due).await? {
                let new_3 = op(
                    world,
                    Op::Add,
                    &now,
                    &world
                        .look_up("hermes_cli.profiles:_SKILL_COUNT_RECHECK_SECONDS")
                        .await?,
                )
                .await?;
                put_item(
                    world,
                    &world
                        .look_up("hermes_cli.profiles:_SKILL_COUNT_NEXT_CHECK")
                        .await?,
                    &key,
                    new_3,
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&due).await? {
            world
                .call(
                    &call(
                        world,
                        "threading:Thread",
                        Args::default()
                            .with(
                                "target",
                                world.look_up("hermes_cli.profiles:_count_skills").await?,
                            )
                            .with("args", Val::tuple([profile_dir.clone()]))
                            .with("name", text("hermes-skill-count"))
                            .with("daemon", Val::Bool(true)),
                    )
                    .await?,
                    "start",
                    Args::default(),
                )
                .await?;
        }
        let cached = world
            .call(
                &world
                    .look_up("hermes_cli.profiles:_SKILL_COUNT_CACHE")
                    .await?,
                "get",
                Args::new([key.clone()]),
            )
            .await?;
        Ok(if !cached.is_none() {
            item(world, &cached, &Val::Int(2)).await?
        } else {
            Val::Int(0)
        })
    })
}

/// `hermes_cli.profiles:read_profile_meta`
fn read_profile_meta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.shared("profile_dir");
        let read = world.closure(
            "hermes_cli.profiles:read_profile_meta.<locals>._read",
            &[],
            read_profile_meta_read,
            vec![],
            &[("profile_dir", &profile_dir)],
        );
        let meta = call(
            world,
            "builtins:dict",
            Args::new([call(
                world,
                "hermes_cli.profiles:_cached_profile_read",
                Args::new([
                    op(world, Op::Div, &profile_dir.get(), &text("profile.yaml")).await?,
                    text("profile-meta"),
                    read.clone(),
                ]),
            )
            .await?]),
        )
        .await?;
        put_item(
            world,
            &meta,
            &text("previous_names"),
            call(
                world,
                "builtins:list",
                Args::new([item(world, &meta, &text("previous_names")).await?]),
            )
            .await?,
        )
        .await?;
        put_item(
            world,
            &meta,
            &text("ui_meta"),
            call(
                world,
                "json:loads",
                Args::new([item(world, &meta, &text("ui_meta")).await?]),
            )
            .await?,
        )
        .await?;
        Ok(meta.clone())
    })
}

/// `hermes_cli.profiles:read_profile_meta.<locals>._read`
fn read_profile_meta_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.shared("profile_dir");
        let data = {
            let first_1 = call(
                world,
                "hermes_cli.profiles:_load_yaml_dict",
                Args::new([op(world, Op::Div, &profile_dir.get(), &text("profile.yaml")).await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let ui_meta = if world
            .is_instance(
                &world
                    .call(&data, "get", Args::new([text("ui_meta")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world
                .call(&data, "get", Args::new([text("ui_meta")]))
                .await?
        } else {
            NewDict::default().done()
        };
        let bots = if world
            .is_instance(
                &world
                    .call(&ui_meta, "get", Args::new([text("hermes-bots")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world
                .call(&ui_meta, "get", Args::new([text("hermes-bots")]))
                .await?
        } else {
            NewDict::default().done()
        };
        Ok({
            let new_2 = NewDict::default();
            new_2.put(
                text("description"),
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_3 = world
                                    .call(&data, "get", Args::new([text("description")]))
                                    .await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            );
            new_2.put(
                text("description_auto"),
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &data,
                            "get",
                            Args::new([text("description_auto"), Val::Bool(false)]),
                        )
                        .await?]),
                )
                .await?,
            );
            new_2.put(
                text("display_name"),
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_4 = world
                                    .call(&data, "get", Args::new([text("display_name")]))
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            );
            new_2.put(
                text("bot_title"),
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_5 =
                                    world.call(&bots, "get", Args::new([text("title")])).await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            );
            new_2.put(
                text("ui_meta"),
                call(
                    world,
                    "hermes_cli.profiles:json_safe_dumps",
                    Args::new([if world.is_true(&bots).await? {
                        {
                            let new_6 = NewDict::default();
                            new_6.put(text("hermes-bots"), bots.clone());
                            new_6.done()
                        }
                    } else {
                        NewDict::default().done()
                    }]),
                )
                .await?,
            );
            new_2.put(
                text("previous_names"),
                call(
                    world,
                    "hermes_cli.profiles:_clean_previous_names",
                    Args::new([world
                        .call(&data, "get", Args::new([text("previous_names")]))
                        .await?]),
                )
                .await?,
            );
            new_2.done()
        })
    })
}

/// `hermes_cli.profiles:_clean_previous_names`
fn clean_previous_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        if !(world
            .is_instance(&raw, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let cleaned = list(vec![]);
        let seen = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(world, &raw).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let item_ = thing_2;
            let name = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_3 = item_.clone();
                            if world.is_true(&first_3).await? {
                                first_3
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
            if world.is_true(&name).await? && (!contains(world, &seen, &name).await?) {
                world.call(&seen, "add", Args::new([name.clone()])).await?;
                world
                    .call(&cleaned, "append", Args::new([name.clone()]))
                    .await?;
            }
        }
        Ok(cleaned.clone())
    })
}

/// `hermes_cli.profiles:write_profile_meta`
fn write_profile_meta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let description = locals.take("description");
        let description_auto = locals.take("description_auto");
        let display_name = locals.take("display_name");
        let previous_names = locals.take("previous_names");
        if !(world
            .is_true(&world.call(&profile_dir, "is_dir", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:FileNotFoundError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("profile directory does not exist: ");
                        shown_1 += &shown(world, &profile_dir, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let path = op(world, Op::Div, &profile_dir, &text("profile.yaml")).await?;
        let existing = {
            let first_2 = call(
                world,
                "hermes_cli.profiles:_load_yaml_dict",
                Args::new([path.clone()]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                NewDict::default().done()
            }
        };
        if !description.is_none() {
            put_item(
                world,
                &existing,
                &text("description"),
                world.call(&description, "strip", Args::default()).await?,
            )
            .await?;
        }
        if !description_auto.is_none() {
            put_item(
                world,
                &existing,
                &text("description_auto"),
                call(
                    world,
                    "builtins:bool",
                    Args::new([description_auto.clone()]),
                )
                .await?,
            )
            .await?;
        }
        if !display_name.is_none() {
            if world
                .is_true(&world.call(&display_name, "strip", Args::default()).await?)
                .await?
            {
                put_item(
                    world,
                    &existing,
                    &text("display_name"),
                    world.call(&display_name, "strip", Args::default()).await?,
                )
                .await?;
            } else {
                world
                    .call(
                        &existing,
                        "pop",
                        Args::new([text("display_name"), Val::None]),
                    )
                    .await?;
            }
        }
        if !previous_names.is_none() {
            let cleaned = call(
                world,
                "hermes_cli.profiles:_clean_previous_names",
                Args::new([previous_names.clone()]),
            )
            .await?;
            if world.is_true(&cleaned).await? {
                put_item(world, &existing, &text("previous_names"), cleaned.clone()).await?;
            } else {
                world
                    .call(
                        &existing,
                        "pop",
                        Args::new([text("previous_names"), Val::None]),
                    )
                    .await?;
            }
        }
        let atomic_yaml_write = world.look_up("utils:atomic_yaml_write").await?;
        world
            .call(
                &atomic_yaml_write,
                "__call__",
                Args::new([path.clone(), existing.clone()]).with("sort_keys", Val::Bool(false)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:format_profile_label`
fn format_profile_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let display_name = locals.take("display_name");
        let dn = world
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
        Ok(
            if world.is_true(&dn).await? && (!equal(world, &dn, &name).await?) {
                {
                    let mut shown_2 = String::new();
                    shown_2 += &shown(world, &dn, ' ', "").await?;
                    shown_2.push_str(" (");
                    shown_2 += &shown(world, &name, ' ', "").await?;
                    shown_2.push_str(")");
                    Val::from(shown_2)
                }
            } else {
                name.clone()
            },
        )
    })
}

/// `hermes_cli.profiles:set_profile_display_name`
fn set_profile_display_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_name = locals.take("profile_name");
        let display_name = locals.take("display_name");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.profiles:_existing_profile_dir",
                Args::new([profile_name.clone()]),
            )
            .await?,
        )
        .await?;
        let _canon = part_1;
        let profile_dir = part_2;
        let cleaned = world
            .call(
                &{
                    let first_3 = display_name.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([cleaned.clone()])).await?,
            &Val::Int(64),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("Display name too long (");
                        shown_4 += &shown(
                            world,
                            &call(world, "builtins:len", Args::new([cleaned.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str(" chars, max 64).");
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "hermes_cli.profiles:write_profile_meta",
            Args::new([profile_dir.clone()]).with("display_name", cleaned.clone()),
        )
        .await?;
        Ok(cleaned.clone())
    })
}

/// `hermes_cli.profiles:_profile_info`
fn profile_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let path = locals.take("path");
        let is_default = locals.take("is_default");
        let alias_name = locals.take("alias_name");
        let lazy_skill_count = locals.take("lazy_skill_count");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.profiles:_read_config_model",
                Args::new([path.clone()]),
            )
            .await?,
        )
        .await?;
        let model = part_1;
        let provider = part_2;
        let [part_3, part_4, part_5] = unpack(
            world,
            &call(
                world,
                "hermes_cli.profiles:_read_distribution_meta",
                Args::new([path.clone()]),
            )
            .await?,
        )
        .await?;
        let dist_name = part_3;
        let dist_version = part_4;
        let dist_source = part_5;
        let meta = call(
            world,
            "hermes_cli.profiles:read_profile_meta",
            Args::new([path.clone()]),
        )
        .await?;
        let alias_path = if world.is_true(&alias_name).await? {
            call(
                world,
                "hermes_cli.profiles:_find_our_wrapper",
                Args::new([alias_name.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        let mut gateway_running = call(
            world,
            "hermes_cli.profiles:_check_gateway_running",
            Args::new([path.clone()]),
        )
        .await?;
        if !world.is_true(&is_default).await? {
            gateway_running = {
                let first_6 = gateway_running.clone();
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    call(
                        world,
                        "hermes_cli.profiles:_served_by_running_multiplexer",
                        Args::new([name.clone()]),
                    )
                    .await?
                }
            };
        }
        let skill_count = if world.is_true(&lazy_skill_count).await? {
            call(
                world,
                "hermes_cli.profiles:_cached_skill_count",
                Args::new([path.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "hermes_cli.profiles:_count_skills",
                Args::new([path.clone()]),
            )
            .await?
        };
        call(
            world,
            "hermes_cli.profiles:ProfileInfo",
            Args::default()
                .with("name", name.clone())
                .with("path", path.clone())
                .with("is_default", is_default.clone())
                .with("gateway_running", gateway_running.clone())
                .with("model", model.clone())
                .with("provider", provider.clone())
                .with(
                    "has_env",
                    world
                        .call(
                            &op(world, Op::Div, &path, &text(".env")).await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .with("skill_count", skill_count.clone())
                .with("alias_path", alias_path.clone())
                .with("alias_name", alias_name.clone())
                .with("distribution_name", dist_name.clone())
                .with("distribution_version", dist_version.clone())
                .with("distribution_source", dist_source.clone())
                .all_named(&meta, world)
                .await?,
        )
        .await
    })
}

/// `hermes_cli.profiles:list_profiles`
fn list_profiles(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lazy_skill_count = locals.take("lazy_skill_count");
        let profiles = list(vec![]);
        let default_home = call(
            world,
            "hermes_cli.profiles:_get_default_hermes_home",
            Args::default(),
        )
        .await?;
        if world
            .is_true(&world.call(&default_home, "is_dir", Args::default()).await?)
            .await?
        {
            world
                .call(
                    &profiles,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.profiles:_profile_info",
                        Args::new([text("default"), default_home.clone()])
                            .with("is_default", Val::Bool(true))
                            .with("lazy_skill_count", lazy_skill_count.clone()),
                    )
                    .await?]),
                )
                .await?;
        }
        let named = call(
            world,
            "hermes_cli.profiles:_iter_named_profile_dirs",
            Args::default(),
        )
        .await?;
        if world.is_true(&named).await? {
            let alias_map = call(
                world,
                "hermes_cli.profiles:build_alias_map",
                Args::default(),
            )
            .await?;
            let mut each_1 = Each::of(world, &named).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let entry = thing_2;
                let alias_name = world
                    .call(
                        &alias_map,
                        "get",
                        Args::new([call(
                            world,
                            "hermes_cli.profiles:normalize_profile_name",
                            Args::new([world.get(&entry, "name").await?]),
                        )
                        .await?]),
                    )
                    .await?;
                world
                    .call(
                        &profiles,
                        "append",
                        Args::new([call(
                            world,
                            "hermes_cli.profiles:_profile_info",
                            Args::new([world.get(&entry, "name").await?, entry.clone()])
                                .with("is_default", Val::Bool(false))
                                .with("alias_name", alias_name.clone())
                                .with("lazy_skill_count", lazy_skill_count.clone()),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        Ok(profiles.clone())
    })
}

/// `hermes_cli.profiles:profile_is_standalone`
fn profile_is_standalone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut home = locals.take("home");
        let yamlerror = world.look_up("hermes_yaml:YAMLError").await?;
        home = call(world, "hermes_cli.profiles:Path", Args::new([home.clone()])).await?;
        let cfg_path = op(world, Op::Div, &home, &text("config.yaml")).await?;
        let key = call(world, "builtins:str", Args::new([home.clone()])).await?;
        let mut signature = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            signature = call(
                world,
                "hermes_cli.profiles:config_cache_version",
                Args::new([cfg_path.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    signature = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
signature = Val::tuple([text("stat-error"), world.get(&exc, "errno").await?]);
if !equal(world, &world.call(&world.look_up("hermes_cli.profiles:_STANDALONE_MEMO").await?, "get", Args::new([key.clone()])).await?, &Val::tuple([signature.clone(), Val::Bool(false)])).await? {
world.call(&world.look_up("hermes_cli.profiles:logger").await?, "warning", Args::new([text("Cannot read gateway.standalone from %s (%s); treating as not standalone"), cfg_path.clone(), world.get(&call(world, "builtins:type", Args::new([exc.clone()])).await?, "__name__").await?])).await?;
}
let new_3 = Val::tuple([signature.clone(), Val::Bool(false)]);
put_item(world, &world.look_up("hermes_cli.profiles:_STANDALONE_MEMO").await?, &key, new_3).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let cached = world
            .call(
                &world
                    .look_up("hermes_cli.profiles:_STANDALONE_MEMO")
                    .await?,
                "get",
                Args::new([key.clone()]),
            )
            .await?;
        if !cached.is_none()
            && (equal(
                world,
                &item(world, &cached, &Val::Int(0)).await?,
                &signature,
            )
            .await?)
            && (!item(world, &cached, &Val::Int(1)).await?.is_none())
        {
            return item(world, &cached, &Val::Int(1)).await;
        }
        let mut value = Val::None;
        if !signature.is_none() {
            let read_user_config_raw = world
                .look_up("hermes_cli.config:read_user_config_raw")
                .await?;
            let mut cfg = Val::None;
            let mut done_4 = block(async {
                cfg = {
                    let first_5 = world
                        .call(
                            &read_user_config_raw,
                            "__call__",
                            Args::new([cfg_path.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        NewDict::default().done()
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_4 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &Val::tuple([
                        yamlerror.clone(),
                        world.name("builtins:OSError")?,
                        world.name("builtins:UnicodeError")?,
                    ]),
                )
                .await?
                {
                    exc = Val::from(error_6.clone());
                    done_4 = block(async {
if cached.is_none() || (!equal(world, &item(world, &cached, &Val::Int(0)).await?, &signature).await?) {
world.call(&world.look_up("hermes_cli.profiles:logger").await?, "warning", Args::new([text("Cannot read gateway.standalone from %s (%s); treating as not standalone"), cfg_path.clone(), world.get(&call(world, "builtins:type", Args::new([exc.clone()])).await?, "__name__").await?])).await?;
}
let new_7 = Val::tuple([signature.clone(), if world.is_instance(&exc, &yamlerror).await? { Val::Bool(false) } else { Val::None }]);
put_item(world, &world.look_up("hermes_cli.profiles:_STANDALONE_MEMO").await?, &key, new_7).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
                }
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if world
                .is_instance(
                    &world
                        .call(&cfg, "get", Args::new([text("gateway")]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?
            {
                value = world
                    .call(
                        &item(world, &cfg, &text("gateway")).await?,
                        "get",
                        Args::new([text("standalone")]),
                    )
                    .await?;
            }
        }
        let mut result = call(
            world,
            "hermes_cli.profiles:_standalone_truthy",
            Args::new([value.clone()]),
        )
        .await?;
        if equal(
            world,
            &home,
            &call(
                world,
                "hermes_cli.profiles:_get_default_hermes_home",
                Args::default(),
            )
            .await?,
        )
        .await?
        {
            if world.is_true(&result).await?
                && !(world
                    .is_true(
                        &world
                            .look_up("hermes_cli.profiles:_STANDALONE_WARNED")
                            .await?,
                    )
                    .await?)
            {
                world
                    .call(
                        &world.look_up("hermes_cli.profiles:logger").await?,
                        "warning",
                        Args::new([world
                            .look_up("hermes_cli.profiles:_STANDALONE_DEFAULT_WARNING")
                            .await?]),
                    )
                    .await?;
                put_global(
                    world,
                    "hermes_cli.profiles",
                    "_STANDALONE_WARNED",
                    Val::Bool(true),
                )
                .await?;
            }
            result = Val::Bool(false);
        }
        let new_8 = Val::tuple([signature.clone(), result.clone()]);
        put_item(
            world,
            &world
                .look_up("hermes_cli.profiles:_STANDALONE_MEMO")
                .await?,
            &key,
            new_8,
        )
        .await?;
        Ok(result.clone())
    })
}

/// `hermes_cli.profiles:_standalone_truthy`
fn standalone_truthy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let parse_bool_token = world.look_up("utils.booleans:parse_bool_token").await?;
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            return Ok(Val::Bool(matches!(
                world
                    .call(&parse_bool_token, "__call__", Args::new([value.clone()]))
                    .await?,
                Val::Bool(true)
            )));
        }
        call(world, "builtins:bool", Args::new([value.clone()])).await
    })
}

/// `hermes_cli.profiles:parked_marker_path`
fn parked_marker_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        op(
            world,
            Op::Div,
            &call(world, "hermes_cli.profiles:Path", Args::new([home.clone()])).await?,
            &text("gateway.parked"),
        )
        .await
    })
}

/// `hermes_cli.profiles:profile_is_parked`
fn profile_is_parked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        world
            .call(
                &call(
                    world,
                    "hermes_cli.profiles:parked_marker_path",
                    Args::new([home.clone()]),
                )
                .await?,
                "exists",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.profiles:profiles_to_serve`
fn profiles_to_serve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let multiplex = locals.take("multiplex");
        let include_standalone = locals.take("include_standalone");
        let include_parked = locals.take("include_parked");
        let include_run_elsewhere = locals.take("include_run_elsewhere");
        let active = {
            let first_1 = call(
                world,
                "hermes_cli.profiles:get_active_profile_name",
                Args::default(),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("default")
            }
        };
        let default = call(
            world,
            "hermes_cli.profiles:_get_default_hermes_home",
            Args::default(),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.profiles:profile_is_parked",
                    Args::new([default.clone()]),
                )
                .await?,
            )
            .await?
            && (!contains(
                world,
                &world
                    .look_up("hermes_cli.profiles:_parked_default_warned")
                    .await?,
                &default,
            )
            .await?)
        {
            world.call(&world.look_up("hermes_cli.profiles:logger").await?, "warning", Args::new([text("Ignoring gateway.parked for the default profile; stop the host gateway instead")])).await?;
            world
                .call(
                    &world
                        .look_up("hermes_cli.profiles:_parked_default_warned")
                        .await?,
                    "add",
                    Args::new([default.clone()]),
                )
                .await?;
        }
        if !world.is_true(&multiplex).await? {
            return Ok(list(vec![Val::tuple([
                active.clone(),
                call(
                    world,
                    "hermes_cli.profiles:get_profile_dir",
                    Args::new([active.clone()]),
                )
                .await?,
            ])]));
        }
        let serve = list(vec![Val::tuple([text("default"), default.clone()])]);
        world
            .call(
                &serve,
                "extend",
                Args::new([list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(
                        world,
                        &call(
                            world,
                            "hermes_cli.profiles:_iter_named_profile_dirs",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let entry = thing_4;
                        if !((world.is_true(&include_standalone).await?
                            || !(world
                                .is_true(
                                    &call(
                                        world,
                                        "hermes_cli.profiles:profile_is_standalone",
                                        Args::new([entry.clone()]),
                                    )
                                    .await?,
                                )
                                .await?))
                            && (world.is_true(&include_parked).await?
                                || !(world
                                    .is_true(
                                        &call(
                                            world,
                                            "hermes_cli.profiles:profile_is_parked",
                                            Args::new([entry.clone()]),
                                        )
                                        .await?,
                                    )
                                    .await?)))
                        {
                            continue;
                        }
                        all_2.push(Val::tuple([
                            world.get(&entry, "name").await?,
                            entry.clone(),
                        ]));
                    }
                    all_2
                })]),
            )
            .await?;
        Ok(if world.is_true(&include_run_elsewhere).await? {
            serve.clone()
        } else {
            call(
                world,
                "hermes_cli.profiles:without_profiles_run_elsewhere",
                Args::new([serve.clone()]),
            )
            .await?
        })
    })
}

/// `hermes_cli.profiles:_resolve_clone_source`
fn resolve_clone_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut clone_from = locals.take("clone_from");
        call(
            world,
            "hermes_cli.profiles:require_file_tooling",
            Args::new([text("Profile clone")]),
        )
        .await?;
        let mut source_dir = Val::None;
        if clone_from.is_none() {
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            source_dir = world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?;
        } else {
            clone_from = call(
                world,
                "hermes_cli.profiles:_canon_valid",
                Args::new([clone_from.clone()]),
            )
            .await?;
            source_dir = call(
                world,
                "hermes_cli.profiles:get_profile_dir",
                Args::new([clone_from.clone()]),
            )
            .await?;
        }
        if !(world
            .is_true(&world.call(&source_dir, "is_dir", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:FileNotFoundError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Source profile '");
                        shown_1 += &shown(
                            world,
                            &{
                                let first_2 = clone_from.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("active")
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str("' does not exist at ");
                        shown_1 += &shown(world, &source_dir, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(source_dir.clone())
    })
}

/// `hermes_cli.profiles:_clone_file`
fn clone_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_dir = locals.take("source_dir");
        let profile_dir = locals.take("profile_dir");
        let relpath = locals.take("relpath");
        let src = op(world, Op::Div, &source_dir, &relpath).await?;
        if !(world
            .is_true(&world.call(&src, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let dst = op(world, Op::Div, &profile_dir, &relpath).await?;
        world
            .call(
                &world.get(&dst, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        call(world, "shutil:copy2", Args::new([src.clone(), dst.clone()])).await?;
        if equal(world, &relpath, &text(".env")).await? {
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                call(
                    world,
                    "os:chmod",
                    Args::new([
                        call(world, "builtins:str", Args::new([dst.clone()])).await?,
                        Val::Int(384),
                    ]),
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
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_materialize_symlinked_files`
fn materialize_symlinked_files(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_dir = locals.take("source_dir");
        let profile_dir = locals.take("profile_dir");
        let done = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_cli.profiles:_CLONE_MATERIALIZE")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            let path = op(world, Op::Div, &profile_dir, &name).await?;
            if !(world
                .is_true(&world.call(&path, "is_symlink", Args::default()).await?)
                .await?)
            {
                continue;
            }
            let target = call(
                world,
                "hermes_cli.profiles:Path",
                Args::new([call(
                    world,
                    "posixpath:realpath",
                    Args::new([op(world, Op::Div, &source_dir, &name).await?]),
                )
                .await?]),
            )
            .await?;
            world.call(&path, "unlink", Args::default()).await?;
            if world
                .is_true(&world.call(&target, "is_file", Args::default()).await?)
                .await?
            {
                call(
                    world,
                    "shutil:copy2",
                    Args::new([target.clone(), path.clone()]),
                )
                .await?;
            }
            world
                .call(&done, "append", Args::new([name.clone()]))
                .await?;
        }
        Ok(done.clone())
    })
}

/// `hermes_cli.profiles:_junction_target`
fn junction_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            return Ok(Val::None);
        }
        let mut target = Val::None;
        let mut done_1 = block(async {
            if !equal(
                world,
                &world
                    .get(
                        &call(world, "os:lstat", Args::new([path.clone()])).await?,
                        "st_reparse_tag",
                    )
                    .await?,
                &world
                    .get(&world.look_up("stat").await?, "IO_REPARSE_TAG_MOUNT_POINT")
                    .await?,
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            target = call(world, "os:readlink", Args::new([path.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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
        if world
            .is_true(
                &world
                    .call(&target, "startswith", Args::new([text("\\\\?\\UNC\\")]))
                    .await?,
            )
            .await?
        {
            return op(
                world,
                Op::Add,
                &text("\\"),
                &item(
                    world,
                    &target,
                    &slice(world, Val::Int(7), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await;
        }
        world
            .call(&target, "removeprefix", Args::new([text("\\\\?\\")]))
            .await
    })
}

/// `hermes_cli.profiles:_copytree_keep_junctions`
fn copytree_keep_junctions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let src = locals.take("src");
        let dst = locals.take("dst");
        let ignore = locals.shared("ignore");
        let dirs_exist_ok = locals.take("dirs_exist_ok");
        let junctions = Shared::of(NewDict::default().done());
        let ignore_2 = world.closure(
            "hermes_cli.profiles:_copytree_keep_junctions.<locals>._ignore",
            &[],
            copytree_keep_junctions_ignore,
            vec![
                Param {
                    name: "directory",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "names",
                    kind: "",
                    default: None,
                },
            ],
            &[("ignore", &ignore), ("junctions", &junctions)],
        );
        call(
            world,
            "shutil:copytree",
            Args::new([src.clone(), dst.clone()])
                .with("symlinks", Val::Bool(true))
                .with("dirs_exist_ok", dirs_exist_ok.clone())
                .with("ignore", ignore_2.clone()),
        )
        .await?;
        let mut winapi = Val::None;
        if world.is_true(&junctions.get()).await? {
            winapi = world.look_up("_winapi").await?;
        }
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(&junctions.get(), "items", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let link = part_3;
            let target = part_4;
            let mut done_5 = block(async {
                world
                    .call(
                        &winapi,
                        "CreateJunction",
                        Args::new([
                            target.clone(),
                            call(
                                world,
                                "posixpath:join",
                                Args::new([
                                    dst.clone(),
                                    call(
                                        world,
                                        "posixpath:relpath",
                                        Args::new([link.clone(), src.clone()]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_6.clone());
                    done_5 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.profiles:logger").await?,
                                "warning",
                                Args::new([
                                    text("clone: skipped junction %s -> %s (%s)"),
                                    link.clone(),
                                    target.clone(),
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
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_copytree_keep_junctions.<locals>._ignore`
fn copytree_keep_junctions_ignore(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let names = locals.take("names");
        let ignore = locals.shared("ignore");
        let junctions = locals.shared("junctions");
        let ignored = call(
            world,
            "builtins:set",
            Args::new([world
                .call(
                    &ignore.get(),
                    "__call__",
                    Args::new([directory.clone(), names.clone()]),
                )
                .await?]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &names).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let n = thing_5;
                    if !(!contains(world, &ignored, &n).await?) {
                        continue;
                    }
                    all_3.push(n.clone());
                }
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            let target = call(
                world,
                "hermes_cli.profiles:_junction_target",
                Args::new([call(
                    world,
                    "posixpath:join",
                    Args::new([directory.clone(), name.clone()]),
                )
                .await?]),
            )
            .await?;
            if !target.is_none() {
                let new_6 = target.clone();
                put_item(
                    world,
                    &junctions.get(),
                    &call(
                        world,
                        "posixpath:join",
                        Args::new([directory.clone(), name.clone()]),
                    )
                    .await?,
                    new_6,
                )
                .await?;
                world
                    .call(&ignored, "add", Args::new([name.clone()]))
                    .await?;
            }
        }
        Ok(ignored.clone())
    })
}

/// `hermes_cli.profiles:_clone_all_into`
fn clone_all_into(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_dir = locals.take("source_dir");
        let profile_dir = locals.take("profile_dir");
        let canon = locals.take("canon");
        call(
            world,
            "hermes_cli.profiles:_copytree_keep_junctions",
            Args::new([
                source_dir.clone(),
                profile_dir.clone(),
                call(
                    world,
                    "hermes_cli.profiles:_clone_all_copytree_ignore",
                    Args::new([source_dir.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        world
            .call(
                &world.look_up("hermes_cli.profiles:projects_db").await?,
                "clone_profile_projects",
                Args::new([source_dir.clone(), profile_dir.clone()]),
            )
            .await?;
        let mut materialized = Val::None;
        if world
            .is_true(&{
                materialized = call(
                    world,
                    "hermes_cli.profiles:_materialize_symlinked_files",
                    Args::new([source_dir.clone(), profile_dir.clone()]),
                )
                .await?;
                materialized.clone()
            })
            .await?
        {
            world.call(&world.look_up("hermes_cli.profiles:logger").await?, "info", Args::new([text("profile %s: materialized symlinked %s so the clone never writes through to %s"), canon.clone(), materialized.clone(), source_dir.clone()])).await?;
        }
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "os:chmod",
                Args::new([
                    call(
                        world,
                        "builtins:str",
                        Args::new([op(world, Op::Div, &profile_dir, &text(".env")).await?]),
                    )
                    .await?,
                    Val::Int(384),
                ]),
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
        let mut each_3 = Each::of(
            world,
            &world.look_up("hermes_cli.profiles:_PROFILE_DIRS").await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let subdir = thing_4;
            world
                .call(
                    &op(world, Op::Div, &profile_dir, &subdir).await?,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
        }
        let mut each_5 = Each::of(
            world,
            &world
                .look_up("hermes_cli.profiles:_CLONE_ALL_STRIP")
                .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let stale = thing_6;
            world
                .call(
                    &op(world, Op::Div, &profile_dir, &stale).await?,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
        }
        let strip_cloned_single_use_oauth_grants = world
            .look_up("hermes_cli.auth:strip_cloned_single_use_oauth_grants")
            .await?;
        let stripped = world
            .call(
                &strip_cloned_single_use_oauth_grants,
                "__call__",
                Args::new([profile_dir.clone()]).with("source_profile_dir", source_dir.clone()),
            )
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:any",
                    Args::new([world.call(&stripped, "values", Args::default()).await?]),
                )
                .await?,
            )
            .await?
        {
            world.call(&world.look_up("hermes_cli.profiles:logger").await?, "info", Args::new([text("profile %s: dropped cloned single-use OAuth grants %s (inherits the root grant instead)"), canon.clone(), stripped.clone()])).await?;
        }
        let vaulterror = world.look_up("agent.vault_store:VaultError").await?;
        let vaultstore = world.look_up("agent.vault_store:VaultStore").await?;
        let mut done_7 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &vaultstore,
                                "__call__",
                                Args::new(
                                    [op(world, Op::Div, &profile_dir, &text("vault")).await?],
                                ),
                            )
                            .await?,
                        "own_copied_key",
                        Args::new([op(
                            world,
                            Op::Div,
                            &call(
                                world,
                                "hermes_cli.profiles:get_profile_dir",
                                Args::new([canon.clone()]),
                            )
                            .await?,
                            &text("vault"),
                        )
                        .await?]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &vaulterror).await? {
                let exc = Val::from(error_8.clone());
                done_7 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9.push_str("Cannot copy the vault from ");
                                shown_9 += &shown(world, &source_dir, ' ', "").await?;
                                shown_9.push_str(": ");
                                shown_9 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_9)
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
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_strip_multiplex_flag`
fn strip_multiplex_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.profiles:config_exists",
                    Args::new([config_path.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let atomic_config_replace = world
                .look_up("hermes_cli.config:atomic_config_replace")
                .await?;
            let read_user_config_raw = world
                .look_up("hermes_cli.config:read_user_config_raw")
                .await?;
            let cfg = world
                .call(
                    &read_user_config_raw,
                    "__call__",
                    Args::new([config_path.clone()]),
                )
                .await?;
            let mut raw_gw = Val::None;
            let gateway = if world
                .is_instance(
                    &{
                        raw_gw = world
                            .call(&cfg, "get", Args::new([text("gateway")]))
                            .await?;
                        raw_gw.clone()
                    },
                    &world.name("builtins:dict")?,
                )
                .await?
            {
                raw_gw.clone()
            } else {
                NewDict::default().done()
            };
            if (!contains(world, &cfg, &text("multiplex_profiles")).await?)
                && (!contains(world, &gateway, &text("multiplex_profiles")).await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            world
                .call(
                    &cfg,
                    "pop",
                    Args::new([text("multiplex_profiles"), Val::None]),
                )
                .await?;
            world
                .call(
                    &gateway,
                    "pop",
                    Args::new([text("multiplex_profiles"), Val::None]),
                )
                .await?;
            if !world.is_true(&gateway).await? && (contains(world, &cfg, &text("gateway")).await?) {
                world
                    .call(&cfg, "pop", Args::new([text("gateway")]))
                    .await?;
            }
            world
                .call(
                    &atomic_config_replace,
                    "__call__",
                    Args::new([config_path.clone(), cfg.clone()]),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_clone_plugins_ignore`
fn clone_plugins_ignore(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plugins_root = locals.take("plugins_root");
        let root =
            Shared::of(call(world, "builtins:str", Args::new([plugins_root.clone()])).await?);
        let ignore = world.closure(
            "hermes_cli.profiles:_clone_plugins_ignore.<locals>._ignore",
            &[],
            clone_plugins_ignore_ignore,
            vec![
                Param {
                    name: "directory",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "names",
                    kind: "",
                    default: None,
                },
            ],
            &[("root", &root)],
        );
        Ok(ignore.clone())
    })
}

/// `hermes_cli.profiles:_clone_plugins_ignore.<locals>._ignore`
fn clone_plugins_ignore_ignore(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let names = locals.take("names");
        let root = locals.shared("root");
        let ignored = call(
            world,
            "hermes_cli.profiles:_non_exportable_entries",
            Args::new([directory.clone(), names.clone()]),
        )
        .await?;
        if equal(world, &directory, &root.get()).await? {
            world
                .call(
                    &ignored,
                    "update",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &names).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let n = thing_3;
                            if !(world
                                .is_true(
                                    &world
                                        .call(
                                            &n,
                                            "startswith",
                                            Args::new([Val::tuple([
                                                text(".install-"),
                                                text(".update-"),
                                            ])]),
                                        )
                                        .await?,
                                )
                                .await?
                                && world
                                    .is_true(
                                        &call(
                                            world,
                                            "posixpath:isdir",
                                            Args::new([call(
                                                world,
                                                "posixpath:join",
                                                Args::new([directory.clone(), n.clone()]),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                    )
                                    .await?)
                            {
                                continue;
                            }
                            all_1.push(n.clone());
                        }
                        all_1
                    })]),
                )
                .await?;
        }
        Ok(ignored.clone())
    })
}

/// `hermes_cli.profiles:_clone_plugins`
fn clone_plugins(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_dir = locals.take("source_dir");
        let profile_dir = locals.take("profile_dir");
        let source_plugins = op(world, Op::Div, &source_dir, &text("plugins")).await?;
        if world
            .is_true(
                &world
                    .call(&source_plugins, "is_dir", Args::default())
                    .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.profiles:_copytree_keep_junctions",
                Args::new([
                    source_plugins.clone(),
                    op(world, Op::Div, &profile_dir, &text("plugins")).await?,
                    call(
                        world,
                        "hermes_cli.profiles:_clone_plugins_ignore",
                        Args::new([source_plugins.clone()]),
                    )
                    .await?,
                ])
                .with("dirs_exist_ok", Val::Bool(true)),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:cloned_plugin_names`
fn cloned_plugin_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:sorted",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(
                            world,
                            &world
                                .call(
                                    &op(world, Op::Div, &profile_dir, &text("plugins")).await?,
                                    "iterdir",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let p = thing_4;
                            if !(!(world
                                .is_true(
                                    &world
                                        .call(
                                            &world.get(&p, "name").await?,
                                            "startswith",
                                            Args::new([text(".")]),
                                        )
                                        .await?,
                                )
                                .await?)
                                && (world
                                    .is_true(&world.call(&p, "is_dir", Args::default()).await?)
                                    .await?
                                    || world
                                        .is_true(
                                            &world.call(&p, "is_symlink", Args::default()).await?,
                                        )
                                        .await?))
                            {
                                continue;
                            }
                            all_2.push(world.get(&p, "name").await?);
                        }
                        all_2
                    })]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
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

/// `hermes_cli.profiles:_bootstrap_profile_dir`
fn bootstrap_profile_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let source_dir = locals.take("source_dir");
        let sync_imports = locals.take("sync_imports");
        let seed_model = locals.take("seed_model");
        world
            .call(
                &profile_dir,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &world.look_up("hermes_cli.profiles:_PROFILE_DIRS").await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let subdir = thing_2;
            world
                .call(
                    &op(world, Op::Div, &profile_dir, &subdir).await?,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
        }
        if source_dir.is_none() {
            return Ok(if world.is_true(&seed_model).await? {
                call(
                    world,
                    "hermes_cli.profiles:_seed_model_config",
                    Args::new([profile_dir.clone()]),
                )
                .await?
            } else {
                Val::None
            });
        }
        let mut relpath = Val::None;
        let mut each_3 = Each::of(
            world,
            &world
                .look_up("hermes_cli.profiles:_CLONE_CONFIG_FILES")
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            relpath = thing_4;
            call(
                world,
                "hermes_cli.profiles:_clone_file",
                Args::new([source_dir.clone(), profile_dir.clone(), relpath.clone()]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.profiles:_strip_multiplex_flag",
            Args::new([op(world, Op::Div, &profile_dir, &text("config.yaml")).await?]),
        )
        .await?;
        let source_skills = op(world, Op::Div, &source_dir, &text("skills")).await?;
        if world
            .is_true(
                &world
                    .call(&source_skills, "is_dir", Args::default())
                    .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.profiles:_copytree_keep_junctions",
                Args::new([
                    source_skills.clone(),
                    op(world, Op::Div, &profile_dir, &text("skills")).await?,
                    world
                        .look_up("hermes_cli.profiles:_non_exportable_entries")
                        .await?,
                ])
                .with("dirs_exist_ok", Val::Bool(true)),
            )
            .await?;
        }
        let mut each_5 = Each::of(
            world,
            &world
                .look_up("hermes_cli.profiles:_CLONE_SUBDIR_FILES")
                .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            relpath = thing_6;
            call(
                world,
                "hermes_cli.profiles:_clone_file",
                Args::new([source_dir.clone(), profile_dir.clone(), relpath.clone()]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.profiles:_clone_plugins",
            Args::new([source_dir.clone(), profile_dir.clone()]),
        )
        .await?;
        let load_config_dict = world
            .look_up("hermes_cli.profile_memory_config:_load_config_dict")
            .await?;
        let active_memory_provider = world
            .look_up("hermes_cli.profile_memory_config:active_memory_provider")
            .await?;
        let clone_memory_provider_config = world
            .look_up("hermes_cli.profile_memory_config:clone_memory_provider_config")
            .await?;
        world
            .call(
                &clone_memory_provider_config,
                "__call__",
                Args::new([
                    source_dir.clone(),
                    profile_dir.clone(),
                    world
                        .call(
                            &active_memory_provider,
                            "__call__",
                            Args::new([world
                                .call(
                                    &load_config_dict,
                                    "__call__",
                                    Args::new([source_dir.clone()]),
                                )
                                .await?]),
                        )
                        .await?,
                ]),
            )
            .await?;
        if world.is_true(&sync_imports).await? {
            call(
                world,
                "hermes_cli.profiles:_clone_file",
                Args::new([
                    source_dir.clone(),
                    profile_dir.clone(),
                    text("import-sync.json"),
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:create_profile`
fn create_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let clone_from = locals.take("clone_from");
        let clone_all = locals.take("clone_all");
        let clone_config = locals.take("clone_config");
        let no_skills = locals.take("no_skills");
        let description = locals.take("description");
        let clone_channels = locals.take("clone_channels");
        let sync_imports = locals.take("sync_imports");
        let soul = locals.take("soul");
        let seed_model = locals.take("seed_model");
        if world.is_true(&no_skills).await?
            && (!clone_from.is_none()
                || world.is_true(&clone_config).await?
                || world.is_true(&clone_all).await?)
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("--no-skills is mutually exclusive with --clone / --clone-from / --clone-all (cloning explicitly copies skills from the source profile).")])).await?).await);
        }
        if world.is_true(&sync_imports).await?
            && !(world.is_true(&clone_config).await? || world.is_true(&clone_all).await?)
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("--sync-imports requires --clone or --clone-from (there is no import manifest to carry over without a source profile).")])).await?).await);
        }
        let cloning = {
            let first_2 = Val::Bool(!clone_from.is_none());
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = clone_all.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        clone_config.clone()
                    }
                }
            }
        };
        if world.is_true(&clone_channels).await? && !world.is_true(&cloning).await? {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("--clone-channels only applies to a clone (--clone, --clone-from or --clone-all).")])).await?).await);
        }
        let canon = Shared::of(
            call(
                world,
                "hermes_cli.profiles:_canon_valid",
                Args::new([name.clone()]),
            )
            .await?,
        );
        if equal(world, &canon.get(), &text("default")).await? {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("Cannot create a profile named 'default' — it is the built-in profile (~/.hermes).")])).await?).await);
        }
        let profile_dir = Shared::of(
            call(
                world,
                "hermes_cli.profiles:get_profile_dir",
                Args::new([canon.get()]),
            )
            .await?,
        );
        if world
            .is_true(
                &world
                    .call(&profile_dir.get(), "exists", Args::default())
                    .await?,
            )
            .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.profiles:named_profile_has_identity",
                        Args::new([profile_dir.get()]),
                    )
                    .await?,
                )
                .await?)
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.profiles:named_profile_delete_incomplete",
                        Args::new([profile_dir.get()]),
                    )
                    .await?,
                )
                .await?)
        {
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.profiles:named_profile_is_deleted",
                        Args::new([profile_dir.get()]),
                    )
                    .await?,
                )
                .await?
            {
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.profiles:wait_profile_unowned",
                            Args::new([profile_dir.get()]).with("timeout", Val::Int(0)),
                        )
                        .await?,
                    )
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:FileExistsError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("Cannot create profile '");
                                shown_3 += &shown(world, &canon.get(), ' ', "").await?;
                                shown_3.push_str("': a running gateway still owns ");
                                shown_3 += &shown(world, &profile_dir.get(), ' ', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                call(world, "shutil:rmtree", Args::new([profile_dir.get()])).await?;
            } else {
                return Err(raised(world, &call(world, "builtins:FileExistsError", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("Cannot create profile '");
shown_4 += &shown(world, &canon.get(), ' ', "").await?;
shown_4.push_str("': ");
shown_4 += &shown(world, &profile_dir.get(), ' ', "").await?;
shown_4.push_str(" exists but carries no profile identity file, so it is not listed as a profile. Move or remove that directory first.");
Val::from(shown_4) }])).await?).await);
            }
        }
        if world
            .is_true(
                &world
                    .call(&profile_dir.get(), "exists", Args::default())
                    .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.profiles:_profile_exists_error",
                    Args::new([canon.get(), profile_dir.get()]),
                )
                .await?,
            )
            .await);
        }
        let source_dir = if world.is_true(&cloning).await? {
            call(
                world,
                "hermes_cli.profiles:_resolve_clone_source",
                Args::new([clone_from.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if !source_dir.is_none() && world.is_true(&clone_channels).await? {
            let clone_channels_refusal = world
                .look_up("hermes_cli.profile_channels:clone_channels_refusal")
                .await?;
            let refusal = world
                .call(
                    &clone_channels_refusal,
                    "__call__",
                    Args::new([source_dir.clone(), {
                        let first_6 = clone_from.clone();
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            {
                                let first_5 = call(
                                    world,
                                    "hermes_cli.profiles:get_active_profile_name",
                                    Args::default(),
                                )
                                .await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    text("default")
                                }
                            }
                        }
                    }]),
                )
                .await?;
            if world.is_true(&refusal).await? {
                return Err(raised(
                    world,
                    &call(world, "builtins:ValueError", Args::new([refusal.clone()])).await?,
                )
                .await);
            }
        }
        call(
            world,
            "hermes_cli.profiles:clear_named_profile_deleted",
            Args::new([profile_dir.get()]),
        )
        .await?;
        let clone_staging_dir = world
            .look_up("hermes_cli.profiles_initialization:clone_staging_dir")
            .await?;
        let discard_unpublished_vault_key = world
            .look_up("hermes_cli.profiles_initialization:discard_unpublished_vault_key")
            .await?;
        let finish_profile_layout = world
            .look_up("hermes_cli.profiles_initialization:finish_profile_layout")
            .await?;
        let publish_staging = world
            .look_up("hermes_cli.profiles_initialization:publish_staging")
            .await?;
        let staging = world
            .call(
                &clone_staging_dir,
                "__call__",
                Args::new([profile_dir.get()]),
            )
            .await?;
        let mut clone_key = Val::None;
        let mut done_7 = block(async {
            if world.is_true(&clone_all).await? && world.is_true(&source_dir).await? {
                clone_key = call(
                    world,
                    "hermes_cli.profiles:_clone_all_into",
                    Args::new([source_dir.clone(), staging.clone(), canon.get()]),
                )
                .await?;
            } else {
                call(
                    world,
                    "hermes_cli.profiles:_bootstrap_profile_dir",
                    Args::new([staging.clone(), source_dir.clone()])
                        .with("sync_imports", sync_imports.clone())
                        .with("seed_model", seed_model.clone()),
                )
                .await?;
            }
            if !source_dir.is_none() && !world.is_true(&clone_channels).await? {
                let strip_channel_settings = world
                    .look_up("hermes_cli.profile_channels:strip_channel_settings")
                    .await?;
                let stripped = world
                    .call(
                        &strip_channel_settings,
                        "__call__",
                        Args::new([staging.clone()])
                            .with("include_state", clone_all.clone())
                            .with("source_dir", source_dir.clone()),
                    )
                    .await?;
                if world.is_true(&stripped).await? {
                    world
                        .call(
                            &world.look_up("hermes_cli.profiles:logger").await?,
                            "info",
                            Args::new([
                                text("profile %s: cloned without messaging channels %s"),
                                canon.get(),
                                stripped.clone(),
                            ]),
                        )
                        .await?;
                }
            }
            world
                .call(
                    &finish_profile_layout,
                    "__call__",
                    Args::new([staging.clone()])
                        .with("no_skills", no_skills.clone())
                        .with("clone_all", clone_all.clone())
                        .with("description", description.clone())
                        .with("soul", soul.clone()),
                )
                .await?;
            world
                .call(
                    &publish_staging,
                    "__call__",
                    Args::new([
                        staging.clone(),
                        profile_dir.get(),
                        world.closure(
                            "hermes_cli.profiles:create_profile.<locals>.<lambda>",
                            &[],
                            create_profile_lambda,
                            vec![],
                            &[("canon", &canon)],
                        ),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:BaseException")?).await? {
                done_7 = block(async {
                    world
                        .call(
                            &discard_unpublished_vault_key,
                            "__call__",
                            Args::new([clone_key.clone()]),
                        )
                        .await?;
                    call(
                        world,
                        "shutil:rmtree",
                        Args::new([staging.clone()]).with("ignore_errors", Val::Bool(true)),
                    )
                    .await?;
                    return Err(error_8.clone());
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let notify_memory_provider = world
            .look_up("hermes_cli.profile_memory_config:notify_memory_provider")
            .await?;
        world
            .call(
                &notify_memory_provider,
                "__call__",
                Args::new([
                    profile_dir.get(),
                    world.closure(
                        "hermes_cli.profiles:create_profile.<locals>.<lambda>",
                        &[],
                        create_profile_lambda_2,
                        vec![Param {
                            name: "p",
                            kind: "",
                            default: None,
                        }],
                        &[("canon", &canon), ("profile_dir", &profile_dir)],
                    ),
                ]),
            )
            .await?;
        call(
            world,
            "hermes_cli.profiles:_maybe_register_gateway_service",
            Args::new([canon.get()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.profiles:_notify_multiplexer",
            Args::new([canon.get()]),
        )
        .await?;
        Ok(profile_dir.get())
    })
}

/// `hermes_cli.profiles:create_profile.<locals>.<lambda>`
fn create_profile_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canon = locals.shared("canon");
        Ok(call(
            world,
            "hermes_cli.profiles:_profile_exists_error",
            Args::new([canon.get()]),
        )
        .await?)
    })
}

/// `hermes_cli.profiles:create_profile.<locals>.<lambda>`
fn create_profile_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        let canon = locals.shared("canon");
        let profile_dir = locals.shared("profile_dir");
        Ok(world
            .call(
                &p,
                "on_profile_created",
                Args::new([
                    canon.get(),
                    call(world, "builtins:str", Args::new([profile_dir.get()])).await?,
                ]),
            )
            .await?)
    })
}

/// `hermes_cli.profiles:_notify_multiplexer`
fn notify_multiplexer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canon = locals.take("canon");
        let notify_multiplexer_profiles_changed = world
            .look_up("hermes_cli.gateway_multiplex_served:notify_multiplexer_profiles_changed")
            .await?;
        world
            .call(
                &notify_multiplexer_profiles_changed,
                "__call__",
                Args::new([canon.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_purge_identity`
fn purge_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canon = locals.take("canon");
        let purge_profile_identity = world
            .look_up("hermes_cli.profile_identity:purge_profile_identity")
            .await?;
        world
            .call(
                &purge_profile_identity,
                "__call__",
                Args::new([canon.clone()]),
            )
            .await
    })
}

/// `hermes_cli.profiles:_live_default_multiplexer`
fn live_default_multiplexer(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let recorded_served_profiles = world
                .look_up("hermes_cli.gateway_multiplex_served:recorded_served_profiles")
                .await?;
            return Ok(Flow::Return(Val::Bool(
                !world
                    .call(&recorded_served_profiles, "__call__", Args::default())
                    .await?
                    .is_none(),
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:seed_profile_skills`
fn seed_profile_skills(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let quiet = locals.shared("quiet");
        let problems = locals.shared("problems");
        let report = world.closure(
            "hermes_cli.profiles:seed_profile_skills.<locals>.report",
            &[],
            seed_profile_skills_report,
            vec![Param {
                name: "lines",
                kind: "*",
                default: None,
            }],
            &[("problems", &problems), ("quiet", &quiet)],
        );
        let mut done_1 = block(async {
let result = call(world, "subprocess:run", Args::new([list(vec![world.look_up("sys:executable").await?, text("-c"), text("import json; from tools.skills_sync import sync_skills; r = sync_skills(quiet=True); print(json.dumps(r))")])]).with("env", { let new_2 = NewDict::default();
new_2.all(&world.look_up("os:environ").await?, world).await?;
new_2.put(text("HERMES_HOME"), call(world, "builtins:str", Args::new([profile_dir.clone()])).await?);
new_2.done() }).with("cwd", call(world, "hermes_cli.profiles:project_root_str", Args::default()).await?).with("capture_output", Val::Bool(true)).with("text", Val::Bool(true)).with("encoding", text("utf-8")).with("errors", text("replace")).with("timeout", Val::Int(60)).with("check", Val::Bool(false))).await?;
if (equal(world, &world.get(&result, "returncode").await?, &Val::Int(0)).await?) && world.is_true(&world.call(&world.get(&result, "stdout").await?, "strip", Args::default()).await?).await? {
return Ok(Flow::Return(call(world, "json:loads", Args::new([world.call(&world.get(&result, "stdout").await?, "strip", Args::default()).await?])).await?));
}
let stderr = world.call(&world.get(&result, "stderr").await?, "strip", Args::default()).await?;
world.call(&report, "__call__", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("⚠ Skill seeding returned exit code ");
shown_3 += &shown(world, &world.get(&result, "returncode").await?, ' ', "").await?;
Val::from(shown_3) }]).all(&if world.is_true(&stderr).await? { list(vec![{ let mut shown_4 = String::new();
shown_4.push_str("  ");
shown_4 += &shown(world, &item(world, &stderr, &slice(world, Val::None, Val::Int(200), Val::None).await?).await?, ' ', "").await?;
Val::from(shown_4) }]) } else { list(vec![]) }, world).await?).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &world.look_up("subprocess:TimeoutExpired").await?,
            )
            .await?
            {
                done_1 = block(async {
                    world
                        .call(
                            &report,
                            "__call__",
                            Args::new([text("⚠ Skill seeding timed out (60s)")]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_5.clone());
                done_1 = block(async {
                    world
                        .call(
                            &report,
                            "__call__",
                            Args::new([{
                                let mut shown_6 = String::new();
                                shown_6.push_str("⚠ Skill seeding failed: ");
                                shown_6 += &shown(world, &e, ' ', "").await?;
                                Val::from(shown_6)
                            }]),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:seed_profile_skills.<locals>.report`
fn seed_profile_skills_report(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let problems = locals.shared("problems");
        let quiet = locals.shared("quiet");
        world
            .call(
                &if !problems.get().is_none() {
                    problems.get()
                } else {
                    list(vec![])
                },
                "extend",
                Args::new([lines.clone()]),
            )
            .await?;
        if !world.is_true(&quiet.get()).await? {
            call(
                world,
                "builtins:print",
                Args::default()
                    .all(&lines, world)
                    .await?
                    .with("sep", text("\n")),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:backfill_profile_envs`
fn backfill_profile_envs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let quiet = locals.take("quiet");
        let backfilled = list(vec![]);
        let mut e = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.profiles:_iter_named_profile_dirs",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            let env_path = op(world, Op::Div, &entry, &text(".env")).await?;
            if world
                .is_true(&world.call(&env_path, "exists", Args::default()).await?)
                .await?
            {
                continue;
            }
            let mut done_3 = block(async {
                world
                    .call(
                        &env_path,
                        "write_text",
                        Args::new([world
                            .look_up("hermes_cli.profiles:_PLACEHOLDER_ENV")
                            .await?])
                        .with("encoding", text("utf-8")),
                    )
                    .await?;
                call(
                    world,
                    "os:chmod",
                    Args::new([
                        call(world, "builtins:str", Args::new([env_path.clone()])).await?,
                        Val::Int(384),
                    ]),
                )
                .await?;
                world
                    .call(
                        &backfilled,
                        "append",
                        Args::new([world.get(&entry, "name").await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    e = Val::from(error_4.clone());
                    done_3 = block(async {
                        if !world.is_true(&quiet).await? {
                            call(
                                world,
                                "builtins:print",
                                Args::new([{
                                    let mut shown_5 = String::new();
                                    shown_5.push_str("⚠ Could not seed .env for profile '");
                                    shown_5 +=
                                        &shown(world, &world.get(&entry, "name").await?, ' ', "")
                                            .await?;
                                    shown_5.push_str("': ");
                                    shown_5 += &shown(world, &e, ' ', "").await?;
                                    Val::from(shown_5)
                                }]),
                            )
                            .await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(backfilled.clone())
    })
}

/// `hermes_cli.profiles:_is_hermes_argv`
fn is_hermes_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let joined = world
            .call(&text(" "), "join", Args::new([argv.clone()]))
            .await?;
        let exe_name = world
            .call(
                &call(
                    world,
                    "posixpath:basename",
                    Args::new([item(world, &argv, &Val::Int(0)).await?]),
                )
                .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.profiles:_HERMES_ARGV_MARKERS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let marker = thing_4;
                if (contains(world, &joined, &marker).await?) {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } || world
            .is_true(
                &world
                    .call(&exe_name, "startswith", Args::new([text("hermes")]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([argv.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.profiles:_PYTHON_INTERPRETER_RE")
                                .await?,
                            "match",
                            Args::new([exe_name.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            let script_name = world
                .call(
                    &call(
                        world,
                        "posixpath:basename",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &argv, &Val::Int(1)).await?]),
                        )
                        .await?]),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            return Ok(Val::Bool(
                contains(
                    world,
                    &world
                        .look_up("hermes_cli.profiles:_HERMES_CONSOLE_SCRIPT_NAMES")
                        .await?,
                    &item(
                        world,
                        &world
                            .call(&script_name, "rsplit", Args::new([text("."), Val::Int(1)]))
                            .await?,
                        &Val::Int(0),
                    )
                    .await?,
                )
                .await?,
            ));
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.profiles:_argv_profile_selectors`
fn argv_profile_selectors(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([argv.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let i = part_3;
            let tok = part_4;
            if (contains(
                world,
                &set(world, vec![text("--profile"), text("-p")]).await?,
                &tok,
            )
            .await?)
                && (ordered(
                    world,
                    &op(world, Op::Add, &i, &Val::Int(1)).await?,
                    &call(world, "builtins:len", Args::new([argv.clone()])).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                locals
                    .give(item(world, &argv, &op(world, Op::Add, &i, &Val::Int(1)).await?).await?)
                    .await?;
            } else if world
                .is_true(
                    &world
                        .call(&tok, "startswith", Args::new([text("--profile=")]))
                        .await?,
                )
                .await?
            {
                locals
                    .give(
                        item(
                            world,
                            &world
                                .call(&tok, "split", Args::new([text("="), Val::Int(1)]))
                                .await?,
                            &Val::Int(1),
                        )
                        .await?,
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_profile_bound_backend_pids`
fn profile_bound_backend_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canon = locals.take("canon");
        let profile_dir = locals.take("profile_dir");
        let mut psutil = Val::None;
        let mut done_1 = block(async {
            psutil = world.look_up("psutil").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut resolved_dir = Val::None;
        let mut done_3 = block(async {
            resolved_dir = world.call(&profile_dir, "resolve", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                done_3 = block(async {
                    resolved_dir = profile_dir.clone();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let skip = set(
            world,
            vec![call(world, "os:getpid", Args::default()).await?],
        )
        .await?;
        let scope_5 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            let mut parent = world
                .call(
                    &world
                        .call(
                            &psutil,
                            "Process",
                            Args::new([call(world, "os:getpid", Args::default()).await?]),
                        )
                        .await?,
                    "parent",
                    Args::default(),
                )
                .await?;
            while !parent.is_none() {
                world
                    .call(&skip, "add", Args::new([world.get(&parent, "pid").await?]))
                    .await?;
                parent = world.call(&parent, "parent", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut current_user = Val::None;
        let mut done_7 = block(async {
            current_user = world
                .call(
                    &world
                        .call(
                            &psutil,
                            "Process",
                            Args::new([call(world, "os:getpid", Args::default()).await?]),
                        )
                        .await?,
                    "username",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_7 = block(async {
                    current_user = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let pids = list(vec![]);
        let mut info = Val::None;
        let mut pid = Val::None;
        let mut argv = Val::None;
        let mut bound = Val::None;
        let mut env_home = Val::None;
        let mut each_9 = Each::of(
            world,
            &world
                .call(
                    &psutil,
                    "process_iter",
                    Args::new([list(vec![
                        text("pid"),
                        text("name"),
                        text("username"),
                        text("cmdline"),
                    ])]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let proc = thing_10;
            let mut done_11 = block(async {
                info = world.get(&proc, "info").await?;
                pid = world.call(&info, "get", Args::new([text("pid")])).await?;
                if pid.is_none() || (contains(world, &skip, &pid).await?) {
                    return Ok(Flow::Continue);
                }
                if !current_user.is_none()
                    && (!equal(
                        world,
                        &world
                            .call(&info, "get", Args::new([text("username")]))
                            .await?,
                        &current_user,
                    )
                    .await?)
                {
                    return Ok(Flow::Continue);
                }
                argv = {
                    let first_12 = world
                        .call(&info, "get", Args::new([text("cmdline")]))
                        .await?;
                    if world.is_true(&first_12).await? {
                        first_12
                    } else {
                        list(vec![])
                    }
                };
                if !world.is_true(&argv).await?
                    || !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.profiles:_is_hermes_argv",
                                Args::new([argv.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    return Ok(Flow::Continue);
                }
                if !(world
                    .is_true(
                        &op(
                            world,
                            Op::And,
                            &set(world, {
                                let mut all_13 = Vec::new();
                                let mut each_14 = Each::of(world, &argv).await?;
                                while let Some(thing_15) = each_14.next(world).await? {
                                    let tok = thing_15;
                                    all_13.push(world.call(&tok, "lower", Args::default()).await?);
                                }
                                all_13
                            })
                            .await?,
                            &world.look_up("hermes_cli.profiles:_BACKEND_TOKENS").await?,
                        )
                        .await?,
                    )
                    .await?)
                {
                    return Ok(Flow::Continue);
                }
                bound = Val::Bool({
                    let mut found_16 = false;
                    let mut each_18 = Each::of(
                        world,
                        &call(
                            world,
                            "hermes_cli.profiles:_argv_profile_selectors",
                            Args::new([argv.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    'search_17: while let Some(thing_19) = each_18.next(world).await? {
                        let sel = thing_19;
                        if (equal(
                            world,
                            &call(
                                world,
                                "hermes_cli.profiles:normalize_profile_name",
                                Args::new([sel.clone()]),
                            )
                            .await?,
                            &canon,
                        )
                        .await?)
                        {
                            found_16 = true;
                            break 'search_17;
                        }
                    }
                    found_16
                });
                if !world.is_true(&bound).await? {
                    let scope_20 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:Exception")?]),
                    )
                    .await?;
                    enter(world, &scope_20).await?;
                    let done_21 = block(async {
                        env_home = world
                            .call(
                                &{
                                    let first_22 =
                                        world.call(&proc, "environ", Args::default()).await?;
                                    if world.is_true(&first_22).await? {
                                        first_22
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                "get",
                                Args::new([text("HERMES_HOME"), text("")]),
                            )
                            .await?;
                        bound = {
                            let first_23 =
                                call(world, "builtins:bool", Args::new([env_home.clone()])).await?;
                            if world.is_true(&first_23).await? {
                                Val::Bool(
                                    equal(
                                        world,
                                        &world
                                            .call(
                                                &call(
                                                    world,
                                                    "hermes_cli.profiles:Path",
                                                    Args::new([env_home.clone()]),
                                                )
                                                .await?,
                                                "resolve",
                                                Args::default(),
                                            )
                                            .await?,
                                        &resolved_dir,
                                    )
                                    .await?,
                                )
                            } else {
                                first_23
                            }
                        };
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_20, done_21).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
                if world.is_true(&bound).await? {
                    world
                        .call(&pids, "append", Args::new([pid.clone()]))
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_24) = &done_11 {
                let error_24 = error_24.clone();
                if takes(world, &error_24, &world.name("builtins:Exception")?).await? {
                    done_11 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_11? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(pids.clone())
    })
}

/// `hermes_cli.profiles:_wait_then_force_kill`
fn wait_then_force_kill(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pids = locals.take("pids");
        let start_times = locals.take("start_times");
        let wait = locals.take("wait");
        let pid_exists = world.look_up("gateway.status:_pid_exists").await?;
        let get_process_start_time = world
            .look_up("gateway.status:get_process_start_time")
            .await?;
        let terminate_pid = world.look_up("gateway.status:terminate_pid").await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([call(
                    world,
                    "builtins:int",
                    Args::new([op(world, Op::Div, &wait, &Val::Float(0.5)).await?]),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            call(world, "time:sleep", Args::new([Val::Float(0.5)])).await?;
            if !({
                let mut found_3 = false;
                let mut each_5 = Each::of(world, &pids).await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let pid_2 = thing_6;
                    if (world
                        .is_true(
                            &world
                                .call(&pid_exists, "__call__", Args::new([pid_2.clone()]))
                                .await?,
                        )
                        .await?)
                    {
                        found_3 = true;
                        break 'search_4;
                    }
                }
                found_3
            }) {
                return Ok(Val::Bool(true));
            }
        }
        let mut each_7 = Each::of(world, &pids).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let pid = thing_8;
            if world
                .is_true(
                    &world
                        .call(&pid_exists, "__call__", Args::new([pid.clone()]))
                        .await?,
                )
                .await?
            {
                let scope_9 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([
                        world.name("builtins:ProcessLookupError")?,
                        world.name("builtins:PermissionError")?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?;
                enter(world, &scope_9).await?;
                let done_10 = block(async {
                    world
                        .call(
                            &terminate_pid,
                            "__call__",
                            Args::new([pid.clone()])
                                .with("force", Val::Bool(true))
                                .with(
                                    "expected_start_time",
                                    world
                                        .call(
                                            &start_times,
                                            "get",
                                            Args::new([
                                                pid.clone(),
                                                world
                                                    .call(
                                                        &get_process_start_time,
                                                        "__call__",
                                                        Args::new([pid.clone()]),
                                                    )
                                                    .await?,
                                            ]),
                                        )
                                        .await?,
                                ),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_9, done_10).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.profiles:_stop_profile_backends`
fn stop_profile_backends(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canon = locals.take("canon");
        let profile_dir = locals.take("profile_dir");
        let pids = call(
            world,
            "hermes_cli.profiles:_profile_bound_backend_pids",
            Args::new([canon.clone(), profile_dir.clone()]),
        )
        .await?;
        if !world.is_true(&pids).await? {
            return Ok(Val::None);
        }
        let mut terminate_pid = Val::None;
        let mut done_1 = block(async {
            terminate_pid = world.look_up("gateway.status:terminate_pid").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        let mut each_3 = Each::of(world, &pids).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let pid = thing_4;
            let mut done_5 = block(async {
                world
                    .call(&terminate_pid, "__call__", Args::new([pid.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &Val::tuple([
                        world.name("builtins:ProcessLookupError")?,
                        world.name("builtins:PermissionError")?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    done_5 = block(async {
                        return Ok(Flow::Continue);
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
        call(
            world,
            "hermes_cli.profiles:_wait_then_force_kill",
            Args::new([pids.clone(), NewDict::default().done()]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_7 = String::new();
                shown_7.push_str("✓ Stopped ");
                shown_7 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([pids.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str(" profile backend process(es)");
                Val::from(shown_7)
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_stop_bot_desktop`
fn stop_bot_desktop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let reset_hermes_home_override = world
            .look_up("hermes_constants:reset_hermes_home_override")
            .await?;
        let set_hermes_home_override = world
            .look_up("hermes_constants:set_hermes_home_override")
            .await?;
        let runtime = world.look_up("bots.desktop.runtime").await?;
        if !(world
            .is_true(
                &world
                    .call(&runtime, "is_supported_host", Args::default())
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let token = world
            .call(
                &set_hermes_home_override,
                "__call__",
                Args::new([profile_dir.clone()]),
            )
            .await?;
        let mut done_1 = block(async {
            if world
                .is_true(&world.call(&runtime, "stop", Args::default()).await?)
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([text("✓ Bot Desktop stopped")]),
                )
                .await?;
                let lease = world.look_up("bots.desktop.lease").await?;
                world.call(&lease, "release", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.profiles:logger").await?,
                            "warning",
                            Args::new([
                                text("Could not stop the Bot Desktop of %s: %s"),
                                profile_dir.clone(),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        let end_3 = block(async {
            world
                .call(
                    &reset_hermes_home_override,
                    "__call__",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_3 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_print_delete_summary`
fn print_delete_summary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canon = locals.take("canon");
        let profile_dir = locals.take("profile_dir");
        let gw_running = locals.take("gw_running");
        let wrapper_path = locals.take("wrapper_path");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.profiles:_read_config_model",
                Args::new([profile_dir.clone()]),
            )
            .await?,
        )
        .await?;
        let model = part_1;
        let provider = part_2;
        let skill_count = call(
            world,
            "hermes_cli.profiles:_count_skills",
            Args::new([profile_dir.clone()]),
        )
        .await?;
        let [part_3, part_4, part_5] = unpack(
            world,
            &call(
                world,
                "hermes_cli.profiles:_read_distribution_meta",
                Args::new([profile_dir.clone()]),
            )
            .await?,
        )
        .await?;
        let dist_name = part_3;
        let dist_version = part_4;
        let dist_source = part_5;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_6 = String::new();
                shown_6.push_str("\nProfile: ");
                shown_6 += &shown(world, &canon, ' ', "").await?;
                Val::from(shown_6)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_7 = String::new();
                shown_7.push_str("Path:    ");
                shown_7 += &shown(world, &profile_dir, ' ', "").await?;
                Val::from(shown_7)
            }]),
        )
        .await?;
        if world.is_true(&model).await? {
            call(
                world,
                "builtins:print",
                Args::new([op(
                    world,
                    Op::Add,
                    &{
                        let mut shown_8 = String::new();
                        shown_8.push_str("Model:   ");
                        shown_8 += &shown(world, &model, ' ', "").await?;
                        Val::from(shown_8)
                    },
                    &if world.is_true(&provider).await? {
                        {
                            let mut shown_9 = String::new();
                            shown_9.push_str(" (");
                            shown_9 += &shown(world, &provider, ' ', "").await?;
                            shown_9.push_str(")");
                            Val::from(shown_9)
                        }
                    } else {
                        text("")
                    },
                )
                .await?]),
            )
            .await?;
        }
        if world.is_true(&skill_count).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_10 = String::new();
                    shown_10.push_str("Skills:  ");
                    shown_10 += &shown(world, &skill_count, ' ', "").await?;
                    Val::from(shown_10)
                }]),
            )
            .await?;
        }
        if world.is_true(&dist_name).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_11 = String::new();
                    shown_11.push_str("Distribution: ");
                    shown_11 += &shown(world, &dist_name, ' ', "").await?;
                    shown_11.push_str("@");
                    shown_11 += &shown(
                        world,
                        &{
                            let first_12 = dist_version.clone();
                            if world.is_true(&first_12).await? {
                                first_12
                            } else {
                                text("?")
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_11)
                }]),
            )
            .await?;
            if world.is_true(&dist_source).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_13 = String::new();
                        shown_13.push_str("Installed from: ");
                        shown_13 += &shown(world, &dist_source, ' ', "").await?;
                        Val::from(shown_13)
                    }]),
                )
                .await?;
            }
        }
        call(
            world,
            "builtins:print",
            Args::new([text("\nThis will permanently delete:")]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "  • All config, API keys, memories, sessions, skills, cron jobs",
            )]),
        )
        .await?;
        if !wrapper_path.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_14 = String::new();
                    shown_14.push_str("  • Command alias (");
                    shown_14 += &shown(world, &wrapper_path, ' ', "").await?;
                    shown_14.push_str(")");
                    Val::from(shown_14)
                }]),
            )
            .await?;
        }
        if world.is_true(&gw_running).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("  ⚠ Gateway is running — it will be stopped.")]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:ProfileIdentitySettlementPending.__init__`
fn profile_identity_settlement_pending_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile = locals.take("profile");
        let path = locals.take("path");
        world.set(&this, "profile", profile.clone()).await?;
        world.set(&this, "path", path.clone()).await?;
        world
            .set(&this, "retry_command", {
                let mut shown_1 = String::new();
                shown_1.push_str("hermes profile purge-identity ");
                shown_1 += &shown(world, &profile, ' ', "").await?;
                Val::from(shown_1)
            })
            .await?;
        world.call(&call(world, "builtins:super", Args::new([world.class_value("hermes_cli.profiles:ProfileIdentitySettlementPending"), this.clone()])).await?, "__init__", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("Profile '");
shown_2 += &shown(world, &profile, ' ', "").await?;
shown_2.push_str("' was deleted, but its session/routing identity settlement is still pending — run: ");
shown_2 += &shown(world, &world.get(&this, "retry_command").await?, ' ', "").await?;
Val::from(shown_2) }])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:delete_profile`
fn delete_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let yes = locals.take("yes");
        let mut canon = call(
            world,
            "hermes_cli.profiles:normalize_profile_name",
            Args::new([name.clone()]),
        )
        .await?;
        if equal(world, &canon, &text("default")).await? {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("Cannot delete the default profile (~/.hermes).\nTo remove everything, use: hermes uninstall")])).await?).await);
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.profiles:_existing_profile_dir",
                Args::new([canon.clone()]),
            )
            .await?,
        )
        .await?;
        canon = part_1;
        let profile_dir = part_2;
        let gw_running = call(
            world,
            "hermes_cli.profiles:_check_gateway_running",
            Args::new([profile_dir.clone()]),
        )
        .await?;
        let wrapper_path = call(
            world,
            "hermes_cli.profiles:_find_our_wrapper",
            Args::new([canon.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.profiles:_print_delete_summary",
            Args::new([
                canon.clone(),
                profile_dir.clone(),
                gw_running.clone(),
                wrapper_path.clone(),
            ]),
        )
        .await?;
        if !world.is_true(&yes).await? {
            call(world, "builtins:print", Args::default()).await?;
            let mut confirm = Val::None;
            let mut done_3 = block(async {
                confirm = world
                    .call(
                        &call(
                            world,
                            "builtins:input",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("Type '");
                                shown_4 += &shown(world, &canon, ' ', "").await?;
                                shown_4.push_str("' to confirm: ");
                                Val::from(shown_4)
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(
                    world,
                    &error_5,
                    &Val::tuple([
                        world.name("builtins:KeyboardInterrupt")?,
                        world.name("builtins:EOFError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async {
                        confirm = Val::None;
                        call(world, "builtins:print", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !equal(world, &confirm, &canon).await? {
                call(world, "builtins:print", Args::new([text("Cancelled.")])).await?;
                return Ok(profile_dir.clone());
            }
        }
        call(
            world,
            "hermes_cli.profiles:_cleanup_gateway_service",
            Args::new([canon.clone(), profile_dir.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.profiles:_maybe_unregister_gateway_service",
            Args::new([canon.clone()]),
        )
        .await?;
        if world.is_true(&gw_running).await? {
            call(
                world,
                "hermes_cli.profiles:_stop_gateway_process",
                Args::new([profile_dir.clone()]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.profiles:_stop_profile_backends",
            Args::new([canon.clone(), profile_dir.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.profiles:_stop_bot_desktop",
            Args::new([profile_dir.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.profiles:mark_named_profile_deleted",
            Args::new([profile_dir.clone()]).with("incomplete", Val::Bool(true)),
        )
        .await?;
        call(
            world,
            "hermes_cli.profiles:_retarget_active_profile",
            Args::new([
                canon.clone(),
                text("default"),
                text("✓ Active profile reset to default"),
            ]),
        )
        .await?;
        call(
            world,
            "hermes_cli.profiles:_notify_multiplexer",
            Args::new([canon.clone()]),
        )
        .await?;
        let identity_settled = call(
            world,
            "hermes_cli.profiles:_purge_identity",
            Args::new([canon.clone()]),
        )
        .await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let shutdown_mcp_servers = world
            .look_up("tools.mcp.runtime:shutdown_mcp_servers")
            .await?;
        world
            .call(
                &shutdown_mcp_servers,
                "__call__",
                Args::default().with(
                    "scope",
                    world
                        .call(
                            &hermes_home_key,
                            "__call__",
                            Args::new([profile_dir.clone()]),
                        )
                        .await?,
                ),
            )
            .await?;
        let scope_6 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
            let import_provider_module = world
                .look_up("plugins.memory:import_provider_module")
                .await?;
            let released = world
                .call(
                    &world
                        .get(
                            &world
                                .call(
                                    &import_provider_module,
                                    "__call__",
                                    Args::new([text("holographic"), text("store")]),
                                )
                                .await?,
                            "MemoryStore",
                        )
                        .await?,
                    "release_all_under",
                    Args::new([profile_dir.clone()]),
                )
                .await?;
            if world.is_true(&released).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_8 = String::new();
                        shown_8.push_str("✓ Released ");
                        shown_8 += &shown(world, &released, ' ', "").await?;
                        shown_8.push_str(" memory-store connection(s) held by this process");
                        Val::from(shown_8)
                    }]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_9 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_9).await?;
        let done_10 = block(async {
            let close_stores_under = world
                .look_up("persistence_assembly:close_stores_under")
                .await?;
            let closed = world
                .call(
                    &close_stores_under,
                    "__call__",
                    Args::new([profile_dir.clone()]),
                )
                .await?;
            if world.is_true(&closed).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("✓ Released ");
                        shown_11 += &shown(world, &closed, ' ', "").await?;
                        shown_11.push_str(" session database connection(s) held by this process");
                        Val::from(shown_11)
                    }]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_9, done_10).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_12 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_12).await?;
        let done_13 = block(async {
            let release_profile_log_handlers = world
                .look_up("hermes_logging:release_profile_log_handlers")
                .await?;
            let released_logs = world
                .call(
                    &release_profile_log_handlers,
                    "__call__",
                    Args::new([profile_dir.clone()]),
                )
                .await?;
            if world.is_true(&released_logs).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_14 = String::new();
                        shown_14.push_str("✓ Released ");
                        shown_14 += &shown(world, &released_logs, ' ', "").await?;
                        shown_14.push_str(" profile log handler(s) held by this process");
                        Val::from(shown_14)
                    }]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_12, done_13).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&wrapper_path).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.profiles:remove_wrapper_script",
                        Args::new([canon.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_15 = String::new();
                    shown_15.push_str("✓ Removed ");
                    shown_15 += &shown(world, &wrapper_path, ' ', "").await?;
                    Val::from(shown_15)
                }]),
            )
            .await?;
        }
        let mut remove_error = Val::None;
        let mut done_16 = block(async {
if !(world.is_true(&call(world, "hermes_cli.profiles:wait_profile_unowned", Args::new([profile_dir.clone()])).await?).await?) {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("a running gateway still owns this profile; retry the delete once it settles")])).await?).await);
}
call(world, "hermes_cli.profiles:_rmtree_with_retry", Args::new([profile_dir.clone(), world.look_up("hermes_cli.profiles:_rmtree_make_writable").await?])).await?;
call(world, "hermes_cli.profiles:record_delete_finished", Args::new([profile_dir.clone()])).await?;
call(world, "builtins:print", Args::new([{ let mut shown_17 = String::new();
shown_17.push_str("✓ Removed ");
shown_17 += &shown(world, &profile_dir, ' ', "").await?;
Val::from(shown_17) }])).await?;
world.call(&world.look_up("hermes_cli.profiles:projects_db").await?, "try_detach_profile", Args::new([canon.clone()])).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_18) = &done_16 {
            let error_18 = error_18.clone();
            if takes(world, &error_18, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_18.clone());
                done_16 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_19 = String::new();
                            shown_19.push_str("⚠ Could not remove ");
                            shown_19 += &shown(world, &profile_dir, ' ', "").await?;
                            shown_19.push_str(": ");
                            shown_19 += &shown(world, &e, ' ', "").await?;
                            Val::from(shown_19)
                        }]),
                    )
                    .await?;
                    remove_error = e.clone();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_16? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !remove_error.is_none() {
            return Err(raised_from(
                world,
                &call(
                    world,
                    "hermes_cli.profiles:delete_failed_error",
                    Args::new([canon.clone(), profile_dir.clone(), remove_error.clone()]),
                )
                .await?,
                &remove_error,
            )
            .await);
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_20 = String::new();
                shown_20.push_str("\nProfile '");
                shown_20 += &shown(world, &canon, ' ', "").await?;
                shown_20.push_str("' deleted.");
                Val::from(shown_20)
            }]),
        )
        .await?;
        if !world.is_true(&identity_settled).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.profiles:ProfileIdentitySettlementPending",
                    Args::new([canon.clone(), profile_dir.clone()]),
                )
                .await?,
            )
            .await);
        }
        Ok(profile_dir.clone())
    })
}

/// `hermes_cli.profiles:_s6_runtime_manager`
fn s6_runtime_manager(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut mgr = Val::None;
        let mut done_1 = block(async {
            let detect_service_manager = world
                .look_up("hermes_cli.service_manager:detect_service_manager")
                .await?;
            let get_service_manager = world
                .look_up("hermes_cli.service_manager:get_service_manager")
                .await?;
            if !equal(
                world,
                &world
                    .call(&detect_service_manager, "__call__", Args::default())
                    .await?,
                &text("s6"),
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            mgr = world
                .call(&get_service_manager, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        Ok(
            if world
                .is_true(
                    &world
                        .call(&mgr, "supports_runtime_registration", Args::default())
                        .await?,
                )
                .await?
            {
                mgr.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.profiles:_maybe_register_gateway_service`
fn maybe_register_gateway_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_name = locals.take("profile_name");
        let mgr = call(
            world,
            "hermes_cli.profiles:_s6_runtime_manager",
            Args::default(),
        )
        .await?;
        if mgr.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            world
                .call(
                    &mgr,
                    "register_profile_gateway",
                    Args::new([profile_name.clone()]).with("start_now", Val::Bool(false)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            } else if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("⚠ Could not register s6 gateway service: ");
                            shown_3 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_maybe_unregister_gateway_service`
fn maybe_unregister_gateway_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_name = locals.take("profile_name");
        let mgr = call(
            world,
            "hermes_cli.profiles:_s6_runtime_manager",
            Args::default(),
        )
        .await?;
        if mgr.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            world
                .call(
                    &mgr,
                    "unregister_profile_gateway",
                    Args::new([profile_name.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("⚠ Could not unregister s6 gateway service: ");
                            shown_3 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_cleanup_gateway_service`
fn cleanup_gateway_service(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let platform = world.look_up("platform").await?;
        let reset_hermes_home_override = world
            .look_up("hermes_constants:reset_hermes_home_override")
            .await?;
        let set_hermes_home_override = world
            .look_up("hermes_constants:set_hermes_home_override")
            .await?;
        let old_home = call(world, "os:environ.get", Args::new([text("HERMES_HOME")])).await?;
        let home_token = world
            .call(
                &set_hermes_home_override,
                "__call__",
                Args::new([call(world, "builtins:str", Args::new([profile_dir.clone()])).await?]),
            )
            .await?;
        let mut done_1 = block(async {
            let new_2 = call(world, "builtins:str", Args::new([profile_dir.clone()])).await?;
            put_item(
                world,
                &world.look_up("os:environ").await?,
                &text("HERMES_HOME"),
                new_2,
            )
            .await?;
            let get_service_name = world.look_up("hermes_cli.gateway:get_service_name").await?;
            let get_launchd_plist_path = world
                .look_up("hermes_cli.gateway:get_launchd_plist_path")
                .await?;
            let user_systemd_unit_dir = world
                .look_up("hermes_cli.gateway:user_systemd_unit_dir")
                .await?;
            let run = world.closure(
                "hermes_cli.profiles:_cleanup_gateway_service.<locals>._run",
                &[],
                cleanup_gateway_service_run,
                vec![Param {
                    name: "cmd",
                    kind: "*",
                    default: None,
                }],
                &[],
            );
            let owned_by_profile = world
                .look_up("hermes_cli.profiles_service_cleanup:owned_by_profile")
                .await?;
            let remove_system_systemd_unit = world
                .look_up("hermes_cli.profiles_service_cleanup:remove_system_systemd_unit")
                .await?;
            let remove_windows_task = world
                .look_up("hermes_cli.profiles_service_cleanup:remove_windows_task")
                .await?;
            let system = world.call(&platform, "system", Args::default()).await?;
            let mut removed = Val::Bool(false);
            if equal(world, &system, &text("Linux")).await? {
                let svc_name = world
                    .call(&get_service_name, "__call__", Args::default())
                    .await?;
                let svc_file = op(
                    world,
                    Op::Div,
                    &world
                        .call(&user_systemd_unit_dir, "__call__", Args::default())
                        .await?,
                    &{
                        let mut shown_3 = String::new();
                        shown_3 += &shown(world, &svc_name, ' ', "").await?;
                        shown_3.push_str(".service");
                        Val::from(shown_3)
                    },
                )
                .await?;
                if world
                    .is_true(&world.call(&svc_file, "exists", Args::default()).await?)
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &owned_by_profile,
                                    "__call__",
                                    Args::new([svc_file.clone(), profile_dir.clone()]),
                                )
                                .await?,
                        )
                        .await?
                {
                    world
                        .call(
                            &run,
                            "__call__",
                            Args::new([
                                text("systemctl"),
                                text("--user"),
                                text("disable"),
                                svc_name.clone(),
                            ]),
                        )
                        .await?;
                    world
                        .call(
                            &run,
                            "__call__",
                            Args::new([
                                text("systemctl"),
                                text("--user"),
                                text("stop"),
                                svc_name.clone(),
                            ]),
                        )
                        .await?;
                    world
                        .call(
                            &svc_file,
                            "unlink",
                            Args::default().with("missing_ok", Val::Bool(true)),
                        )
                        .await?;
                    world
                        .call(
                            &run,
                            "__call__",
                            Args::new([text("systemctl"), text("--user"), text("daemon-reload")]),
                        )
                        .await?;
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("✓ Service ");
                            shown_4 += &shown(world, &svc_name, ' ', "").await?;
                            shown_4.push_str(" removed");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                    removed = Val::Bool(true);
                }
                removed = {
                    let first_5 = world
                        .call(
                            &remove_system_systemd_unit,
                            "__call__",
                            Args::new([profile_dir.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        removed.clone()
                    }
                };
            } else if equal(world, &system, &text("Darwin")).await? {
                let plist_path = world
                    .call(&get_launchd_plist_path, "__call__", Args::default())
                    .await?;
                if world
                    .is_true(&world.call(&plist_path, "exists", Args::default()).await?)
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &owned_by_profile,
                                    "__call__",
                                    Args::new([plist_path.clone(), profile_dir.clone()]),
                                )
                                .await?,
                        )
                        .await?
                {
                    world
                        .call(
                            &run,
                            "__call__",
                            Args::new([
                                text("launchctl"),
                                text("unload"),
                                call(world, "builtins:str", Args::new([plist_path.clone()]))
                                    .await?,
                            ]),
                        )
                        .await?;
                    world
                        .call(
                            &plist_path,
                            "unlink",
                            Args::default().with("missing_ok", Val::Bool(true)),
                        )
                        .await?;
                    call(
                        world,
                        "builtins:print",
                        Args::new([text("✓ Launchd service removed")]),
                    )
                    .await?;
                    removed = Val::Bool(true);
                }
            } else if equal(world, &system, &text("Windows")).await? {
                removed = world
                    .call(&remove_windows_task, "__call__", Args::default())
                    .await?;
            }
            return Ok(Flow::Return(removed.clone()));
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_6.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("⚠ Service cleanup: ");
                            shown_7 += &shown(world, &e, ' ', "").await?;
                            Val::from(shown_7)
                        }]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        let end_8 = block(async {
            world
                .call(
                    &reset_hermes_home_override,
                    "__call__",
                    Args::new([home_token.clone()]),
                )
                .await?;
            call(
                world,
                "os:environ.pop",
                Args::new([text("HERMES_HOME"), Val::None]),
            )
            .await?;
            if !old_home.is_none() {
                let new_9 = old_home.clone();
                put_item(
                    world,
                    &world.look_up("os:environ").await?,
                    &text("HERMES_HOME"),
                    new_9,
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_8 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.profiles:_cleanup_gateway_service.<locals>._run`
fn cleanup_gateway_service_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd = locals.take("cmd");
        call(
            world,
            "subprocess:run",
            Args::new([call(world, "builtins:list", Args::new([cmd.clone()])).await?])
                .with("capture_output", Val::Bool(true))
                .with("check", Val::Bool(false))
                .with("timeout", Val::Int(10)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_stop_gateway_process`
fn stop_gateway_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let pid_file = op(world, Op::Div, &profile_dir, &text("gateway.pid")).await?;
        if !(world
            .is_true(&world.call(&pid_file, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let raw = world
                .call(
                    &world
                        .call(
                            &pid_file,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            let data = if world
                .is_true(
                    &world
                        .call(&raw, "startswith", Args::new([text("{")]))
                        .await?,
                )
                .await?
            {
                call(world, "json:loads", Args::new([raw.clone()])).await?
            } else {
                {
                    let new_2 = NewDict::default();
                    new_2.put(
                        text("pid"),
                        call(world, "builtins:int", Args::new([raw.clone()])).await?,
                    );
                    new_2.done()
                }
            };
            let pid = call(
                world,
                "builtins:int",
                Args::new([item(world, &data, &text("pid")).await?]),
            )
            .await?;
            let get_process_start_time = world
                .look_up("gateway.status:get_process_start_time")
                .await?;
            let recorded_gateway_home_conflicts = world
                .look_up("gateway.status:recorded_gateway_home_conflicts")
                .await?;
            let terminate_pid = world.look_up("gateway.status:terminate_pid").await?;
            if world
                .is_true(
                    &world
                        .call(
                            &recorded_gateway_home_conflicts,
                            "__call__",
                            Args::new([data.clone()]).with("expected_home", profile_dir.clone()),
                        )
                        .await?,
                )
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("✗ Refusing to stop PID ");
                        shown_3 += &shown(world, &pid, ' ', "").await?;
                        shown_3.push_str(
                            ": its recorded HERMES_HOME belongs to a different profile than ",
                        );
                        shown_3 += &shown(world, &profile_dir, ' ', "").await?;
                        shown_3.push_str(" (stale/poisoned PID record, #89315).");
                        Val::from(shown_3)
                    }]),
                )
                .await?;
                return Ok(Flow::Return(Val::None));
            }
            let mut expected_start_time = world
                .call(&data, "get", Args::new([text("start_time")]))
                .await?;
            if expected_start_time.is_none() {
                expected_start_time = world
                    .call(
                        &get_process_start_time,
                        "__call__",
                        Args::new([pid.clone()]),
                    )
                    .await?;
            }
            world
                .call(&terminate_pid, "__call__", Args::new([pid.clone()]))
                .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.profiles:_wait_then_force_kill",
                        Args::new([list(vec![pid.clone()]), {
                            let new_5 = NewDict::default();
                            new_5.put(pid.clone(), expected_start_time.clone());
                            new_5.done()
                        }]),
                    )
                    .await?,
                )
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("✓ Gateway stopped (PID ");
                        shown_4 += &shown(world, &pid, ' ', "").await?;
                        shown_4.push_str(")");
                        Val::from(shown_4)
                    }]),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("✓ Gateway force-stopped (PID ");
                        shown_6 += &shown(world, &pid, ' ', "").await?;
                        shown_6.push_str(")");
                        Val::from(shown_6)
                    }]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &Val::tuple([
                    world.name("builtins:ProcessLookupError")?,
                    world.name("builtins:PermissionError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([text("✓ Gateway already stopped")]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_7.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_8 = String::new();
                            shown_8.push_str("⚠ Could not stop gateway: ");
                            shown_8 += &shown(world, &e, ' ', "").await?;
                            Val::from(shown_8)
                        }]),
                    )
                    .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:get_active_profile`
fn get_active_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let path = if !root.is_none() {
            op(world, Op::Div, &root, &text("active_profile")).await?
        } else {
            call(
                world,
                "hermes_cli.profiles:_get_active_profile_path",
                Args::default(),
            )
            .await?
        };
        let mut done_1 = block(async {
            let name = world
                .call(
                    &world
                        .call(
                            &path,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&name).await? {
                return Ok(Flow::Return(text("default")));
            }
            return Ok(Flow::Return(name.clone()));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:FileNotFoundError")?,
                    world.name("builtins:UnicodeDecodeError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(text("default")));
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

/// `hermes_cli.profiles:set_active_profile`
fn set_active_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let canon = call(
            world,
            "hermes_cli.profiles:_canon_valid",
            Args::new([name.clone()]),
        )
        .await?;
        if (!equal(world, &canon, &text("default")).await?)
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.profiles:profile_exists",
                        Args::new([canon.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.profiles:_missing_profile_error",
                    Args::new([
                        canon.clone(),
                        call(
                            world,
                            "hermes_cli.profiles:get_profile_dir",
                            Args::new([canon.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let path = call(
            world,
            "hermes_cli.profiles:_get_active_profile_path",
            Args::default(),
        )
        .await?;
        world
            .call(
                &world.get(&path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        if equal(world, &canon, &text("default")).await? {
            world
                .call(
                    &path,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
        } else {
            let tmp = world
                .call(&path, "with_suffix", Args::new([text(".tmp")]))
                .await?;
            world
                .call(
                    &tmp,
                    "write_text",
                    Args::new([op(world, Op::Add, &canon, &text("\n")).await?])
                        .with("encoding", text("utf-8")),
                )
                .await?;
            world
                .call(&tmp, "replace", Args::new([path.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_retarget_active_profile`
fn retarget_active_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old = locals.take("old");
        let new = locals.take("new");
        let message = locals.take("message");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if equal(
                world,
                &call(
                    world,
                    "hermes_cli.profiles:get_active_profile",
                    Args::default(),
                )
                .await?,
                &old,
            )
            .await?
            {
                call(
                    world,
                    "hermes_cli.profiles:set_active_profile",
                    Args::new([new.clone()]),
                )
                .await?;
                call(world, "builtins:print", Args::new([message.clone()])).await?;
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

/// `hermes_cli.profiles:get_active_profile_name`
fn get_active_profile_name(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let resolved = world
            .call(
                &world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        if equal(
            world,
            &resolved,
            &world
                .call(
                    &call(
                        world,
                        "hermes_cli.profiles:_get_default_hermes_home",
                        Args::default(),
                    )
                    .await?,
                    "resolve",
                    Args::default(),
                )
                .await?,
        )
        .await?
        {
            return Ok(text("default"));
        }
        let profiles_root = world
            .call(
                &call(
                    world,
                    "hermes_cli.profiles:_get_profiles_root",
                    Args::default(),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let mut done_1 = block(async {
            let parts = world
                .get(
                    &world
                        .call(&resolved, "relative_to", Args::new([profiles_root.clone()]))
                        .await?,
                    "parts",
                )
                .await?;
            if (equal(
                world,
                &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                &Val::Int(1),
            )
            .await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("hermes_cli.profiles:_PROFILE_ID_RE").await?,
                                "match",
                                Args::new([item(world, &parts, &Val::Int(0)).await?]),
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(Flow::Return(item(world, &parts, &Val::Int(0)).await?));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(text("custom"))
    })
}

/// `hermes_cli.profiles:current_profile_name`
fn current_profile_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default = locals.take("default");
        let get_hermes_home_override = world
            .look_up("hermes_constants:get_hermes_home_override")
            .await?;
        if world
            .call(&get_hermes_home_override, "__call__", Args::default())
            .await?
            .is_none()
        {
            let mut each_1 = Each::of(
                world,
                &Val::tuple([text("HERMES_PROFILE_NAME"), text("HERMES_PROFILE")]),
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let env_name = thing_2;
                let value = world
                    .call(
                        &{
                            let first_3 =
                                call(world, "os:environ.get", Args::new([env_name.clone()]))
                                    .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&value).await? {
                    return Ok(value.clone());
                }
            }
        }
        let mut done_4 = block(async {
            return Ok(Flow::Return({
                let first_5 = call(
                    world,
                    "hermes_cli.profiles:get_active_profile_name",
                    Args::default(),
                )
                .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    default.clone()
                }
            }));
        })
        .await;
        if let Err(error_6) = &done_4 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_4 = block(async {
                    return Ok(Flow::Return(default.clone()));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:_inside_git_checkout`
fn inside_git_checkout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut resolved = Val::None;
        let mut done_1 = block(async {
            resolved = world.call(&path, "resolve", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:RuntimeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool({
            let mut found_3 = false;
            let mut each_5 = Each::of(
                world,
                &Val::tuple({
                    let mut all_7 = Vec::new();
                    all_7.push(resolved.clone());
                    all_7.extend(world.items(&world.get(&resolved, "parents").await?).await?);
                    all_7
                }),
            )
            .await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let candidate = thing_6;
                if (world
                    .is_true(
                        &world
                            .call(
                                &op(world, Op::Div, &candidate, &text(".git")).await?,
                                "exists",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        }))
    })
}

/// `hermes_cli.profiles:_profile_export_directory`
fn profile_export_directory(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tempfile = world.look_up("tempfile").await?;
        let export_dir = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.profiles:_get_default_hermes_home",
                Args::default(),
            )
            .await?,
            &text("profile-exports"),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.profiles:_inside_git_checkout",
                    Args::new([export_dir.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(export_dir.clone());
        }
        let uid_suffix = if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.look_up("os").await?, text("getuid")]),
                )
                .await?,
            )
            .await?
        {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("-");
                shown_1 += &shown(
                    world,
                    &call(world, "os:getuid", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        let candidates = Val::tuple([
            op(
                world,
                Op::Div,
                &world
                    .call(
                        &world.look_up("hermes_cli.profiles:Path").await?,
                        "home",
                        Args::default(),
                    )
                    .await?,
                &text(".hermes-profile-exports"),
            )
            .await?,
            op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli.profiles:Path",
                    Args::new([world.call(&tempfile, "gettempdir", Args::default()).await?]),
                )
                .await?,
                &{
                    let mut shown_2 = String::new();
                    shown_2.push_str("hermes-profile-exports");
                    shown_2 += &shown(world, &uid_suffix, ' ', "").await?;
                    Val::from(shown_2)
                },
            )
            .await?,
        ]);
        let mut each_3 = Each::of(world, &candidates).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let candidate = thing_4;
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.profiles:_inside_git_checkout",
                        Args::new([candidate.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(candidate.clone());
            }
        }
        return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("No safe automatic export destination: every candidate directory is inside a Git checkout. Provide an explicit output path outside the checkout (CLI: -o /path/outside/repo/profile.tar.gz).")])).await?).await);
    })
}

/// `hermes_cli.profiles:get_profile_export_path`
fn get_profile_export_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let timestamp = locals.take("timestamp");
        let canon = call(
            world,
            "hermes_cli.profiles:_canon_valid",
            Args::new([name.clone()]),
        )
        .await?;
        let export_dir = call(
            world,
            "hermes_cli.profiles:_profile_export_directory",
            Args::default(),
        )
        .await?;
        world
            .call(
                &export_dir,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&export_dir, "is_symlink", Args::default())
                    .await?,
            )
            .await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Export directory ");
shown_1 += &shown(world, &export_dir, ' ', "").await?;
shown_1.push_str(" is a symlink; refusing to write a profile archive through it. Provide an explicit output path.");
Val::from(shown_1) }])).await?).await);
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.look_up("os").await?, text("getuid")]),
                )
                .await?,
            )
            .await?
            && (!equal(
                world,
                &world
                    .get(
                        &world.call(&export_dir, "stat", Args::default()).await?,
                        "st_uid",
                    )
                    .await?,
                &call(world, "os:getuid", Args::default()).await?,
            )
            .await?)
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("Export directory ");
shown_2 += &shown(world, &export_dir, ' ', "").await?;
shown_2.push_str(" is owned by another user; refusing to write a profile archive there. Provide an explicit output path.");
Val::from(shown_2) }])).await?).await);
        }
        let stamp = {
            let first_3 = timestamp.clone();
            if world.is_true(&first_3).await? {
                first_3
            } else {
                call(world, "time:strftime", Args::new([text("%Y%m%d-%H%M%S")])).await?
            }
        };
        op(world, Op::Div, &export_dir, &{
            let mut shown_4 = String::new();
            shown_4 += &shown(world, &canon, ' ', "").await?;
            shown_4.push_str("-");
            shown_4 += &shown(world, &stamp, ' ', "").await?;
            shown_4.push_str(".tar.gz");
            Val::from(shown_4)
        })
        .await
    })
}

/// `hermes_cli.profiles:_default_export_ignore`
fn default_export_ignore(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root_dir = locals.shared("root_dir");
        let ignore = world.closure(
            "hermes_cli.profiles:_default_export_ignore.<locals>._ignore",
            &[],
            default_export_ignore_ignore,
            vec![
                Param {
                    name: "directory",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "contents",
                    kind: "",
                    default: None,
                },
            ],
            &[("root_dir", &root_dir)],
        );
        Ok(ignore.clone())
    })
}

/// `hermes_cli.profiles:_default_export_ignore.<locals>._ignore`
fn default_export_ignore_ignore(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let contents = locals.take("contents");
        let root_dir = locals.shared("root_dir");
        let ignored = call(
            world,
            "hermes_cli.profiles:_non_exportable_entries",
            Args::new([directory.clone(), contents.clone()]),
        )
        .await?;
        world
            .call(
                &ignored,
                "update",
                Args::new([op(
                    world,
                    Op::And,
                    &set(world, vec![text("package.json"), text("package-lock.json")]).await?,
                    &call(world, "builtins:set", Args::new([contents.clone()])).await?,
                )
                .await?]),
            )
            .await?;
        world
            .call(
                &ignored,
                "update",
                Args::new([call(
                    world,
                    "hermes_cli.profiles:_export_credential_entries",
                    Args::new([directory.clone(), contents.clone()]),
                )
                .await?]),
            )
            .await?;
        if equal(
            world,
            &call(
                world,
                "hermes_cli.profiles:Path",
                Args::new([directory.clone()]),
            )
            .await?,
            &root_dir.get(),
        )
        .await?
        {
            world
                .call(
                    &ignored,
                    "update",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &contents).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let entry = thing_3;
                            if !(!contains(
                                world,
                                &world
                                    .look_up("hermes_cli.profiles:_DEFAULT_EXPORT_INCLUDE_ROOT")
                                    .await?,
                                &entry,
                            )
                            .await?)
                            {
                                continue;
                            }
                            all_1.push(entry.clone());
                        }
                        all_1
                    })]),
                )
                .await?;
        }
        Ok(ignored.clone())
    })
}

/// `hermes_cli.profiles:_export_credential_entries`
fn export_credential_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let contents = locals.take("contents");
        let parts = world
            .get(
                &call(
                    world,
                    "hermes_cli.profiles:Path",
                    Args::new([directory.clone()]),
                )
                .await?,
                "parts",
            )
            .await?;
        set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &contents).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entry = thing_3;
                let mut each_4 = Each::of(
                    world,
                    &world
                        .look_up("hermes_cli.profiles:_EXPORT_CREDENTIAL_PARTS")
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let store = thing_5;
                    if !((equal(world, &entry, &item(world, &store, &Val::Int(-1)).await?).await?)
                        && (equal(
                            world,
                            &item(
                                world,
                                &parts,
                                &slice(
                                    world,
                                    op(
                                        world,
                                        Op::Sub,
                                        &op(
                                            world,
                                            Op::Add,
                                            &call(
                                                world,
                                                "builtins:len",
                                                Args::new([parts.clone()]),
                                            )
                                            .await?,
                                            &Val::Int(1),
                                        )
                                        .await?,
                                        &call(world, "builtins:len", Args::new([store.clone()]))
                                            .await?,
                                    )
                                    .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            &item(
                                world,
                                &store,
                                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                            )
                            .await?,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_1.push(entry.clone());
                }
            }
            all_1
        })
        .await
    })
}

/// `hermes_cli.profiles:export_profile`
fn export_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let output_path = locals.take("output_path");
        let extra_files = locals.take("extra_files");
        let tempfile = world.look_up("tempfile").await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.profiles:_existing_profile_dir",
                Args::new([name.clone()]),
            )
            .await?,
        )
        .await?;
        let canon = part_1;
        let profile_dir = Shared::of(part_2);
        let base = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([call(
                                world,
                                "hermes_cli.profiles:Path",
                                Args::new([output_path.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                        "removesuffix",
                        Args::new([text(".tar.gz")]),
                    )
                    .await?,
                "removesuffix",
                Args::new([text(".tgz")]),
            )
            .await?;
        let ignore_credentials = world.closure(
            "hermes_cli.profiles:export_profile.<locals>._ignore_credentials",
            &[],
            export_profile_ignore_credentials,
            vec![
                Param {
                    name: "directory",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "contents",
                    kind: "",
                    default: None,
                },
            ],
            &[("profile_dir", &profile_dir)],
        );
        let ignore = if equal(world, &canon, &text("default")).await? {
            call(
                world,
                "hermes_cli.profiles:_default_export_ignore",
                Args::new([profile_dir.get()]),
            )
            .await?
        } else {
            ignore_credentials.clone()
        };
        let scope_3 = world
            .call(&tempfile, "TemporaryDirectory", Args::default())
            .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let tmpdir = entered_5;
            let staged = op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli.profiles:Path",
                    Args::new([tmpdir.clone()]),
                )
                .await?,
                &canon,
            )
            .await?;
            call(
                world,
                "shutil:copytree",
                Args::new([profile_dir.get(), staged.clone()])
                    .with("symlinks", Val::Bool(true))
                    .with("ignore", ignore.clone()),
            )
            .await?;
            let mut each_6 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let first_10 = extra_files.clone();
                            if world.is_true(&first_10).await? {
                                first_10
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let rel = part_8;
                let content = part_9;
                call(
                    world,
                    "hermes_cli.profiles:write_staged_archive_file",
                    Args::new([staged.clone(), rel.clone(), content.clone()]),
                )
                .await?;
            }
            call(
                world,
                "hermes_cli.profiles:_scrub_export_secrets",
                Args::new([staged.clone()]),
            )
            .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.profiles:Path",
                    Args::new([call(
                        world,
                        "hermes_cli.profiles:make_targz",
                        Args::new([base.clone(), tmpdir.clone(), canon.clone()])
                            .with("link_source", profile_dir.get()),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:export_profile.<locals>._ignore_credentials`
fn export_profile_ignore_credentials(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let contents = locals.take("contents");
        let profile_dir = locals.shared("profile_dir");
        let mut ignored = call(
            world,
            "hermes_cli.profiles:_non_exportable_entries",
            Args::new([directory.clone(), contents.clone()]),
        )
        .await?;
        world
            .call(
                &ignored,
                "update",
                Args::new([call(
                    world,
                    "hermes_cli.profiles:_export_credential_entries",
                    Args::new([directory.clone(), contents.clone()]),
                )
                .await?]),
            )
            .await?;
        let rel = world
            .get(
                &world
                    .call(
                        &call(
                            world,
                            "hermes_cli.profiles:Path",
                            Args::new([directory.clone()]),
                        )
                        .await?,
                        "relative_to",
                        Args::new([profile_dir.get()]),
                    )
                    .await?,
                "parts",
            )
            .await?;
        world
            .call(
                &ignored,
                "update",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &contents).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let e = thing_3;
                        if !(world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.profiles:profile_path_is_private",
                                    Args::new([Val::tuple({
                                        let mut all_4 = Vec::new();
                                        all_4.extend(world.items(&rel).await?);
                                        all_4.push(e.clone());
                                        all_4
                                    })]),
                                )
                                .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_1.push(e.clone());
                    }
                    all_1
                })]),
            )
            .await?;
        if equal(
            world,
            &call(
                world,
                "hermes_cli.profiles:Path",
                Args::new([directory.clone()]),
            )
            .await?,
            &profile_dir.get(),
        )
        .await?
        {
            ignored = change(
                world,
                Op::Or,
                &ignored,
                &op(
                    world,
                    Op::And,
                    &world
                        .look_up("hermes_cli.profiles:PM_RUNTIME_ROOT_DIRS")
                        .await?,
                    &call(world, "builtins:set", Args::new([contents.clone()])).await?,
                )
                .await?,
            )
            .await?;
        }
        Ok(ignored.clone())
    })
}

/// `hermes_cli.profiles:import_profile`
fn import_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let archive_path = locals.take("archive_path");
        let name = locals.take("name");
        let archive = call(
            world,
            "hermes_cli.profiles:Path",
            Args::new([archive_path.clone()]),
        )
        .await?;
        if !(world
            .is_true(&world.call(&archive, "exists", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:FileNotFoundError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Archive not found: ");
                        shown_1 += &shown(world, &archive, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let top_dirs = call(
            world,
            "hermes_cli.profiles:archive_root_dirs",
            Args::new([archive.clone()]),
        )
        .await?;
        let archive_root = if equal(
            world,
            &call(world, "builtins:len", Args::new([top_dirs.clone()])).await?,
            &Val::Int(1),
        )
        .await?
        {
            world.call(&top_dirs, "pop", Args::default()).await?
        } else {
            Val::None
        };
        let inferred_name = {
            let first_2 = name.clone();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                archive_root.clone()
            }
        };
        if !world.is_true(&inferred_name).await? {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("Cannot determine profile name from archive. Specify it explicitly: hermes profile import <archive> --name <name>")])).await?).await);
        }
        if archive_root.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "Profile archive must contain exactly one top-level directory.",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let canon = Shared::of(
            call(
                world,
                "hermes_cli.profiles:_canon_valid",
                Args::new([inferred_name.clone()]),
            )
            .await?,
        );
        if equal(world, &canon.get(), &text("default")).await? {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("Cannot import as 'default' — that is the built-in root profile (~/.hermes). Specify a different name: hermes profile import <archive> --name <name>")])).await?).await);
        }
        let profile_dir = Shared::of(
            call(
                world,
                "hermes_cli.profiles:get_profile_dir",
                Args::new([canon.get()]),
            )
            .await?,
        );
        if world
            .is_true(
                &world
                    .call(&profile_dir.get(), "exists", Args::default())
                    .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.profiles:_profile_exists_error",
                    Args::new([canon.get(), profile_dir.get()]),
                )
                .await?,
            )
            .await);
        }
        let tempfile = world.look_up("tempfile").await?;
        let create_lock = world
            .look_up("hermes_cli.profile_provision:_create_lock")
            .await?;
        let prepare_imported_tree = world
            .look_up("hermes_cli.profiles_initialization:prepare_imported_tree")
            .await?;
        let publish_staging = world
            .look_up("hermes_cli.profiles_initialization:publish_staging")
            .await?;
        world
            .call(
                &world.get(&profile_dir.get(), "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let scope_3 = world
            .call(&create_lock, "__call__", Args::new([canon.get()]))
            .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let scope_5 = world
                .call(
                    &tempfile,
                    "TemporaryDirectory",
                    Args::default()
                        .with("prefix", {
                            let mut shown_7 = String::new();
                            shown_7.push_str(".");
                            shown_7 += &shown(world, &canon.get(), ' ', "").await?;
                            shown_7.push_str(".staging-");
                            Val::from(shown_7)
                        })
                        .with("dir", world.get(&profile_dir.get(), "parent").await?)
                        .with("ignore_cleanup_errors", Val::Bool(true)),
                )
                .await?;
            let entered_8 = enter(world, &scope_5).await?;
            let done_6 = block(async {
                let staging_root = entered_8;
                call(
                    world,
                    "hermes_cli.profiles:safe_extract_targz",
                    Args::new([
                        archive.clone(),
                        call(
                            world,
                            "hermes_cli.profiles:Path",
                            Args::new([staging_root.clone()]),
                        )
                        .await?,
                    ])
                    .with("allow_symlinks", Val::Bool(true)),
                )
                .await?;
                let extracted = op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "hermes_cli.profiles:Path",
                        Args::new([staging_root.clone()]),
                    )
                    .await?,
                    &archive_root,
                )
                .await?;
                if !(world
                    .is_true(&world.call(&extracted, "is_dir", Args::default()).await?)
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9.push_str("Profile archive root is missing or invalid: ");
                                shown_9 += &shown(world, &archive_root, ' ', "").await?;
                                Val::from(shown_9)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                world
                    .call(
                        &prepare_imported_tree,
                        "__call__",
                        Args::new([extracted.clone()]),
                    )
                    .await?;
                world
                    .call(
                        &publish_staging,
                        "__call__",
                        Args::new([
                            extracted.clone(),
                            profile_dir.get(),
                            world.closure(
                                "hermes_cli.profiles:import_profile.<locals>.<lambda>",
                                &[],
                                import_profile_lambda,
                                vec![],
                                &[("canon", &canon), ("profile_dir", &profile_dir)],
                            ),
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.profiles:clear_named_profile_deleted",
            Args::new([profile_dir.get()]),
        )
        .await?;
        Ok(profile_dir.get())
    })
}

/// `hermes_cli.profiles:import_profile.<locals>.<lambda>`
fn import_profile_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canon = locals.shared("canon");
        let profile_dir = locals.shared("profile_dir");
        Ok(call(
            world,
            "hermes_cli.profiles:_profile_exists_error",
            Args::new([canon.get(), profile_dir.get()]),
        )
        .await?)
    })
}

/// `hermes_cli.profiles:_refuse_rename_without_file_tooling`
fn refuse_rename_without_file_tooling(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old_canon = locals.take("old_canon");
        let backend = world
            .call(
                &world.look_up("hermes_cli.profiles:_config_backend").await?,
                "get_config_backend",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(&backend, "supports_file_tooling", Args::default())
                    .await?,
            )
            .await?)
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Cannot rename profile '");
shown_1 += &shown(world, &old_canon, ' ', "").await?;
shown_1.push_str("': its config lives in the ");
shown_1 += &shown(world, &world.get(&backend, "name").await?, 'r', "").await?;
shown_1.push_str(" config backend under that name, and renaming it there is not supported. Nothing was changed.");
Val::from(shown_1) }])).await?).await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles:rename_profile`
fn rename_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old_name = locals.take("old_name");
        let new_name = locals.take("new_name");
        let old_canon = Shared::of(
            call(
                world,
                "hermes_cli.profiles:_canon_valid",
                Args::new([old_name.clone()]),
            )
            .await?,
        );
        if equal(world, &old_canon.get(), &text("default")).await? {
            if !(world
                .is_true(
                    &world
                        .call(
                            &{
                                let first_1 = new_name.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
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
                        Args::new([text("Display name cannot be empty.")]),
                    )
                    .await?,
                )
                .await);
            }
            let cleaned = call(
                world,
                "hermes_cli.profiles:set_profile_display_name",
                Args::new([text("default"), new_name.clone()]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2.push_str("✓ Display name set: ");
                    shown_2 += &shown(world, &cleaned, ' ', "").await?;
                    shown_2.push_str(" (canonical id remains 'default')");
                    Val::from(shown_2)
                }]),
            )
            .await?;
            return call(
                world,
                "hermes_cli.profiles:_get_default_hermes_home",
                Args::default(),
            )
            .await;
        }
        let new_canon = Shared::of(
            call(
                world,
                "hermes_cli.profiles:_canon_valid",
                Args::new([new_name.clone()]),
            )
            .await?,
        );
        if equal(world, &new_canon.get(), &text("default")).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Cannot rename to 'default' — it is reserved.")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "hermes_cli.profiles:_refuse_rename_without_file_tooling",
            Args::new([old_canon.get()]),
        )
        .await?;
        let old_dir = call(
            world,
            "hermes_cli.profiles:get_profile_dir",
            Args::new([old_canon.get()]),
        )
        .await?;
        let new_dir = Shared::of(
            call(
                world,
                "hermes_cli.profiles:get_profile_dir",
                Args::new([new_canon.get()]),
            )
            .await?,
        );
        if !(world
            .is_true(&world.call(&old_dir, "is_dir", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.profiles:_unknown_profile_error",
                    Args::new([old_canon.get()]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &world
                    .call(&new_dir.get(), "exists", Args::default())
                    .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.profiles:_profile_exists_error",
                    Args::new([new_canon.get(), new_dir.get()]),
                )
                .await?,
            )
            .await);
        }
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let publish_staging = world
            .look_up("hermes_cli.profiles_initialization:publish_staging")
            .await?;
        let shutdown_mcp_servers = world
            .look_up("tools.mcp.runtime:shutdown_mcp_servers")
            .await?;
        let gw_running = call(
            world,
            "hermes_cli.profiles:_check_gateway_running",
            Args::new([old_dir.clone()]),
        )
        .await?;
        let value_3 = Val::Bool(false);
        let mut service_removed = value_3.clone();
        let mut live_mux = value_3.clone();
        let mut renamed = value_3.clone();
        let [part_4, part_5] = unpack(
            world,
            &Val::tuple([
                Val::None,
                call(
                    world,
                    "hermes_cli.profiles:named_profile_is_deleted",
                    Args::new([old_dir.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let mut old_identity = part_4;
        let unfinished_delete = part_5;
        let done_6 = block(async {
service_removed = call(world, "hermes_cli.profiles:_cleanup_gateway_service", Args::new([old_canon.get(), old_dir.clone()])).await?;
call(world, "hermes_cli.profiles:_maybe_unregister_gateway_service", Args::new([old_canon.get()])).await?;
if world.is_true(&gw_running).await? {
call(world, "hermes_cli.profiles:_stop_gateway_process", Args::new([old_dir.clone()])).await?;
}
call(world, "hermes_cli.profiles:_stop_bot_desktop", Args::new([old_dir.clone()])).await?;
let [part_7, part_8] = unpack(world, &Val::tuple([call(world, "hermes_cli.profiles:_live_default_multiplexer", Args::default()).await?, world.call(&old_dir, "lstat", Args::default()).await?])).await?;
live_mux = part_7;
old_identity = part_8;
call(world, "hermes_cli.profiles:mark_named_profile_deleted", Args::new([old_dir.clone()]).with("incomplete", Val::Bool(true))).await?;
if world.is_true(&live_mux).await? {
call(world, "hermes_cli.profiles:_notify_multiplexer", Args::new([old_canon.get()])).await?;
}
world.call(&shutdown_mcp_servers, "__call__", Args::default().with("scope", world.call(&hermes_home_key, "__call__", Args::new([old_dir.clone()])).await?)).await?;
if world.is_true(&live_mux).await? && !(world.is_true(&call(world, "hermes_cli.profiles:wait_profile_unowned", Args::new([old_dir.clone()])).await?).await?) {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("a running gateway still owns this profile; retry the rename once it settles")])).await?).await);
}
world.call(&publish_staging, "__call__", Args::new([old_dir.clone(), new_dir.get(), world.closure("hermes_cli.profiles:rename_profile.<locals>.<lambda>", &[], rename_profile_lambda, vec![], &[("new_canon", &new_canon), ("new_dir", &new_dir)])])).await?;
renamed = Val::Bool(true);
Ok(Flow::Next)
}).await;
        let end_9 =
            block(async {
                let mut moved = renamed.clone();
                if !world.is_true(&moved).await? && !old_identity.is_none() {
                    let scope_10 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:OSError")?]),
                    )
                    .await?;
                    enter(world, &scope_10).await?;
                    let done_11 = block(async {
                        moved = call(
                            world,
                            "posixpath:samestat",
                            Args::new([
                                world.call(&new_dir.get(), "lstat", Args::default()).await?,
                                old_identity.clone(),
                            ]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_10, done_11).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
                if world.is_true(&moved).await? {
                    call(
                        world,
                        "hermes_cli.profiles:clear_named_profile_deleted",
                        Args::new([new_dir.get()]),
                    )
                    .await?;
                } else if !world.is_true(&unfinished_delete).await?
                    && world
                        .is_true(&world.call(&old_dir, "is_dir", Args::default()).await?)
                        .await?
                {
                    call(
                        world,
                        "hermes_cli.profiles:clear_named_profile_deleted",
                        Args::new([old_dir.clone()]),
                    )
                    .await?;
                    if world.is_true(&live_mux).await? {
                        call(
                            world,
                            "hermes_cli.profiles:_notify_multiplexer",
                            Args::new([old_canon.get()]),
                        )
                        .await?;
                    }
                    call(
                        world,
                        "hermes_cli.profiles:_maybe_register_gateway_service",
                        Args::new([old_canon.get()]),
                    )
                    .await?;
                    if world.is_true(&service_removed).await? {
                        call(world, "builtins:print", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("⚠ The gateway service was removed. Reinstall it with: hermes -p ");
shown_12 += &shown(world, &old_canon.get(), ' ', "").await?;
shown_12.push_str(" gateway install");
Val::from(shown_12) }])).await?;
                    }
                }
                Ok(Flow::Next)
            })
            .await?;
        match end_9 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_13 = String::new();
                shown_13.push_str("✓ Renamed ");
                shown_13 += &shown(world, &world.get(&old_dir, "name").await?, ' ', "").await?;
                shown_13.push_str(" → ");
                shown_13 +=
                    &shown(world, &world.get(&new_dir.get(), "name").await?, ' ', "").await?;
                Val::from(shown_13)
            }]),
        )
        .await?;
        world
            .call(
                &world.look_up("hermes_cli.profiles:projects_db").await?,
                "try_rename_profile_agents",
                Args::new([old_canon.get(), new_canon.get()]),
            )
            .await?;
        let record_profile_rename = world
            .look_up("hermes_cli.profile_identity:_record_profile_rename")
            .await?;
        world
            .call(
                &record_profile_rename,
                "__call__",
                Args::new([new_dir.get(), old_canon.get()]),
            )
            .await?;
        let notify_memory_provider = world
            .look_up("hermes_cli.profile_memory_config:notify_memory_provider")
            .await?;
        world
            .call(
                &notify_memory_provider,
                "__call__",
                Args::new([
                    new_dir.get(),
                    world.closure(
                        "hermes_cli.profiles:rename_profile.<locals>.<lambda>",
                        &[],
                        rename_profile_lambda_2,
                        vec![Param {
                            name: "p",
                            kind: "",
                            default: None,
                        }],
                        &[
                            ("new_canon", &new_canon),
                            ("new_dir", &new_dir),
                            ("old_canon", &old_canon),
                        ],
                    ),
                ]),
            )
            .await?;
        call(
            world,
            "hermes_cli.profiles:remove_wrapper_script",
            Args::new([old_canon.get()]),
        )
        .await?;
        let collision = call(
            world,
            "hermes_cli.profiles:check_alias_collision",
            Args::new([new_canon.get()]),
        )
        .await?;
        if !world.is_true(&collision).await? {
            call(
                world,
                "hermes_cli.profiles:create_wrapper_script",
                Args::new([new_canon.get()]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_14 = String::new();
                    shown_14.push_str("✓ Alias updated: ");
                    shown_14 += &shown(world, &new_canon.get(), ' ', "").await?;
                    Val::from(shown_14)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_15 = String::new();
                    shown_15.push_str("⚠ Cannot create alias '");
                    shown_15 += &shown(world, &new_canon.get(), ' ', "").await?;
                    shown_15.push_str("' — ");
                    shown_15 += &shown(world, &collision, ' ', "").await?;
                    Val::from(shown_15)
                }]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.profiles:_retarget_active_profile",
            Args::new([old_canon.get(), new_canon.get(), {
                let mut shown_16 = String::new();
                shown_16.push_str("✓ Active profile updated: ");
                shown_16 += &shown(world, &new_canon.get(), ' ', "").await?;
                Val::from(shown_16)
            }]),
        )
        .await?;
        let migrate_profile_identity = world
            .look_up("hermes_cli.profile_identity:_migrate_profile_identity")
            .await?;
        world
            .call(
                &migrate_profile_identity,
                "__call__",
                Args::new([old_canon.get(), new_canon.get(), live_mux.clone()]),
            )
            .await?;
        if world.is_true(&live_mux).await? {
            call(
                world,
                "hermes_cli.profiles:_notify_multiplexer",
                Args::new([new_canon.get()]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.profiles:_maybe_register_gateway_service",
            Args::new([new_canon.get()]),
        )
        .await?;
        if world.is_true(&service_removed).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_17 = String::new();
                    shown_17.push_str(
                        "⚠ The gateway service was removed. Reinstall it with: hermes -p ",
                    );
                    shown_17 += &shown(world, &new_canon.get(), ' ', "").await?;
                    shown_17.push_str(" gateway install");
                    Val::from(shown_17)
                }]),
            )
            .await?;
        }
        Ok(new_dir.get())
    })
}

/// `hermes_cli.profiles:rename_profile.<locals>.<lambda>`
fn rename_profile_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let new_canon = locals.shared("new_canon");
        let new_dir = locals.shared("new_dir");
        Ok(call(
            world,
            "hermes_cli.profiles:_profile_exists_error",
            Args::new([new_canon.get(), new_dir.get()]),
        )
        .await?)
    })
}

/// `hermes_cli.profiles:rename_profile.<locals>.<lambda>`
fn rename_profile_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        let new_canon = locals.shared("new_canon");
        let new_dir = locals.shared("new_dir");
        let old_canon = locals.shared("old_canon");
        Ok(world
            .call(
                &p,
                "on_profile_renamed",
                Args::new([
                    old_canon.get(),
                    new_canon.get(),
                    call(world, "builtins:str", Args::new([new_dir.get()])).await?,
                ]),
            )
            .await?)
    })
}

/// `hermes_cli.profiles:profile_root_for_env_home`
fn profile_root_for_env_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut env_home = locals.take("env_home");
        let default_root = locals.take("default_root");
        env_home = world.call(&env_home, "strip", Args::default()).await?;
        if !world.is_true(&env_home).await? {
            return Ok(default_root.clone());
        }
        call(
            world,
            "hermes_cli.profiles:profile_layout_root",
            Args::new([call(
                world,
                "hermes_cli.profiles:Path",
                Args::new([env_home.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.profiles:resolve_profile_env`
fn resolve_profile_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_name = locals.take("profile_name");
        let canon = call(
            world,
            "hermes_cli.profiles:_canon_valid",
            Args::new([profile_name.clone()]),
        )
        .await?;
        let root = call(
            world,
            "hermes_cli.profiles:profile_root_for_env_home",
            Args::new([
                call(
                    world,
                    "os:environ.get",
                    Args::new([text("HERMES_HOME"), text("")]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.profiles:_get_default_hermes_home",
                    Args::default(),
                )
                .await?,
            ]),
        )
        .await?;
        if equal(world, &canon, &text("default")).await? {
            return call(world, "builtins:str", Args::new([root.clone()])).await;
        }
        let profile_dir = op(
            world,
            Op::Div,
            &op(world, Op::Div, &root, &text("profiles")).await?,
            &canon,
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.profiles:named_profile_is_live",
                    Args::new([profile_dir.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.profiles:_missing_profile_error",
                    Args::new([canon.clone(), profile_dir.clone()]),
                )
                .await?,
            )
            .await);
        }
        call(world, "builtins:str", Args::new([profile_dir.clone()])).await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.profiles:_non_exportable_entries",
        non_exportable_entries
    ),
    code!(
        "hermes_cli.profiles:_clone_all_copytree_ignore",
        clone_all_copytree_ignore
    ),
    code!("hermes_cli.profiles:_fold", fold),
    code!(
        "hermes_cli.profiles:profile_path_is_private",
        profile_path_is_private
    ),
    code!(
        "hermes_cli.profiles:profile_path_contains_private_store",
        profile_path_contains_private_store
    ),
    code!("hermes_cli.profiles:_get_profiles_root", get_profiles_root),
    code!(
        "hermes_cli.profiles:_get_default_hermes_home",
        get_default_hermes_home
    ),
    code!(
        "hermes_cli.profiles:_get_active_profile_path",
        get_active_profile_path
    ),
    code!("hermes_cli.profiles:_get_wrapper_dir", get_wrapper_dir),
    code!("hermes_cli.profiles:_wrapper_path", wrapper_path),
    code!("hermes_cli.profiles:_find_our_wrapper", find_our_wrapper),
    code!("hermes_cli.profiles:_is_our_wrapper", is_our_wrapper),
    code!(
        "hermes_cli.profiles:_missing_profile_error",
        missing_profile_error
    ),
    code!(
        "hermes_cli.profiles:_unknown_profile_error",
        unknown_profile_error
    ),
    code!(
        "hermes_cli.profiles:_profile_exists_error",
        profile_exists_error
    ),
    code!(
        "hermes_cli.profiles:_suggest_profile_name",
        suggest_profile_name
    ),
    code!(
        "hermes_cli.profiles:_invalid_profile_name_error",
        invalid_profile_name_error
    ),
    code!(
        "hermes_cli.profiles:normalize_profile_name",
        normalize_profile_name
    ),
    code!(
        "hermes_cli.profiles:validate_profile_name",
        validate_profile_name
    ),
    code!(
        "hermes_cli.profiles:validate_alias_name",
        validate_alias_name
    ),
    code!("hermes_cli.profiles:_canon_valid", canon_valid),
    code!(
        "hermes_cli.profiles:_existing_profile_dir",
        existing_profile_dir
    ),
    code!("hermes_cli.profiles:get_profile_dir", get_profile_dir),
    code!("hermes_cli.profiles:profile_exists", profile_exists),
    code!(
        "hermes_cli.profiles:profile_matches_home",
        profile_matches_home
    ),
    code!(
        "hermes_cli.profiles:_iter_named_profile_dirs",
        iter_named_profile_dirs
    ),
    code!("hermes_cli.profiles:list_profile_names", list_profile_names),
    code!(
        "hermes_cli.profiles:check_alias_collision",
        check_alias_collision
    ),
    code!(
        "hermes_cli.profiles:_is_wrapper_dir_in_path",
        is_wrapper_dir_in_path
    ),
    code!(
        "hermes_cli.profiles:create_wrapper_script",
        create_wrapper_script
    ),
    code!(
        "hermes_cli.profiles:remove_wrapper_script",
        remove_wrapper_script
    ),
    code!(
        "hermes_cli.profiles:find_alias_for_profile",
        find_alias_for_profile
    ),
    code!("hermes_cli.profiles:build_alias_map", build_alias_map),
    code!("hermes_cli.profiles:_load_yaml_dict", load_yaml_dict),
    code!(
        "hermes_cli.profiles:_read_distribution_meta",
        read_distribution_meta
    ),
    code!("hermes_cli.profiles:_read_config_model", read_config_model),
    code!("hermes_cli.profiles:_seed_model_config", seed_model_config),
    code!(
        "hermes_cli.profiles:_check_gateway_running",
        check_gateway_running
    ),
    code!(
        "hermes_cli.profiles:_served_by_running_multiplexer",
        served_by_running_multiplexer
    ),
    code!(
        "hermes_cli.profiles:_skills_dir_signature",
        skills_dir_signature
    ),
    code!("hermes_cli.profiles:_walk_skill_count", walk_skill_count),
    code!("hermes_cli.profiles:_count_skills", count_skills),
    code!(
        "hermes_cli.profiles:_cached_skill_count",
        cached_skill_count
    ),
    code!("hermes_cli.profiles:read_profile_meta", read_profile_meta),
    code!(
        "hermes_cli.profiles:_clean_previous_names",
        clean_previous_names
    ),
    code!("hermes_cli.profiles:write_profile_meta", write_profile_meta),
    code!(
        "hermes_cli.profiles:format_profile_label",
        format_profile_label
    ),
    code!(
        "hermes_cli.profiles:set_profile_display_name",
        set_profile_display_name
    ),
    code!("hermes_cli.profiles:_profile_info", profile_info),
    code!("hermes_cli.profiles:list_profiles", list_profiles),
    code!(
        "hermes_cli.profiles:profile_is_standalone",
        profile_is_standalone
    ),
    code!("hermes_cli.profiles:_standalone_truthy", standalone_truthy),
    code!("hermes_cli.profiles:parked_marker_path", parked_marker_path),
    code!("hermes_cli.profiles:profile_is_parked", profile_is_parked),
    code!("hermes_cli.profiles:profiles_to_serve", profiles_to_serve),
    code!(
        "hermes_cli.profiles:_resolve_clone_source",
        resolve_clone_source
    ),
    code!("hermes_cli.profiles:_clone_file", clone_file),
    code!(
        "hermes_cli.profiles:_materialize_symlinked_files",
        materialize_symlinked_files
    ),
    code!("hermes_cli.profiles:_junction_target", junction_target),
    code!(
        "hermes_cli.profiles:_copytree_keep_junctions",
        copytree_keep_junctions
    ),
    code!("hermes_cli.profiles:_clone_all_into", clone_all_into),
    code!(
        "hermes_cli.profiles:_strip_multiplex_flag",
        strip_multiplex_flag
    ),
    code!(
        "hermes_cli.profiles:_clone_plugins_ignore",
        clone_plugins_ignore
    ),
    code!("hermes_cli.profiles:_clone_plugins", clone_plugins),
    code!(
        "hermes_cli.profiles:cloned_plugin_names",
        cloned_plugin_names
    ),
    code!(
        "hermes_cli.profiles:_bootstrap_profile_dir",
        bootstrap_profile_dir
    ),
    code!("hermes_cli.profiles:create_profile", create_profile),
    code!(
        "hermes_cli.profiles:_notify_multiplexer",
        notify_multiplexer
    ),
    code!("hermes_cli.profiles:_purge_identity", purge_identity),
    code!(
        "hermes_cli.profiles:_live_default_multiplexer",
        live_default_multiplexer
    ),
    code!(
        "hermes_cli.profiles:seed_profile_skills",
        seed_profile_skills
    ),
    code!(
        "hermes_cli.profiles:backfill_profile_envs",
        backfill_profile_envs
    ),
    code!("hermes_cli.profiles:_is_hermes_argv", is_hermes_argv),
    code!(
        "hermes_cli.profiles:_argv_profile_selectors",
        argv_profile_selectors
    ),
    code!(
        "hermes_cli.profiles:_profile_bound_backend_pids",
        profile_bound_backend_pids
    ),
    code!(
        "hermes_cli.profiles:_wait_then_force_kill",
        wait_then_force_kill
    ),
    code!(
        "hermes_cli.profiles:_stop_profile_backends",
        stop_profile_backends
    ),
    code!("hermes_cli.profiles:_stop_bot_desktop", stop_bot_desktop),
    code!(
        "hermes_cli.profiles:_print_delete_summary",
        print_delete_summary
    ),
    code!(
        "hermes_cli.profiles:ProfileIdentitySettlementPending.__init__",
        profile_identity_settlement_pending_init
    ),
    code!("hermes_cli.profiles:delete_profile", delete_profile),
    code!(
        "hermes_cli.profiles:_s6_runtime_manager",
        s6_runtime_manager
    ),
    code!(
        "hermes_cli.profiles:_maybe_register_gateway_service",
        maybe_register_gateway_service
    ),
    code!(
        "hermes_cli.profiles:_maybe_unregister_gateway_service",
        maybe_unregister_gateway_service
    ),
    code!(
        "hermes_cli.profiles:_cleanup_gateway_service",
        cleanup_gateway_service
    ),
    code!(
        "hermes_cli.profiles:_stop_gateway_process",
        stop_gateway_process
    ),
    code!("hermes_cli.profiles:get_active_profile", get_active_profile),
    code!("hermes_cli.profiles:set_active_profile", set_active_profile),
    code!(
        "hermes_cli.profiles:_retarget_active_profile",
        retarget_active_profile
    ),
    code!(
        "hermes_cli.profiles:get_active_profile_name",
        get_active_profile_name
    ),
    code!(
        "hermes_cli.profiles:current_profile_name",
        current_profile_name
    ),
    code!(
        "hermes_cli.profiles:_inside_git_checkout",
        inside_git_checkout
    ),
    code!(
        "hermes_cli.profiles:_profile_export_directory",
        profile_export_directory
    ),
    code!(
        "hermes_cli.profiles:get_profile_export_path",
        get_profile_export_path
    ),
    code!(
        "hermes_cli.profiles:_default_export_ignore",
        default_export_ignore
    ),
    code!(
        "hermes_cli.profiles:_export_credential_entries",
        export_credential_entries
    ),
    code!("hermes_cli.profiles:export_profile", export_profile),
    code!("hermes_cli.profiles:import_profile", import_profile),
    code!(
        "hermes_cli.profiles:_refuse_rename_without_file_tooling",
        refuse_rename_without_file_tooling
    ),
    code!("hermes_cli.profiles:rename_profile", rename_profile),
    code!(
        "hermes_cli.profiles:profile_root_for_env_home",
        profile_root_for_env_home
    ),
    code!(
        "hermes_cli.profiles:resolve_profile_env",
        resolve_profile_env
    ),
];
