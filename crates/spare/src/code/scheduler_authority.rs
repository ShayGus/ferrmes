//! `cron.scheduler_authority` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_authority:job_executes_in_gateway`
fn job_executes_in_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&job, "get", Args::new([text("no_agent")]))
                            .await?]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `cron.scheduler_authority:external_worker_is_restart_safe`
fn external_worker_is_restart_safe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let dispatch_mode = locals.take("dispatch_mode");
        Ok(Val::Bool(
            (equal(world, &dispatch_mode, &text("scoped")).await?)
                && !(world
                    .is_true(
                        &call(
                            world,
                            "cron.scheduler_authority:job_executes_in_gateway",
                            Args::new([job.clone()]),
                        )
                        .await?,
                    )
                    .await?),
        ))
    })
}

/// `cron.scheduler_authority:external_worker_work_label`
fn external_worker_work_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "cron.scheduler_authority:job_executes_in_gateway",
                        Args::new([job.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                text("gateway (a restart ends this fire)")
            } else {
                text("worker")
            },
        )
    })
}

/// `cron.scheduler_authority:replayable_completions`
fn replayable_completions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let completions = locals.take("completions");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = completions.clone();
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let eid = thing_3;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &call(
                                    world,
                                    "cron.scheduler_authority:journal_path",
                                    Args::new([job_id.clone(), eid.clone()]),
                                )
                                .await?,
                                "exists",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(eid.clone());
            }
            all_1
        }))
    })
}

/// `cron.scheduler_authority:pause_for_unknown`
fn pause_for_unknown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let execution_id = locals.take("execution_id");
        let reason = locals.take("reason");
        let pause_job = world.look_up("cron.jobs:pause_job").await?;
        let atomic_json_write = world.look_up("utils:atomic_json_write").await?;
        let paused = world
            .call(
                &pause_job,
                "__call__",
                Args::new([job_id.clone()]).with("reason", reason.clone()),
            )
            .await?;
        let journal = call(
            world,
            "cron.scheduler_authority:journal_path",
            Args::new([job_id.clone(), execution_id.clone()]),
        )
        .await?;
        if world.is_true(&paused).await?
            && world
                .is_true(&world.call(&journal, "exists", Args::default()).await?)
                .await?
        {
            let record = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &journal,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
            put_item(
                world,
                &record,
                &text("pause_recorded"),
                call(
                    world,
                    "cron.scheduler_authority:_pause_identity",
                    Args::new([paused.clone()]),
                )
                .await?,
            )
            .await?;
            world
                .call(
                    &atomic_json_write,
                    "__call__",
                    Args::new([journal.clone(), record.clone()])
                        .with("mode", Val::Int(384))
                        .with("fsync_dir", Val::Bool(true)),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_authority:run_canonical_job`
fn run_canonical_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.shared("job");
        let extra_prompt = locals.take("extra_prompt");
        let cancel_event = locals.shared("cancel_event");
        let execution_id = locals.take("execution_id");
        let pregate = locals.shared("pregate");
        let booked = locals.shared("booked");
        let owner_for_home = world.look_up("gateway.session_cron:owner_for_home").await?;
        let operation = Shared::of(world.look_up("gateway.session_cron:operation").await?);
        let connect_gateway = Shared::of(
            world
                .look_up("hermes_cli.gateway_client:connect_gateway")
                .await?,
        );
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let error_type_name = Shared::of(world.look_up("storage_user_copy:error_type_name").await?);
        let atomic_json_write = Shared::of(world.look_up("utils:atomic_json_write").await?);
        let request_id = Shared::of({
            let first_1 = execution_id.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(&job.get(), "get", Args::new([text("execution_id")]))
                    .await?
            }
        });
        if !world.is_true(&request_id.get()).await? {
            let value_2 = world
                .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                .await?;
            request_id.set(value_2.clone());
            let new_3 = value_2.clone();
            put_item(world, &job.get(), &text("execution_id"), new_3).await?;
        }
        let params = Shared::of({
            let new_4 = NewDict::default();
            new_4.put(text("job_id"), item(world, &job.get(), &text("id")).await?);
            new_4.put(text("request_id"), request_id.get());
            new_4.put(text("extra_prompt"), extra_prompt.clone());
            new_4.done()
        });
        let root = Shared::of(
            op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?,
                    &text("cron"),
                )
                .await?,
                &text("admissions"),
            )
            .await?,
        );
        let journal = Shared::of(
            call(
                world,
                "cron.scheduler_authority:journal_path",
                Args::new([
                    item(world, &params.get(), &text("job_id")).await?,
                    item(world, &params.get(), &text("request_id")).await?,
                ]),
            )
            .await?,
        );
        let record = Shared::of({
            let new_5 = NewDict::default();
            new_5.put(text("params"), params.get());
            new_5.put(text("receipt"), Val::None);
            new_5.done()
        });
        if world
            .is_true(
                &world
                    .call(&journal.get(), "exists", Args::default())
                    .await?,
            )
            .await?
        {
            record.set(
                call(
                    world,
                    "json:loads",
                    Args::new([world
                        .call(
                            &journal.get(),
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?]),
                )
                .await?,
            );
            if !equal(
                world,
                &item(world, &record.get(), &text("params")).await?,
                &params.get(),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "cron.scheduler_authority:CronExecutionUnknown",
                        Args::new([text("cron admission identity conflict")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let attempted = Shared::of(
            world
                .call(&journal.get(), "exists", Args::default())
                .await?,
        );
        let owner = Shared::of(
            world
                .call(
                    &owner_for_home,
                    "__call__",
                    Args::new([world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?]),
                )
                .await?,
        );
        let write_journal = Shared::of(world.closure(
            "cron.scheduler_authority:run_canonical_job.<locals>.write_journal",
            &[],
            run_canonical_job_write_journal,
            vec![],
            &[
                ("atomic_json_write", &atomic_json_write),
                ("journal", &journal),
                ("record", &record),
                ("root", &root),
            ],
        ));
        let save = Shared::of(world.closure(
            "cron.scheduler_authority:run_canonical_job.<locals>.save",
            &["async"],
            run_canonical_job_save,
            vec![],
            &[("write_journal", &write_journal)],
        ));
        let gate = Shared::of(world.closure(
            "cron.scheduler_authority:run_canonical_job.<locals>.gate",
            &[],
            run_canonical_job_gate,
            vec![Param {
                name: "prepared_now",
                kind: "",
                default: None,
            }],
            &[("record", &record)],
        ));
        let poll = Shared::of(Val::None);
        let observe = Shared::of(world.closure(
            "cron.scheduler_authority:run_canonical_job.<locals>.observe",
            &["async"],
            run_canonical_job_observe,
            vec![Param {
                name: "call",
                kind: "",
                default: None,
            }],
            &[
                ("attempted", &attempted),
                ("booked", &booked),
                ("error_type_name", &error_type_name),
                ("job", &job),
                ("owner", &owner),
                ("params", &params),
                ("poll", &poll),
                ("record", &record),
                ("save", &save),
            ],
        ));
        poll.set(world.closure(
            "cron.scheduler_authority:run_canonical_job.<locals>.poll",
            &["async"],
            run_canonical_job_poll,
            vec![
                Param {
                    name: "call",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "receipt",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("cancel_event", &cancel_event),
                ("job", &job),
                ("request_id", &request_id),
            ],
        ));
        let remote = world.closure(
            "cron.scheduler_authority:run_canonical_job.<locals>.remote",
            &["async"],
            run_canonical_job_remote,
            vec![],
            &[
                ("attempted", &attempted),
                ("booked", &booked),
                ("connect_gateway", &connect_gateway),
                ("gate", &gate),
                ("journal", &journal),
                ("observe", &observe),
                ("params", &params),
                ("pregate", &pregate),
            ],
        );
        let mut done_6 = block(async {
if !owner.get().is_none() {
let [part_7, part_8] = unpack(world, &owner.get()).await?;
let authority = Shared::of(part_7);
let loop_ = part_8;
let mut current = Val::None;
let mut done_9 = block(async {
current = call(world, "asyncio:get_running_loop", Args::default()).await?;
Ok(Flow::Next)
}).await;
if let Err(error_10) = &done_9 {
let error_10 = error_10.clone();
if takes(world, &error_10, &world.name("builtins:RuntimeError")?).await? {
done_9 = block(async {
current = Val::None;
Ok(Flow::Next)
}).await;
}
}
match done_9? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
if is_same(&current, &loop_) {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("cron synchronous execution must run off the owner event loop")])).await?).await);
}
if !pregate.get().is_none() && !world.is_true(&attempted.get()).await? && booked.get().is_none() {
let early = world.call(&gate.get(), "__call__", Args::new([world.call(&pregate.get(), "__call__", Args::default()).await?])).await?;
if !early.is_none() {
return Ok(Flow::Return(call(world, "builtins:tuple", Args::new([early.clone()])).await?));
}
}
return Ok(Flow::Return(world.call(&call(world, "asyncio:run_coroutine_threadsafe", Args::new([world.call(&observe.get(), "__call__", Args::new([world.closure("cron.scheduler_authority:run_canonical_job.<locals>.<lambda>", &[], run_canonical_job_lambda, vec![Param { name: "op", kind: "", default: None }, Param { name: "data", kind: "", default: None }], &[("authority", &authority), ("operation", &operation)])])).await?, loop_.clone()])).await?, "result", Args::default()).await?));
}
return Ok(Flow::Return(call(world, "asyncio:run", Args::new([world.call(&remote, "__call__", Args::default()).await?])).await?));
}).await;
        if let Err(error_11) = &done_6 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_11.clone());
                done_6 = block(async {
                    if world.is_true(&attempted.get()).await? {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "cron.scheduler_authority:CronExecutionUnknown",
                                Args::new([{
                                    let mut shown_12 = String::new();
                                    shown_12.push_str("Cron execution unverified; reconcile ");
                                    shown_12 += &shown(world, &journal.get(), ' ', "").await?;
                                    shown_12.push_str(": ");
                                    shown_12 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_12)
                                }]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    }
                    let error = {
                        let mut shown_13 = String::new();
                        shown_13 += &shown(
                            world,
                            &world
                                .call(&error_type_name.get(), "__call__", Args::new([exc.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_13.push_str(": ");
                        shown_13 += &shown(world, &exc, ' ', "").await?;
                        Val::from(shown_13)
                    };
                    return Ok(Flow::Return(Val::tuple([
                        Val::Bool(false),
                        {
                            let mut shown_14 = String::new();
                            shown_14.push_str("# Cron Job: ");
                            shown_14 += &shown(
                                world,
                                &item(world, &job.get(), &text("id")).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_14.push_str(" (FAILED)\n\n");
                            shown_14 += &shown(world, &error, ' ', "").await?;
                            shown_14.push_str("\n");
                            Val::from(shown_14)
                        },
                        text(""),
                        error.clone(),
                    ])));
                })
                .await;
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

/// `cron.scheduler_authority:run_canonical_job.<locals>.write_journal`
fn run_canonical_job_write_journal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let atomic_json_write = locals.shared("atomic_json_write");
        let journal = locals.shared("journal");
        let record = locals.shared("record");
        let root = locals.shared("root");
        world
            .call(
                &root.get(),
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        world
            .call(
                &atomic_json_write.get(),
                "__call__",
                Args::new([journal.get(), record.get()])
                    .with("mode", Val::Int(384))
                    .with("fsync_dir", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.scheduler_authority:run_canonical_job.<locals>.save`
fn run_canonical_job_save(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let write_journal = locals.shared("write_journal");
        world
            .wait(call(world, "asyncio:to_thread", Args::new([write_journal.get()])).await?)
            .await?;
        Ok(Val::None)
    })
}

/// `cron.scheduler_authority:run_canonical_job.<locals>.gate`
fn run_canonical_job_gate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prepared_now = locals.take("prepared_now");
        let record = locals.shared("record");
        let [part_1, part_2] = unpack(world, &prepared_now).await?;
        let early = part_1;
        let prepared = part_2;
        if early.is_none() {
            let new_3 = prepared.clone();
            put_item(world, &record.get(), &text("prepared"), new_3).await?;
        }
        Ok(early.clone())
    })
}

/// `cron.scheduler_authority:run_canonical_job.<locals>.observe`
fn run_canonical_job_observe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let call_ = locals.take("call");
        let _attempted = locals.shared("attempted");
        let booked = locals.shared("booked");
        let error_type_name = locals.shared("error_type_name");
        let job = locals.shared("job");
        let owner = locals.shared("owner");
        let params = locals.shared("params");
        let poll = locals.shared("poll");
        let record = locals.shared("record");
        let save = locals.shared("save");
        let mut state = Val::None;
        if !booked.get().is_none() {
            state = world
                .wait(
                    world
                        .call(
                            &call_,
                            "__call__",
                            Args::new([text("recover"), params.get()]),
                        )
                        .await?,
                )
                .await?;
            if equal(
                world,
                &item(world, &state, &text("status")).await?,
                &text("missing"),
            )
            .await?
            {
                return call(
                    world,
                    "builtins:tuple",
                    Args::new([{
                        let first_1 = world
                            .call(&record.get(), "get", Args::new([text("refusal")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            booked.get()
                        }
                    }]),
                )
                .await;
            }
            return world
                .wait(
                    world
                        .call(
                            &poll.get(),
                            "__call__",
                            Args::new([call_.clone(), {
                                let new_2 = NewDict::default();
                                new_2.put(
                                    text("session_id"),
                                    item(world, &state, &text("session_id")).await?,
                                );
                                new_2.put(
                                    text("admission_id"),
                                    item(world, &state, &text("admission_id")).await?,
                                );
                                new_2.done()
                            }]),
                        )
                        .await?,
                )
                .await;
        }
        _attempted.set(Val::Bool(true));
        world
            .wait(world.call(&save.get(), "__call__", Args::default()).await?)
            .await?;
        let mut receipt = Val::None;
        let mut done_3 = block(async {
            receipt = world
                .wait(
                    world
                        .call(
                            &call_,
                            "__call__",
                            Args::new([text("submit"), params.get()]),
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    let gatewayrpcerror = world
                        .look_up("hermes_cli.gateway_client:GatewayRPCError")
                        .await?;
                    if !owner.get().is_none() || world.is_instance(&exc, &gatewayrpcerror).await? {
                        state = world
                            .wait(
                                world
                                    .call(
                                        &call_,
                                        "__call__",
                                        Args::new([text("recover"), params.get()]),
                                    )
                                    .await?,
                            )
                            .await?;
                        if equal(
                            world,
                            &item(world, &state, &text("status")).await?,
                            &text("missing"),
                        )
                        .await?
                        {
                            let error = {
                                let mut shown_5 = String::new();
                                shown_5 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &error_type_name.get(),
                                            "__call__",
                                            Args::new([exc.clone()]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_5.push_str(": ");
                                shown_5 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_5)
                            };
                            let result = list(vec![
                                Val::Bool(false),
                                {
                                    let mut shown_6 = String::new();
                                    shown_6.push_str("# Cron Job: ");
                                    shown_6 += &shown(
                                        world,
                                        &item(world, &job.get(), &text("id")).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_6.push_str(" (FAILED)\n\n");
                                    shown_6 += &shown(world, &error, ' ', "").await?;
                                    shown_6.push_str("\n");
                                    Val::from(shown_6)
                                },
                                text(""),
                                error.clone(),
                            ]);
                            let new_7 = result.clone();
                            put_item(world, &record.get(), &text("refusal"), new_7).await?;
                            let new_8 =
                                call(world, "builtins:dict", Args::new([job.get()])).await?;
                            put_item(world, &record.get(), &text("job"), new_8).await?;
                            world
                                .wait(world.call(&save.get(), "__call__", Args::default()).await?)
                                .await?;
                            return Ok(Flow::Return(
                                call(world, "builtins:tuple", Args::new([result.clone()])).await?,
                            ));
                        }
                        if !contains(
                            world,
                            &set(
                                world,
                                vec![text("queued"), text("started"), text("terminal")],
                            )
                            .await?,
                            &item(world, &state, &text("status")).await?,
                        )
                        .await?
                        {
                            return Err(error_4.clone());
                        }
                        receipt = {
                            let new_9 = NewDict::default();
                            new_9.put(
                                text("session_id"),
                                item(world, &state, &text("session_id")).await?,
                            );
                            new_9.put(
                                text("admission_id"),
                                item(world, &state, &text("admission_id")).await?,
                            );
                            new_9.done()
                        };
                    } else {
                        return Err(error_4.clone());
                    }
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
        let new_10 = receipt.clone();
        put_item(world, &record.get(), &text("receipt"), new_10).await?;
        world
            .wait(world.call(&save.get(), "__call__", Args::default()).await?)
            .await?;
        world
            .wait(
                world
                    .call(
                        &poll.get(),
                        "__call__",
                        Args::new([call_.clone(), receipt.clone()]),
                    )
                    .await?,
            )
            .await
    })
}

/// `cron.scheduler_authority:run_canonical_job.<locals>.poll`
fn run_canonical_job_poll(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let call_ = locals.take("call");
        let receipt = locals.take("receipt");
        let cancel_event = locals.shared("cancel_event");
        let job = locals.shared("job");
        let request_id = locals.shared("request_id");
        let [part_1, part_2] = unpack(world, &Val::tuple([Val::Float(0.1), Val::None])).await?;
        let mut delay = part_1;
        let mut progress = part_2;
        let mut touch_execution_progress = Val::None;
        loop {
            if !cancel_event.get().is_none()
                && world
                    .is_true(
                        &world
                            .call(&cancel_event.get(), "is_set", Args::default())
                            .await?,
                    )
                    .await?
            {
                world
                    .wait(
                        world
                            .call(
                                &call_,
                                "__call__",
                                Args::new([text("cancel"), receipt.clone()]),
                            )
                            .await?,
                    )
                    .await?;
            }
            let state = world
                .wait(
                    world
                        .call(
                            &call_,
                            "__call__",
                            Args::new([text("status"), receipt.clone()]),
                        )
                        .await?,
                )
                .await?;
            if !contains(
                world,
                &Val::tuple([Val::None, progress.clone()]),
                &world
                    .call(&state, "get", Args::new([text("progress_at")]))
                    .await?,
            )
            .await?
            {
                touch_execution_progress = world
                    .look_up("cron.executions:touch_execution_progress")
                    .await?;
                progress = item(world, &state, &text("progress_at")).await?;
                world
                    .wait(
                        call(
                            world,
                            "asyncio:to_thread",
                            Args::new([touch_execution_progress.clone(), request_id.get()]),
                        )
                        .await?,
                    )
                    .await?;
            }
            if equal(
                world,
                &item(world, &state, &text("status")).await?,
                &text("terminal"),
            )
            .await?
            {
                world
                    .call(
                        &job.get(),
                        "update",
                        Args::new([{
                            let first_3 = world
                                .call(&state, "get", Args::new([text("job_flags")]))
                                .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                NewDict::default().done()
                            }
                        }]),
                    )
                    .await?;
                let new_4 = world
                    .call(&receipt, "get", Args::new([text("session_id")]))
                    .await?;
                put_item(world, &job.get(), &text("_run_session_id"), new_4).await?;
                return call(
                    world,
                    "builtins:tuple",
                    Args::new([item(world, &state, &text("result")).await?]),
                )
                .await;
            }
            if equal(
                world,
                &item(world, &state, &text("status")).await?,
                &text("unknown"),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "cron.scheduler_authority:CronExecutionUnknown",
                        Args::new([text("unknown_execution: cron admission was not replayed")]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .wait(call(world, "asyncio:sleep", Args::new([delay.clone()])).await?)
                .await?;
            delay = call(
                world,
                "builtins:min",
                Args::new([
                    op(world, Op::Mul, &delay, &Val::Int(2)).await?,
                    Val::Float(2.0),
                ]),
            )
            .await?;
        }
    })
}

/// `cron.scheduler_authority:run_canonical_job.<locals>.remote`
fn run_canonical_job_remote(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let attempted = locals.shared("attempted");
        let booked = locals.shared("booked");
        let connect_gateway = locals.shared("connect_gateway");
        let gate = locals.shared("gate");
        let journal = locals.shared("journal");
        let observe = locals.shared("observe");
        let params = locals.shared("params");
        let pregate = locals.shared("pregate");
        let scope_1 = world
            .call(&connect_gateway.get(), "__call__", Args::default())
            .await?;
        let entered_3 = enter_async(world, &scope_1).await?;
        let done_2 = block(async {
            let client = Shared::of(entered_3);
            let call_ = world.closure(
                "cron.scheduler_authority:run_canonical_job.<locals>.remote.<locals>.call",
                &["async"],
                run_canonical_job_remote_call,
                vec![
                    Param {
                        name: "op",
                        kind: "",
                        default: None,
                    },
                    Param {
                        name: "data",
                        kind: "",
                        default: None,
                    },
                ],
                &[("client", &client)],
            );
            if !pregate.get().is_none()
                && !world.is_true(&attempted.get()).await?
                && booked.get().is_none()
            {
                let [part_4, part_5] = unpack(
                    world,
                    &Val::tuple([
                        world
                            .call(&journal.get(), "with_suffix", Args::new([text(".pregate")]))
                            .await?,
                        world
                            .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                            .await?,
                    ]),
                )
                .await?;
                let marker = part_4;
                let nonce = part_5;
                world
                    .call(
                        &world.get(&marker, "parent").await?,
                        "mkdir",
                        Args::default()
                            .with("parents", Val::Bool(true))
                            .with("exist_ok", Val::Bool(true)),
                    )
                    .await?;
                world
                    .call(
                        &marker,
                        "write_text",
                        Args::new([nonce.clone()]).with("encoding", text("utf-8")),
                    )
                    .await?;
                let mut probe = Val::None;
                let done_6 = block(async {
                    probe = world
                        .wait(
                            world
                                .call(
                                    &call_,
                                    "__call__",
                                    Args::new([text("recover"), params.get()]),
                                )
                                .await?,
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                let end_7 = block(async {
                    world
                        .call(
                            &marker,
                            "unlink",
                            Args::default().with("missing_ok", Val::Bool(true)),
                        )
                        .await?;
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
                if (equal(
                    world,
                    &world
                        .call(&probe, "get", Args::new([text("status")]))
                        .await?,
                    &text("missing"),
                )
                .await?)
                    && (equal(
                        world,
                        &world
                            .call(&probe, "get", Args::new([text("consumes_prepared")]))
                            .await?,
                        &nonce,
                    )
                    .await?)
                {
                    let early = world
                        .call(
                            &gate.get(),
                            "__call__",
                            Args::new([world
                                .wait(
                                    call(world, "asyncio:to_thread", Args::new([pregate.get()]))
                                        .await?,
                                )
                                .await?]),
                        )
                        .await?;
                    if !early.is_none() {
                        return Ok(Flow::Return(
                            call(world, "builtins:tuple", Args::new([early.clone()])).await?,
                        ));
                    }
                }
            }
            return Ok(Flow::Return(
                world
                    .wait(
                        world
                            .call(&observe.get(), "__call__", Args::new([call_.clone()]))
                            .await?,
                    )
                    .await?,
            ));
        })
        .await;
        match leave_async(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_authority:run_canonical_job.<locals>.remote.<locals>.call`
fn run_canonical_job_remote_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let op_ = locals.take("op");
        let data = locals.take("data");
        let client = locals.shared("client");
        world
            .wait(
                world
                    .call(
                        &client.get(),
                        "rpc",
                        Args::new([op(world, Op::Add, &text("cron."), &op_).await?])
                            .all_named(&data, world)
                            .await?,
                    )
                    .await?,
            )
            .await
    })
}

/// `cron.scheduler_authority:run_canonical_job.<locals>.<lambda>`
fn run_canonical_job_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let op_ = locals.take("op");
        let data = locals.take("data");
        let authority = locals.shared("authority");
        let operation = locals.shared("operation");
        Ok(world
            .call(
                &operation.get(),
                "__call__",
                Args::new([authority.get(), op_.clone(), data.clone()]),
            )
            .await?)
    })
}

/// `cron.scheduler_authority:reconcile_pending`
fn reconcile_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let allow_connect = locals.take("allow_connect");
        let owner_for_home = world.look_up("gateway.session_cron:owner_for_home").await?;
        let operation = Shared::of(world.look_up("gateway.session_cron:operation").await?);
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let connect_gateway = Shared::of(
            world
                .look_up("hermes_cli.gateway_client:connect_gateway")
                .await?,
        );
        let firer_finished_states = world
            .look_up("cron.executions:FIRER_FINISHED_STATES")
            .await?;
        let execution_owner_live = world
            .look_up("cron.executions:execution_owner_live")
            .await?;
        let get_execution = world.look_up("cron.executions:get_execution").await?;
        let get_job = world.look_up("cron.jobs:get_job").await?;
        let pause_job = world.look_up("cron.jobs:pause_job").await?;
        let rundelivery = world.look_up("cron.scheduler:_RunDelivery").await?;
        let fireownership = world.look_up("cron.scheduler:_FireOwnership").await?;
        let apply_agent_failure_marker = world
            .look_up("cron.scheduler:_apply_agent_failure_marker")
            .await?;
        let fire_secret_scope = world.look_up("cron.scheduler:_fire_secret_scope").await?;
        let save_compose_deliver = world
            .look_up("cron.scheduler:_save_compose_deliver")
            .await?;
        let fail_empty_response = world
            .look_up("cron.scheduler_bookkeeping:fail_empty_response")
            .await?;
        let finish_completed_run = world
            .look_up("cron.scheduler_bookkeeping:finish_completed_run")
            .await?;
        let atomic_json_write = world.look_up("utils:atomic_json_write").await?;
        let logging = world.look_up("logging").await?;
        let root = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?,
                &text("cron"),
            )
            .await?,
            &text("admissions"),
        )
        .await?;
        let mut record = Val::None;
        let params = Shared::of(Val::None);
        let mut row = Val::None;
        let mut state = Val::None;
        let owner = Shared::of(Val::None);
        let mut observe = Val::None;
        let mut current = Val::None;
        let mut error = Val::None;
        let mut reason = Val::None;
        let mut success = Val::None;
        let mut output = Val::None;
        let mut answer = Val::None;
        let mut job = Val::None;
        let mut declared = Val::None;
        let mut delivery = Val::None;
        let mut fence = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world
                    .call(&root, "glob", Args::new([text("*.json")]))
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let journal = thing_2;
            let mut done_3 = block(async {
                record = call(
                    world,
                    "json:loads",
                    Args::new([world
                        .call(
                            &journal,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?]),
                )
                .await?;
                params.set(item(world, &record, &text("params")).await?);
                if !equal(
                    world,
                    &journal,
                    &call(
                        world,
                        "cron.scheduler_authority:journal_path",
                        Args::new([
                            item(world, &params.get(), &text("job_id")).await?,
                            item(world, &params.get(), &text("request_id")).await?,
                        ]),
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
                            Args::new([text("cron journal identity conflict")]),
                        )
                        .await?,
                    )
                    .await);
                }
                if world
                    .is_true(
                        &world
                            .call(
                                &execution_owner_live,
                                "__call__",
                                Args::new([
                                    item(world, &params.get(), &text("request_id")).await?,
                                    item(world, &params.get(), &text("job_id")).await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Continue);
                }
                row = world
                    .call(
                        &get_execution,
                        "__call__",
                        Args::new([item(world, &params.get(), &text("request_id")).await?]),
                    )
                    .await?;
                if !row.is_none()
                    && (equal(
                        world,
                        &item(world, &row, &text("job_id")).await?,
                        &item(world, &params.get(), &text("job_id")).await?,
                    )
                    .await?)
                    && (contains(
                        world,
                        &firer_finished_states,
                        &item(world, &row, &text("status")).await?,
                    )
                    .await?)
                {
                    world
                        .call(
                            &journal,
                            "unlink",
                            Args::default().with("missing_ok", Val::Bool(true)),
                        )
                        .await?;
                    return Ok(Flow::Continue);
                }
                if contains(world, &record, &text("refusal")).await? {
                    state = {
                        let new_4 = NewDict::default();
                        new_4.put(text("status"), text("terminal"));
                        new_4.put(
                            text("result"),
                            item(world, &record, &text("refusal")).await?,
                        );
                        new_4.put(text("job"), item(world, &record, &text("job")).await?);
                        new_4.done()
                    };
                } else {
                    owner.set(
                        world
                            .call(
                                &owner_for_home,
                                "__call__",
                                Args::new([world
                                    .call(&get_hermes_home, "__call__", Args::default())
                                    .await?]),
                            )
                            .await?,
                    );
                    if owner.get().is_none() && !world.is_true(&allow_connect).await? {
                        return Ok(Flow::Continue);
                    }
                    observe = world.closure(
                        "cron.scheduler_authority:reconcile_pending.<locals>.observe",
                        &["async"],
                        reconcile_pending_observe,
                        vec![],
                        &[
                            ("connect_gateway", &connect_gateway),
                            ("operation", &operation),
                            ("owner", &owner),
                            ("params", &params),
                        ],
                    );
                    if !owner.get().is_none() {
                        state = world
                            .call(
                                &call(
                                    world,
                                    "asyncio:run_coroutine_threadsafe",
                                    Args::new([
                                        world.call(&observe, "__call__", Args::default()).await?,
                                        item(world, &owner.get(), &Val::Int(1)).await?,
                                    ]),
                                )
                                .await?,
                                "result",
                                Args::default().with("timeout", Val::Int(20)),
                            )
                            .await?;
                    } else {
                        state = call(
                            world,
                            "asyncio:run",
                            Args::new([world.call(&observe, "__call__", Args::default()).await?]),
                        )
                        .await?;
                    }
                }
                if world
                    .is_true(
                        &call(
                            world,
                            "cron.scheduler_authority:_retire_deleted_job",
                            Args::new([state.clone(), params.get(), journal.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Continue);
                }
                if equal(
                    world,
                    &item(world, &state, &text("status")).await?,
                    &text("missing"),
                )
                .await?
                {
                    current = world
                        .call(
                            &get_job,
                            "__call__",
                            Args::new([item(world, &params.get(), &text("job_id")).await?]),
                        )
                        .await?;
                    error = text("Cron admission missing: the owner never admitted this fire");
                    state = {
                        let new_5 = NewDict::default();
                        new_5.put(text("status"), text("terminal"));
                        new_5.put(text("job"), current.clone());
                        new_5.put(
                            text("result"),
                            list(vec![
                                Val::Bool(false),
                                {
                                    let mut shown_6 = String::new();
                                    shown_6.push_str("# Cron Job: ");
                                    shown_6 += &shown(
                                        world,
                                        &item(world, &params.get(), &text("job_id")).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_6.push_str(" (FAILED)\n\n");
                                    shown_6 += &shown(world, &error, ' ', "").await?;
                                    shown_6.push_str("\n");
                                    Val::from(shown_6)
                                },
                                text(""),
                                error.clone(),
                            ]),
                        );
                        new_5.done()
                    };
                }
                if !equal(
                    world,
                    &item(world, &state, &text("status")).await?,
                    &text("terminal"),
                )
                .await?
                {
                    if (equal(
                        world,
                        &item(world, &state, &text("status")).await?,
                        &text("unknown"),
                    )
                    .await?)
                        && !(world
                            .is_true(
                                &world
                                    .call(&record, "get", Args::new([text("pause_recorded")]))
                                    .await?,
                            )
                            .await?)
                    {
                        reason = text("Canonical cron unknown; no automatic re-execution");
                        put_item(
                            world,
                            &record,
                            &text("pause_recorded"),
                            call(
                                world,
                                "cron.scheduler_authority:_pause_identity",
                                Args::new([world
                                    .call(
                                        &pause_job,
                                        "__call__",
                                        Args::new([
                                            item(world, &params.get(), &text("job_id")).await?
                                        ])
                                        .with("reason", reason.clone()),
                                    )
                                    .await?]),
                            )
                            .await?,
                        )
                        .await?;
                        world
                            .call(
                                &atomic_json_write,
                                "__call__",
                                Args::new([journal.clone(), record.clone()])
                                    .with("mode", Val::Int(384))
                                    .with("fsync_dir", Val::Bool(true)),
                            )
                            .await?;
                    }
                    return Ok(Flow::Continue);
                }
                let [part_7, part_8, part_9, part_10] =
                    unpack(world, &item(world, &state, &text("result")).await?).await?;
                success = part_7;
                output = part_8;
                answer = part_9;
                error = part_10;
                job = call(
                    world,
                    "builtins:dict",
                    Args::new([item(world, &state, &text("job")).await?])
                        .all_named(
                            &{
                                let first_11 = world
                                    .call(&state, "get", Args::new([text("job_flags")]))
                                    .await?;
                                if world.is_true(&first_11).await? {
                                    first_11
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            world,
                        )
                        .await?,
                )
                .await?;
                put_item(
                    world,
                    &job,
                    &text("execution_id"),
                    item(world, &params.get(), &text("request_id")).await?,
                )
                .await?;
                put_item(
                    world,
                    &job,
                    &text("_run_session_id"),
                    world
                        .call(&state, "get", Args::new([text("session_id")]))
                        .await?,
                )
                .await?;
                let [part_12, part_13, part_14] = unpack(
                    world,
                    &world
                        .call(
                            &apply_agent_failure_marker,
                            "__call__",
                            Args::new([
                                job.clone(),
                                success.clone(),
                                error.clone(),
                                answer.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?;
                success = part_12;
                error = part_13;
                declared = part_14;
                delivery = world
                    .call(
                        &rundelivery,
                        "__call__",
                        Args::new([job.clone(), success.clone(), error.clone()])
                            .with("agent_declared", declared.clone()),
                    )
                    .await?;
                fence = world
                    .call(
                        &fireownership,
                        "__call__",
                        Args::new([call(
                            world,
                            "builtins:dict",
                            Args::new([job.clone()]).with("fire_claim", Val::None),
                        )
                        .await?]),
                    )
                    .await?;
                let scope_15 = world
                    .call(&fire_secret_scope, "__call__", Args::default())
                    .await?;
                enter(world, &scope_15).await?;
                let done_16 = block(async {
                    world
                        .call(
                            &save_compose_deliver,
                            "__call__",
                            Args::new([
                                delivery.clone(),
                                fence.clone(),
                                answer.clone(),
                                output.clone(),
                            ])
                            .with("adapters", Val::None)
                            .with("loop", Val::None)
                            .with("verbose", Val::Bool(false))
                            .with("execution_token", Val::None),
                        )
                        .await?;
                    world
                        .call(
                            &fail_empty_response,
                            "__call__",
                            Args::new([delivery.clone(), answer.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_15, done_16).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                if world
                    .is_true(
                        &world
                            .call(
                                &finish_completed_run,
                                "__call__",
                                Args::new([
                                    delivery.clone(),
                                    Val::None,
                                    item(world, &params.get(), &text("request_id")).await?,
                                ])
                                .with("recovered", Val::Bool(true)),
                            )
                            .await?,
                    )
                    .await?
                {
                    call(
                        world,
                        "cron.scheduler_authority:_lift_pause",
                        Args::new([
                            item(world, &params.get(), &text("job_id")).await?,
                            world
                                .call(&record, "get", Args::new([text("pause_recorded")]))
                                .await?,
                        ]),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_17) = &done_3 {
                let error_17 = error_17.clone();
                if takes(world, &error_17, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        world
                            .call(
                                &world
                                    .call(
                                        &logging,
                                        "getLogger",
                                        Args::new([text("cron.scheduler_authority")]),
                                    )
                                    .await?,
                                "warning",
                                Args::new([
                                    text("Cron receipt recovery deferred: %s"),
                                    journal.clone(),
                                ])
                                .with("exc_info", error_17.clone()),
                            )
                            .await?;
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
        Ok(Val::None)
    })
}

/// `cron.scheduler_authority:reconcile_pending.<locals>.observe`
fn reconcile_pending_observe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connect_gateway = locals.shared("connect_gateway");
        let operation = locals.shared("operation");
        let owner = locals.shared("owner");
        let params = locals.shared("params");
        if !owner.get().is_none() {
            return world
                .wait(
                    world
                        .call(
                            &operation.get(),
                            "__call__",
                            Args::new([
                                item(world, &owner.get(), &Val::Int(0)).await?,
                                text("recover"),
                                params.get(),
                            ]),
                        )
                        .await?,
                )
                .await;
        }
        let scope_1 = world
            .call(&connect_gateway.get(), "__call__", Args::default())
            .await?;
        let entered_3 = enter_async(world, &scope_1).await?;
        let done_2 = block(async {
            let client = entered_3;
            return Ok(Flow::Return(
                world
                    .wait(
                        world
                            .call(
                                &client,
                                "rpc",
                                Args::new([text("cron.recover")])
                                    .all_named(&params.get(), world)
                                    .await?,
                            )
                            .await?,
                    )
                    .await?,
            ));
        })
        .await;
        match leave_async(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.scheduler_authority:job_executes_in_gateway",
        job_executes_in_gateway
    ),
    code!(
        "cron.scheduler_authority:external_worker_is_restart_safe",
        external_worker_is_restart_safe
    ),
    code!(
        "cron.scheduler_authority:external_worker_work_label",
        external_worker_work_label
    ),
    code!(
        "cron.scheduler_authority:replayable_completions",
        replayable_completions
    ),
    code!(
        "cron.scheduler_authority:pause_for_unknown",
        pause_for_unknown
    ),
    code!(
        "cron.scheduler_authority:run_canonical_job",
        run_canonical_job
    ),
    code!(
        "cron.scheduler_authority:reconcile_pending",
        reconcile_pending
    ),
];
