//! `hermes_platform.host.runtime` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_platform.host.runtime:is_termux`
fn is_termux(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prefix = call(world, "os:getenv", Args::new([text("PREFIX"), text("")])).await?;
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_1 = call(world, "os:getenv", Args::new([text("TERMUX_VERSION")])).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Bool(contains(world, &prefix, &text("com.termux/files/usr")).await?)
                }
            }]),
        )
        .await
    })
}

/// `hermes_platform.host.runtime:_read_proc`
fn read_proc(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([path.clone(), text("r")]).with("encoding", text("utf-8")),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let f = entered_4;
                return Ok(Flow::Return(world.call(&f, "read", Args::default()).await?));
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
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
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

/// `hermes_platform.host.runtime:_proc_file_has_marker`
fn proc_file_has_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let markers = locals.take("markers");
        let content = call(
            world,
            "hermes_platform.host.runtime:_read_proc",
            Args::new([path.clone()]),
        )
        .await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &markers).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let marker = thing_4;
                if (contains(world, &content, &marker).await?) {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `hermes_platform.host.runtime:is_container_in`
fn is_container_in(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let environ = locals.take("environ");
        call(
            world,
            "hermes_platform.host.runtime:_detect_container",
            Args::new([environ.clone()]),
        )
        .await
    })
}

/// `hermes_platform.host.runtime:_detect_container`
fn detect_container(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let environ = locals.take("environ");
        Ok({
            let first_1 = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(
                        &if environ.is_none() {
                            world.look_up("os:environ").await?
                        } else {
                            environ.clone()
                        },
                        "get",
                        Args::new([text("KUBERNETES_SERVICE_HOST")]),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_platform.host.runtime:_container_files_present",
                    Args::default(),
                )
                .await?
            }
        })
    })
}

/// `hermes_platform.host.runtime:_container_files_present`
fn container_files_present(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(&call(world, "posixpath:exists", Args::new([text("/.dockerenv")])).await?)
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "posixpath:exists",
                        Args::new([text("/run/.containerenv")]),
                    )
                    .await?,
                )
                .await?
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_platform.host.runtime:_proc_file_has_marker",
                        Args::new([
                            text("/proc/1/cgroup"),
                            Val::tuple([
                                text("docker"),
                                text("podman"),
                                text("/lxc/"),
                                text("kubepods"),
                                text("containerd"),
                                text("crio"),
                            ]),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "hermes_platform.host.runtime:_root_mount_has_marker",
            Args::new([
                text("/proc/self/mountinfo"),
                Val::tuple([text("kubepods"), text("containerd"), text("crio")]),
            ]),
        )
        .await
    })
}

/// `hermes_platform.host.runtime:_root_mount_has_marker`
fn root_mount_has_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let markers = locals.take("markers");
        let mut f = Val::None;
        let root_lines = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "hermes_platform.host.runtime:_read_proc",
                            Args::new([path.clone()]),
                        )
                        .await?,
                        "splitlines",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let line = thing_3;
                if !((ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([{
                            f = world.call(&line, "split", Args::default()).await?;
                            f.clone()
                        }]),
                    )
                    .await?,
                    &Val::Int(5),
                    std::cmp::Ordering::is_ge,
                )
                .await?)
                    && (equal(world, &item(world, &f, &Val::Int(4)).await?, &text("/")).await?))
                {
                    continue;
                }
                all_1.push(line.clone());
            }
            all_1
        });
        Ok(Val::Bool({
            let mut found_4 = false;
            let mut each_6 = Each::of(world, &root_lines).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let line = thing_7;
                let mut each_8 = Each::of(world, &markers).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let marker = thing_9;
                    if (contains(world, &line, &marker).await?) {
                        found_4 = true;
                        break 'search_5;
                    }
                }
            }
            found_4
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_platform.host.runtime:is_termux", is_termux),
    code!("hermes_platform.host.runtime:_read_proc", read_proc),
    code!(
        "hermes_platform.host.runtime:_proc_file_has_marker",
        proc_file_has_marker
    ),
    code!(
        "hermes_platform.host.runtime:is_container_in",
        is_container_in
    ),
    code!(
        "hermes_platform.host.runtime:_detect_container",
        detect_container
    ),
    code!(
        "hermes_platform.host.runtime:_container_files_present",
        container_files_present
    ),
    code!(
        "hermes_platform.host.runtime:_root_mount_has_marker",
        root_mount_has_marker
    ),
];
