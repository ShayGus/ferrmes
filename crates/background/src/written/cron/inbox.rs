//! `cron.inbox` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.inbox:is_inbox_token`
fn is_inbox_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &{
                                    let first_1 = part.clone();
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
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &world.look_up("cron.inbox:INBOX_PLATFORM").await?,
            )
            .await?,
        ))
    })
}

/// `cron.inbox:inbox_target`
fn inbox_target(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("platform"),
                world.look_up("cron.inbox:INBOX_PLATFORM").await?,
            );
            new_1.put(text("chat_id"), text(""));
            new_1.put(text("thread_id"), Val::None);
            new_1.done()
        })
    })
}

/// `cron.inbox:target_for`
fn target_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let creating_chat = locals.take("creating_chat");
        if !(world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("execution_id")]))
                    .await?,
            )
            .await?)
        {
            return call(world, "cron.inbox:inbox_target", Args::default()).await;
        }
        let open_persistence = world
            .look_up("persistence_assembly:open_persistence")
            .await?;
        let profile_scope = world.look_up("persistence_assembly:profile_scope").await?;
        if world
            .is_true(
                &call(
                    world,
                    "cron.inbox:_run_session",
                    Args::new([
                        world
                            .call(
                                &open_persistence,
                                "__call__",
                                Args::new([world
                                    .call(&profile_scope, "__call__", Args::default())
                                    .await?]),
                            )
                            .await?,
                        job.clone(),
                    ]),
                )
                .await?,
            )
            .await?
        {
            return call(world, "cron.inbox:inbox_target", Args::default()).await;
        }
        world.call(&world.look_up("cron.inbox:logger").await?, "info", Args::new([text("Job '%s': no run session to file into the Inbox; delivering to its creating chat"), world.call(&job, "get", Args::new([text("id")])).await?])).await?;
        world
            .call(&creating_chat, "__call__", Args::default())
            .await
    })
}

/// `cron.inbox:file_run`
fn file_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let content = locals.take("content");
        let open_persistence = world
            .look_up("persistence_assembly:open_persistence")
            .await?;
        let profile_scope = world.look_up("persistence_assembly:profile_scope").await?;
        let store = world
            .call(
                &open_persistence,
                "__call__",
                Args::new([world
                    .call(&profile_scope, "__call__", Args::default())
                    .await?]),
            )
            .await?;
        let session_id = call(
            world,
            "cron.inbox:_run_session",
            Args::new([store.clone(), job.clone()]),
        )
        .await?;
        if !world.is_true(&session_id).await? {
            return Ok(text("inbox: this run has no session to file"));
        }
        let preview = item(
            world,
            &world
                .call(
                    &text(" "),
                    "join",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_1 = content.clone();
                                    if world.is_true(&first_1).await? {
                                        first_1
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "split",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            &slice(
                world,
                Val::None,
                world.look_up("cron.inbox:PREVIEW_CHARS").await?,
                Val::None,
            )
            .await?,
        )
        .await?;
        let tip = world
            .call(
                &world.get(&store, "sessions").await?,
                "patch_model_config_at_tip",
                Args::new([session_id.clone(), {
                    let new_2 = NewDict::default();
                    new_2.put(world.look_up("cron.inbox:INBOX_MARKER").await?, {
                        let new_3 = NewDict::default();
                        new_3.put(
                            text("job_id"),
                            world.call(&job, "get", Args::new([text("id")])).await?,
                        );
                        new_3.put(text("job_name"), {
                            let first_4 =
                                world.call(&job, "get", Args::new([text("name")])).await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                world.call(&job, "get", Args::new([text("id")])).await?
                            }
                        });
                        new_3.put(
                            text("delivered_at"),
                            call(world, "time:time", Args::default()).await?,
                        );
                        new_3.put(text("preview"), preview.clone());
                        new_3.done()
                    });
                    new_2.done()
                }]),
            )
            .await?;
        world
            .call(
                &world.get(&store, "sessions").await?,
                "set_read",
                Args::new([tip.clone(), Val::Bool(false)]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.inbox:_run_session`
fn run_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let job = locals.take("job");
        let sessionwindow = world
            .look_up("persistence.conversation.sessions:SessionWindow")
            .await?;
        let execution_id = world
            .call(&job, "get", Args::new([text("execution_id")]))
            .await?;
        if !world.is_true(&execution_id).await? {
            return Ok(Val::None);
        }
        let runs = world
            .call(
                &world.get(&store, "sessions").await?,
                "list_cron_job_runs",
                Args::new([
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &job, &text("id")).await?]),
                    )
                    .await?,
                    world
                        .call(
                            &sessionwindow,
                            "__call__",
                            Args::default().with("limit", Val::Int(20)),
                        )
                        .await?,
                ]),
            )
            .await?;
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &runs).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let run = thing_4;
                if !(equal(
                    world,
                    &world.get(&run, "cron_execution_id").await?,
                    &execution_id,
                )
                .await?)
                {
                    continue;
                }
                found_1 = Some(
                    call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&run, "entry.session.session_id").await?]),
                    )
                    .await?,
                );
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.inbox:is_inbox_token", is_inbox_token),
    code!("cron.inbox:inbox_target", inbox_target),
    code!("cron.inbox:target_for", target_for),
    code!("cron.inbox:file_run", file_run),
    code!("cron.inbox:_run_session", run_session),
];
