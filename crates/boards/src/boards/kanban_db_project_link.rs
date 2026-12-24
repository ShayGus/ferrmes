//! `hermes_cli.kanban_db_project_link` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_db_project_link:same_dir_workspace`
fn same_dir_workspace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let path = locals.take("path");
        let other_kind = locals.take("other_kind");
        let other_path = locals.take("other_path");
        if !(('compare: {
            let side_3 = kind.clone();
            let side_1 = other_kind.clone();
            if !(equal(world, &side_3, &side_1).await?) {
                break 'compare false;
            }
            let side_2 = text("dir");
            if !(equal(world, &side_1, &side_2).await?) {
                break 'compare false;
            }
            true
        }) && world.is_true(&path).await?
            && world.is_true(&other_path).await?)
        {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "posixpath:isabs",
                    Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?]),
                )
                .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "posixpath:isabs",
                        Args::new([
                            call(world, "builtins:str", Args::new([other_path.clone()])).await?
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db_project_link:_canonical",
                    Args::new([path.clone()]),
                )
                .await?,
                &call(
                    world,
                    "hermes_cli.kanban_db_project_link:_canonical",
                    Args::new([other_path.clone()]),
                )
                .await?,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.kanban_db_project_link:_canonical`
fn canonical(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(
            world,
            "posixpath:normcase",
            Args::new([call(
                world,
                "posixpath:realpath",
                Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_project_link:_slug_or_none`
fn slug_or_none(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pdb = locals.take("_pdb");
        let value = locals.take("value");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:ValueError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return({
                let first_3 = world
                    .call(&pdb, "normalize_slug", Args::new([value.clone()]))
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    Val::None
                }
            }));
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

/// `hermes_cli.kanban_db_project_link:project_from_source_task`
fn project_from_source_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_task = locals.take("source_task");
        let pdb = locals.take("_pdb");
        let project_id = locals.take("project_id");
        let child_workspace_kind = locals.take("child_workspace_kind");
        let child_workspace_path = locals.take("child_workspace_path");
        if source_task.is_none()
            || (!equal(
                world,
                &world.get(&source_task, "project_id").await?,
                &project_id,
            )
            .await?)
        {
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        let mut slug = Val::None;
        if equal(
            world,
            &world.get(&source_task, "workspace_kind").await?,
            &text("dir"),
        )
        .await?
        {
            slug = call(
                world,
                "hermes_cli.kanban_db_project_link:_slug_or_none",
                Args::new([pdb.clone(), project_id.clone()]),
            )
            .await?;
            if slug.is_none()
                || !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.kanban_db_project_link:same_dir_workspace",
                            Args::new([
                                world.get(&source_task, "workspace_kind").await?,
                                world.get(&source_task, "workspace_path").await?,
                                child_workspace_kind.clone(),
                                child_workspace_path.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?)
            {
                return Ok(Val::tuple([Val::None, Val::None]));
            }
            return Ok(Val::tuple([
                world
                    .call(
                        &pdb,
                        "Project",
                        Args::default()
                            .with("id", project_id.clone())
                            .with("slug", slug.clone())
                            .with("name", slug.clone())
                            .with("created_at", Val::Int(0))
                            .with(
                                "primary_path",
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([world.get(&source_task, "workspace_path").await?]),
                                )
                                .await?,
                            ),
                    )
                    .await?,
                Val::None,
            ]));
        }
        if !((equal(
            world,
            &world.get(&source_task, "workspace_kind").await?,
            &text("worktree"),
        )
        .await?)
            && world
                .is_true(&world.get(&source_task, "workspace_path").await?)
                .await?)
        {
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        let source_path = call(
            world,
            "hermes_cli.kanban_db_project_link:Path",
            Args::new([world.get(&source_task, "workspace_path").await?]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&source_path, "is_absolute", Args::default())
                    .await?,
            )
            .await?
            && (equal(
                world,
                &world.get(&source_path, "name").await?,
                &world.get(&source_task, "id").await?,
            )
            .await?)
            && (equal(
                world,
                &world.get(&source_path, "parent.name").await?,
                &text(".worktrees"),
            )
            .await?))
        {
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        slug = Val::None;
        if world
            .is_true(&world.get(&source_task, "branch_name").await?)
            .await?
        {
            let [part_1, part_2, part_3] = unpack(
                world,
                &world
                    .call(
                        &world.get(&source_task, "branch_name").await?,
                        "partition",
                        Args::new([text("/")]),
                    )
                    .await?,
            )
            .await?;
            let prefix = part_1;
            let separator = part_2;
            let leaf = part_3;
            if world.is_true(&separator).await?
                && ((equal(world, &leaf, &world.get(&source_task, "id").await?).await?)
                    || world
                        .is_true(
                            &world
                                .call(
                                    &leaf,
                                    "startswith",
                                    Args::new([{
                                        let mut shown_4 = String::new();
                                        shown_4 += &shown(
                                            world,
                                            &world.get(&source_task, "id").await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_4.push_str("-");
                                        Val::from(shown_4)
                                    }]),
                                )
                                .await?,
                        )
                        .await?)
            {
                slug = call(
                    world,
                    "hermes_cli.kanban_db_project_link:_slug_or_none",
                    Args::new([pdb.clone(), prefix.clone()]),
                )
                .await?;
            }
        }
        slug = {
            let first_5 = slug.clone();
            if world.is_true(&first_5).await? {
                first_5
            } else {
                call(
                    world,
                    "hermes_cli.kanban_db_project_link:_slug_or_none",
                    Args::new([pdb.clone(), project_id.clone()]),
                )
                .await?
            }
        };
        if slug.is_none() {
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        let project_repo = call(
            world,
            "builtins:str",
            Args::new([world.get(&source_path, "parent.parent").await?]),
        )
        .await?;
        Ok(Val::tuple([
            world
                .call(
                    &pdb,
                    "Project",
                    Args::default()
                        .with("id", project_id.clone())
                        .with("slug", slug.clone())
                        .with("name", slug.clone())
                        .with("created_at", Val::Int(0))
                        .with("primary_path", project_repo.clone()),
                )
                .await?,
            project_repo.clone(),
        ]))
    })
}

/// `hermes_cli.kanban_db_project_link:board_project_link`
fn board_project_link(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let read_meta = locals.take("read_meta");
        let board = locals.take("board");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([
                world.name("builtins:OSError")?,
                world.name("builtins:ValueError")?,
            ]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let meta = world
                .call(&read_meta, "__call__", Args::new([board.clone()]))
                .await?;
            let project_id = {
                let first_3 = world
                    .call(
                        &{
                            let first_4 = world
                                .call(&meta, "get", Args::new([text("project_id")]))
                                .await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    Val::None
                }
            };
            return Ok(Flow::Return(Val::tuple([project_id.clone(), {
                let first_5 = {
                    let first_7 = project_id.clone();
                    if world.is_true(&first_7).await? {
                        world
                            .call(
                                &{
                                    let first_6 = world
                                        .call(&meta, "get", Args::new([text("project_profile")]))
                                        .await?;
                                    if world.is_true(&first_6).await? {
                                        first_6
                                    } else {
                                        text("")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?
                    } else {
                        first_7
                    }
                };
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    Val::None
                }
            }])));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([Val::None, Val::None]))
    })
}

/// `hermes_cli.kanban_db_project_link:MissingProjectOwner.__init__`
fn missing_project_owner_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let owner = locals.take("owner");
        let project_id = locals.take("project_id");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.kanban_db_project_link:MissingProjectOwner"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("this board's project ");
                    shown_1 += &shown(world, &project_id, 'r', "").await?;
                    shown_1.push_str(" belongs to agent ");
                    shown_1 += &shown(world, &owner, 'r', "").await?;
                    shown_1.push_str(
                        ", which no longer has it; re-point the board's project in its settings",
                    );
                    Val::from(shown_1)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_project_link:lookup_project`
fn lookup_project(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pdb = locals.take("_pdb");
        let project_id = locals.take("project_id");
        let owner = locals.take("owner");
        if world.is_true(&owner).await? {
            let project = world
                .call(
                    &pdb,
                    "get_profile_project",
                    Args::new([owner.clone(), project_id.clone()]),
                )
                .await?;
            if project.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.kanban_db_project_link:MissingProjectOwner",
                        Args::new([owner.clone(), project_id.clone()]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(project.clone());
        }
        let mut done_1 = block(async {
            let scope_2 = world.call(&pdb, "connect_closing", Args::default()).await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let conn = entered_4;
                return Ok(Flow::Return(
                    world
                        .call(
                            &pdb,
                            "get_project",
                            Args::new([conn.clone(), project_id.clone()]),
                        )
                        .await?,
                ));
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
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.look_up("sqlite3:Error").await?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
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
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_db_project_link:same_dir_workspace",
        same_dir_workspace
    ),
    code!("hermes_cli.kanban_db_project_link:_canonical", canonical),
    code!(
        "hermes_cli.kanban_db_project_link:_slug_or_none",
        slug_or_none
    ),
    code!(
        "hermes_cli.kanban_db_project_link:project_from_source_task",
        project_from_source_task
    ),
    code!(
        "hermes_cli.kanban_db_project_link:board_project_link",
        board_project_link
    ),
    code!(
        "hermes_cli.kanban_db_project_link:MissingProjectOwner.__init__",
        missing_project_owner_init
    ),
    code!(
        "hermes_cli.kanban_db_project_link:lookup_project",
        lookup_project
    ),
];
