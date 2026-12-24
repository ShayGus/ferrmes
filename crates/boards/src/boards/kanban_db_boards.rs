//! `hermes_cli.kanban_db_boards` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_db_boards:_dir_holds_board`
fn dir_holds_board(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        world
            .call(
                &op(world, Op::Div, &d, &text("board.json")).await?,
                "exists",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.kanban_db_boards:board_metadata_path`
fn board_metadata_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.take("board");
        op(
            world,
            Op::Div,
            &world
                .call(
                    &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                    "board_dir",
                    Args::new([world
                        .call(
                            &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                            "_slug_or_default",
                            Args::new([board.clone()]),
                        )
                        .await?]),
                )
                .await?,
            &text("board.json"),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_boards:_default_board_display_name`
fn default_board_display_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        Ok({
            let first_1 = world
                .call(
                    &text(" "),
                    "join",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(
                            world,
                            &world
                                .call(
                                    &world
                                        .call(&slug, "replace", Args::new([text("_"), text("-")]))
                                        .await?,
                                    "split",
                                    Args::new([text("-")]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let part = thing_4;
                            if !world.is_true(&part).await? {
                                continue;
                            }
                            all_2.push(world.call(&part, "capitalize", Args::default()).await?);
                        }
                        all_2
                    })]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                slug.clone()
            }
        })
    })
}

/// `hermes_cli.kanban_db_boards:read_board_metadata`
fn read_board_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.take("board");
        let slug = world
            .call(
                &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                "_slug_or_default",
                Args::new([board.clone()]),
            )
            .await?;
        let meta = {
            let new_1 = NewDict::default();
            new_1.put(text("slug"), slug.clone());
            new_1.put(
                text("name"),
                call(
                    world,
                    "hermes_cli.kanban_db_boards:_default_board_display_name",
                    Args::new([slug.clone()]),
                )
                .await?,
            );
            new_1.put(text("description"), text(""));
            new_1.put(text("icon"), text(""));
            new_1.put(text("color"), text(""));
            new_1.put(text("default_workdir"), Val::None);
            new_1.put(text("project_id"), Val::None);
            new_1.put(text("project_profile"), Val::None);
            new_1.put(text("created_at"), Val::None);
            new_1.put(text("archived"), Val::Bool(false));
            new_1.done()
        };
        let mut done_2 = block(async {
            let p = call(
                world,
                "hermes_cli.kanban_db_boards:board_metadata_path",
                Args::new([slug.clone()]),
            )
            .await?;
            if world
                .is_true(&world.call(&p, "exists", Args::default()).await?)
                .await?
            {
                let raw = call(
                    world,
                    "json:loads",
                    Args::new([world
                        .call(
                            &p,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?]),
                )
                .await?;
                if world
                    .is_instance(&raw, &world.name("builtins:dict")?)
                    .await?
                {
                    put_item(world, &raw, &text("slug"), slug.clone()).await?;
                    world
                        .call(&meta, "update", Args::new([raw.clone()]))
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("json:JSONDecodeError").await?,
                ]),
            )
            .await?
            {
                done_2 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        put_item(
            world,
            &meta,
            &text("db_path"),
            call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                        "kanban_db_path",
                        Args::new([slug.clone()]),
                    )
                    .await?]),
            )
            .await?,
        )
        .await?;
        Ok(meta.clone())
    })
}

/// `hermes_cli.kanban_db_boards:write_board_metadata`
fn write_board_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.take("board");
        let name = locals.take("name");
        let description = locals.take("description");
        let icon = locals.take("icon");
        let color = locals.take("color");
        let archived = locals.take("archived");
        let default_workdir = locals.take("default_workdir");
        let project_id = locals.take("project_id");
        let mut project_profile = locals.take("project_profile");
        world
            .call(
                &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                "_assert_not_delegated_child_mutation",
                Args::default(),
            )
            .await?;
        let slug = world
            .call(
                &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                "_slug_or_default",
                Args::new([board.clone()]),
            )
            .await?;
        let meta = call(
            world,
            "hermes_cli.kanban_db_boards:read_board_metadata",
            Args::new([slug.clone()]),
        )
        .await?;
        world
            .call(&meta, "pop", Args::new([text("db_path"), Val::None]))
            .await?;
        if !name.is_none() {
            put_item(world, &meta, &text("name"), {
                let first_1 = world
                    .call(
                        &call(world, "builtins:str", Args::new([name.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(
                        world,
                        "hermes_cli.kanban_db_boards:_default_board_display_name",
                        Args::new([slug.clone()]),
                    )
                    .await?
                }
            })
            .await?;
        }
        let mut key = Val::None;
        let mut value = Val::None;
        let mut each_2 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("description"), description.clone()]),
                Val::tuple([text("icon"), icon.clone()]),
                Val::tuple([text("color"), color.clone()]),
            ]),
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            key = part_4;
            value = part_5;
            if !value.is_none() {
                put_item(
                    world,
                    &meta,
                    &key,
                    call(world, "builtins:str", Args::new([value.clone()])).await?,
                )
                .await?;
            }
        }
        if !archived.is_none() {
            put_item(
                world,
                &meta,
                &text("archived"),
                call(world, "builtins:bool", Args::new([archived.clone()])).await?,
            )
            .await?;
        }
        if !project_id.is_none() && project_profile.is_none() {
            project_profile = text("");
        }
        let mut each_6 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("default_workdir"), default_workdir.clone()]),
                Val::tuple([text("project_id"), project_id.clone()]),
                Val::tuple([text("project_profile"), project_profile.clone()]),
            ]),
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            key = part_8;
            value = part_9;
            if !value.is_none() {
                put_item(
                    world,
                    &meta,
                    &key,
                    if world.is_true(&value).await? {
                        call(world, "builtins:str", Args::new([value.clone()])).await?
                    } else {
                        Val::None
                    },
                )
                .await?;
            }
        }
        if !(world
            .is_true(
                &world
                    .call(&meta, "get", Args::new([text("created_at")]))
                    .await?,
            )
            .await?)
        {
            put_item(
                world,
                &meta,
                &text("created_at"),
                call(
                    world,
                    "builtins:int",
                    Args::new([call(world, "time:time", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
        }
        let path = call(
            world,
            "hermes_cli.kanban_db_boards:board_metadata_path",
            Args::new([slug.clone()]),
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
        world
            .call(
                &path,
                "write_text",
                Args::new([op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "json:dumps",
                        Args::new([meta.clone()])
                            .with("indent", Val::Int(2))
                            .with("ensure_ascii", Val::Bool(false)),
                    )
                    .await?,
                    &text("\n"),
                )
                .await?])
                .with("encoding", text("utf-8")),
            )
            .await?;
        put_item(
            world,
            &meta,
            &text("db_path"),
            call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                        "kanban_db_path",
                        Args::new([slug.clone()]),
                    )
                    .await?]),
            )
            .await?,
        )
        .await?;
        Ok(meta.clone())
    })
}

/// `hermes_cli.kanban_db_boards:retarget_project_owner`
fn retarget_project_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old = locals.take("old");
        let new = locals.take("new");
        let changed = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.kanban_db_boards:list_boards",
                Args::default().with("include_archived", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let meta = thing_2;
            if equal(
                world,
                &world
                    .call(&meta, "get", Args::new([text("project_profile")]))
                    .await?,
                &old,
            )
            .await?
            {
                call(
                    world,
                    "hermes_cli.kanban_db_boards:write_board_metadata",
                    Args::new([item(world, &meta, &text("slug")).await?])
                        .with("project_profile", new.clone()),
                )
                .await?;
                world
                    .call(
                        &changed,
                        "append",
                        Args::new([item(world, &meta, &text("slug")).await?]),
                    )
                    .await?;
            }
        }
        Ok(changed.clone())
    })
}

/// `hermes_cli.kanban_db_boards:create_board`
fn create_board(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let name = locals.take("name");
        let description = locals.take("description");
        let icon = locals.take("icon");
        let color = locals.take("color");
        let default_workdir = locals.take("default_workdir");
        let project_id = locals.take("project_id");
        let project_profile = locals.take("project_profile");
        let normed = world
            .call(
                &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                "_require_slug",
                Args::new([slug.clone()]),
            )
            .await?;
        let meta = call(
            world,
            "hermes_cli.kanban_db_boards:write_board_metadata",
            Args::new([normed.clone()])
                .with("name", name.clone())
                .with("description", description.clone())
                .with("icon", icon.clone())
                .with("color", color.clone())
                .with("default_workdir", default_workdir.clone())
                .with("project_id", project_id.clone())
                .with("project_profile", project_profile.clone())
                .with("archived", Val::Bool(false)),
        )
        .await?;
        world
            .call(
                &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                "init_db",
                Args::default().with("board", normed.clone()),
            )
            .await?;
        Ok(meta.clone())
    })
}

/// `hermes_cli.kanban_db_boards:list_boards`
fn list_boards(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let include_archived = locals.take("include_archived");
        let entries = list(vec![
            call(
                world,
                "hermes_cli.kanban_db_boards:read_board_metadata",
                Args::new([world
                    .get(
                        &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                        "DEFAULT_BOARD",
                    )
                    .await?]),
            )
            .await?,
        ]);
        let seen = set(
            world,
            vec![
                world
                    .get(
                        &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                        "DEFAULT_BOARD",
                    )
                    .await?,
            ],
        )
        .await?;
        let root = world
            .call(
                &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                "boards_root",
                Args::default(),
            )
            .await?;
        if world
            .is_true(&world.call(&root, "is_dir", Args::default()).await?)
            .await?
        {
            let mut normed = Val::None;
            let mut each_1 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([world.call(&root, "iterdir", Args::default()).await?]).with(
                        "key",
                        world.closure(
                            "hermes_cli.kanban_db_boards:list_boards.<locals>.<lambda>",
                            &[],
                            list_boards_lambda,
                            vec![Param {
                                name: "p",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    ),
                )
                .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let child = thing_2;
                if !(world
                    .is_true(&world.call(&child, "is_dir", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                let mut done_3 = block(async {
                    normed = world
                        .call(
                            &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                            "_normalize_board_slug",
                            Args::new([world.get(&child, "name").await?]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_4) = &done_3 {
                    let error_4 = error_4.clone();
                    if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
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
                if !world.is_true(&normed).await?
                    || (contains(world, &seen, &normed).await?)
                    || !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.kanban_db_boards:_dir_holds_board",
                                Args::new([child.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    continue;
                }
                let meta = call(
                    world,
                    "hermes_cli.kanban_db_boards:read_board_metadata",
                    Args::new([normed.clone()]),
                )
                .await?;
                if world
                    .is_true(
                        &world
                            .call(&meta, "get", Args::new([text("archived")]))
                            .await?,
                    )
                    .await?
                    && !world.is_true(&include_archived).await?
                {
                    continue;
                }
                world
                    .call(&entries, "append", Args::new([meta.clone()]))
                    .await?;
                world
                    .call(&seen, "add", Args::new([normed.clone()]))
                    .await?;
            }
        }
        Ok(entries.clone())
    })
}

/// `hermes_cli.kanban_db_boards:list_boards.<locals>.<lambda>`
fn list_boards_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        Ok(world
            .call(&world.get(&p, "name").await?, "lower", Args::default())
            .await?)
    })
}

/// `hermes_cli.kanban_db_boards:remove_board`
fn remove_board(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let archive = locals.take("archive");
        world
            .call(
                &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                "_assert_not_delegated_child_mutation",
                Args::default(),
            )
            .await?;
        let normed = world
            .call(
                &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                "_require_slug",
                Args::new([slug.clone()]),
            )
            .await?;
        if equal(
            world,
            &normed,
            &world
                .get(
                    &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                    "DEFAULT_BOARD",
                )
                .await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("the 'default' board cannot be removed")]),
                )
                .await?,
            )
            .await);
        }
        let d = world
            .call(
                &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                "board_dir",
                Args::new([normed.clone()]),
            )
            .await?;
        if !(world
            .is_true(&world.call(&d, "exists", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("board ");
                        shown_1 += &shown(world, &normed, 'r', "").await?;
                        shown_1.push_str(" does not exist");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if equal(
            world,
            &world
                .call(
                    &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                    "get_current_board",
                    Args::default(),
                )
                .await?,
            &normed,
        )
        .await?
        {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                    "clear_current_board",
                    Args::default(),
                )
                .await?;
        }
        world
            .call(
                &world
                    .get(
                        &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                        "_INITIALIZED_PATHS",
                    )
                    .await?,
                "discard",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &op(world, Op::Div, &d, &text("kanban.db")).await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?]),
            )
            .await?;
        if world.is_true(&archive).await? {
            let prior_meta = call(
                world,
                "hermes_cli.kanban_db_boards:read_board_metadata",
                Args::new([normed.clone()]),
            )
            .await?;
            let archive_root = op(
                world,
                Op::Div,
                &world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_boards:_kb").await?,
                        "boards_root",
                        Args::default(),
                    )
                    .await?,
                &text("_archived"),
            )
            .await?;
            world
                .call(
                    &archive_root,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            let ts = call(
                world,
                "builtins:int",
                Args::new([call(world, "time:time", Args::default()).await?]),
            )
            .await?;
            let mut target = op(world, Op::Div, &archive_root, &{
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &normed, ' ', "").await?;
                shown_2.push_str("-");
                shown_2 += &shown(world, &ts, ' ', "").await?;
                Val::from(shown_2)
            })
            .await?;
            let mut suffix = Val::Int(1);
            while world
                .is_true(&world.call(&target, "exists", Args::default()).await?)
                .await?
            {
                target = op(world, Op::Div, &archive_root, &{
                    let mut shown_3 = String::new();
                    shown_3 += &shown(world, &normed, ' ', "").await?;
                    shown_3.push_str("-");
                    shown_3 += &shown(world, &ts, ' ', "").await?;
                    shown_3.push_str("-");
                    shown_3 += &shown(world, &suffix, ' ', "").await?;
                    Val::from(shown_3)
                })
                .await?;
                suffix = change(world, Op::Add, &suffix, &Val::Int(1)).await?;
            }
            world
                .call(&d, "rename", Args::new([target.clone()]))
                .await?;
            call(
                world,
                "hermes_cli.kanban_db_boards:write_board_metadata",
                Args::new([normed.clone()])
                    .with(
                        "name",
                        world
                            .call(&prior_meta, "get", Args::new([text("name")]))
                            .await?,
                    )
                    .with(
                        "description",
                        world
                            .call(&prior_meta, "get", Args::new([text("description")]))
                            .await?,
                    )
                    .with(
                        "icon",
                        world
                            .call(&prior_meta, "get", Args::new([text("icon")]))
                            .await?,
                    )
                    .with(
                        "color",
                        world
                            .call(&prior_meta, "get", Args::new([text("color")]))
                            .await?,
                    )
                    .with(
                        "default_workdir",
                        world
                            .call(&prior_meta, "get", Args::new([text("default_workdir")]))
                            .await?,
                    )
                    .with(
                        "project_id",
                        world
                            .call(&prior_meta, "get", Args::new([text("project_id")]))
                            .await?,
                    )
                    .with(
                        "project_profile",
                        world
                            .call(&prior_meta, "get", Args::new([text("project_profile")]))
                            .await?,
                    )
                    .with("archived", Val::Bool(true)),
            )
            .await?;
            return Ok({
                let new_4 = NewDict::default();
                new_4.put(text("slug"), normed.clone());
                new_4.put(text("action"), text("archived"));
                new_4.put(
                    text("new_path"),
                    call(world, "builtins:str", Args::new([target.clone()])).await?,
                );
                new_4.done()
            });
        }
        let shutil = world.look_up("shutil").await?;
        world
            .call(&shutil, "rmtree", Args::new([d.clone()]))
            .await?;
        Ok({
            let new_5 = NewDict::default();
            new_5.put(text("slug"), normed.clone());
            new_5.put(text("action"), text("deleted"));
            new_5.put(text("new_path"), text(""));
            new_5.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_db_boards:_dir_holds_board",
        dir_holds_board
    ),
    code!(
        "hermes_cli.kanban_db_boards:board_metadata_path",
        board_metadata_path
    ),
    code!(
        "hermes_cli.kanban_db_boards:_default_board_display_name",
        default_board_display_name
    ),
    code!(
        "hermes_cli.kanban_db_boards:read_board_metadata",
        read_board_metadata
    ),
    code!(
        "hermes_cli.kanban_db_boards:write_board_metadata",
        write_board_metadata
    ),
    code!(
        "hermes_cli.kanban_db_boards:retarget_project_owner",
        retarget_project_owner
    ),
    code!("hermes_cli.kanban_db_boards:create_board", create_board),
    code!("hermes_cli.kanban_db_boards:list_boards", list_boards),
    code!("hermes_cli.kanban_db_boards:remove_board", remove_board),
];
