//! `gateway.session_cold_review` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_cold_review:cold_review_history`
fn cold_review_history(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let source = locals.shared("source");
        let local_session = world
            .look_up("gateway.session_refine:_local_session")
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &local_session,
                    "__call__",
                    Args::new([runner.clone(), source.get()]),
                )
                .await?,
        )
        .await?;
        let authority = Shared::of(part_1);
        let live = part_2;
        if !live.is_none() {
            let sessionref =
                Shared::of(world.look_up("gateway.session_contract:SessionRef").await?);
            let transcript_target = Shared::of(
                world
                    .look_up("gateway.session_local_recovery:transcript_target")
                    .await?,
            );
            let authority_persistence = Shared::of(
                world
                    .look_up("gateway.session_persistence:authority_persistence")
                    .await?,
            );
            let conversationrequest = Shared::of(
                world
                    .look_up("persistence.conversation.messages:ConversationRequest")
                    .await?,
            );
            let load = world.closure(
                "gateway.session_cold_review:cold_review_history.<locals>.load",
                &[],
                cold_review_history_load,
                vec![],
                &[
                    ("ConversationRequest", &conversationrequest),
                    ("SessionRef", &sessionref),
                    ("authority", &authority),
                    ("authority_persistence", &authority_persistence),
                    ("source", &source),
                    ("transcript_target", &transcript_target),
                ],
            );
            return world
                .wait(call(world, "asyncio:to_thread", Args::new([load.clone()])).await?)
                .await;
        }
        let entry = world
            .wait(
                world
                    .call(
                        &world.get(&runner, "async_session_store").await?,
                        "get_or_create_session",
                        Args::new([source.get()]),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::tuple([
            world.get(&entry, "session_id").await?,
            world
                .wait(
                    world
                        .call(
                            &world.get(&runner, "async_session_store").await?,
                            "load_transcript",
                            Args::new([world.get(&entry, "session_id").await?]),
                        )
                        .await?,
                )
                .await?,
        ]))
    })
}

/// `gateway.session_cold_review:cold_review_history.<locals>.load`
fn cold_review_history_load(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conversationrequest = locals.shared("ConversationRequest");
        let sessionref = locals.shared("SessionRef");
        let authority = locals.shared("authority");
        let authority_persistence = locals.shared("authority_persistence");
        let source = locals.shared("source");
        let transcript_target = locals.shared("transcript_target");
        let target = world
            .call(
                &transcript_target.get(),
                "__call__",
                Args::new([
                    authority.get(),
                    world
                        .call(
                            &sessionref.get(),
                            "__call__",
                            Args::new([
                                world.get(&authority.get(), "profile_id").await?,
                                world.get(&source.get(), "chat_id").await?,
                            ]),
                        )
                        .await?,
                ]),
            )
            .await?;
        let rows = world
            .call(
                &world
                    .get(
                        &world
                            .call(
                                &authority_persistence.get(),
                                "__call__",
                                Args::new([authority.get()]),
                            )
                            .await?,
                        "messages",
                    )
                    .await?,
                "read_conversation",
                Args::new([
                    target.clone(),
                    world
                        .call(
                            &conversationrequest.get(),
                            "__call__",
                            Args::default().with("include_lineage", Val::Bool(true)),
                        )
                        .await?,
                ]),
            )
            .await?;
        Ok(Val::tuple([
            target.clone(),
            list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &rows).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(
                        world
                            .call(&row, "as_openai_message", Args::default())
                            .await?,
                    );
                }
                all_1
            }),
        ]))
    })
}

/// `gateway.session_cold_review:start_cold_refine`
fn start_cold_refine(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.shared("runner");
        let source = locals.shared("source");
        let session_key = locals.shared("session_key");
        let session_id = locals.shared("session_id");
        let history = locals.shared("history");
        let focus = locals.shared("focus");
        let media = locals.shared("media");
        let safe_schedule_threadsafe = Shared::of(
            world
                .look_up("agent.async_utils:safe_schedule_threadsafe")
                .await?,
        );
        let spawn_context_thread = world
            .look_up("agent.memory_provider:spawn_context_thread")
            .await?;
        let interim_metadata = world.look_up("gateway.run:_interim_metadata").await?;
        let non_conversational_metadata = world
            .look_up("gateway.run:_non_conversational_metadata")
            .await?;
        let loop_ = Shared::of(call(world, "asyncio:get_running_loop", Args::default()).await?);
        let adapter = Shared::of(
            world
                .call(
                    &runner.get(),
                    "_delivery_adapter_for",
                    Args::new([source.get()]),
                )
                .await?,
        );
        let metadata = Shared::of(
            world
                .call(
                    &interim_metadata,
                    "__call__",
                    Args::new([world
                        .call(
                            &non_conversational_metadata,
                            "__call__",
                            Args::new([world
                                .call(
                                    &runner.get(),
                                    "_thread_metadata_for_source",
                                    Args::new([source.get()]),
                                )
                                .await?])
                            .with("platform", world.get(&source.get(), "platform").await?),
                        )
                        .await?]),
                )
                .await?,
        );
        let started = Shared::of(call(world, "concurrent.futures:Future", Args::default()).await?);
        let deliver = Shared::of(world.closure(
            "gateway.session_cold_review:start_cold_refine.<locals>.deliver",
            &[],
            start_cold_refine_deliver,
            vec![Param {
                name: "message",
                kind: "",
                default: None,
            }],
            &[
                ("adapter", &adapter),
                ("loop", &loop_),
                ("metadata", &metadata),
                ("safe_schedule_threadsafe", &safe_schedule_threadsafe),
                ("source", &source),
            ],
        ));
        let body = world.closure(
            "gateway.session_cold_review:start_cold_refine.<locals>.body",
            &[],
            start_cold_refine_body,
            vec![],
            &[
                ("deliver", &deliver),
                ("focus", &focus),
                ("history", &history),
                ("media", &media),
                ("runner", &runner),
                ("session_id", &session_id),
                ("session_key", &session_key),
                ("source", &source),
                ("started", &started),
            ],
        );
        world
            .call(
                &world
                    .call(
                        &spawn_context_thread,
                        "__call__",
                        Args::new([body.clone()]).with("name", text("cold-refine")),
                    )
                    .await?,
                "start",
                Args::default(),
            )
            .await?;
        call(world, "asyncio:wrap_future", Args::new([started.get()])).await
    })
}

/// `gateway.session_cold_review:start_cold_refine.<locals>.deliver`
fn start_cold_refine_deliver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let adapter = locals.shared("adapter");
        let loop_ = locals.shared("loop");
        let metadata = locals.shared("metadata");
        let safe_schedule_threadsafe = locals.shared("safe_schedule_threadsafe");
        let source = locals.shared("source");
        if !adapter.get().is_none() {
            world
                .call(
                    &safe_schedule_threadsafe.get(),
                    "__call__",
                    Args::new([
                        world
                            .call(
                                &adapter.get(),
                                "send",
                                Args::new([
                                    world.get(&source.get(), "chat_id").await?,
                                    call(world, "builtins:str", Args::new([message.clone()]))
                                        .await?,
                                ])
                                .with("metadata", metadata.get()),
                            )
                            .await?,
                        loop_.get(),
                    ])
                    .with(
                        "logger",
                        world.look_up("gateway.session_cold_review:logger").await?,
                    )
                    .with(
                        "log_message",
                        text("cold /refine summary delivery scheduling failed"),
                    )
                    .with("log_level", world.look_up("logging:WARNING").await?),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_cold_review:start_cold_refine.<locals>.body`
fn start_cold_refine_body(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deliver = locals.shared("deliver");
        let focus = locals.shared("focus");
        let history = locals.shared("history");
        let media = locals.shared("media");
        let runner = locals.shared("runner");
        let session_id = locals.shared("session_id");
        let session_key = locals.shared("session_key");
        let source = locals.shared("source");
        let started = locals.shared("started");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "gateway.session_cold_review:cold_review_parent",
                Args::new([
                    runner.get(),
                    source.get(),
                    session_key.get(),
                    session_id.get(),
                ]),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let parent = entered_4;
                world
                    .set(&parent, "background_review_callback", deliver.get())
                    .await?;
                let mut prepared = Val::None;
                if world.is_true(&media.get()).await? {
                    let prepare_review_media = world
                        .look_up("agent.background_review:prepare_review_media")
                        .await?;
                    prepared = world
                        .call(
                            &prepare_review_media,
                            "__call__",
                            Args::new([parent.clone(), media.get()]),
                        )
                        .await?;
                }
                world
                    .call(
                        &parent,
                        "_spawn_background_review",
                        Args::default()
                            .with("messages_snapshot", history.get())
                            .with("review_memory", Val::Bool(true))
                            .with(
                                "review_skills",
                                Val::Bool(
                                    contains(
                                        world,
                                        &call(
                                            world,
                                            "builtins:getattr",
                                            Args::new([
                                                parent.clone(),
                                                text("valid_tool_names"),
                                                call(world, "builtins:set", Args::default())
                                                    .await?,
                                            ]),
                                        )
                                        .await?,
                                        &text("skill_manage"),
                                    )
                                    .await?,
                                ),
                            )
                            .with("focus", {
                                let first_5 = focus.get();
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    Val::None
                                }
                            })
                            .with("explicit", Val::Bool(true))
                            .all_named(
                                &if world.is_true(&prepared).await? {
                                    {
                                        let new_6 = NewDict::default();
                                        new_6.put(text("media"), prepared.clone());
                                        new_6.done()
                                    }
                                } else {
                                    NewDict::default().done()
                                },
                                world,
                            )
                            .await?,
                    )
                    .await?;
                world
                    .call(&started.get(), "set_result", Args::new([Val::None]))
                    .await?;
                let run = call(
                    world,
                    "builtins:getattr",
                    Args::new([parent.clone(), text("_background_review_run"), Val::None]),
                )
                .await?;
                if !run.is_none() {
                    world
                        .call(
                            &world.get(&run, "request_done").await?,
                            "wait",
                            Args::default(),
                        )
                        .await?;
                }
                Ok(Flow::Next)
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
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_7.clone());
                done_1 = block(async {
                    if world
                        .is_true(&world.call(&started.get(), "done", Args::default()).await?)
                        .await?
                    {
                        world
                            .call(
                                &world.look_up("gateway.session_cold_review:logger").await?,
                                "warning",
                                Args::new([text("cold /refine failed after it started")])
                                    .with("exc_info", error_7.clone()),
                            )
                            .await?;
                    } else {
                        world
                            .call(&started.get(), "set_exception", Args::new([exc.clone()]))
                            .await?;
                    }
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

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_cold_review:cold_review_history",
        cold_review_history
    ),
    code!(
        "gateway.session_cold_review:start_cold_refine",
        start_cold_refine
    ),
];
