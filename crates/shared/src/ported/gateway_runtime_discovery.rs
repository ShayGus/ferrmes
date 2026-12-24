//! `hermes_cli.gateway_runtime_discovery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_runtime_discovery:DiscoveryError.__init__`
fn discovery_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reason = locals.take("reason");
        let detail = locals.take("detail");
        let fix = locals.take("fix");
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([reason.clone(), detail.clone(), fix.clone()]),
        )
        .await?;
        world.set(&this, "reason", part_1).await?;
        world.set(&this, "cause", part_2).await?;
        world.set(&this, "fix", part_3).await?;
        world
            .set(
                &this,
                "detail",
                if world.is_true(&detail).await? && world.is_true(&fix).await? {
                    {
                        let mut shown_4 = String::new();
                        shown_4 += &shown(world, &detail, ' ', "").await?;
                        shown_4.push_str("; ");
                        shown_4 += &shown(world, &fix, ' ', "").await?;
                        Val::from(shown_4)
                    }
                } else {
                    detail.clone()
                },
            )
            .await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.gateway_runtime_discovery:DiscoveryError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([
                    if world.is_true(&world.get(&this, "detail").await?).await? {
                        {
                            let mut shown_5 = String::new();
                            shown_5 += &shown(world, &reason, ' ', "").await?;
                            shown_5.push_str(": ");
                            shown_5 +=
                                &shown(world, &world.get(&this, "detail").await?, ' ', "").await?;
                            Val::from(shown_5)
                        }
                    } else {
                        reason.clone()
                    },
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime_discovery:DiscoveryError.bounded_detail`
fn discovery_error_bounded_detail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let limit = locals.take("limit");
        if (world.get(&this, "detail").await?.is_none())
            || (ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "detail").await?]),
                )
                .await?,
                &limit,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return world.get(&this, "detail").await;
        }
        let notice = if world.is_true(&world.get(&this, "fix").await?).await? {
            text("; repair command omitted (path too long to print)")
        } else {
            text("")
        };
        let [part_2, part_3, part_4] = unpack(
            world,
            &Val::tuple([
                op(
                    world,
                    Op::Sub,
                    &limit,
                    &call(world, "builtins:len", Args::new([notice.clone()])).await?,
                )
                .await?,
                text("… [truncated]"),
                {
                    let first_1 = world.get(&this, "cause").await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
            ]),
        )
        .await?;
        let room = part_2;
        let marker = part_3;
        let mut cause = part_4;
        cause = if ordered(
            world,
            &call(world, "builtins:len", Args::new([cause.clone()])).await?,
            &room,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            cause.clone()
        } else {
            op(
                world,
                Op::Add,
                &item(
                    world,
                    &cause,
                    &slice(
                        world,
                        Val::None,
                        op(
                            world,
                            Op::Sub,
                            &room,
                            &call(world, "builtins:len", Args::new([marker.clone()])).await?,
                        )
                        .await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
                &marker,
            )
            .await?
        };
        op(world, Op::Add, &cause, &notice).await
    })
}

/// `hermes_cli.gateway_runtime_discovery:_may_have_access_acl`
fn may_have_access_acl(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.look_up("os").await?, text("listxattr")]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                contains(
                    world,
                    &call(
                        world,
                        "os:listxattr",
                        Args::new([path.clone()]).with("follow_symlinks", Val::Bool(false)),
                    )
                    .await?,
                    &text("system.posix_acl_access"),
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if contains(
                        world,
                        &set(
                            world,
                            vec![
                                world.look_up("errno:ENOTSUP").await?,
                                world.look_up("errno:EOPNOTSUPP").await?,
                            ],
                        )
                        .await?,
                        &world.get(&exc, "errno").await?,
                    )
                    .await?
                    {
                        return Ok(Flow::Return(Val::Bool(false)));
                    }
                    return Ok(Flow::Return(Val::Bool(true)));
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

/// `hermes_cli.gateway_runtime_discovery:home_mode_unsafe`
fn home_mode_unsafe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let node = locals.take("node");
        let path = locals.take("path");
        let mode = call(
            world,
            "stat:S_IMODE",
            Args::new([world.get(&node, "st_mode").await?]),
        )
        .await?;
        if world
            .is_true(&op(world, Op::And, &mode, &Val::Int(2)).await?)
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if !(world
            .is_true(&op(world, Op::And, &mode, &Val::Int(16)).await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.gateway_runtime_discovery:_may_have_access_acl",
                    Args::new([path.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let mut user = Val::None;
        let mut group = Val::None;
        let mut primary_members = Val::None;
        let mut done_1 = block(async {
            let grp = world.look_up("grp").await?;
            let pwd = world.look_up("pwd").await?;
            let [part_2, part_3] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(
                            &pwd,
                            "getpwuid",
                            Args::new([world.get(&node, "st_uid").await?]),
                        )
                        .await?,
                    world
                        .call(
                            &grp,
                            "getgrgid",
                            Args::new([world.get(&node, "st_gid").await?]),
                        )
                        .await?,
                ]),
            )
            .await?;
            user = part_2;
            group = part_3;
            primary_members = set(world, {
                let mut all_4 = Vec::new();
                let mut each_5 =
                    Each::of(world, &world.call(&pwd, "getpwall", Args::default()).await?).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let p = thing_6;
                    if !(equal(
                        world,
                        &world.get(&p, "pw_gid").await?,
                        &world.get(&group, "gr_gid").await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_4.push(world.get(&p, "pw_uid").await?);
                }
                all_4
            })
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &Val::tuple([
                    world.name("builtins:ImportError")?,
                    world.name("builtins:KeyError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(
            !((equal(
                world,
                &world.get(&group, "gr_gid").await?,
                &world.get(&user, "pw_gid").await?,
            )
            .await?)
                && (equal(
                    world,
                    &world.get(&group, "gr_name").await?,
                    &world.get(&user, "pw_name").await?,
                )
                .await?)
                && (ordered(
                    world,
                    &call(
                        world,
                        "builtins:set",
                        Args::new([world.get(&group, "gr_mem").await?]),
                    )
                    .await?,
                    &set(world, vec![world.get(&user, "pw_name").await?]).await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
                && (ordered(
                    world,
                    &primary_members,
                    &set(world, vec![world.get(&node, "st_uid").await?]).await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)),
        ))
    })
}

/// `hermes_cli.gateway_runtime_discovery:_private_node`
fn private_node(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let kind = locals.take("kind");
        let home = locals.take("home");
        let node = world.call(&path, "lstat", Args::default()).await?;
        let predicates = {
            let new_1 = NewDict::default();
            new_1.put(text("socket"), world.look_up("stat:S_ISSOCK").await?);
            new_1.put(text("file"), world.look_up("stat:S_ISREG").await?);
            new_1.put(text("directory"), world.look_up("stat:S_ISDIR").await?);
            new_1.done()
        };
        if !(world
            .is_true(
                &world
                    .call(
                        &item(world, &predicates, &kind).await?,
                        "__call__",
                        Args::new([world.get(&node, "st_mode").await?]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_discovery:DiscoveryError",
                    Args::new([text("unsafe_control_path"), {
                        let mut shown_2 = String::new();
                        shown_2 += &shown(world, &path, ' ', "").await?;
                        shown_2.push_str(" is ");
                        shown_2 += &shown(
                            world,
                            &call(
                                world,
                                "stat:filemode",
                                Args::new([world.get(&node, "st_mode").await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str(", expected ");
                        shown_2 += &shown(world, &kind, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let expected_uid = call(world, "os:getuid", Args::default()).await?;
        if !equal(world, &world.get(&node, "st_uid").await?, &expected_uid).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_discovery:DiscoveryError",
                    Args::new([text("unsafe_control_path"), {
                        let mut shown_3 = String::new();
                        shown_3 += &shown(world, &path, ' ', "").await?;
                        shown_3.push_str(" is owned by uid ");
                        shown_3 +=
                            &shown(world, &world.get(&node, "st_uid").await?, ' ', "").await?;
                        shown_3.push_str(", expected uid ");
                        shown_3 += &shown(world, &expected_uid, ' ', "").await?;
                        shown_3.push_str(" (gateway user); chown it to the gateway user");
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mode = call(
            world,
            "stat:S_IMODE",
            Args::new([world.get(&node, "st_mode").await?]),
        )
        .await?;
        if world.is_true(&home).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_discovery:home_mode_unsafe",
                        Args::new([node.clone(), path.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_discovery:DiscoveryError",
                    Args::new([
                        text("unsafe_control_permissions"),
                        {
                            let mut shown_4 = String::new();
                            shown_4 += &shown(world, &path, ' ', "").await?;
                            shown_4.push_str(" has mode ");
                            shown_4 += &shown(world, &mode, ' ', "04o").await?;
                            shown_4.push_str(", writable by another user");
                            Val::from(shown_4)
                        },
                        {
                            let mut shown_5 = String::new();
                            shown_5.push_str("chmod go-w ");
                            shown_5 += &shown(
                                world,
                                &call(
                                    world,
                                    "shlex:quote",
                                    Args::new([call(
                                        world,
                                        "builtins:str",
                                        Args::new([path.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_5)
                        },
                    ]),
                )
                .await?,
            )
            .await);
        }
        if !world.is_true(&home).await?
            && world
                .is_true(&op(world, Op::And, &mode, &Val::Int(63)).await?)
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_discovery:_open_mode",
                    Args::new([
                        path.clone(),
                        mode.clone(),
                        if equal(world, &kind, &text("directory")).await? {
                            Val::Int(448)
                        } else {
                            Val::Int(384)
                        },
                    ]),
                )
                .await?,
            )
            .await);
        }
        Ok(node.clone())
    })
}

/// `hermes_cli.gateway_runtime_discovery:_open_mode`
fn open_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mode = locals.take("mode");
        let expected = locals.take("expected");
        call(
            world,
            "hermes_cli.gateway_runtime_discovery:DiscoveryError",
            Args::new([
                text("unsafe_control_permissions"),
                {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &path, ' ', "").await?;
                    shown_1.push_str(" has mode ");
                    shown_1 += &shown(world, &mode, ' ', "04o").await?;
                    shown_1.push_str(", expected ");
                    shown_1 += &shown(world, &expected, ' ', "04o").await?;
                    Val::from(shown_1)
                },
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("chmod ");
                    shown_2 += &shown(world, &expected, ' ', "o").await?;
                    shown_2.push_str(" ");
                    shown_2 += &shown(
                        world,
                        &call(
                            world,
                            "shlex:quote",
                            Args::new([
                                call(world, "builtins:str", Args::new([path.clone()])).await?
                            ]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_2)
                },
            ]),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime_discovery:socket_peer_uid`
fn socket_peer_uid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sock = locals.take("sock");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.look_up("socket").await?, text("SO_PEERCRED")]),
                )
                .await?,
            )
            .await?
        {
            let struct_ = world.look_up("struct").await?;
            return item(
                world,
                &world
                    .call(
                        &struct_,
                        "unpack",
                        Args::new([
                            text("3i"),
                            world
                                .call(
                                    &sock,
                                    "getsockopt",
                                    Args::new([
                                        world.look_up("socket:SOL_SOCKET").await?,
                                        world.look_up("socket:SO_PEERCRED").await?,
                                        Val::Int(12),
                                    ]),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                &Val::Int(1),
            )
            .await;
        }
        if !equal(
            world,
            &world.look_up("sys:platform").await?,
            &text("darwin"),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let ctypes = world.look_up("ctypes").await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.call(&ctypes, "c_uint", Args::default()).await?,
                world.call(&ctypes, "c_uint", Args::default()).await?,
            ]),
        )
        .await?;
        let uid = part_1;
        let gid = part_2;
        let getpeereid = world
            .get(
                &world
                    .call(
                        &ctypes,
                        "CDLL",
                        Args::new([Val::None]).with("use_errno", Val::Bool(true)),
                    )
                    .await?,
                "getpeereid",
            )
            .await?;
        world
            .set(
                &getpeereid,
                "argtypes",
                list(vec![
                    world.get(&ctypes, "c_int").await?,
                    world
                        .call(
                            &ctypes,
                            "POINTER",
                            Args::new([world.get(&ctypes, "c_uint").await?]),
                        )
                        .await?,
                    world
                        .call(
                            &ctypes,
                            "POINTER",
                            Args::new([world.get(&ctypes, "c_uint").await?]),
                        )
                        .await?,
                ]),
            )
            .await?;
        world
            .set(&getpeereid, "restype", world.get(&ctypes, "c_int").await?)
            .await?;
        if !equal(
            world,
            &world
                .call(
                    &getpeereid,
                    "__call__",
                    Args::new([
                        world.call(&sock, "fileno", Args::default()).await?,
                        world
                            .call(&ctypes, "byref", Args::new([uid.clone()]))
                            .await?,
                        world
                            .call(&ctypes, "byref", Args::new([gid.clone()]))
                            .await?,
                    ]),
                )
                .await?,
            &Val::Int(0),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:OSError",
                    Args::new([
                        world.call(&ctypes, "get_errno", Args::default()).await?,
                        text("getpeereid failed"),
                    ]),
                )
                .await?,
            )
            .await);
        }
        world.get(&uid, "value").await
    })
}

/// `hermes_cli.gateway_runtime_discovery:connect_private`
fn connect_private(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let timeout = locals.take("timeout");
        let path = call(
            world,
            "hermes_cli.gateway_runtime_discovery:resolve_private_socket_path",
            Args::new([home.clone()]),
        )
        .await?;
        let peer = call(
            world,
            "socket:socket",
            Args::new([
                world.look_up("socket:AF_UNIX").await?,
                world.look_up("socket:SOCK_STREAM").await?,
            ]),
        )
        .await?;
        let mut done_1 = block(async {
            world
                .call(&peer, "settimeout", Args::new([timeout.clone()]))
                .await?;
            world
                .call(
                    &peer,
                    "connect",
                    Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?]),
                )
                .await?;
            let uid = call(
                world,
                "hermes_cli.gateway_runtime_discovery:socket_peer_uid",
                Args::new([peer.clone()]),
            )
            .await?;
            if !uid.is_none()
                && (!equal(
                    world,
                    &uid,
                    &call(world, "os:getuid", Args::default()).await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_discovery:DiscoveryError",
                        Args::new([text("unsafe_control_peer")]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Flow::Return(peer.clone()));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    world.call(&peer, "close", Args::default()).await?;
                    return Err(error_2.clone());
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

/// `hermes_cli.gateway_runtime_discovery:resolve_private_socket_path`
fn resolve_private_socket_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        call(
            world,
            "hermes_cli.gateway_runtime_discovery:_private_node",
            Args::new([home.clone()])
                .with("kind", text("directory"))
                .with("home", Val::Bool(true)),
        )
        .await?;
        let direct = op(world, Op::Div, &home, &text("gateway.sock")).await?;
        if world
            .is_true(&call(world, "posixpath:lexists", Args::new([direct.clone()])).await?)
            .await?
        {
            let mut done_1 = block(async {
                call(
                    world,
                    "hermes_cli.gateway_runtime_discovery:_private_node",
                    Args::new([direct.clone()]).with("kind", text("socket")),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &world
                        .look_up("hermes_cli.gateway_runtime_discovery:DiscoveryError")
                        .await?,
                )
                .await?
                {
                    let exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        if !equal(
                            world,
                            &world.get(&exc, "reason").await?,
                            &text("unsafe_control_permissions"),
                        )
                        .await?
                        {
                            return Err(error_2.clone());
                        }
                        let mut done_3 = block(async {
                            return Ok(Flow::Return(
                                call(
                                    world,
                                    "hermes_cli.gateway_runtime_discovery:_pointer_socket_path",
                                    Args::new([home.clone()]),
                                )
                                .await?,
                            ));
                        })
                        .await;
                        if let Err(error_4) = &done_3 {
                            let error_4 = error_4.clone();
                            if takes(
                                world,
                                &error_4,
                                &Val::tuple([
                                    world.name("builtins:OSError")?,
                                    world.name("builtins:ValueError")?,
                                ]),
                            )
                            .await?
                            {
                                done_3 = block(async {
                                    return Err(raised_from(world, &exc, &Val::None).await);
                                })
                                .await;
                            }
                        }
                        match done_3? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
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
            return Ok(direct.clone());
        }
        call(
            world,
            "hermes_cli.gateway_runtime_discovery:_pointer_socket_path",
            Args::new([home.clone()]),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime_discovery:_pointer_socket_path`
fn pointer_socket_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let pointer = op(world, Op::Div, &home, &text("gateway.sock.path")).await?;
        let flags = op(
            world,
            Op::Or,
            &op(
                world,
                Op::Or,
                &world.look_up("os:O_RDONLY").await?,
                &world.look_up("os:O_NOFOLLOW").await?,
            )
            .await?,
            &world.look_up("os:O_NONBLOCK").await?,
        )
        .await?;
        let mut data = Val::None;
        let scope_1 = call(
            world,
            "os:fdopen",
            Args::new([
                call(
                    world,
                    "os:open",
                    Args::new([pointer.clone(), flags.clone()]),
                )
                .await?,
                text("rb"),
            ]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let stream = entered_3;
            let metadata = call(
                world,
                "os:fstat",
                Args::new([world.call(&stream, "fileno", Args::default()).await?]),
            )
            .await?;
            if !(world
                .is_true(
                    &call(
                        world,
                        "stat:S_ISREG",
                        Args::new([world.get(&metadata, "st_mode").await?]),
                    )
                    .await?,
                )
                .await?)
                || (!equal(
                    world,
                    &world.get(&metadata, "st_uid").await?,
                    &call(world, "os:getuid", Args::default()).await?,
                )
                .await?)
                || world
                    .is_true(
                        &op(
                            world,
                            Op::And,
                            &call(
                                world,
                                "stat:S_IMODE",
                                Args::new([world.get(&metadata, "st_mode").await?]),
                            )
                            .await?,
                            &Val::Int(63),
                        )
                        .await?,
                    )
                    .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.gateway_runtime_discovery:DiscoveryError",
                        Args::new([text("unsafe_control_pointer")]),
                    )
                    .await?,
                )
                .await);
            }
            data = world
                .call(&stream, "read", Args::new([Val::Int(4097)]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
            &Val::Int(4096),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_discovery:DiscoveryError",
                    Args::new([text("invalid_control_pointer")]),
                )
                .await?,
            )
            .await);
        }
        let target = call(
            world,
            "hermes_cli.gateway_runtime_discovery:Path",
            Args::new([world
                .call(
                    &world
                        .call(&data, "decode", Args::new([text("utf-8")]))
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        if !(world
            .is_true(&world.call(&target, "is_absolute", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_discovery:DiscoveryError",
                    Args::new([text("invalid_control_pointer")]),
                )
                .await?,
            )
            .await);
        }
        let home_hash = world.look_up("gateway.control_socket:_home_hash").await?;
        if (!equal(
            world,
            &world.get(&target, "name").await?,
            &text("control.sock"),
        )
        .await?)
            || (!equal(world, &world.get(&target, "parent.name").await?, &{
                let mut shown_4 = String::new();
                shown_4.push_str("hermes-gw-");
                shown_4 += &shown(
                    world,
                    &world
                        .call(&home_hash, "__call__", Args::new([home.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            })
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_discovery:DiscoveryError",
                    Args::new([text("invalid_control_pointer")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "hermes_cli.gateway_runtime_discovery:_private_node",
            Args::new([world.get(&target, "parent").await?]).with("kind", text("directory")),
        )
        .await?;
        call(
            world,
            "hermes_cli.gateway_runtime_discovery:_private_node",
            Args::new([target.clone()]).with("kind", text("socket")),
        )
        .await?;
        Ok(target.clone())
    })
}

/// `hermes_cli.gateway_runtime_discovery:query_identify`
fn query_identify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let timeout = locals.take("timeout");
        if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            let query_runtime_control = world
                .look_up("gateway.runtime_bootstrap_windows:query_runtime_control")
                .await?;
            return call(
                world,
                "hermes_cli.gateway_runtime_discovery:_identify_response",
                Args::new([world
                    .call(
                        &query_runtime_control,
                        "__call__",
                        Args::new([
                            home.clone(),
                            Val::from(vec![
                                123, 34, 112, 114, 111, 116, 111, 99, 111, 108, 34, 58, 49, 44, 34,
                                118, 101, 114, 98, 34, 58, 34, 105, 100, 101, 110, 116, 105, 102,
                                121, 34, 44, 34, 105, 100, 34, 58, 49, 125, 10,
                            ]),
                            timeout.clone(),
                        ]),
                    )
                    .await?]),
            )
            .await;
        }
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &timeout,
        )
        .await?;
        let request = Val::from(vec![
            123, 34, 112, 114, 111, 116, 111, 99, 111, 108, 34, 58, 49, 44, 34, 118, 101, 114, 98,
            34, 58, 34, 105, 100, 101, 110, 116, 105, 102, 121, 34, 44, 34, 105, 100, 34, 58, 49,
            125, 10,
        ]);
        let mut data = Val::None;
        let scope_1 = call(
            world,
            "hermes_cli.gateway_runtime_discovery:connect_private",
            Args::new([home.clone(), timeout.clone()]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let client = entered_3;
            let budget = op(
                world,
                Op::Sub,
                &deadline,
                &call(world, "time:monotonic", Args::default()).await?,
            )
            .await?;
            if ordered(world, &budget, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                return Err(raised(world, &world.name("builtins:TimeoutError")?).await);
            }
            world
                .call(&client, "settimeout", Args::new([budget.clone()]))
                .await?;
            world
                .call(&client, "sendall", Args::new([request.clone()]))
                .await?;
            data = call(world, "builtins:bytearray", Args::default()).await?;
            while !contains(world, &data, &Val::from(vec![10])).await? {
                let remaining = op(
                    world,
                    Op::Sub,
                    &deadline,
                    &call(world, "time:monotonic", Args::default()).await?,
                )
                .await?;
                if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                    return Err(raised(world, &world.name("builtins:TimeoutError")?).await);
                }
                world
                    .call(&client, "settimeout", Args::new([remaining.clone()]))
                    .await?;
                let chunk = world
                    .call(
                        &client,
                        "recv",
                        Args::new([call(
                            world,
                            "builtins:min",
                            Args::new([
                                Val::Int(65_536),
                                op(
                                    world,
                                    Op::Sub,
                                    &Val::Int(524_289),
                                    &call(world, "builtins:len", Args::new([data.clone()])).await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                if !world.is_true(&chunk).await? {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_runtime_discovery:DiscoveryError",
                            Args::new([text("incomplete_control_response")]),
                        )
                        .await?,
                    )
                    .await);
                }
                world
                    .call(&data, "extend", Args::new([chunk.clone()]))
                    .await?;
                if ordered(
                    world,
                    &call(world, "builtins:len", Args::new([data.clone()])).await?,
                    &Val::Int(524_288),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "hermes_cli.gateway_runtime_discovery:DiscoveryError",
                            Args::new([text("oversized_control_response")]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.gateway_runtime_discovery:_identify_response",
            Args::new([call(world, "builtins:bytes", Args::new([data.clone()])).await?]),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime_discovery:_identify_response`
fn identify_response(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let response = call(
            world,
            "json:loads",
            Args::new([item(
                world,
                &world
                    .call(
                        &data,
                        "split",
                        Args::new([Val::from(vec![10]), Val::Int(1)]),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?]),
        )
        .await?;
        if !(world
            .is_instance(&response, &world.name("builtins:dict")?)
            .await?)
            || (!matches!(
                world
                    .call(&response, "get", Args::new([text("ok")]))
                    .await?,
                Val::Bool(true)
            ))
            || (!equal(
                world,
                &world
                    .call(&response, "get", Args::new([text("protocol")]))
                    .await?,
                &Val::Int(1),
            )
            .await?)
            || (!equal(
                world,
                &world
                    .call(&response, "get", Args::new([text("id")]))
                    .await?,
                &Val::Int(1),
            )
            .await?)
            || !(world
                .is_instance(
                    &world
                        .call(&response, "get", Args::new([text("result")]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.gateway_runtime_discovery:DiscoveryError",
                    Args::new([text("invalid_control_response")]),
                )
                .await?,
            )
            .await);
        }
        item(world, &response, &text("result")).await
    })
}

/// `hermes_cli.gateway_runtime_discovery:_private_lock`
fn private_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock = locals.take("lock");
        let mut repair = locals.take("repair");
        let decided = world
            .look_up("hermes_cli.gateway_lock_repair:decided")
            .await?;
        repair = world
            .call(
                &decided,
                "__call__",
                Args::new([world.get(&lock, "parent").await?, repair.clone()]),
            )
            .await?;
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.gateway_runtime_discovery:_private_node",
                Args::new([lock.clone()]).with("kind", text("file")),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world
                    .look_up("hermes_cli.gateway_runtime_discovery:DiscoveryError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if (!equal(
                        world,
                        &world.get(&exc, "reason").await?,
                        &text("unsafe_control_permissions"),
                    )
                    .await?)
                        || !world.is_true(&repair).await?
                    {
                        return Err(error_2.clone());
                    }
                    let tighten_lock_mode = world
                        .look_up("gateway.runtime_ownership:tighten_lock_mode")
                        .await?;
                    let fd = call(
                        world,
                        "os:open",
                        Args::new([
                            lock.clone(),
                            op(
                                world,
                                Op::Or,
                                &op(
                                    world,
                                    Op::Or,
                                    &world.look_up("os:O_RDONLY").await?,
                                    &world.look_up("os:O_NOFOLLOW").await?,
                                )
                                .await?,
                                &world.look_up("os:O_NONBLOCK").await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                    let done_3 = block(async {
                        world
                            .call(&tighten_lock_mode, "__call__", Args::new([fd.clone()]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    let end_4 = block(async {
                        call(world, "os:close", Args::new([fd.clone()])).await?;
                        Ok(Flow::Next)
                    })
                    .await?;
                    match end_4 {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    match done_3? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    call(
                        world,
                        "hermes_cli.gateway_runtime_discovery:_private_node",
                        Args::new([lock.clone()]).with("kind", text("file")),
                    )
                    .await?;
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

/// `hermes_cli.gateway_runtime_discovery:missing_owner_state`
fn missing_owner_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut repair = locals.take("repair");
        let is_gateway_runtime_lock_active_strict = world
            .look_up("gateway.status:_is_gateway_runtime_lock_active_strict")
            .await?;
        let decided = world
            .look_up("hermes_cli.gateway_lock_repair:decided")
            .await?;
        repair = world
            .call(
                &decided,
                "__call__",
                Args::new([home.clone(), repair.clone()]),
            )
            .await?;
        let lock = op(world, Op::Div, &home, &text("gateway.lock")).await?;
        let mut done_1 = block(async {
            if !equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
                call(
                    world,
                    "hermes_cli.gateway_runtime_discovery:_private_lock",
                    Args::new([lock.clone()]).with("repair", repair.clone()),
                )
                .await?;
            }
            return Ok(Flow::Return(
                if world
                    .is_true(
                        &world
                            .call(
                                &is_gateway_runtime_lock_active_strict,
                                "__call__",
                                Args::new([lock.clone()]),
                            )
                            .await?,
                    )
                    .await?
                {
                    text("starting")
                } else {
                    text("absent")
                },
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("absent")));
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:RuntimeError")?,
                    world
                        .look_up("hermes_cli.gateway_runtime_discovery:DiscoveryError")
                        .await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(text("inaccessible")));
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
        "hermes_cli.gateway_runtime_discovery:DiscoveryError.__init__",
        discovery_error_init
    ),
    code!(
        "hermes_cli.gateway_runtime_discovery:DiscoveryError.bounded_detail",
        discovery_error_bounded_detail
    ),
    code!(
        "hermes_cli.gateway_runtime_discovery:_may_have_access_acl",
        may_have_access_acl
    ),
    code!(
        "hermes_cli.gateway_runtime_discovery:home_mode_unsafe",
        home_mode_unsafe
    ),
    code!(
        "hermes_cli.gateway_runtime_discovery:_private_node",
        private_node
    ),
    code!("hermes_cli.gateway_runtime_discovery:_open_mode", open_mode),
    code!(
        "hermes_cli.gateway_runtime_discovery:socket_peer_uid",
        socket_peer_uid
    ),
    code!(
        "hermes_cli.gateway_runtime_discovery:connect_private",
        connect_private
    ),
    code!(
        "hermes_cli.gateway_runtime_discovery:resolve_private_socket_path",
        resolve_private_socket_path
    ),
    code!(
        "hermes_cli.gateway_runtime_discovery:_pointer_socket_path",
        pointer_socket_path
    ),
    code!(
        "hermes_cli.gateway_runtime_discovery:query_identify",
        query_identify
    ),
    code!(
        "hermes_cli.gateway_runtime_discovery:_identify_response",
        identify_response
    ),
    code!(
        "hermes_cli.gateway_runtime_discovery:_private_lock",
        private_lock
    ),
    code!(
        "hermes_cli.gateway_runtime_discovery:missing_owner_state",
        missing_owner_state
    ),
];
