//! `hermes_cli.kanban_notify_thread` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_notify_thread:_session_thread_for`
fn session_thread_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let get_session_env = world
            .look_up("gateway.session_context:get_session_env")
            .await?;
        if (equal(
            world,
            &world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .call(
                                &get_session_env,
                                "__call__",
                                Args::new([text("HERMES_SESSION_PLATFORM"), text("")]),
                            )
                            .await?]),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            &world.call(&platform, "lower", Args::default()).await?,
        )
        .await?)
            && (equal(
                world,
                &call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &get_session_env,
                            "__call__",
                            Args::new([text("HERMES_SESSION_CHAT_ID"), text("")]),
                        )
                        .await?]),
                )
                .await?,
                &call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
            )
            .await?)
        {
            return Ok({
                let first_1 = world
                    .call(
                        &get_session_env,
                        "__call__",
                        Args::new([text("HERMES_SESSION_THREAD_ID"), text("")]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::None
                }
            });
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_notify_thread:_chat_threads`
fn chat_threads(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subs = locals.take("subs");
        let args_ = locals.take("args");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &subs).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let sub = thing_3;
                if !((equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([world
                                    .call(&sub, "get", Args::new([text("platform"), text("")]))
                                    .await?]),
                            )
                            .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    &world
                        .call(
                            &world.get(&args_, "platform").await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
                    && (equal(
                        world,
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(&sub, "get", Args::new([text("chat_id"), text("")]))
                                .await?]),
                        )
                        .await?,
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&args_, "chat_id").await?]),
                        )
                        .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(
                    if world
                        .is_true(
                            &world
                                .call(&sub, "get", Args::new([text("thread_id")]))
                                .await?,
                        )
                        .await?
                    {
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &sub, &text("thread_id")).await?]),
                        )
                        .await?
                    } else {
                        Val::None
                    },
                );
            }
            all_1
        }))
    })
}

/// `hermes_cli.kanban_notify_thread:resolve_unsubscribe_thread`
fn resolve_unsubscribe_thread(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let args_ = locals.take("args");
        let kbn = world.look_up("hermes_cli.kanban_db_notify").await?;
        if !world.get(&args_, "thread_id").await?.is_none() {
            return world.get(&args_, "thread_id").await;
        }
        let threads = call(
            world,
            "hermes_cli.kanban_notify_thread:_chat_threads",
            Args::new([
                world
                    .call(
                        &kbn,
                        "list_notify_subs",
                        Args::new([conn.clone(), world.get(&args_, "task_id").await?]),
                    )
                    .await?,
                args_.clone(),
            ]),
        )
        .await?;
        if contains(world, &threads, &Val::None).await? {
            return Ok(Val::None);
        }
        let mut session_thread = Val::None;
        if contains(world, &threads, &{
            session_thread = call(
                world,
                "hermes_cli.kanban_notify_thread:_session_thread_for",
                Args::new([
                    world.get(&args_, "platform").await?,
                    world.get(&args_, "chat_id").await?,
                ]),
            )
            .await?;
            session_thread.clone()
        })
        .await?
        {
            return Ok(session_thread.clone());
        }
        Ok(
            if equal(
                world,
                &call(world, "builtins:len", Args::new([threads.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                item(world, &threads, &Val::Int(0)).await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.kanban_notify_thread:resolve_subscribe_thread`
fn resolve_subscribe_thread(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let args_ = locals.take("args");
        let kbn = world.look_up("hermes_cli.kanban_db_notify").await?;
        if !world.get(&args_, "thread_id").await?.is_none() {
            return world.get(&args_, "thread_id").await;
        }
        let mut thread_id = Val::None;
        if world
            .is_true(&{
                thread_id = call(
                    world,
                    "hermes_cli.kanban_notify_thread:_session_thread_for",
                    Args::new([
                        world.get(&args_, "platform").await?,
                        world.get(&args_, "chat_id").await?,
                    ]),
                )
                .await?;
                thread_id.clone()
            })
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("(no --thread-id given; using this session's thread_id=");
                    shown_1 += &shown(world, &thread_id, ' ', "").await?;
                    shown_1.push_str(")");
                    Val::from(shown_1)
                }])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
            return Ok(thread_id.clone());
        }
        let threads = call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.kanban_notify_thread:_chat_threads",
                        Args::new([
                            world
                                .call(
                                    &kbn,
                                    "list_notify_subs",
                                    Args::new([conn.clone(), world.get(&args_, "task_id").await?]),
                                )
                                .await?,
                            args_.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let t = thing_4;
                    if !world.is_true(&t).await? {
                        continue;
                    }
                    all_2.push(t.clone());
                }
                all_2
            })]),
        )
        .await?;
        if world.is_true(&threads).await? {
            let alternatives = if ordered(
                world,
                &call(world, "builtins:len", Args::new([threads.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                {
                    let mut shown_5 = String::new();
                    shown_5.push_str(" (others: ");
                    shown_5 += &shown(
                        world,
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([item(
                                    world,
                                    &threads,
                                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                )
                                .await?]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_5.push_str("; pass --thread-id to choose)");
                    Val::from(shown_5)
                }
            } else {
                text("")
            };
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("(no --thread-id given; inherited thread_id=");
                    shown_6 +=
                        &shown(world, &item(world, &threads, &Val::Int(0)).await?, ' ', "").await?;
                    shown_6.push_str(" from this task's existing ");
                    shown_6 +=
                        &shown(world, &world.get(&args_, "platform").await?, ' ', "").await?;
                    shown_6.push_str(":");
                    shown_6 += &shown(world, &world.get(&args_, "chat_id").await?, ' ', "").await?;
                    shown_6.push_str(" subscription");
                    shown_6 += &shown(world, &alternatives, ' ', "").await?;
                    shown_6.push_str(")");
                    Val::from(shown_6)
                }])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
            return item(world, &threads, &Val::Int(0)).await;
        }
        if (equal(
            world,
            &world
                .call(
                    &world.get(&args_, "platform").await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            &text("telegram"),
        )
        .await?)
            && (contains(
                world,
                &Val::tuple([Val::None, text("dm")]),
                &world.get(&args_, "chat_type").await?,
            )
            .await?)
        {
            call(world, "builtins:print", Args::new([text("warning: no --thread-id given and none to infer; the completion ping will go to the chat's DM root, not a topic")]).with("file", world.look_up("sys:stderr").await?)).await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_notify_thread:_session_thread_for",
        session_thread_for
    ),
    code!(
        "hermes_cli.kanban_notify_thread:_chat_threads",
        chat_threads
    ),
    code!(
        "hermes_cli.kanban_notify_thread:resolve_unsubscribe_thread",
        resolve_unsubscribe_thread
    ),
    code!(
        "hermes_cli.kanban_notify_thread:resolve_subscribe_thread",
        resolve_subscribe_thread
    ),
];
