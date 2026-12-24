//! `persistence.sqlite._state.lockowners` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._state.lockowners:_describe_range`
fn describe_range(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sidecar = locals.take("sidecar");
        let start = locals.take("start");
        let end = locals.take("end");
        if equal(world, &sidecar, &text("-shm")).await? {
            if (contains(
                world,
                &world
                    .look_up("persistence.sqlite._state.lockowners:_SHM_LOCK_NAMES")
                    .await?,
                &start,
            )
            .await?)
                && (equal(world, &end, &start).await?)
            {
                return item(
                    world,
                    &world
                        .look_up("persistence.sqlite._state.lockowners:_SHM_LOCK_NAMES")
                        .await?,
                    &start,
                )
                .await;
            }
            if ('compare: {
                let side_4 = Val::Int(123);
                let side_2 = start.clone();
                if !(ordered(world, &side_4, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_3 = Val::Int(127);
                if !(ordered(world, &side_2, &side_3, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) && (equal(world, &end, &start).await?)
            {
                return Ok({
                    let mut shown_1 = String::new();
                    shown_1.push_str("WAL read slot ");
                    shown_1 += &shown(
                        world,
                        &op(world, Op::Sub, &start, &Val::Int(123)).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                });
            }
            return Ok({
                let mut shown_5 = String::new();
                shown_5.push_str("shm bytes ");
                shown_5 += &shown(world, &start, ' ', "").await?;
                shown_5.push_str("-");
                shown_5 += &shown(world, &end, ' ', "").await?;
                Val::from(shown_5)
            });
        }
        if (equal(world, &start, &end).await?)
            && (contains(
                world,
                &world
                    .look_up("persistence.sqlite._state.lockowners:_MAIN_LOCK_NAMES")
                    .await?,
                &start,
            )
            .await?)
        {
            return item(
                world,
                &world
                    .look_up("persistence.sqlite._state.lockowners:_MAIN_LOCK_NAMES")
                    .await?,
                &start,
            )
            .await;
        }
        if equal(
            world,
            &start,
            &op(
                world,
                Op::Add,
                &world
                    .look_up("persistence.sqlite._state.lockowners:_PENDING_BYTE")
                    .await?,
                &Val::Int(2),
            )
            .await?,
        )
        .await?
        {
            return Ok(text("SHARED range"));
        }
        Ok({
            let mut shown_6 = String::new();
            shown_6.push_str("db bytes ");
            shown_6 += &shown(world, &start, ' ', "").await?;
            shown_6.push_str("-");
            shown_6 += &shown(world, &end, ' ', "").await?;
            Val::from(shown_6)
        })
    })
}

/// `persistence.sqlite._state.lockowners:parse_proc_locks`
fn parse_proc_locks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let inodes = locals.take("inodes");
        let found = list(vec![]);
        let mut major_s = Val::None;
        let mut minor_s = Val::None;
        let mut ino_s = Val::None;
        let mut dev = Val::None;
        let mut key = Val::None;
        let mut pid = Val::None;
        let mut start = Val::None;
        let mut end = Val::None;
        let mut each_1 = Each::of(
            world,
            &world.call(&text_, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            let fields = world.call(&line, "split", Args::default()).await?;
            if (ordered(
                world,
                &call(world, "builtins:len", Args::new([fields.clone()])).await?,
                &Val::Int(8),
                std::cmp::Ordering::is_lt,
            )
            .await?)
                || (equal(
                    world,
                    &item(world, &fields, &Val::Int(1)).await?,
                    &text("->"),
                )
                .await?)
            {
                continue;
            }
            let [
                part_3,
                part_4,
                part_5,
                part_6,
                part_7,
                part_8,
                part_9,
                part_10,
            ] = unpack(
                world,
                &item(
                    world,
                    &fields,
                    &slice(world, Val::None, Val::Int(8), Val::None).await?,
                )
                .await?,
            )
            .await?;
            let _unused = part_3;
            let _kind = part_4;
            let _cls = part_5;
            let access = part_6;
            let pid_s = part_7;
            let ident = part_8;
            let start_s = part_9;
            let end_s = part_10;
            if !equal(world, &access, &text("WRITE")).await? {
                continue;
            }
            let mut done_11 = block(async {
                let [part_12, part_13, part_14] = unpack(
                    world,
                    &world.call(&ident, "split", Args::new([text(":")])).await?,
                )
                .await?;
                major_s = part_12;
                minor_s = part_13;
                ino_s = part_14;
                dev = call(
                    world,
                    "os:makedev",
                    Args::new([
                        call(
                            world,
                            "builtins:int",
                            Args::new([major_s.clone(), Val::Int(16)]),
                        )
                        .await?,
                        call(
                            world,
                            "builtins:int",
                            Args::new([minor_s.clone(), Val::Int(16)]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                key = Val::tuple([
                    dev.clone(),
                    call(world, "builtins:int", Args::new([ino_s.clone()])).await?,
                ]);
                pid = call(world, "builtins:int", Args::new([pid_s.clone()])).await?;
                start = call(world, "builtins:int", Args::new([start_s.clone()])).await?;
                end = if equal(world, &end_s, &text("EOF")).await? {
                    start.clone()
                } else {
                    call(world, "builtins:int", Args::new([end_s.clone()])).await?
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_15) = &done_11 {
                let error_15 = error_15.clone();
                if takes(world, &error_15, &world.name("builtins:ValueError")?).await? {
                    done_11 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_11? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            let sidecar = world.call(&inodes, "get", Args::new([key.clone()])).await?;
            if sidecar.is_none() {
                continue;
            }
            world
                .call(
                    &found,
                    "append",
                    Args::new([Val::tuple([
                        pid.clone(),
                        call(
                            world,
                            "persistence.sqlite._state.lockowners:_describe_range",
                            Args::new([sidecar.clone(), start.clone(), end.clone()]),
                        )
                        .await?,
                        sidecar.clone(),
                    ])]),
                )
                .await?;
        }
        Ok(found.clone())
    })
}

/// `persistence.sqlite._state.lockowners:state_db_write_lock_holders`
fn state_db_write_lock_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        if !(world
            .is_true(&call(world, "sys:platform.startswith", Args::new([text("linux")])).await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let base = call(
            world,
            "posixpath:realpath",
            Args::new([call(world, "os:fspath", Args::new([db_path.clone()])).await?]),
        )
        .await?;
        let inodes = NewDict::default().done();
        let mut sidecar = Val::None;
        let mut st = Val::None;
        let mut each_1 =
            Each::of(world, &Val::tuple([text(""), text("-wal"), text("-shm")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            sidecar = thing_2;
            let mut done_3 = block(async {
                st = call(
                    world,
                    "os:stat",
                    Args::new([op(world, Op::Add, &base, &sidecar).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            let new_5 = sidecar.clone();
            put_item(
                world,
                &inodes,
                &Val::tuple([
                    world.get(&st, "st_dev").await?,
                    world.get(&st, "st_ino").await?,
                ]),
                new_5,
            )
            .await?;
        }
        let held = list(vec![]);
        let mut handle = Val::None;
        let mut text_ = Val::None;
        let mut each_6 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(3)])).await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let _unused = thing_7;
            let mut done_8 = block(async {
                let scope_9 = call(
                    world,
                    "builtins:open",
                    Args::new([text("/proc/locks")])
                        .with("encoding", text("ascii"))
                        .with("errors", text("replace")),
                )
                .await?;
                let entered_11 = enter(world, &scope_9).await?;
                let done_10 = block(async {
                    handle = entered_11;
                    text_ = world.call(&handle, "read", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_9, done_10).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_12) = &done_8 {
                let error_12 = error_12.clone();
                if takes(world, &error_12, &world.name("builtins:OSError")?).await? {
                    done_8 = block(async {
                        return Ok(Flow::Return(list(vec![])));
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            world
                .call(
                    &held,
                    "extend",
                    Args::new([list({
                        let mut all_13 = Vec::new();
                        let mut each_14 = Each::of(
                            world,
                            &call(
                                world,
                                "persistence.sqlite._state.lockowners:parse_proc_locks",
                                Args::new([text_.clone(), inodes.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_15) = each_14.next(world).await? {
                            let entry = thing_15;
                            if !(!contains(world, &held, &entry).await?) {
                                continue;
                            }
                            all_13.push(entry.clone());
                        }
                        all_13
                    })]),
                )
                .await?;
        }
        let describe_holder_pid = world
            .look_up("persistence.sqlite._state.holders:describe_holder_pid")
            .await?;
        let lines = list(vec![]);
        let mut each_16 = Each::of(world, &held).await?;
        while let Some(thing_17) = each_16.next(world).await? {
            let [part_18, part_19, part_20] = unpack(world, &thing_17).await?;
            let pid = part_18;
            let kind = part_19;
            sidecar = part_20;
            let who = if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                world
                    .call(&describe_holder_pid, "__call__", Args::new([pid.clone()]))
                    .await?
            } else {
                text("OFD lock, owner pid not exported by the kernel")
            };
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_21 = String::new();
                        shown_21 += &shown(world, &who, ' ', "").await?;
                        shown_21.push_str(" holds ");
                        shown_21 += &shown(world, &kind, ' ', "").await?;
                        shown_21.push_str(" lock on ");
                        shown_21 += &shown(
                            world,
                            &world
                                .get(
                                    &call(
                                        world,
                                        "persistence.sqlite._state.lockowners:Path",
                                        Args::new([op(world, Op::Add, &base, &sidecar).await?]),
                                    )
                                    .await?,
                                    "name",
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_21)
                    }]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

/// `persistence.sqlite._state.lockowners:log_write_lock_holders`
fn log_write_lock_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let patience_s = locals.take("patience_s");
        let holders = call(
            world,
            "persistence.sqlite._state.lockowners:state_db_write_lock_holders",
            Args::new([db_path.clone()]),
        )
        .await?;
        let mut detail = Val::None;
        if world.is_true(&holders).await? {
            detail = world
                .call(&text(" | "), "join", Args::new([holders.clone()]))
                .await?;
        } else {
            detail = text(
                "no write-class lock held at the deadline (the holder released just before it)",
            );
        }
        world
            .call(
                &world
                    .look_up("persistence.sqlite._state.lockowners:logger")
                    .await?,
                "warning",
                Args::new([
                    text("state.db write lock unavailable for %.0fs (%s): %s"),
                    patience_s.clone(),
                    world
                        .get(
                            &call(
                                world,
                                "persistence.sqlite._state.lockowners:Path",
                                Args::new([db_path.clone()]),
                            )
                            .await?,
                            "name",
                        )
                        .await?,
                    detail.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite._state.lockowners:_describe_range",
        describe_range
    ),
    code!(
        "persistence.sqlite._state.lockowners:parse_proc_locks",
        parse_proc_locks
    ),
    code!(
        "persistence.sqlite._state.lockowners:state_db_write_lock_holders",
        state_db_write_lock_holders
    ),
    code!(
        "persistence.sqlite._state.lockowners:log_write_lock_holders",
        log_write_lock_holders
    ),
];
