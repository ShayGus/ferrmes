//! `hermes_dir_acl` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_dir_acl:is_reparse_point`
fn is_reparse_point(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = call(world, "os:lstat", Args::new([path.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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
        if world
            .is_true(
                &call(
                    world,
                    "stat:S_ISLNK",
                    Args::new([world.get(&st, "st_mode").await?]),
                )
                .await?,
            )
            .await?
            || world
                .is_true(
                    &op(
                        world,
                        Op::And,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([st.clone(), text("st_file_attributes"), Val::Int(0)]),
                        )
                        .await?,
                        &world
                            .look_up("hermes_dir_acl:FILE_ATTRIBUTE_REPARSE_POINT")
                            .await?,
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        let isjunction = call(
            world,
            "builtins:getattr",
            Args::new([
                world.look_up("posixpath").await?,
                text("isjunction"),
                Val::None,
            ]),
        )
        .await?;
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_3 = isjunction.clone();
                if world.is_true(&first_3).await? {
                    world
                        .call(&isjunction, "__call__", Args::new([path.clone()]))
                        .await?
                } else {
                    first_3
                }
            }]),
        )
        .await
    })
}

/// `hermes_dir_acl:process_elevation`
fn process_elevation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let value = call(
            world,
            "hermes_dir_acl:_token_dword",
            Args::new([
                pid.clone(),
                world.look_up("hermes_dir_acl:_TOKEN_ELEVATION").await?,
            ]),
        )
        .await?;
        Ok(if value.is_none() {
            Val::None
        } else {
            call(world, "builtins:bool", Args::new([value.clone()])).await?
        })
    })
}

/// `hermes_dir_acl:process_elevation_type`
fn process_elevation_type(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(
            if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                call(
                    world,
                    "hermes_dir_acl:_token_dword",
                    Args::new([
                        Val::None,
                        world
                            .look_up("hermes_dir_acl:_TOKEN_ELEVATION_TYPE")
                            .await?,
                    ]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_dir_acl:_token_dword`
fn token_dword(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let info_class = locals.take("info_class");
        let ctypes = world.look_up("ctypes").await?;
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let advapi = world
            .call(
                &ctypes,
                "WinDLL",
                Args::new([text("advapi32")]).with("use_last_error", Val::Bool(true)),
            )
            .await?;
        let kernel = world
            .call(
                &ctypes,
                "WinDLL",
                Args::new([text("kernel32")]).with("use_last_error", Val::Bool(true)),
            )
            .await?;
        let new_1 = world.get(&wintypes, "HANDLE").await?;
        world
            .set(
                &world.get(&kernel, "GetCurrentProcess").await?,
                "restype",
                new_1,
            )
            .await?;
        let new_2 = world.get(&wintypes, "HANDLE").await?;
        world
            .set(&world.get(&kernel, "OpenProcess").await?, "restype", new_2)
            .await?;
        let new_3 = list(vec![
            world.get(&wintypes, "DWORD").await?,
            world.get(&wintypes, "BOOL").await?,
            world.get(&wintypes, "DWORD").await?,
        ]);
        world
            .set(&world.get(&kernel, "OpenProcess").await?, "argtypes", new_3)
            .await?;
        let new_4 = list(vec![
            world.get(&wintypes, "HANDLE").await?,
            world.get(&wintypes, "DWORD").await?,
            world
                .call(
                    &ctypes,
                    "POINTER",
                    Args::new([world.get(&wintypes, "HANDLE").await?]),
                )
                .await?,
        ]);
        world
            .set(
                &world.get(&advapi, "OpenProcessToken").await?,
                "argtypes",
                new_4,
            )
            .await?;
        let new_5 = list(vec![
            world.get(&wintypes, "HANDLE").await?,
            world.get(&ctypes, "c_int").await?,
            world.get(&ctypes, "c_void_p").await?,
            world.get(&wintypes, "DWORD").await?,
            world
                .call(
                    &ctypes,
                    "POINTER",
                    Args::new([world.get(&wintypes, "DWORD").await?]),
                )
                .await?,
        ]);
        world
            .set(
                &world.get(&advapi, "GetTokenInformation").await?,
                "argtypes",
                new_5,
            )
            .await?;
        let new_6 = list(vec![world.get(&wintypes, "HANDLE").await?]);
        world
            .set(&world.get(&kernel, "CloseHandle").await?, "argtypes", new_6)
            .await?;
        let own = Val::Bool(pid.is_none());
        let process = if world.is_true(&own).await? {
            world
                .call(&kernel, "GetCurrentProcess", Args::default())
                .await?
        } else {
            world
                .call(
                    &kernel,
                    "OpenProcess",
                    Args::new([
                        world
                            .look_up("hermes_dir_acl:_PROCESS_QUERY_LIMITED_INFORMATION")
                            .await?,
                        Val::Bool(false),
                        pid.clone(),
                    ]),
                )
                .await?
        };
        if !world.is_true(&process).await? {
            return Ok(Val::None);
        }
        let token = world.call(&wintypes, "HANDLE", Args::default()).await?;
        let done_7 = block(async {
            if !(world
                .is_true(
                    &world
                        .call(
                            &advapi,
                            "OpenProcessToken",
                            Args::new([
                                process.clone(),
                                world.look_up("hermes_dir_acl:_TOKEN_QUERY").await?,
                                world
                                    .call(&ctypes, "byref", Args::new([token.clone()]))
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let [part_8, part_9] = unpack(
                world,
                &Val::tuple([
                    world.call(&wintypes, "DWORD", Args::default()).await?,
                    world.call(&wintypes, "DWORD", Args::default()).await?,
                ]),
            )
            .await?;
            let value = part_8;
            let size = part_9;
            if !(world
                .is_true(
                    &world
                        .call(
                            &advapi,
                            "GetTokenInformation",
                            Args::new([
                                token.clone(),
                                info_class.clone(),
                                world
                                    .call(&ctypes, "byref", Args::new([value.clone()]))
                                    .await?,
                                world
                                    .call(&ctypes, "sizeof", Args::new([value.clone()]))
                                    .await?,
                                world
                                    .call(&ctypes, "byref", Args::new([size.clone()]))
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            return Ok(Flow::Return(world.get(&value, "value").await?));
        })
        .await;
        let end_10 = block(async {
            if world.is_true(&token).await? {
                world
                    .call(&kernel, "CloseHandle", Args::new([token.clone()]))
                    .await?;
            }
            if !world.is_true(&own).await? {
                world
                    .call(&kernel, "CloseHandle", Args::new([process.clone()]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_10 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_dir_acl:process_is_elevated`
fn process_is_elevated(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "builtins:bool",
            Args::new([call(world, "hermes_dir_acl:process_elevation", Args::default()).await?]),
        )
        .await
    })
}

/// `hermes_dir_acl:_strip_win32_prefix`
fn strip_win32_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if world
            .is_true(
                &world
                    .call(&path, "startswith", Args::new([text("\\\\?\\UNC\\")]))
                    .await?,
            )
            .await?
        {
            return op(
                world,
                Op::Add,
                &text("\\\\"),
                &item(
                    world,
                    &path,
                    &slice(world, Val::Int(8), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await;
        }
        world
            .call(&path, "removeprefix", Args::new([text("\\\\?\\")]))
            .await
    })
}

/// `hermes_dir_acl:_grant_with_pywin32`
fn grant_with_pywin32(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut is_dir = locals.take("is_dir");
        let expected = locals.take("expected");
        let ntsecuritycon = world.look_up("ntsecuritycon").await?;
        let win32api = world.look_up("win32api").await?;
        let win32file = world.look_up("win32file").await?;
        let win32security = world.look_up("win32security").await?;
        let token = world
            .call(
                &win32security,
                "OpenProcessToken",
                Args::new([
                    world
                        .call(&win32api, "GetCurrentProcess", Args::default())
                        .await?,
                    world.get(&win32security, "TOKEN_QUERY").await?,
                ]),
            )
            .await?;
        let user_sid = item(
            world,
            &world
                .call(
                    &win32security,
                    "GetTokenInformation",
                    Args::new([token.clone(), world.get(&win32security, "TokenUser").await?]),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        let handle = world
            .call(
                &win32file,
                "CreateFile",
                Args::new([
                    call(world, "builtins:str", Args::new([path.clone()])).await?,
                    op(
                        world,
                        Op::Or,
                        &world.look_up("hermes_dir_acl:_READ_CONTROL").await?,
                        &world.look_up("hermes_dir_acl:_WRITE_DAC").await?,
                    )
                    .await?,
                    world.look_up("hermes_dir_acl:_FILE_SHARE_ALL").await?,
                    Val::None,
                    world.look_up("hermes_dir_acl:_OPEN_EXISTING").await?,
                    op(
                        world,
                        Op::Or,
                        &world
                            .look_up("hermes_dir_acl:_FILE_FLAG_BACKUP_SEMANTICS")
                            .await?,
                        &world
                            .look_up("hermes_dir_acl:_FILE_FLAG_OPEN_REPARSE_POINT")
                            .await?,
                    )
                    .await?,
                    Val::None,
                ]),
            )
            .await?;
        let done_1 = block(async {
            if !expected.is_none() {
                let final_ = call(
                    world,
                    "hermes_dir_acl:_strip_win32_prefix",
                    Args::new([world
                        .call(
                            &win32file,
                            "GetFinalPathNameByHandle",
                            Args::new([handle.clone(), Val::Int(0)]),
                        )
                        .await?]),
                )
                .await?;
                if !equal(
                    world,
                    &call(
                        world,
                        "posixpath:normcase",
                        Args::new([world
                            .call(&final_, "rstrip", Args::new([text("\\")]))
                            .await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "posixpath:normcase",
                        Args::new([world
                            .call(&expected, "rstrip", Args::new([text("\\")]))
                            .await?]),
                    )
                    .await?,
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "hermes_dir_acl:ReparsePointRefused",
                            Args::new([{
                                let mut shown_2 = String::new();
                                shown_2 += &shown(world, &path, ' ', "").await?;
                                shown_2.push_str(" resolves to ");
                                shown_2 += &shown(world, &final_, ' ', "").await?;
                                shown_2.push_str(", not ");
                                shown_2 += &shown(world, &expected, ' ', "").await?;
                                Val::from(shown_2)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
            let info = world
                .call(
                    &win32file,
                    "GetFileInformationByHandle",
                    Args::new([handle.clone()]),
                )
                .await?;
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    item(world, &info, &Val::Int(0)).await?,
                    item(world, &info, &Val::Int(7)).await?,
                ]),
            )
            .await?;
            let attributes = part_3;
            let links = part_4;
            if world
                .is_true(
                    &op(
                        world,
                        Op::And,
                        &attributes,
                        &world
                            .look_up("hermes_dir_acl:FILE_ATTRIBUTE_REPARSE_POINT")
                            .await?,
                    )
                    .await?,
                )
                .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_dir_acl:ReparsePointRefused",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5 += &shown(world, &path, ' ', "").await?;
                            shown_5.push_str(" is a junction, symlink or other reparse point");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if !(world
                .is_true(
                    &op(
                        world,
                        Op::And,
                        &attributes,
                        &world
                            .look_up("hermes_dir_acl:FILE_ATTRIBUTE_DIRECTORY")
                            .await?,
                    )
                    .await?,
                )
                .await?)
                && (ordered(world, &links, &Val::Int(1), std::cmp::Ordering::is_gt).await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_dir_acl:ReparsePointRefused",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6 += &shown(world, &path, ' ', "").await?;
                            shown_6.push_str(" is a hard link (");
                            shown_6 += &shown(world, &links, ' ', "").await?;
                            shown_6.push_str(" names); its other names may be outside");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            is_dir = call(
                world,
                "builtins:bool",
                Args::new([op(
                    world,
                    Op::And,
                    &attributes,
                    &world
                        .look_up("hermes_dir_acl:FILE_ATTRIBUTE_DIRECTORY")
                        .await?,
                )
                .await?]),
            )
            .await?;
            let descriptor = world
                .call(
                    &win32security,
                    "GetKernelObjectSecurity",
                    Args::new([
                        handle.clone(),
                        world
                            .get(&win32security, "DACL_SECURITY_INFORMATION")
                            .await?,
                    ]),
                )
                .await?;
            let mut dacl = world
                .call(&descriptor, "GetSecurityDescriptorDacl", Args::default())
                .await?;
            let inherit = if world.is_true(&is_dir).await? {
                op(
                    world,
                    Op::Or,
                    &world.get(&win32security, "OBJECT_INHERIT_ACE").await?,
                    &world.get(&win32security, "CONTAINER_INHERIT_ACE").await?,
                )
                .await?
            } else {
                Val::Int(0)
            };
            if !dacl.is_none() {
                let mut each_7 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:range",
                        Args::new([world.call(&dacl, "GetAceCount", Args::default()).await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let index = thing_8;
                    let [part_9, part_10, part_11] = unpack(
                        world,
                        &item(
                            world,
                            &world
                                .call(&dacl, "GetAce", Args::new([index.clone()]))
                                .await?,
                            &slice(world, Val::None, Val::Int(3), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
                    let [part_12, part_13, part_14] = unpack_rest(world, &part_9, 2).await?;
                    let ace_type = part_12;
                    let flags = part_13;
                    let _unused = part_14;
                    let mask = part_10;
                    let sid = part_11;
                    if (equal(
                        world,
                        &ace_type,
                        &world.get(&win32security, "ACCESS_ALLOWED_ACE_TYPE").await?,
                    )
                    .await?)
                        && (equal(world, &sid, &user_sid).await?)
                        && (equal(
                            world,
                            &op(
                                world,
                                Op::And,
                                &mask,
                                &world.get(&ntsecuritycon, "FILE_ALL_ACCESS").await?,
                            )
                            .await?,
                            &world.get(&ntsecuritycon, "FILE_ALL_ACCESS").await?,
                        )
                        .await?)
                        && (equal(
                            world,
                            &op(world, Op::And, &flags, &inherit).await?,
                            &inherit,
                        )
                        .await?)
                        && !(world
                            .is_true(
                                &op(
                                    world,
                                    Op::And,
                                    &flags,
                                    &world.get(&win32security, "INHERIT_ONLY_ACE").await?,
                                )
                                .await?,
                            )
                            .await?)
                    {
                        return Ok(Flow::Return(Val::Bool(false)));
                    }
                }
            } else {
                dacl = world.call(&win32security, "ACL", Args::default()).await?;
            }
            world
                .call(
                    &dacl,
                    "AddAccessAllowedAceEx",
                    Args::new([
                        world.get(&win32security, "ACL_REVISION_DS").await?,
                        inherit.clone(),
                        world.get(&ntsecuritycon, "FILE_ALL_ACCESS").await?,
                        user_sid.clone(),
                    ]),
                )
                .await?;
            world
                .call(
                    &descriptor,
                    "SetSecurityDescriptorDacl",
                    Args::new([Val::Bool(true), dacl.clone(), Val::Bool(false)]),
                )
                .await?;
            world
                .call(
                    &win32security,
                    "SetKernelObjectSecurity",
                    Args::new([
                        handle.clone(),
                        world
                            .get(&win32security, "DACL_SECURITY_INFORMATION")
                            .await?,
                        descriptor.clone(),
                    ]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        let end_15 = block(async {
            world.call(&handle, "Close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_15 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_dir_acl:_whoami_sid`
fn whoami_sid(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let whoami = call(
            world,
            "subprocess:run",
            Args::new([list(vec![
                text("whoami"),
                text("/user"),
                text("/fo"),
                text("csv"),
                text("/nh"),
            ])])
            .with("capture_output", Val::Bool(true))
            .with("text", Val::Bool(true))
            .with("check", Val::Bool(true))
            .with("encoding", text("utf-8"))
            .with("errors", text("replace"))
            .with(
                "timeout",
                call(
                    world,
                    "hermes_dir_acl:_bounded_timeout",
                    Args::new([Val::Int(30)]),
                )
                .await?,
            ),
        )
        .await?;
        let sid = world
            .call(
                &world
                    .call(
                        &item(
                            world,
                            &world
                                .call(
                                    &world
                                        .call(
                                            &world.get(&whoami, "stdout").await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                    "rsplit",
                                    Args::new([text(","), Val::Int(1)]),
                                )
                                .await?,
                            &Val::Int(-1),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "strip",
                Args::new([text("\"")]),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.call(&sid, "upper", Args::default()).await?,
                        "startswith",
                        Args::new([text("S-1-")]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:OSError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("could not resolve the current user SID from whoami: ");
                        shown_1 +=
                            &shown(world, &world.get(&whoami, "stdout").await?, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(sid.clone())
    })
}

/// `hermes_dir_acl:_grant_with_icacls`
fn grant_with_icacls(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let is_dir = locals.take("is_dir");
        let expected = locals.take("expected");
        let subtree_has_link = locals.take("subtree_has_link");
        if expected.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_dir_acl:ReparsePointRefused",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &path, ' ', "").await?;
                        shown_1.push_str(
                            " has no trusted root to check (icacls fallback, no pywin32)",
                        );
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&is_dir).await? && world.is_true(&subtree_has_link).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_dir_acl:ReparsePointRefused",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(world, &path, ' ', "").await?;
                        shown_2
                            .push_str(" holds a junction, symlink or hard link (icacls fallback)");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&is_dir).await? && subtree_has_link.is_none() {
            let nested = list(vec![]);
            let linked = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_dir_acl:iter_tree_without_reparse_points",
                        Args::new([path.clone(), nested.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let entry = part_6;
                    let entry_is_dir = part_7;
                    if !(!world.is_true(&entry_is_dir).await?
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_dir_acl:_hard_linked_file",
                                    Args::new([entry.clone()]),
                                )
                                .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    all_3.push(entry.clone());
                }
                all_3
            });
            if world.is_true(&nested).await? || world.is_true(&linked).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_dir_acl:ReparsePointRefused",
                        Args::new([{
                            let mut shown_8 = String::new();
                            shown_8 += &shown(
                                world,
                                &item(
                                    world,
                                    &op(world, Op::Add, &nested, &linked).await?,
                                    &Val::Int(0),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_8.push_str(" under ");
                            shown_8 += &shown(world, &path, ' ', "").await?;
                            shown_8
                                .push_str(" is a junction, symlink or hard link (icacls fallback)");
                            Val::from(shown_8)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let ace = if world.is_true(&is_dir).await? {
            {
                let mut shown_9 = String::new();
                shown_9.push_str("*");
                shown_9 += &shown(
                    world,
                    &call(world, "hermes_dir_acl:_whoami_sid", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_9.push_str(":(OI)(CI)F");
                Val::from(shown_9)
            }
        } else {
            {
                let mut shown_10 = String::new();
                shown_10.push_str("*");
                shown_10 += &shown(
                    world,
                    &call(world, "hermes_dir_acl:_whoami_sid", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_10.push_str(":F");
                Val::from(shown_10)
            }
        };
        call(
            world,
            "subprocess:run",
            Args::new([list(vec![
                text("icacls"),
                call(world, "builtins:str", Args::new([path.clone()])).await?,
                text("/grant"),
                ace.clone(),
                text("/Q"),
                text("/L"),
            ])])
            .with("capture_output", Val::Bool(true))
            .with("check", Val::Bool(true))
            .with(
                "timeout",
                call(
                    world,
                    "hermes_dir_acl:_bounded_timeout",
                    Args::new([Val::Int(60)]),
                )
                .await?,
            ),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_dir_acl:_hard_linked_file`
fn hard_linked_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = call(world, "os:lstat", Args::new([path.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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
            !(world
                .is_true(
                    &call(
                        world,
                        "stat:S_ISDIR",
                        Args::new([world.get(&st, "st_mode").await?]),
                    )
                    .await?,
                )
                .await?)
                && (ordered(
                    world,
                    &world.get(&st, "st_nlink").await?,
                    &Val::Int(1),
                    std::cmp::Ordering::is_gt,
                )
                .await?),
        ))
    })
}

/// `hermes_dir_acl:_grant`
fn grant(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let is_dir = locals.take("is_dir");
        let expected = locals.take("expected");
        let subtree_has_link = locals.take("subtree_has_link");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_dir_acl:is_reparse_point",
                    Args::new([path.clone()]),
                )
                .await?,
            )
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_dir_acl:_hard_linked_file",
                        Args::new([path.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_dir_acl:ReparsePointRefused",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &path, ' ', "").await?;
                        shown_1
                            .push_str(" is a junction, symlink, other reparse point or hard link");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut done_2 = block(async {
            return Ok(Flow::Return({
                let first_3 = call(
                    world,
                    "hermes_dir_acl:_grant_with_pywin32",
                    Args::new([path.clone(), is_dir.clone(), expected.clone()]),
                )
                .await?;
                if world.is_true(&first_3).await? {
                    is_dir.clone()
                } else {
                    first_3
                }
            }));
        })
        .await;
        if let Err(error_4) = &done_2 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:ImportError")?).await? {
                done_2 = block(async {
                    call(
                        world,
                        "hermes_dir_acl:_grant_with_icacls",
                        Args::new([
                            path.clone(),
                            is_dir.clone(),
                            expected.clone(),
                            subtree_has_link.clone(),
                        ]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_dir_acl:_components_below_home`
fn components_below_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut home = Val::None;
        let mut rel = Val::None;
        let mut done_1 = block(async {
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            home = call(
                world,
                "hermes_dir_acl:Path",
                Args::new([call(
                    world,
                    "posixpath:abspath",
                    Args::new([world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?]),
                )
                .await?]),
            )
            .await?;
            rel = world
                .call(
                    &call(
                        world,
                        "hermes_dir_acl:Path",
                        Args::new([
                            call(world, "posixpath:abspath", Args::new([path.clone()])).await?
                        ]),
                    )
                    .await?,
                    "relative_to",
                    Args::new([home.clone()]),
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
                &Val::tuple([
                    world.name("builtins:ImportError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([
                        Val::Int(1),
                        op(
                            world,
                            Op::Add,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([world.get(&rel, "parts").await?]),
                            )
                            .await?,
                            &Val::Int(1),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let i = thing_5;
                all_3.push(
                    world
                        .call(
                            &home,
                            "joinpath",
                            Args::default()
                                .all(
                                    &item(
                                        world,
                                        &world.get(&rel, "parts").await?,
                                        &slice(world, Val::None, i.clone(), Val::None).await?,
                                    )
                                    .await?,
                                    world,
                                )
                                .await?,
                        )
                        .await?,
                );
            }
            all_3
        }))
    })
}

/// `hermes_dir_acl:_expected_final`
fn expected_final(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let components = call(
            world,
            "hermes_dir_acl:_components_below_home",
            Args::new([path.clone()]),
        )
        .await?;
        if !world.is_true(&components).await? {
            return Ok(Val::None);
        }
        let home = world
            .get(&item(world, &components, &Val::Int(0)).await?, "parent")
            .await?;
        call(
            world,
            "posixpath:join",
            Args::new([call(world, "posixpath:realpath", Args::new([home.clone()])).await?])
                .all(
                    &world
                        .get(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_dir_acl:Path",
                                        Args::new([call(
                                            world,
                                            "posixpath:abspath",
                                            Args::new([path.clone()]),
                                        )
                                        .await?]),
                                    )
                                    .await?,
                                    "relative_to",
                                    Args::new([home.clone()]),
                                )
                                .await?,
                            "parts",
                        )
                        .await?,
                    world,
                )
                .await?,
        )
        .await
    })
}

/// `hermes_dir_acl:_warn_refused`
fn warn_refused(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let exc = locals.take("exc");
        world.call(&world.look_up("hermes_dir_acl:log").await?, "warning", Args::new([text("Not granting the current user access to %s while elevated (%s): an elevated grant never follows a junction or link out of the Hermes home. If this is your own link, point HERMES_HOME (or the link) at the real directory."), path.clone(), exc.clone()])).await?;
        Ok(Val::None)
    })
}

/// `hermes_dir_acl:_elevated`
fn elevated(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let elevated = locals.take("elevated");
        Ok(if elevated.is_none() {
            call(world, "hermes_dir_acl:process_is_elevated", Args::default()).await?
        } else {
            elevated.clone()
        })
    })
}

/// `hermes_dir_acl:grant_user_access`
fn grant_user_access(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let elevated = locals.take("elevated");
        let repair_children = locals.take("repair_children");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_dir_acl:_elevated",
                    Args::new([elevated.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let target = call(world, "hermes_dir_acl:Path", Args::new([path.clone()])).await?;
        let mut expected = Val::None;
        let mut children_owed = Val::None;
        let mut done_1 = block(async {
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "hermes_dir_acl:_components_below_home",
                    Args::new([target.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let component = thing_3;
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_dir_acl:is_reparse_point",
                            Args::new([component.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "hermes_dir_acl:ReparsePointRefused",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4 += &shown(world, &component, ' ', "").await?;
                                shown_4.push_str(" is a junction, symlink or other reparse point");
                                Val::from(shown_4)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
            expected = call(
                world,
                "hermes_dir_acl:_expected_final",
                Args::new([target.clone()]),
            )
            .await?;
            children_owed = call(
                world,
                "hermes_dir_acl:_grant",
                Args::new([target.clone()]).with("expected", expected.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &world.look_up("hermes_dir_acl:ReparsePointRefused").await?,
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    call(
                        world,
                        "hermes_dir_acl:_warn_refused",
                        Args::new([target.clone(), exc.clone()]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
world.call(&world.look_up("hermes_dir_acl:log").await?, "warning", Args::new([text("Could not grant the current user access to %s created while elevated (%s); a non-elevated Hermes may not be able to use it. To repair, from an elevated prompt run: icacls \"%s\" /reset /t"), target.clone(), exc.clone(), target.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&repair_children).await? && world.is_true(&children_owed).await? {
            let real = {
                let first_6 = expected.clone();
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    call(world, "posixpath:realpath", Args::new([target.clone()])).await?
                }
            };
            let skipped = list(vec![]);
            let entries = list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_dir_acl:iter_tree_without_reparse_points",
                        Args::new([target.clone(), skipped.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let [part_10, part_11] = unpack(world, &thing_9).await?;
                    let p = part_10;
                    let d = part_11;
                    if !(!equal(world, &p, &target).await?) {
                        continue;
                    }
                    all_7.push(Val::tuple([p.clone(), d.clone()]));
                }
                all_7
            });
            let mut _unused = Val::None;
            let [part_12, part_13, part_14] = unpack(
                world,
                &call(
                    world,
                    "hermes_dir_acl:_grant_entries",
                    Args::new([
                        target.clone(),
                        real.clone(),
                        entries.clone(),
                        skipped.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
            _unused = part_12;
            _unused = part_13;
            let failed = part_14;
            if world.is_true(&failed).await? {
                world
                    .call(
                        &world.look_up("hermes_dir_acl:log").await?,
                        "debug",
                        Args::new([
                            text(
                                "Granting the existing entries under %s failed for %d, e.g. %s: %s",
                            ),
                            target.clone(),
                            call(world, "builtins:len", Args::new([failed.clone()])).await?,
                        ])
                        .all(&item(world, &failed, &Val::Int(0)).await?, world)
                        .await?,
                    )
                    .await?;
            }
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_dir_acl:_past`
fn past(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deadline = locals.take("deadline");
        Ok(Val::Bool(
            !deadline.is_none()
                && (ordered(
                    world,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &deadline,
                    std::cmp::Ordering::is_ge,
                )
                .await?),
        ))
    })
}

/// `hermes_dir_acl:iter_tree_without_reparse_points`
fn iter_tree_without_reparse_points(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut root = locals.take("root");
        let skipped = locals.take("skipped");
        root = call(world, "hermes_dir_acl:Path", Args::new([root.clone()])).await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_dir_acl:is_reparse_point",
                    Args::new([root.clone()]),
                )
                .await?,
            )
            .await?
        {
            world
                .call(&skipped, "append", Args::new([root.clone()]))
                .await?;
            return Ok(Val::None);
        }
        let stack = list(vec![root.clone()]);
        let deadline = world
            .call(
                &world.look_up("hermes_dir_acl:_walk_deadline").await?,
                "get",
                Args::default(),
            )
            .await?;
        let mut listing = Val::None;
        let mut child = Val::None;
        while world.is_true(&stack).await? {
            let directory = world.call(&stack, "pop", Args::default()).await?;
            locals
                .give(Val::tuple([directory.clone(), Val::Bool(true)]))
                .await?;
            let mut done_1 = block(async {
                listing = call(world, "os:scandir", Args::new([directory.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let scope_3 = listing.clone();
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                loop {
                    if world
                        .is_true(
                            &call(world, "hermes_dir_acl:_past", Args::new([deadline.clone()]))
                                .await?,
                        )
                        .await?
                    {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "hermes_dir_acl:AclGrantDeferred",
                                Args::new([Val::Int(0), skipped.clone(), list(vec![])]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    let mut done_5 = block(async {
                        child = call(
                            world,
                            "hermes_dir_acl:Path",
                            Args::new([world
                                .get(
                                    &call(world, "builtins:next", Args::new([listing.clone()]))
                                        .await?,
                                    "path",
                                )
                                .await?]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_6) = &done_5 {
                        let error_6 = error_6.clone();
                        if takes(world, &error_6, &world.name("builtins:StopIteration")?).await? {
                            done_5 = block(async {
                                return Ok(Flow::Break);
                            })
                            .await;
                        } else if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                            done_5 = block(async {
                                return Ok(Flow::Break);
                            })
                            .await;
                        }
                    }
                    match done_5? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                    if world
                        .is_true(
                            &call(
                                world,
                                "hermes_dir_acl:is_reparse_point",
                                Args::new([child.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        world
                            .call(&skipped, "append", Args::new([child.clone()]))
                            .await?;
                    } else if world
                        .is_true(&world.call(&child, "is_dir", Args::default()).await?)
                        .await?
                    {
                        world
                            .call(&stack, "append", Args::new([child.clone()]))
                            .await?;
                    } else {
                        locals
                            .give(Val::tuple([child.clone(), Val::Bool(false)]))
                            .await?;
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_dir_acl:_bounded_timeout`
fn bounded_timeout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default = locals.take("default");
        let deadline = world
            .call(
                &world.look_up("hermes_dir_acl:_walk_deadline").await?,
                "get",
                Args::default(),
            )
            .await?;
        if deadline.is_none() {
            return Ok(default.clone());
        }
        let left = op(
            world,
            Op::Sub,
            &deadline,
            &call(world, "time:monotonic", Args::default()).await?,
        )
        .await?;
        if ordered(world, &left, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_dir_acl:AclGrantDeferred",
                    Args::new([Val::Int(0), list(vec![]), list(vec![])]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "builtins:min",
            Args::new([default.clone(), left.clone()]),
        )
        .await
    })
}

/// `hermes_dir_acl:_grant_named`
fn grant_named(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.shared("root");
        let real_root = locals.shared("real_root");
        let names = locals.take("names");
        let deadline = locals.shared("deadline");
        let left = Shared::of(list(vec![]));
        let done = Shared::of(call(world, "builtins:set", Args::default()).await?);
        let unlisted = call(world, "builtins:set", Args::default()).await?;
        let grant = world.closure(
            "hermes_dir_acl:_grant_named.<locals>.grant",
            &[],
            grant_named_grant,
            vec![Param {
                name: "path",
                kind: "",
                default: None,
            }],
            &[
                ("deadline", &deadline),
                ("done", &done),
                ("left", &left),
                ("real_root", &real_root),
                ("root", &root),
            ],
        );
        let mut directory = Val::None;
        let mut listing = Val::None;
        let mut entry = Val::None;
        let mut rest = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([names.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let index = part_3;
            let name = part_4;
            let [part_5, part_6, part_7] = unpack(
                world,
                &world
                    .call(&name, "partition", Args::new([text("/*")]))
                    .await?,
            )
            .await?;
            let head = part_5;
            let star = part_6;
            let leaf = part_7;
            let mut done_8 = block(async {
                if !world.is_true(&star).await? {
                    world
                        .call(
                            &grant,
                            "__call__",
                            Args::new([if world.is_true(&head).await? {
                                op(world, Op::Div, &root.get(), &head).await?
                            } else {
                                root.get()
                            }]),
                        )
                        .await?;
                    return Ok(Flow::Continue);
                }
                directory = op(world, Op::Div, &root.get(), &head).await?;
                if !(world
                    .is_true(
                        &call(world, "posixpath:lexists", Args::new([directory.clone()])).await?,
                    )
                    .await?)
                {
                    return Ok(Flow::Continue);
                }
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_dir_acl:is_reparse_point",
                            Args::new([directory.clone()]),
                        )
                        .await?,
                    )
                    .await?
                    || !(world
                        .is_true(&world.call(&directory, "is_dir", Args::default()).await?)
                        .await?)
                {
                    world
                        .call(&left.get(), "append", Args::new([directory.clone()]))
                        .await?;
                    return Ok(Flow::Continue);
                }
                let mut done_9 = block(async {
                    listing = call(world, "os:scandir", Args::new([directory.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_10) = &done_9 {
                    let error_10 = error_10.clone();
                    if takes(world, &error_10, &world.name("builtins:OSError")?).await? {
                        done_9 = block(async {
                            world
                                .call(&left.get(), "append", Args::new([directory.clone()]))
                                .await?;
                            world
                                .call(&unlisted, "add", Args::new([directory.clone()]))
                                .await?;
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_9? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                let scope_11 = listing.clone();
                enter(world, &scope_11).await?;
                let done_12 = block(async {
                    let mut each_13 = Each::of(world, &listing).await?;
                    while let Some(thing_14) = each_13.next(world).await? {
                        entry = thing_14;
                        if world
                            .is_true(
                                &call(world, "hermes_dir_acl:_past", Args::new([deadline.get()]))
                                    .await?,
                            )
                            .await?
                        {
                            return Err(raised(
                                world,
                                &call(
                                    world,
                                    "hermes_dir_acl:AclGrantDeferred",
                                    Args::new([Val::Int(0), list(vec![]), list(vec![])]),
                                )
                                .await?,
                            )
                            .await);
                        }
                        world
                            .call(
                                &grant,
                                "__call__",
                                Args::new([if world.is_true(&leaf).await? {
                                    call(
                                        world,
                                        "hermes_dir_acl:Path",
                                        Args::new([
                                            world.get(&entry, "path").await?,
                                            world
                                                .call(&leaf, "lstrip", Args::new([text("/")]))
                                                .await?,
                                        ]),
                                    )
                                    .await?
                                } else {
                                    call(
                                        world,
                                        "hermes_dir_acl:Path",
                                        Args::new([world.get(&entry, "path").await?]),
                                    )
                                    .await?
                                }]),
                            )
                            .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_11, done_12).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_15) = &done_8 {
                let error_15 = error_15.clone();
                if takes(
                    world,
                    &error_15,
                    &world.look_up("hermes_dir_acl:AclGrantDeferred").await?,
                )
                .await?
                {
                    done_8 = block(async {
                        rest = list({
                            let mut all_16 = Vec::new();
                            let mut each_17 = Each::of(
                                world,
                                &item(
                                    world,
                                    &names,
                                    &slice(world, index.clone(), Val::None, Val::None).await?,
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_18) = each_17.next(world).await? {
                                let n = thing_18;
                                all_16.push(
                                    if world
                                        .is_true(
                                            &item(
                                                world,
                                                &world
                                                    .call(&n, "partition", Args::new([text("/*")]))
                                                    .await?,
                                                &Val::Int(0),
                                            )
                                            .await?,
                                        )
                                        .await?
                                    {
                                        op(
                                            world,
                                            Op::Div,
                                            &root.get(),
                                            &item(
                                                world,
                                                &world
                                                    .call(&n, "partition", Args::new([text("/*")]))
                                                    .await?,
                                                &Val::Int(0),
                                            )
                                            .await?,
                                        )
                                        .await?
                                    } else {
                                        root.get()
                                    },
                                );
                            }
                            all_16
                        });
                        left.set(
                            change(
                                world,
                                Op::Add,
                                &left.get(),
                                &list({
                                    let mut all_19 = Vec::new();
                                    let mut each_20 = Each::of(world, &rest).await?;
                                    while let Some(thing_21) = each_20.next(world).await? {
                                        let p = thing_21;
                                        if !(world
                                            .is_true(
                                                &call(
                                                    world,
                                                    "posixpath:lexists",
                                                    Args::new([p.clone()]),
                                                )
                                                .await?,
                                            )
                                            .await?)
                                        {
                                            continue;
                                        }
                                        all_19.push(p.clone());
                                    }
                                    all_19
                                }),
                            )
                            .await?,
                        );
                        world
                            .call(
                                &unlisted,
                                "update",
                                Args::new([list({
                                    let mut all_22 = Vec::new();
                                    let mut each_23 = Each::of(world, &rest).await?;
                                    while let Some(thing_24) = each_23.next(world).await? {
                                        let p = thing_24;
                                        if !(world
                                            .is_true(
                                                &world.call(&p, "is_dir", Args::default()).await?,
                                            )
                                            .await?)
                                        {
                                            continue;
                                        }
                                        all_22.push(p.clone());
                                    }
                                    all_22
                                })]),
                            )
                            .await?;
                        return Ok(Flow::Break);
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::tuple([
            call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world.name("builtins:dict")?,
                        "fromkeys",
                        Args::new([left.get()]),
                    )
                    .await?]),
            )
            .await?,
            done.get(),
            unlisted.clone(),
        ]))
    })
}

/// `hermes_dir_acl:_grant_named.<locals>.grant`
fn grant_named_grant(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let deadline = locals.shared("deadline");
        let done = locals.shared("done");
        let left = locals.shared("left");
        let real_root = locals.shared("real_root");
        let root = locals.shared("root");
        if !(world
            .is_true(&call(world, "posixpath:lexists", Args::new([path.clone()])).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        if world
            .is_true(&call(world, "hermes_dir_acl:_past", Args::new([deadline.get()])).await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_dir_acl:AclGrantDeferred",
                    Args::new([Val::Int(0), list(vec![]), list(vec![])]),
                )
                .await?,
            )
            .await);
        }
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &world.get(&path, "parents").await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let parent = thing_4;
                if !(contains(world, &world.get(&parent, "parents").await?, &root.get()).await?) {
                    continue;
                }
                if (world
                    .is_true(
                        &call(
                            world,
                            "hermes_dir_acl:is_reparse_point",
                            Args::new([parent.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            world
                .call(&left.get(), "append", Args::new([path.clone()]))
                .await?;
            return Ok(Val::None);
        }
        let mut done_5 = block(async {
            call(
                world,
                "hermes_dir_acl:_grant",
                Args::new([
                    path.clone(),
                    world.call(&path, "is_dir", Args::default()).await?,
                    call(
                        world,
                        "posixpath:join",
                        Args::new([real_root.get()])
                            .all(
                                &world
                                    .get(
                                        &world
                                            .call(&path, "relative_to", Args::new([root.get()]))
                                            .await?,
                                        "parts",
                                    )
                                    .await?,
                                world,
                            )
                            .await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &world.look_up("hermes_dir_acl:AclGrantDeferred").await?,
            )
            .await?
            {
                done_5 = block(async {
                    return Err(error_6.clone());
                })
                .await;
            } else if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_5 = block(async {
                    world
                        .call(&left.get(), "append", Args::new([path.clone()]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        } else if matches!(done_5, Ok(Flow::Next)) {
            done_5 = block(async {
                world
                    .call(&done.get(), "add", Args::new([path.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_dir_acl:_bulk`
fn bulk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let walk = locals.take("walk");
        let done = locals.take("done");
        let retry = locals.take("retry");
        let walked = locals.take("walked");
        let mut each_1 = Each::of(world, &walk).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            if contains(world, &done, &item(world, &entry, &Val::Int(0)).await?).await? {
                continue;
            }
            if contains(world, &retry, &item(world, &entry, &Val::Int(0)).await?).await? {
                world
                    .call(
                        &walked,
                        "add",
                        Args::new([item(world, &entry, &Val::Int(0)).await?]),
                    )
                    .await?;
            }
            locals.give(entry.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_dir_acl:grant_tree_user_access`
fn grant_tree_user_access(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut root = locals.take("root");
        let pin_root = locals.take("pin_root");
        let elevated = locals.take("elevated");
        let deadline = locals.take("deadline");
        let progress = locals.take("progress");
        let first = locals.take("first");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_dir_acl:_elevated",
                    Args::new([elevated.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([Val::Int(0), list(vec![]), list(vec![])]));
        }
        root = call(
            world,
            "hermes_dir_acl:Path",
            Args::new([if world.is_true(&pin_root).await? {
                call(world, "posixpath:realpath", Args::new([root.clone()])).await?
            } else {
                call(world, "posixpath:abspath", Args::new([root.clone()])).await?
            }]),
        )
        .await?;
        let mut skipped = list(vec![]);
        let real_root = call(world, "posixpath:realpath", Args::new([root.clone()])).await?;
        let mut walk = call(
            world,
            "hermes_dir_acl:iter_tree_without_reparse_points",
            Args::new([root.clone(), skipped.clone()]),
        )
        .await?;
        let token = world
            .call(
                &world.look_up("hermes_dir_acl:_walk_deadline").await?,
                "set",
                Args::new([deadline.clone()]),
            )
            .await?;
        let mut essentials = list(vec![]);
        let mut done = call(world, "builtins:set", Args::default()).await?;
        let walked = call(world, "builtins:set", Args::default()).await?;
        let mut granted = Val::None;
        let mut failed = Val::None;
        let mut done_1 = block(async {
            if world.is_true(&first).await? {
                let [part_2, part_3, part_4] = unpack(
                    world,
                    &call(
                        world,
                        "hermes_dir_acl:_grant_named",
                        Args::new([
                            root.clone(),
                            real_root.clone(),
                            first.clone(),
                            deadline.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
                essentials = part_2;
                done = part_3;
                let unlisted = part_4;
                walk = call(
                    world,
                    "hermes_dir_acl:_bulk",
                    Args::new([
                        walk.clone(),
                        done.clone(),
                        op(
                            world,
                            Op::Sub,
                            &call(world, "builtins:set", Args::new([essentials.clone()])).await?,
                            &unlisted,
                        )
                        .await?,
                        walked.clone(),
                    ]),
                )
                .await?;
            }
            let mut done_5 = block(async {
                let [part_6, part_7, part_8] = unpack(
                    world,
                    &call(
                        world,
                        "hermes_dir_acl:_grant_entries_streaming",
                        Args::new([
                            root.clone(),
                            real_root.clone(),
                            walk.clone(),
                            skipped.clone(),
                        ])
                        .with("deadline", deadline.clone())
                        .with("progress", progress.clone()),
                    )
                    .await?,
                )
                .await?;
                granted = part_6;
                skipped = part_7;
                failed = part_8;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_5 {
                let error_9 = error_9.clone();
                if takes(
                    world,
                    &error_9,
                    &world.look_up("hermes_dir_acl:_NativeWriterMissing").await?,
                )
                .await?
                {
                    let missing = Val::from(error_9.clone());
                    done_5 = block(async {
                        let entries = list({
                            let mut all_10 = Vec::new();
                            all_10.push(world.get(&missing, "entry").await?);
                            all_10.extend(world.items(&walk).await?);
                            all_10
                        });
                        let [part_11, part_12, part_13] = unpack(
                            world,
                            &call(
                                world,
                                "hermes_dir_acl:_grant_entries",
                                Args::new([
                                    root.clone(),
                                    real_root.clone(),
                                    entries.clone(),
                                    skipped.clone(),
                                ])
                                .with("deadline", deadline.clone())
                                .with("progress", progress.clone()),
                            )
                            .await?,
                        )
                        .await?;
                        granted = part_11;
                        skipped = part_12;
                        failed = part_13;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_1 {
            let error_14 = error_14.clone();
            if takes(
                world,
                &error_14,
                &world.look_up("hermes_dir_acl:AclGrantDeferred").await?,
            )
            .await?
            {
                let deferred = Val::from(error_14.clone());
                done_1 = block(async {
                    let [part_15, part_16] = unpack(
                        world,
                        &Val::tuple([
                            essentials.clone(),
                            op(
                                world,
                                Op::Add,
                                &world.get(&deferred, "granted").await?,
                                &call(world, "builtins:len", Args::new([done.clone()])).await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                    world.set(&deferred, "essentials", part_15).await?;
                    world.set(&deferred, "granted", part_16).await?;
                    return Err(error_14.clone());
                })
                .await;
            }
        }
        let end_17 = block(async {
            world
                .call(
                    &world.look_up("hermes_dir_acl:_walk_deadline").await?,
                    "reset",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_17 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        granted = change(
            world,
            Op::Add,
            &granted,
            &call(world, "builtins:len", Args::new([done.clone()])).await?,
        )
        .await?;
        let retried = op(
            world,
            Op::Sub,
            &op(
                world,
                Op::Sub,
                &walked,
                &set(world, {
                    let mut all_18 = Vec::new();
                    let mut each_19 = Each::of(world, &failed).await?;
                    while let Some(thing_20) = each_19.next(world).await? {
                        let [part_21, part_22] = unpack(world, &thing_20).await?;
                        let path = part_21;
                        let _unused = part_22;
                        all_18.push(path.clone());
                    }
                    all_18
                })
                .await?,
            )
            .await?,
            &call(world, "builtins:set", Args::new([skipped.clone()])).await?,
        )
        .await?;
        failed = list({
            let mut all_23 = Vec::new();
            all_23.extend(world.items(&failed).await?);
            all_23.extend(
                world
                    .items(
                        &world
                            .iterator(&list({
                                let mut all_24 = Vec::new();
                                let mut each_25 = Each::of(world, &essentials).await?;
                                while let Some(thing_26) = each_25.next(world).await? {
                                    let path = thing_26;
                                    if !(!contains(world, &retried, &path).await?) {
                                        continue;
                                    }
                                    all_24.push(Val::tuple([
                                        path.clone(),
                                        world
                                            .look_up("hermes_dir_acl:NAMED_PATH_NOT_GRANTED")
                                            .await?,
                                    ]));
                                }
                                all_24
                            }))
                            .await?,
                    )
                    .await?,
            );
            all_23
        });
        if world.is_true(&skipped).await? {
            world.call(&world.look_up("hermes_dir_acl:log").await?, "warning", Args::new([text("Elevated ACL repair skipped %d junction/symlink/hard-link entr%s under %s (never granted through): %s"), call(world, "builtins:len", Args::new([skipped.clone()])).await?, if equal(world, &call(world, "builtins:len", Args::new([skipped.clone()])).await?, &Val::Int(1)).await? { text("y") } else { text("ies") }, root.clone(), op(world, Op::Add, &world.call(&text(", "), "join", Args::new([list({ let mut all_27 = Vec::new();
let mut each_28 = Each::of(world, &item(world, &skipped, &slice(world, Val::None, Val::Int(5), Val::None).await?).await?).await?;
while let Some(thing_29) = each_28.next(world).await? {
let p = thing_29;
all_27.push(call(world, "builtins:str", Args::new([p.clone()])).await?);
}
all_27 })])).await?, &if ordered(world, &call(world, "builtins:len", Args::new([skipped.clone()])).await?, &Val::Int(5), std::cmp::Ordering::is_gt).await? { text(" ...") } else { text("") }).await?])).await?;
        }
        Ok(Val::tuple([
            granted.clone(),
            skipped.clone(),
            failed.clone(),
        ]))
    })
}

/// `hermes_dir_acl:AclGrantDeferred.__init__`
fn acl_grant_deferred_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let granted = locals.take("granted");
        let skipped = locals.take("skipped");
        let failed = locals.take("failed");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_dir_acl:AclGrantDeferred"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("ACL repair stopped at its time budget after granting ");
                    shown_1 += &shown(world, &granted, ' ', "").await?;
                    shown_1.push_str(" entr");
                    shown_1 += &shown(
                        world,
                        &if equal(world, &granted, &Val::Int(1)).await? {
                            text("y")
                        } else {
                            text("ies")
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        world.set(&this, "granted", granted.clone()).await?;
        world.set(&this, "skipped", skipped.clone()).await?;
        world.set(&this, "failed", failed.clone()).await?;
        world.set(&this, "essentials", list(vec![])).await?;
        Ok(Val::None)
    })
}

/// `hermes_dir_acl:_NativeWriterMissing.__init__`
fn native_writer_missing_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let entry = locals.take("entry");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_dir_acl:_NativeWriterMissing"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([text("pywin32 is unavailable")]),
            )
            .await?;
        world.set(&this, "entry", entry.clone()).await?;
        Ok(Val::None)
    })
}

/// `hermes_dir_acl:_grant_native`
fn grant_native(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let is_dir = locals.take("is_dir");
        let expected = locals.take("expected");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_dir_acl:is_reparse_point",
                    Args::new([path.clone()]),
                )
                .await?,
            )
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_dir_acl:_hard_linked_file",
                        Args::new([path.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_dir_acl:ReparsePointRefused",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &path, ' ', "").await?;
                        shown_1
                            .push_str(" is a junction, symlink, other reparse point or hard link");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "hermes_dir_acl:_grant_with_pywin32",
            Args::new([path.clone(), is_dir.clone(), expected.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_dir_acl:_grant_entries_streaming`
fn grant_entries_streaming(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let real_root = locals.take("real_root");
        let walk = locals.take("walk");
        let skipped = locals.take("skipped");
        let deadline = locals.take("deadline");
        let progress = locals.take("progress");
        let first = Shared::of(list(vec![Val::Bool(true)]));
        let grant = world.closure(
            "hermes_dir_acl:_grant_entries_streaming.<locals>.grant",
            &[],
            grant_entries_streaming_grant,
            vec![
                Param {
                    name: "path",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "is_dir",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "expected",
                    kind: "",
                    default: None,
                },
            ],
            &[("first", &first)],
        );
        call(
            world,
            "hermes_dir_acl:_grant_each",
            Args::new([
                root.clone(),
                real_root.clone(),
                walk.clone(),
                skipped.clone(),
                grant.clone(),
            ])
            .with("deadline", deadline.clone())
            .with("progress", progress.clone()),
        )
        .await
    })
}

/// `hermes_dir_acl:_grant_entries_streaming.<locals>.grant`
fn grant_entries_streaming_grant(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let is_dir = locals.take("is_dir");
        let expected = locals.take("expected");
        let first = locals.shared("first");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(world, &first.get(), &Val::Int(0)).await?,
                Val::Bool(false),
            ]),
        )
        .await?;
        let was_first = part_1;
        let new_3 = part_2;
        put_item(world, &first.get(), &Val::Int(0), new_3).await?;
        let mut done_4 = block(async {
            call(
                world,
                "hermes_dir_acl:_grant_native",
                Args::new([path.clone(), is_dir.clone(), expected.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:ImportError")?).await? {
                let exc = Val::from(error_5.clone());
                done_4 = block(async {
                    if world.is_true(&was_first).await? {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "hermes_dir_acl:_NativeWriterMissing",
                                Args::new([Val::tuple([path.clone(), is_dir.clone()])]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    }
                    return Err(error_5.clone());
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_dir_acl:_grant_each`
fn grant_each(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let real_root = locals.take("real_root");
        let entries = locals.take("entries");
        let skipped = locals.take("skipped");
        let grant = locals.take("grant");
        let deadline = locals.take("deadline");
        let progress = locals.take("progress");
        let [part_1, part_2] = unpack(world, &Val::tuple([Val::Int(0), list(vec![])])).await?;
        let mut granted = part_1;
        let failed = part_2;
        let iterator = call(world, "builtins:iter", Args::new([entries.clone()])).await?;
        let mut path = Val::None;
        let mut is_dir = Val::None;
        let mut exc = Val::None;
        loop {
            let mut done_3 = block(async {
                let [part_4, part_5] = unpack(
                    world,
                    &call(world, "builtins:next", Args::new([iterator.clone()])).await?,
                )
                .await?;
                path = part_4;
                is_dir = part_5;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:StopIteration")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Return(Val::tuple([
                            granted.clone(),
                            skipped.clone(),
                            failed.clone(),
                        ])));
                    })
                    .await;
                } else if takes(
                    world,
                    &error_6,
                    &world.look_up("hermes_dir_acl:AclGrantDeferred").await?,
                )
                .await?
                {
                    done_3 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "hermes_dir_acl:AclGrantDeferred",
                                Args::new([granted.clone(), skipped.clone(), failed.clone()]),
                            )
                            .await?,
                            &Val::None,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
            if world
                .is_true(&call(world, "hermes_dir_acl:_past", Args::new([deadline.clone()])).await?)
                .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_dir_acl:AclGrantDeferred",
                        Args::new([granted.clone(), skipped.clone(), failed.clone()]),
                    )
                    .await?,
                )
                .await);
            }
            let mut done_7 = block(async {
                world
                    .call(
                        &grant,
                        "__call__",
                        Args::new([
                            path.clone(),
                            is_dir.clone(),
                            call(
                                world,
                                "posixpath:join",
                                Args::new([real_root.clone()])
                                    .all(
                                        &world
                                            .get(
                                                &world
                                                    .call(
                                                        &path,
                                                        "relative_to",
                                                        Args::new([root.clone()]),
                                                    )
                                                    .await?,
                                                "parts",
                                            )
                                            .await?,
                                        world,
                                    )
                                    .await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(
                    world,
                    &error_8,
                    &world.look_up("hermes_dir_acl:ReparsePointRefused").await?,
                )
                .await?
                {
                    done_7 = block(async {
                        world
                            .call(&skipped, "append", Args::new([path.clone()]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                } else if takes(
                    world,
                    &error_8,
                    &world.look_up("hermes_dir_acl:_NativeWriterMissing").await?,
                )
                .await?
                {
                    done_7 = block(async {
                        return Err(error_8.clone());
                    })
                    .await;
                } else if takes(
                    world,
                    &error_8,
                    &world.look_up("hermes_dir_acl:AclGrantDeferred").await?,
                )
                .await?
                {
                    done_7 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "hermes_dir_acl:AclGrantDeferred",
                                Args::new([granted.clone(), skipped.clone(), failed.clone()]),
                            )
                            .await?,
                            &Val::None,
                        )
                        .await);
                    })
                    .await;
                } else if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_8.clone());
                    done_7 = block(async {
                        world
                            .call(
                                &failed,
                                "append",
                                Args::new([Val::tuple([path.clone(), {
                                    let first_9 =
                                        call(world, "builtins:str", Args::new([exc.clone()]))
                                            .await?;
                                    if world.is_true(&first_9).await? {
                                        first_9
                                    } else {
                                        world
                                            .get(
                                                &call(
                                                    world,
                                                    "builtins:type",
                                                    Args::new([exc.clone()]),
                                                )
                                                .await?,
                                                "__name__",
                                            )
                                            .await?
                                    }
                                }])]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            } else if matches!(done_7, Ok(Flow::Next)) {
                done_7 = block(async {
                    granted = change(world, Op::Add, &granted, &Val::Int(1)).await?;
                    if !progress.is_none()
                        && !(world
                            .is_true(
                                &op(
                                    world,
                                    Op::Mod,
                                    &granted,
                                    &world
                                        .look_up("hermes_dir_acl:_TREE_GRANT_PROGRESS_EVERY")
                                        .await?,
                                )
                                .await?,
                            )
                            .await?)
                    {
                        world
                            .call(
                                &progress,
                                "__call__",
                                Args::new([granted.clone(), skipped.clone(), failed.clone()]),
                            )
                            .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
            match done_7? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
        }
    })
}

/// `hermes_dir_acl:_link_ancestor_dirs`
fn link_ancestor_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let linked = locals.take("linked");
        let deadline = locals.take("deadline");
        let holds_link = call(world, "builtins:set", Args::default()).await?;
        let mut parent = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([op(
                    world,
                    Op::Sub,
                    &linked,
                    &set(world, vec![root.clone()]).await?,
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let count = part_3;
            let link = part_4;
            if !(world
                .is_true(&op(world, Op::Mod, &count, &Val::Int(256)).await?)
                .await?)
                && world
                    .is_true(
                        &call(world, "hermes_dir_acl:_past", Args::new([deadline.clone()])).await?,
                    )
                    .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_dir_acl:AclGrantDeferred",
                        Args::new([Val::Int(0), list(vec![]), list(vec![])]),
                    )
                    .await?,
                )
                .await);
            }
            if !(world
                .is_true(
                    &world
                        .call(&link, "is_relative_to", Args::new([root.clone()]))
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let mut each_5 = Each::of(world, &world.get(&link, "parents").await?).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                parent = thing_6;
                if contains(world, &holds_link, &parent).await? {
                    break;
                }
                world
                    .call(&holds_link, "add", Args::new([parent.clone()]))
                    .await?;
                if equal(world, &parent, &root).await? {
                    break;
                }
            }
        }
        Ok(holds_link.clone())
    })
}

/// `hermes_dir_acl:_grant_entries`
fn grant_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let real_root = locals.take("real_root");
        let entries = locals.take("entries");
        let skipped = locals.take("skipped");
        let deadline = locals.take("deadline");
        let progress = locals.take("progress");
        let linked = set(world, {
            let mut all_1 = Vec::new();
            all_1.push(root.clone());
            all_1.extend(world.items(&skipped).await?);
            all_1
        })
        .await?;
        let mut each_2 = Each::of(world, &entries).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let path = part_4;
            let is_dir = part_5;
            if world
                .is_true(&call(world, "hermes_dir_acl:_past", Args::new([deadline.clone()])).await?)
                .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_dir_acl:AclGrantDeferred",
                        Args::new([Val::Int(0), skipped.clone(), list(vec![])]),
                    )
                    .await?,
                )
                .await);
            }
            if !world.is_true(&is_dir).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_dir_acl:_hard_linked_file",
                            Args::new([path.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(&linked, "add", Args::new([path.clone()]))
                    .await?;
            }
        }
        let holds_link = Shared::of(
            call(
                world,
                "hermes_dir_acl:_link_ancestor_dirs",
                Args::new([root.clone(), linked.clone(), deadline.clone()]),
            )
            .await?,
        );
        if contains(world, &skipped, &root).await? {
            world
                .call(&holds_link.get(), "add", Args::new([root.clone()]))
                .await?;
        }
        let grant = world.closure(
            "hermes_dir_acl:_grant_entries.<locals>.grant",
            &[],
            grant_entries_grant,
            vec![
                Param {
                    name: "path",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "is_dir",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "expected",
                    kind: "",
                    default: None,
                },
            ],
            &[("holds_link", &holds_link)],
        );
        call(
            world,
            "hermes_dir_acl:_grant_each",
            Args::new([
                root.clone(),
                real_root.clone(),
                entries.clone(),
                skipped.clone(),
                grant.clone(),
            ])
            .with("deadline", deadline.clone())
            .with("progress", progress.clone()),
        )
        .await
    })
}

/// `hermes_dir_acl:_grant_entries.<locals>.grant`
fn grant_entries_grant(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let is_dir = locals.take("is_dir");
        let expected = locals.take("expected");
        let holds_link = locals.shared("holds_link");
        call(
            world,
            "hermes_dir_acl:_grant",
            Args::new([path.clone(), is_dir.clone(), expected.clone()]).with("subtree_has_link", {
                let first_1 = is_dir.clone();
                if world.is_true(&first_1).await? {
                    Val::Bool(contains(world, &holds_link.get(), &path).await?)
                } else {
                    first_1
                }
            }),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_dir_acl:_identity`
fn identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = call(world, "os:lstat", Args::new([path.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            path.clone(),
            world.get(&st, "st_dev").await?,
            world.get(&st, "st_ino").await?,
        ]))
    })
}

/// `hermes_dir_acl:_grant_dirs`
fn grant_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let to_grant = locals.take("to_grant");
        let fresh = locals.take("fresh");
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        all_3.extend(
                            world
                                .items(
                                    &call(
                                        world,
                                        "hermes_dir_acl:_components_below_home",
                                        Args::new([target.clone()]),
                                    )
                                    .await?,
                                )
                                .await?,
                        );
                        all_3.extend(world.items(&to_grant).await?);
                        all_3
                    })]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let component = thing_2;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_dir_acl:is_reparse_point",
                        Args::new([component.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                call(
                    world,
                    "hermes_dir_acl:_warn_refused",
                    Args::new([
                        component.clone(),
                        call(
                            world,
                            "hermes_dir_acl:ReparsePointRefused",
                            Args::new([text("junction, symlink or other reparse point")]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                return Ok(Val::None);
            }
        }
        let mut each_4 = Each::of(world, &to_grant).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let directory = thing_5;
            let key = call(
                world,
                "hermes_dir_acl:_identity",
                Args::new([directory.clone()]),
            )
            .await?;
            if key.is_none()
                || ((!contains(world, &fresh, &directory).await?)
                    && (contains(
                        world,
                        &world.look_up("hermes_dir_acl:_granted").await?,
                        &key,
                    )
                    .await?))
            {
                continue;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_dir_acl:grant_user_access",
                        Args::new([directory.clone()])
                            .with("elevated", Val::Bool(true))
                            .with(
                                "repair_children",
                                Val::Bool(!contains(world, &fresh, &directory).await?),
                            ),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("hermes_dir_acl:_granted").await?,
                        "add",
                        Args::new([key.clone()]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_dir_acl:is_reparse_point", is_reparse_point),
    code!("hermes_dir_acl:process_elevation", process_elevation),
    code!(
        "hermes_dir_acl:process_elevation_type",
        process_elevation_type
    ),
    code!("hermes_dir_acl:_token_dword", token_dword),
    code!("hermes_dir_acl:process_is_elevated", process_is_elevated),
    code!("hermes_dir_acl:_strip_win32_prefix", strip_win32_prefix),
    code!("hermes_dir_acl:_grant_with_pywin32", grant_with_pywin32),
    code!("hermes_dir_acl:_whoami_sid", whoami_sid),
    code!("hermes_dir_acl:_grant_with_icacls", grant_with_icacls),
    code!("hermes_dir_acl:_hard_linked_file", hard_linked_file),
    code!("hermes_dir_acl:_grant", grant),
    code!(
        "hermes_dir_acl:_components_below_home",
        components_below_home
    ),
    code!("hermes_dir_acl:_expected_final", expected_final),
    code!("hermes_dir_acl:_warn_refused", warn_refused),
    code!("hermes_dir_acl:_elevated", elevated),
    code!("hermes_dir_acl:grant_user_access", grant_user_access),
    code!("hermes_dir_acl:_past", past),
    code!(
        "hermes_dir_acl:iter_tree_without_reparse_points",
        iter_tree_without_reparse_points
    ),
    code!("hermes_dir_acl:_bounded_timeout", bounded_timeout),
    code!("hermes_dir_acl:_grant_named", grant_named),
    code!("hermes_dir_acl:_bulk", bulk),
    code!(
        "hermes_dir_acl:grant_tree_user_access",
        grant_tree_user_access
    ),
    code!(
        "hermes_dir_acl:AclGrantDeferred.__init__",
        acl_grant_deferred_init
    ),
    code!(
        "hermes_dir_acl:_NativeWriterMissing.__init__",
        native_writer_missing_init
    ),
    code!("hermes_dir_acl:_grant_native", grant_native),
    code!(
        "hermes_dir_acl:_grant_entries_streaming",
        grant_entries_streaming
    ),
    code!("hermes_dir_acl:_grant_each", grant_each),
    code!("hermes_dir_acl:_link_ancestor_dirs", link_ancestor_dirs),
    code!("hermes_dir_acl:_grant_entries", grant_entries),
    code!("hermes_dir_acl:_identity", identity),
    code!("hermes_dir_acl:_grant_dirs", grant_dirs),
];
