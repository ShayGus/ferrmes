//! `hermes_constants_scratch_detach` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_constants_scratch_detach:spawn_prune`
fn spawn_prune(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scratch = locals.take("scratch");
        let running_service = locals.take("running_service");
        let mut argv = list(vec![world.look_up("sys:executable").await?, text("-I")]);
        if world
            .is_true(&world.look_up("sys:dont_write_bytecode").await?)
            .await?
        {
            world.call(&argv, "append", Args::new([text("-B")])).await?;
        }
        if world
            .is_true(&world.look_up("sys:pycache_prefix").await?)
            .await?
        {
            argv = change(
                world,
                Op::Add,
                &argv,
                &list(vec![text("-X"), {
                    let mut shown_1 = String::new();
                    shown_1.push_str("pycache_prefix=");
                    shown_1 +=
                        &shown(world, &world.look_up("sys:pycache_prefix").await?, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        }
        argv = change(
            world,
            Op::Add,
            &argv,
            &list({
                let mut all_2 = Vec::new();
                all_2.push(text("-c"));
                all_2.push(
                    world
                        .look_up("hermes_constants_scratch_detach:_CHILD")
                        .await?,
                );
                all_2.push(call(world, "os:fspath", Args::new([scratch.clone()])).await?);
                all_2.push(
                    call(
                        world,
                        "hermes_constants_scratch_detach:_encode_lineage",
                        Args::new([world
                            .call(
                                &world
                                    .look_up("hermes_constants_scratch_detach:rules")
                                    .await?,
                                "lineage_with_start_times",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
                );
                all_2.extend(world.items(&world.look_up("sys:path").await?).await?);
                all_2
            }),
        )
        .await?;
        let popen_detached = world
            .look_up("hermes_cli._subprocess_compat:popen_detached")
            .await?;
        let reap = call(
            world,
            "builtins:getattr",
            Args::new([
                call(
                    world,
                    "importlib:import_module",
                    Args::new([text("hermes_cli._subprocess_compat")]),
                )
                .await?,
                text("reap_in_background"),
                Val::None,
            ]),
        )
        .await?;
        let hand_to_init = Val::Bool(
            (!equal(world, &world.look_up("sys:platform").await?, &text("win32")).await?)
                && !world.is_true(&running_service).await?
                && (!equal(
                    world,
                    &call(world, "os:getpid", Args::default()).await?,
                    &Val::Int(1),
                )
                .await?),
        );
        let mut done_3 = block(async {
if world.is_true(&hand_to_init).await? {
let intermediate = world.call(&popen_detached, "__call__", Args::new([list({ let mut all_4 = Vec::new();
all_4.push(world.look_up("sys:executable").await?);
all_4.push(text("-I"));
all_4.push(text("-c"));
all_4.push(world.look_up("hermes_constants_scratch_detach:_TRAMPOLINE").await?);
all_4.extend(world.items(&argv).await?);
all_4 })]).with("close_fds", Val::Bool(true)).with("stdin", world.look_up("subprocess:DEVNULL").await?).with("stdout", world.look_up("subprocess:DEVNULL").await?).with("stderr", world.look_up("subprocess:DEVNULL").await?)).await?;
let mut code_ = Val::None;
let mut done_5 = block(async {
code_ = world.call(&intermediate, "wait", Args::default().with("timeout", world.look_up("hermes_constants_scratch_detach:_INTERMEDIATE_WAIT_SECONDS").await?)).await?;
Ok(Flow::Next)
}).await;
if let Err(error_6) = &done_5 {
let error_6 = error_6.clone();
if takes(world, &error_6, &world.look_up("subprocess:TimeoutExpired").await?).await? {
done_5 = block(async {
if !reap.is_none() {
world.call(&reap, "__call__", Args::new([intermediate.clone()])).await?;
}
return Ok(Flow::Return(Val::None));
}).await;
}
}
match done_5? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
if world.is_true(&code_).await? {
world.call(&world.look_up("hermes_constants_scratch_detach:logger").await?, "debug", Args::new([text("scratch prune: the pass for %s was not started (the intermediate exited %s)"), scratch.clone(), code_.clone()])).await?;
}
}
else {
let proc = world.call(&popen_detached, "__call__", Args::new([argv.clone()]).with("close_fds", Val::Bool(true)).with("stdin", world.look_up("subprocess:DEVNULL").await?).with("stdout", world.look_up("subprocess:DEVNULL").await?).with("stderr", world.look_up("subprocess:DEVNULL").await?)).await?;
if !reap.is_none() {
world.call(&reap, "__call__", Args::new([proc.clone()])).await?;
}
}
Ok(Flow::Next)
}).await;
        if let Err(error_7) = &done_3 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:RuntimeError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_7.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_constants_scratch_detach:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("scratch prune: could not start the detached pass for %s: %s"),
                                scratch.clone(),
                                exc.clone(),
                            ]),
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
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_constants_scratch_detach:_encode_lineage`
fn encode_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chain = locals.take("chain");
        Ok(if chain.is_none() {
            text("-")
        } else {
            world
                .call(
                    &text(","),
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &chain).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let [part_4, part_5] = unpack(world, &thing_3).await?;
                            let pid = part_4;
                            let started = part_5;
                            all_1.push({
                                let mut shown_6 = String::new();
                                shown_6 += &shown(world, &pid, ' ', "").await?;
                                shown_6.push_str(":");
                                shown_6 += &shown(world, &started, 'r', "").await?;
                                Val::from(shown_6)
                            });
                        }
                        all_1
                    })]),
                )
                .await?
        })
    })
}

/// `hermes_constants_scratch_detach:run`
fn run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scratch = locals.take("scratch");
        let lineage = locals.take("lineage");
        let mut done_1 = block(async {
            let prune_scratch_dir = world.look_up("hermes_constants:prune_scratch_dir").await?;
            let new_10 = if equal(world, &lineage, &text("-")).await? {
                Val::None
            } else {
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(
                            world,
                            &world
                                .iterator(&list({
                                    let mut all_5 = Vec::new();
                                    let mut each_6 = Each::of(
                                        world,
                                        &world
                                            .call(&lineage, "split", Args::new([text(",")]))
                                            .await?,
                                    )
                                    .await?;
                                    while let Some(thing_7) = each_6.next(world).await? {
                                        let item_ = thing_7;
                                        all_5.push(
                                            world
                                                .call(&item_, "split", Args::new([text(":")]))
                                                .await?,
                                        );
                                    }
                                    all_5
                                }))
                                .await?,
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let [part_8, part_9] = unpack(world, &thing_4).await?;
                            let pid = part_8;
                            let started = part_9;
                            all_2.push(Val::tuple([
                                call(world, "builtins:int", Args::new([pid.clone()])).await?,
                                call(world, "builtins:float", Args::new([started.clone()])).await?,
                            ]));
                        }
                        all_2
                    })]),
                )
                .await?
            };
            world
                .set(
                    &world
                        .look_up("hermes_constants_scratch_detach:rules")
                        .await?,
                    "_launcher_lineage",
                    new_10,
                )
                .await?;
            world
                .call(
                    &prune_scratch_dir,
                    "__call__",
                    Args::new([call(
                        world,
                        "hermes_constants_scratch_detach:Path",
                        Args::new([scratch.clone()]),
                    )
                    .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_1 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_11.clone());
                done_1 = block(async {
                    let audit = world
                        .call(
                            &world
                                .look_up("hermes_constants_scratch_detach:rules")
                                .await?,
                            "_open_prune_log",
                            Args::new([op(
                                world,
                                Op::Div,
                                &op(
                                    world,
                                    Op::Div,
                                    &world
                                        .get(
                                            &call(
                                                world,
                                                "hermes_constants_scratch_detach:Path",
                                                Args::new([scratch.clone()]),
                                            )
                                            .await?,
                                            "parent.parent",
                                        )
                                        .await?,
                                    &text("logs"),
                                )
                                .await?,
                                &text("scratch-prune.log"),
                            )
                            .await?]),
                        )
                        .await?;
                    world
                        .call(
                            &audit,
                            "info",
                            Args::new([
                                text("scratch prune: detached pass failed (%s: %r)"),
                                world
                                    .get(
                                        &call(world, "builtins:type", Args::new([exc.clone()]))
                                            .await?,
                                        "__name__",
                                    )
                                    .await?,
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            ]),
                        )
                        .await?;
                    if !is_same(
                        &audit,
                        &world
                            .get(
                                &world
                                    .look_up("hermes_constants_scratch_detach:rules")
                                    .await?,
                                "logger",
                            )
                            .await?,
                    ) {
                        let mut each_12 =
                            Each::of(world, &world.get(&audit, "handlers").await?).await?;
                        while let Some(thing_13) = each_12.next(world).await? {
                            let handler = thing_13;
                            world.call(&handler, "close", Args::default()).await?;
                        }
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
    code!("hermes_constants_scratch_detach:spawn_prune", spawn_prune),
    code!(
        "hermes_constants_scratch_detach:_encode_lineage",
        encode_lineage
    ),
    code!("hermes_constants_scratch_detach:run", run),
];
