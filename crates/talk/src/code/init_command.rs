//! `hermes_cli.init_command` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.init_command:build_init_prompt`
fn build_init_prompt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let existing_file = locals.take("existing_file");
        let mut extra = locals.take("extra");
        extra = world
            .call(
                &{
                    let first_1 = extra.clone();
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
        let update = Val::Bool(!existing_file.is_none());
        let parts = list(vec![op(world, Op::Add, &op(world, Op::Add, &text("[/init] The user wants you to "), &if world.is_true(&update).await? { text("UPDATE the existing") } else { text("generate an") }).await?, &{ let mut shown_2 = String::new();
shown_2.push_str(" AGENTS.md project-instructions file for the project at: ");
shown_2 += &shown(world, &cwd, ' ', "").await?;
shown_2.push_str("\n");
Val::from(shown_2) }).await?, text("AGENTS.md is the instruction file coding agents (Hermes included) load as project context every session. It should teach an agent how to work in THIS repo: what the project is, how to set up, the exact build/test/lint commands, the conventions the code actually follows, and the pitfalls that waste time.\n"), op(world, Op::Add, &op(world, Op::Add, &{ let mut shown_3 = String::new();
shown_3.push_str("Do this:\n1. Inspect the project with your read-only tools (`read_file`, `search_files`) — start with manifests and toolchain files (package.json, pyproject.toml, Cargo.toml, go.mod, Makefile, CI workflow configs, lockfiles), then the directory layout, existing README/docs, and test/lint configuration. Learn the real commands, don't guess them.\n2. Write the file to ");
shown_3 += &shown(world, &world.call(&cwd, "rstrip", Args::new([text("/")])).await?, ' ', "").await?;
shown_3.push_str("/AGENTS.md with `write_file`");
Val::from(shown_3) }, &if world.is_true(&update).await? { text(" — but this is an UPDATE, so follow the merge discipline below.") } else { text(".") }).await?, &text("\n3. Confirm to the user the exact path you wrote and summarize in one or two lines what the file covers.\n")).await?]);
        if world.is_true(&update).await? {
            world.call(&parts, "append", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("MERGE DISCIPLINE — an AGENTS.md already exists (its current content is below). Do NOT overwrite or regenerate it from scratch. Preserve the user's existing content — their wording, their sections, their rules — and merge in only what is missing or verifiably stale (e.g. a command that no longer exists in the repo). When existing content conflicts with what you observed, prefer minimal surgical edits over rewrites, and keep the user's intent. The result must still meet the quality bar.\n\nCURRENT AGENTS.md CONTENT:\n<<<EXISTING_AGENTS_MD\n");
shown_4 += &shown(world, &existing_file, ' ', "").await?;
shown_4.push_str("\nEXISTING_AGENTS_MD\n");
Val::from(shown_4) }])).await?;
        }
        world
            .call(
                &parts,
                "append",
                Args::new([world
                    .look_up("hermes_cli.init_command:_QUALITY_BAR")
                    .await?]),
            )
            .await?;
        if world.is_true(&extra).await? {
            world.call(&parts, "append", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("\nUSER NOTES — honor these while authoring (they override the defaults above where they conflict):\n");
shown_5 += &shown(world, &extra, ' ', "").await?;
Val::from(shown_5) }])).await?;
        }
        world
            .call(&text("\n"), "join", Args::new([parts.clone()]))
            .await
    })
}

/// `hermes_cli.init_command:_resolve_session_cwd`
fn resolve_session_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_key = locals.take("session_key");
        let mut done_1 = block(async {
            let get_session_env = world
                .look_up("gateway.session_context:get_session_env")
                .await?;
            let get_session_cwd = world.look_up("tools.terminal_tool:get_session_cwd").await?;
            let key = if !session_key.is_none() {
                session_key.clone()
            } else {
                world
                    .call(
                        &get_session_env,
                        "__call__",
                        Args::new([text("HERMES_SESSION_KEY"), text("")]),
                    )
                    .await?
            };
            let recorded = world
                .call(&get_session_cwd, "__call__", Args::new([key.clone()]))
                .await?;
            if world.is_true(&recorded).await?
                && world
                    .is_true(&call(world, "posixpath:isdir", Args::new([recorded.clone()])).await?)
                    .await?
            {
                return Ok(Flow::Return(recorded.clone()));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
            let resolve_agent_cwd = world.look_up("agent.runtime_cwd:resolve_agent_cwd").await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(&resolve_agent_cwd, "__call__", Args::default())
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(
                        call(world, "os:getcwd", Args::default()).await?,
                    ));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.init_command:build_init_prompt_for_cwd`
fn build_init_prompt_for_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let extra = locals.take("extra");
        let session_key = locals.take("session_key");
        let resolved = call(
            world,
            "posixpath:abspath",
            Args::new([
                if world.is_true(&cwd).await?
                    && world
                        .is_true(&call(world, "posixpath:isdir", Args::new([cwd.clone()])).await?)
                        .await?
                {
                    cwd.clone()
                } else {
                    call(
                        world,
                        "hermes_cli.init_command:_resolve_session_cwd",
                        Args::new([session_key.clone()]),
                    )
                    .await?
                },
            ]),
        )
        .await?;
        let mut existing = Val::None;
        let agents_path = call(
            world,
            "posixpath:join",
            Args::new([resolved.clone(), text("AGENTS.md")]),
        )
        .await?;
        let mut done_1 = block(async {
            if world
                .is_true(&call(world, "posixpath:isfile", Args::new([agents_path.clone()])).await?)
                .await?
            {
                let path = world.look_up("pathlib:Path").await?;
                let project_root = world.look_up("agent.prompt_builder:_project_root").await?;
                let resolved_hint_target = world
                    .look_up("agent.subdirectory_hints:_resolved_hint_target")
                    .await?;
                let target = world
                    .call(
                        &resolved_hint_target,
                        "__call__",
                        Args::new([
                            world
                                .call(&path, "__call__", Args::new([agents_path.clone()]))
                                .await?,
                            world
                                .call(
                                    &project_root,
                                    "__call__",
                                    Args::new([world
                                        .call(&path, "__call__", Args::new([resolved.clone()]))
                                        .await?]),
                                )
                                .await?,
                        ]),
                    )
                    .await?;
                if !target.is_none() {
                    let scope_2 = call(
                        world,
                        "builtins:open",
                        Args::new([target.clone()])
                            .with("encoding", text("utf-8-sig"))
                            .with("errors", text("replace")),
                    )
                    .await?;
                    let entered_4 = enter(world, &scope_2).await?;
                    let done_3 = block(async {
                        let fh = entered_4;
                        existing = world.call(&fh, "read", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_2, done_3).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    existing = Val::None;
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
        call(
            world,
            "hermes_cli.init_command:build_init_prompt",
            Args::new([resolved.clone()])
                .with("existing_file", existing.clone())
                .with("extra", extra.clone()),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.init_command:build_init_prompt",
        build_init_prompt
    ),
    code!(
        "hermes_cli.init_command:_resolve_session_cwd",
        resolve_session_cwd
    ),
    code!(
        "hermes_cli.init_command:build_init_prompt_for_cwd",
        build_init_prompt_for_cwd
    ),
];
