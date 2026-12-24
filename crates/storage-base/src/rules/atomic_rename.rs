//! `utils.atomic_rename` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `utils.atomic_rename:rename_noreplace`
fn rename_noreplace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let src = locals.take("src");
        let dst = locals.take("dst");
        let src_b = call(world, "os:fsencode", Args::new([src.clone()])).await?;
        let dst_b = call(world, "os:fsencode", Args::new([dst.clone()])).await?;
        let mut rc = Val::None;
        if world
            .is_true(&call(world, "sys:platform.startswith", Args::new([text("linux")])).await?)
            .await?
        {
            let libc = call(
                world,
                "ctypes:CDLL",
                Args::new([Val::None]).with("use_errno", Val::Bool(true)),
            )
            .await?;
            let fn_ = call(
                world,
                "builtins:getattr",
                Args::new([libc.clone(), text("renameat2"), Val::None]),
            )
            .await?;
            if !fn_.is_none() {
                world
                    .set(
                        &fn_,
                        "argtypes",
                        list(vec![
                            world.look_up("ctypes:c_int").await?,
                            world.look_up("ctypes:c_char_p").await?,
                            world.look_up("ctypes:c_int").await?,
                            world.look_up("ctypes:c_char_p").await?,
                            world.look_up("ctypes:c_uint").await?,
                        ]),
                    )
                    .await?;
                world
                    .set(&fn_, "restype", world.look_up("ctypes:c_int").await?)
                    .await?;
                call(world, "ctypes:set_errno", Args::new([Val::Int(0)])).await?;
                rc = world
                    .call(
                        &fn_,
                        "__call__",
                        Args::new([
                            Val::Int(-100),
                            src_b.clone(),
                            Val::Int(-100),
                            dst_b.clone(),
                            Val::Int(1),
                        ]),
                    )
                    .await?;
            } else {
                let syscall = call(
                    world,
                    "builtins:getattr",
                    Args::new([libc.clone(), text("syscall"), Val::None]),
                )
                .await?;
                let mut arch =
                    call(world, "utils.atomic_rename:machine_name", Args::default()).await?;
                if (contains(world, &Val::tuple([text("x86_64"), text("amd64")]), &arch).await?)
                    && (ordered(
                        world,
                        &world.look_up("sys:maxsize").await?,
                        &op(world, Op::Pow, &Val::Int(2), &Val::Int(32)).await?,
                        std::cmp::Ordering::is_le,
                    )
                    .await?)
                {
                    arch = text("i386");
                }
                let sys_nr = world
                    .call(
                        &world
                            .look_up("utils.atomic_rename:_LINUX_SYS_RENAMEAT2")
                            .await?,
                        "get",
                        Args::new([arch.clone()]),
                    )
                    .await?;
                if syscall.is_none() || sys_nr.is_none() {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:OSError",
                            Args::new([
                                world.look_up("errno:ENOSYS").await?,
                                call(
                                    world,
                                    "os:strerror",
                                    Args::new([world.look_up("errno:ENOSYS").await?]),
                                )
                                .await?,
                                src.clone(),
                                Val::None,
                                dst.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
                world
                    .set(
                        &syscall,
                        "argtypes",
                        list(vec![
                            world.look_up("ctypes:c_long").await?,
                            world.look_up("ctypes:c_int").await?,
                            world.look_up("ctypes:c_char_p").await?,
                            world.look_up("ctypes:c_int").await?,
                            world.look_up("ctypes:c_char_p").await?,
                            world.look_up("ctypes:c_uint").await?,
                        ]),
                    )
                    .await?;
                world
                    .set(&syscall, "restype", world.look_up("ctypes:c_long").await?)
                    .await?;
                call(world, "ctypes:set_errno", Args::new([Val::Int(0)])).await?;
                rc = world
                    .call(
                        &syscall,
                        "__call__",
                        Args::new([
                            sys_nr.clone(),
                            Val::Int(-100),
                            src_b.clone(),
                            Val::Int(-100),
                            dst_b.clone(),
                            Val::Int(1),
                        ]),
                    )
                    .await?;
            }
        } else if equal(
            world,
            &world.look_up("sys:platform").await?,
            &text("darwin"),
        )
        .await?
        {
            let libc = call(
                world,
                "ctypes:CDLL",
                Args::new([Val::None]).with("use_errno", Val::Bool(true)),
            )
            .await?;
            let fn_ = call(
                world,
                "builtins:getattr",
                Args::new([libc.clone(), text("renamex_np"), Val::None]),
            )
            .await?;
            if fn_.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:OSError",
                        Args::new([
                            world.look_up("errno:ENOSYS").await?,
                            call(
                                world,
                                "os:strerror",
                                Args::new([world.look_up("errno:ENOSYS").await?]),
                            )
                            .await?,
                            src.clone(),
                            Val::None,
                            dst.clone(),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .set(
                    &fn_,
                    "argtypes",
                    list(vec![
                        world.look_up("ctypes:c_char_p").await?,
                        world.look_up("ctypes:c_char_p").await?,
                        world.look_up("ctypes:c_uint").await?,
                    ]),
                )
                .await?;
            world
                .set(&fn_, "restype", world.look_up("ctypes:c_int").await?)
                .await?;
            call(world, "ctypes:set_errno", Args::new([Val::Int(0)])).await?;
            rc = world
                .call(
                    &fn_,
                    "__call__",
                    Args::new([src_b.clone(), dst_b.clone(), Val::Int(4)]),
                )
                .await?;
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:OSError",
                    Args::new([
                        world.look_up("errno:ENOSYS").await?,
                        call(
                            world,
                            "os:strerror",
                            Args::new([world.look_up("errno:ENOSYS").await?]),
                        )
                        .await?,
                        src.clone(),
                        Val::None,
                        dst.clone(),
                    ]),
                )
                .await?,
            )
            .await);
        }
        if equal(world, &rc, &Val::Int(0)).await? {
            return Ok(Val::Bool(true));
        }
        let err = call(world, "ctypes:get_errno", Args::default()).await?;
        if equal(world, &err, &world.look_up("errno:EEXIST").await?).await? {
            return Ok(Val::Bool(false));
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:OSError",
                Args::new([
                    err.clone(),
                    call(world, "os:strerror", Args::new([err.clone()])).await?,
                    src.clone(),
                    Val::None,
                    dst.clone(),
                ]),
            )
            .await?,
        )
        .await);
    })
}

/// `utils.atomic_rename:publish_file_exclusive`
fn publish_file_exclusive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tmp_path = locals.take("tmp_path");
        let dest = locals.take("dest");
        let mut done_1 = block(async {
            if world
                .is_true(&world.look_up("utils.atomic_rename:_IS_WINDOWS").await?)
                .await?
            {
                call(
                    world,
                    "os:rename",
                    Args::new([tmp_path.clone(), dest.clone()]),
                )
                .await?;
                return Ok(Flow::Return(Val::Bool(true)));
            }
            let mut done_2 = block(async {
                call(
                    world,
                    "os:link",
                    Args::new([tmp_path.clone(), dest.clone()]),
                )
                .await?;
                return Ok(Flow::Return(Val::Bool(true)));
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                    let exc = Val::from(error_3.clone());
                    done_2 = block(async {
                        if !contains(
                            world,
                            &world
                                .look_up("utils.atomic_rename:_HARDLINK_UNSUPPORTED_ERRNOS")
                                .await?,
                            &world.get(&exc, "errno").await?,
                        )
                        .await?
                        {
                            return Err(error_3.clone());
                        }
                        return Ok(Flow::Return(
                            call(
                                world,
                                "utils.atomic_rename:rename_noreplace",
                                Args::new([tmp_path.clone(), dest.clone()]),
                            )
                            .await?,
                        ));
                    })
                    .await;
                }
            }
            match done_2? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:FileExistsError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("utils.atomic_rename:rename_noreplace", rename_noreplace),
    code!(
        "utils.atomic_rename:publish_file_exclusive",
        publish_file_exclusive
    ),
];
