//! `hermes_platform.host.facts` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_platform.host.facts:normalize_arch`
fn normalize_arch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        world
            .call(
                &world
                    .look_up("hermes_platform.host.facts:_ARCH_NAMES")
                    .await?,
                "get",
                Args::new([
                    world
                        .call(
                            &world
                                .call(
                                    &{
                                        let first_1 = raw.clone();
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
                    text("unknown"),
                ]),
            )
            .await
    })
}

/// `hermes_platform.host.facts:has_interface_address`
fn has_interface_address(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let host = locals.take("host");
        let ipaddress = world.look_up("ipaddress").await?;
        let socket = world.look_up("socket").await?;
        let psutil = world.look_up("psutil").await?;
        let wanted = world
            .call(&ipaddress, "ip_address", Args::new([host.clone()]))
            .await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &world.call(&psutil, "net_if_addrs", Args::default()).await?,
                        "values",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let rows = thing_4;
                let mut each_5 = Each::of(world, &rows).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let row = thing_6;
                    if !(contains(
                        world,
                        &Val::tuple([
                            world.get(&socket, "AF_INET").await?,
                            world.get(&socket, "AF_INET6").await?,
                        ]),
                        &world.get(&row, "family").await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    if (equal(
                        world,
                        &world
                            .call(
                                &ipaddress,
                                "ip_address",
                                Args::new([item(
                                    world,
                                    &world
                                        .call(
                                            &world.get(&row, "address").await?,
                                            "partition",
                                            Args::new([text("%")]),
                                        )
                                        .await?,
                                    &Val::Int(0),
                                )
                                .await?]),
                            )
                            .await?,
                        &wanted,
                    )
                    .await?)
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
            }
            found_1
        }))
    })
}

/// `hermes_platform.host.facts:os_family`
fn os_family(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world.look_up("sys:platform").await
    })
}

/// `hermes_platform.host.facts:machine_name`
fn machine_name(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .call(
                        &call(world, "platform:machine", Args::default()).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await
    })
}

/// `hermes_platform.host.facts:process_arch`
fn process_arch(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return world
                .call(
                    &world
                        .look_up("hermes_platform.host.facts:_WINDOWS_BUILD_ARCH")
                        .await?,
                    "get",
                    Args::new([
                        call(world, "sysconfig:get_platform", Args::default()).await?,
                        text("unknown"),
                    ]),
                )
                .await;
        }
        call(
            world,
            "hermes_platform.host.facts:normalize_arch",
            Args::new([call(
                world,
                "hermes_platform.host.facts:machine_name",
                Args::default(),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_platform.host.facts:windows_native_arch`
fn windows_native_arch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wow64_native = locals.take("wow64_native");
        let machine = locals.take("machine");
        Ok({
            let first_1 = world
                .call(
                    &world
                        .look_up("hermes_platform.host.facts:IMAGE_FILE_MACHINE")
                        .await?,
                    "get",
                    Args::new([{
                        let first_2 = wow64_native.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_platform.host.facts:normalize_arch",
                    Args::new([machine.clone()]),
                )
                .await?
            }
        })
    })
}

/// `hermes_platform.host.facts:_wow64_native_machine`
fn wow64_native_machine(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ctypes = world.look_up("ctypes").await?;
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let kernel32 = world
            .call(
                &ctypes,
                "WinDLL",
                Args::new([text("kernel32")]).with("use_last_error", Val::Bool(true)),
            )
            .await?;
        let probe = call(
            world,
            "builtins:getattr",
            Args::new([kernel32.clone(), text("IsWow64Process2"), Val::None]),
        )
        .await?;
        if probe.is_none() {
            return Ok(Val::None);
        }
        let new_1 = world.get(&wintypes, "HANDLE").await?;
        world
            .set(
                &world.get(&kernel32, "GetCurrentProcess").await?,
                "restype",
                new_1,
            )
            .await?;
        let new_2 = list(vec![]);
        world
            .set(
                &world.get(&kernel32, "GetCurrentProcess").await?,
                "argtypes",
                new_2,
            )
            .await?;
        world
            .set(
                &probe,
                "argtypes",
                list(vec![
                    world.get(&wintypes, "HANDLE").await?,
                    world
                        .call(
                            &ctypes,
                            "POINTER",
                            Args::new([world.get(&wintypes, "USHORT").await?]),
                        )
                        .await?,
                    world
                        .call(
                            &ctypes,
                            "POINTER",
                            Args::new([world.get(&wintypes, "USHORT").await?]),
                        )
                        .await?,
                ]),
            )
            .await?;
        world
            .set(&probe, "restype", world.get(&wintypes, "BOOL").await?)
            .await?;
        let process_machine = world
            .call(&wintypes, "USHORT", Args::new([Val::Int(0)]))
            .await?;
        let native_machine = world
            .call(&wintypes, "USHORT", Args::new([Val::Int(0)]))
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &probe,
                        "__call__",
                        Args::new([
                            world
                                .call(&kernel32, "GetCurrentProcess", Args::default())
                                .await?,
                            world
                                .call(&ctypes, "byref", Args::new([process_machine.clone()]))
                                .await?,
                            world
                                .call(&ctypes, "byref", Args::new([native_machine.clone()]))
                                .await?,
                        ]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok({
            let first_3 = world.get(&native_machine, "value").await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                Val::None
            }
        })
    })
}

/// `hermes_platform.host.facts:_darwin_translated`
fn darwin_translated(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "hermes_platform.host.facts:_sysctl_int",
                    Args::new([Val::from(vec![
                        115, 121, 115, 99, 116, 108, 46, 112, 114, 111, 99, 95, 116, 114, 97, 110,
                        115, 108, 97, 116, 101, 100,
                    ])]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?,
        ))
    })
}

/// `hermes_platform.host.facts:native_arch`
fn native_arch(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let mut wow64 = Val::None;
            let mut done_1 = block(async {
                wow64 = call(
                    world,
                    "hermes_platform.host.facts:_wow64_native_machine",
                    Args::default(),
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
                        world.name("builtins:OSError")?,
                        world.name("builtins:AttributeError")?,
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_1 = block(async {
                        wow64 = Val::None;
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
            return call(
                world,
                "hermes_platform.host.facts:windows_native_arch",
                Args::default().with("wow64_native", wow64.clone()).with(
                    "machine",
                    call(world, "platform:machine", Args::default()).await?,
                ),
            )
            .await;
        }
        if (equal(
            world,
            &world.look_up("sys:platform").await?,
            &text("darwin"),
        )
        .await?)
            && (equal(
                world,
                &call(
                    world,
                    "hermes_platform.host.facts:process_arch",
                    Args::default(),
                )
                .await?,
                &text("amd64"),
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_platform.host.facts:_darwin_translated",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(text("arm64"));
        }
        call(
            world,
            "hermes_platform.host.facts:process_arch",
            Args::default(),
        )
        .await
    })
}

/// `hermes_platform.host.facts:parse_cpuinfo`
fn parse_cpuinfo(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let device_tree_model = locals.take("device_tree_model");
        let mut line = Val::None;
        let mut each_1 =
            Each::of(world, &Val::tuple([text("model name"), text("Hardware")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            let mut each_3 = Each::of(
                world,
                &world.call(&text_, "splitlines", Args::default()).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                line = thing_4;
                if world
                    .is_true(
                        &world
                            .call(
                                &world.call(&line, "lower", Args::default()).await?,
                                "startswith",
                                Args::new([world.call(&key, "lower", Args::default()).await?]),
                            )
                            .await?,
                    )
                    .await?
                    && (contains(world, &line, &text(":")).await?)
                {
                    return world
                        .call(
                            &item(
                                world,
                                &world
                                    .call(&line, "split", Args::new([text(":"), Val::Int(1)]))
                                    .await?,
                                &Val::Int(1),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await;
                }
            }
        }
        world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &device_tree_model,
                                "replace",
                                Args::new([text("\u{0}"), text("")]),
                            )
                            .await?,
                        "replace",
                        Args::new([text("_"), text(" ")]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await
    })
}

/// `hermes_platform.host.facts:_read_text`
fn read_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let limit = locals.take("limit");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([path.clone(), text("r")])
                    .with("encoding", text("utf-8-sig"))
                    .with("errors", text("replace")),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let handle = entered_4;
                return Ok(Flow::Return(
                    world
                        .call(&handle, "read", Args::new([limit.clone()]))
                        .await?,
                ));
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

/// `hermes_platform.host.facts:_winreg_str`
fn winreg_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subkey = locals.take("subkey");
        let name = locals.take("name");
        let winreg = world.look_up("winreg").await?;
        let mut value = Val::None;
        let mut done_1 = block(async {
            let scope_2 = world
                .call(
                    &winreg,
                    "OpenKey",
                    Args::new([
                        world.get(&winreg, "HKEY_LOCAL_MACHINE").await?,
                        subkey.clone(),
                    ]),
                )
                .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let key = entered_4;
                value = item(
                    world,
                    &world
                        .call(
                            &winreg,
                            "QueryValueEx",
                            Args::new([key.clone(), name.clone()]),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?;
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
        world
            .call(
                &call(world, "builtins:str", Args::new([value.clone()])).await?,
                "strip",
                Args::default(),
            )
            .await
    })
}

/// `hermes_platform.host.facts:_sysctl_int`
fn sysctl_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mut ctypes = world.look_up("ctypes").await?;
        ctypes = world.look_up("ctypes").await?;
        let libc = world
            .call(
                &ctypes,
                "CDLL",
                Args::new([world
                    .call(
                        &world.get(&ctypes, "util").await?,
                        "find_library",
                        Args::new([text("c")]),
                    )
                    .await?]),
            )
            .await?;
        let value = world
            .call(&ctypes, "c_int", Args::new([Val::Int(0)]))
            .await?;
        let size = world
            .call(
                &ctypes,
                "c_size_t",
                Args::new([world
                    .call(
                        &ctypes,
                        "sizeof",
                        Args::new([world.get(&ctypes, "c_int").await?]),
                    )
                    .await?]),
            )
            .await?;
        if !equal(
            world,
            &world
                .call(
                    &libc,
                    "sysctlbyname",
                    Args::new([
                        name.clone(),
                        world
                            .call(&ctypes, "byref", Args::new([value.clone()]))
                            .await?,
                        world
                            .call(&ctypes, "byref", Args::new([size.clone()]))
                            .await?,
                        Val::None,
                        Val::Int(0),
                    ]),
                )
                .await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::None);
        }
        world.get(&value, "value").await
    })
}

/// `hermes_platform.host.facts:_sysctl_u64`
fn sysctl_u64(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mut ctypes = world.look_up("ctypes").await?;
        ctypes = world.look_up("ctypes").await?;
        let libc = world
            .call(
                &ctypes,
                "CDLL",
                Args::new([world
                    .call(
                        &world.get(&ctypes, "util").await?,
                        "find_library",
                        Args::new([text("c")]),
                    )
                    .await?]),
            )
            .await?;
        let value = world
            .call(&ctypes, "c_uint64", Args::new([Val::Int(0)]))
            .await?;
        let size = world
            .call(
                &ctypes,
                "c_size_t",
                Args::new([world
                    .call(
                        &ctypes,
                        "sizeof",
                        Args::new([world.get(&ctypes, "c_uint64").await?]),
                    )
                    .await?]),
            )
            .await?;
        if !equal(
            world,
            &world
                .call(
                    &libc,
                    "sysctlbyname",
                    Args::new([
                        name.clone(),
                        world
                            .call(&ctypes, "byref", Args::new([value.clone()]))
                            .await?,
                        world
                            .call(&ctypes, "byref", Args::new([size.clone()]))
                            .await?,
                        Val::None,
                        Val::Int(0),
                    ]),
                )
                .await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::None);
        }
        world.get(&value, "value").await
    })
}

/// `hermes_platform.host.facts:_sysctl_str`
fn sysctl_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mut ctypes = world.look_up("ctypes").await?;
        ctypes = world.look_up("ctypes").await?;
        let libc = world
            .call(
                &ctypes,
                "CDLL",
                Args::new([world
                    .call(
                        &world.get(&ctypes, "util").await?,
                        "find_library",
                        Args::new([text("c")]),
                    )
                    .await?]),
            )
            .await?;
        let size = world
            .call(&ctypes, "c_size_t", Args::new([Val::Int(0)]))
            .await?;
        if !equal(
            world,
            &world
                .call(
                    &libc,
                    "sysctlbyname",
                    Args::new([
                        name.clone(),
                        Val::None,
                        world
                            .call(&ctypes, "byref", Args::new([size.clone()]))
                            .await?,
                        Val::None,
                        Val::Int(0),
                    ]),
                )
                .await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(text(""));
        }
        let buffer = world
            .call(
                &ctypes,
                "create_string_buffer",
                Args::new([world.get(&size, "value").await?]),
            )
            .await?;
        if !equal(
            world,
            &world
                .call(
                    &libc,
                    "sysctlbyname",
                    Args::new([
                        name.clone(),
                        buffer.clone(),
                        world
                            .call(&ctypes, "byref", Args::new([size.clone()]))
                            .await?,
                        Val::None,
                        Val::Int(0),
                    ]),
                )
                .await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(text(""));
        }
        world
            .call(
                &world
                    .call(
                        &world.get(&buffer, "value").await?,
                        "decode",
                        Args::default().with("errors", text("replace")),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await
    })
}

/// `hermes_platform.host.facts:cpu_model`
fn cpu_model(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return call(
                world,
                "hermes_platform.host.facts:_winreg_str",
                Args::new([
                    world.look_up("hermes_platform.host.facts:_CPU_KEY").await?,
                    text("ProcessorNameString"),
                ]),
            )
            .await;
        }
        if equal(
            world,
            &world.look_up("sys:platform").await?,
            &text("darwin"),
        )
        .await?
        {
            return call(
                world,
                "hermes_platform.host.facts:_sysctl_str",
                Args::new([Val::from(vec![
                    109, 97, 99, 104, 100, 101, 112, 46, 99, 112, 117, 46, 98, 114, 97, 110, 100,
                    95, 115, 116, 114, 105, 110, 103,
                ])]),
            )
            .await;
        }
        call(
            world,
            "hermes_platform.host.facts:parse_cpuinfo",
            Args::new([call(
                world,
                "hermes_platform.host.facts:_read_text",
                Args::new([text("/proc/cpuinfo")]),
            )
            .await?])
            .with(
                "device_tree_model",
                call(
                    world,
                    "hermes_platform.host.facts:_read_text",
                    Args::new([text("/proc/device-tree/model"), Val::Int(512)]),
                )
                .await?,
            ),
        )
        .await
    })
}

/// `hermes_platform.host.facts:parse_cpuinfo_vendor`
fn parse_cpuinfo_vendor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let pairs = world
            .iterator(&list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world.call(&text_, "splitlines", Args::default()).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let line = thing_3;
                    if !(contains(world, &line, &text(":")).await?) {
                        continue;
                    }
                    all_1.push(
                        world
                            .call(&line, "split", Args::new([text(":"), Val::Int(1)]))
                            .await?,
                    );
                }
                all_1
            }))
            .await?;
        let fields = {
            let new_4 = NewDict::default();
            let mut each_5 = Each::of(world, &pairs).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let key = part_7;
                let value = part_8;
                new_4.put(
                    world.call(&key, "strip", Args::default()).await?,
                    world.call(&value, "strip", Args::default()).await?,
                );
            }
            new_4.done()
        };
        if world
            .is_true(
                &world
                    .call(&fields, "get", Args::new([text("vendor_id")]))
                    .await?,
            )
            .await?
        {
            return item(world, &fields, &text("vendor_id")).await;
        }
        let mut done_9 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("hermes_platform.host.facts:_ARM_IMPLEMENTERS")
                            .await?,
                        "get",
                        Args::new([
                            call(
                                world,
                                "builtins:int",
                                Args::new([
                                    world
                                        .call(
                                            &fields,
                                            "get",
                                            Args::new([text("CPU implementer"), text("")]),
                                        )
                                        .await?,
                                    Val::Int(16),
                                ]),
                            )
                            .await?,
                            text(""),
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:ValueError")?).await? {
                done_9 = block(async {
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_platform.host.facts:cpu_vendor`
fn cpu_vendor(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return call(
                world,
                "hermes_platform.host.facts:_winreg_str",
                Args::new([
                    world.look_up("hermes_platform.host.facts:_CPU_KEY").await?,
                    text("VendorIdentifier"),
                ]),
            )
            .await;
        }
        if equal(
            world,
            &world.look_up("sys:platform").await?,
            &text("darwin"),
        )
        .await?
        {
            return Ok(
                if equal(
                    world,
                    &call(
                        world,
                        "hermes_platform.host.facts:native_arch",
                        Args::default(),
                    )
                    .await?,
                    &text("arm64"),
                )
                .await?
                {
                    text("Apple")
                } else {
                    call(
                        world,
                        "hermes_platform.host.facts:_sysctl_str",
                        Args::new([Val::from(vec![
                            109, 97, 99, 104, 100, 101, 112, 46, 99, 112, 117, 46, 118, 101, 110,
                            100, 111, 114,
                        ])]),
                    )
                    .await?
                },
            );
        }
        call(
            world,
            "hermes_platform.host.facts:parse_cpuinfo_vendor",
            Args::new([call(
                world,
                "hermes_platform.host.facts:_read_text",
                Args::new([text("/proc/cpuinfo")]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_platform.host.facts:parse_meminfo_total`
fn parse_meminfo_total(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let mut fields = Val::None;
        let mut each_1 = Each::of(
            world,
            &world.call(&text_, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            if world
                .is_true(
                    &world
                        .call(&line, "startswith", Args::new([text("MemTotal:")]))
                        .await?,
                )
                .await?
            {
                fields = world.call(&line, "split", Args::default()).await?;
                if (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([fields.clone()])).await?,
                    &Val::Int(2),
                    std::cmp::Ordering::is_ge,
                )
                .await?)
                    && world
                        .is_true(
                            &world
                                .call(
                                    &item(world, &fields, &Val::Int(1)).await?,
                                    "isdigit",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?
                {
                    return op(
                        world,
                        Op::Mul,
                        &call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &fields, &Val::Int(1)).await?]),
                        )
                        .await?,
                        &Val::Int(1024),
                    )
                    .await;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_platform.host.facts:ram_total_bytes`
fn ram_total_bytes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_platform.host.facts:_windows_ram_total",
                        Args::default(),
                    )
                    .await?,
                ));
            }
            if equal(
                world,
                &world.look_up("sys:platform").await?,
                &text("darwin"),
            )
            .await?
            {
                return Ok(Flow::Return({
                    let first_2 = call(
                        world,
                        "hermes_platform.host.facts:_sysctl_u64",
                        Args::new([Val::from(vec![
                            104, 119, 46, 109, 101, 109, 115, 105, 122, 101,
                        ])]),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::None
                    }
                }));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:OSError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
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
        call(
            world,
            "hermes_platform.host.facts:parse_meminfo_total",
            Args::new([call(
                world,
                "hermes_platform.host.facts:_read_text",
                Args::new([text("/proc/meminfo"), Val::Int(4096)]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_platform.host.facts:classify_gpu_vendors`
fn classify_gpu_vendors(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let vendor_ids = locals.take("vendor_ids");
        if world.is_true(&vendor_ids).await?
            && !({
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &vendor_ids).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let v = thing_4;
                    if (world
                        .is_true(&world.call(&v, "strip", Args::default()).await?)
                        .await?)
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            })
        {
            return Ok(text("unknown"));
        }
        let found = set(world, {
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &vendor_ids).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let v = thing_7;
                all_5.push(
                    world
                        .call(
                            &world
                                .look_up("hermes_platform.host.facts:_GPU_PCI_VENDORS")
                                .await?,
                            "get",
                            Args::new([world
                                .call(
                                    &world
                                        .call(
                                            &world.call(&v, "strip", Args::default()).await?,
                                            "lower",
                                            Args::default(),
                                        )
                                        .await?,
                                    "removeprefix",
                                    Args::new([text("0x")]),
                                )
                                .await?]),
                        )
                        .await?,
                );
            }
            all_5
        })
        .await?;
        Ok({
            let mut found_8 = None;
            let mut each_10 = Each::of(
                world,
                &world
                    .look_up("hermes_platform.host.facts:_GPU_PRIORITY")
                    .await?,
            )
            .await?;
            'search_9: while let Some(thing_11) = each_10.next(world).await? {
                let name = thing_11;
                if !(contains(world, &found, &name).await?) {
                    continue;
                }
                found_8 = Some(name.clone());
                break 'search_9;
            }
            match found_8 {
                Some(found_8) => found_8,
                None => text("none"),
            }
        })
    })
}

/// `hermes_platform.host.facts:_linux_gpu_vendor_ids`
fn linux_gpu_vendor_ids(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = text("/sys/class/drm");
        let mut entries = Val::None;
        let mut done_1 = block(async {
            entries = item(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([call(world, "os:listdir", Args::new([root.clone()])).await?]),
                )
                .await?,
                &slice(
                    world,
                    Val::None,
                    op(
                        world,
                        Op::Mul,
                        &world
                            .look_up("hermes_platform.host.facts:_GPU_SCAN_LIMIT")
                            .await?,
                        &Val::Int(4),
                    )
                    .await?,
                    Val::None,
                )
                .await?,
            )
            .await?;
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
        let cards = item(
            world,
            &list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &entries).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let e = thing_5;
                    if !(world
                        .is_true(
                            &world
                                .call(&e, "startswith", Args::new([text("card")]))
                                .await?,
                        )
                        .await?
                        && (!contains(world, &e, &text("-")).await?))
                    {
                        continue;
                    }
                    all_3.push(e.clone());
                }
                all_3
            }),
            &slice(
                world,
                Val::None,
                world
                    .look_up("hermes_platform.host.facts:_GPU_SCAN_LIMIT")
                    .await?,
                Val::None,
            )
            .await?,
        )
        .await?;
        Ok(list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &cards).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let card = thing_8;
                all_6.push(
                    world
                        .call(
                            &call(
                                world,
                                "hermes_platform.host.facts:_read_text",
                                Args::new([
                                    {
                                        let mut shown_9 = String::new();
                                        shown_9 += &shown(world, &root, ' ', "").await?;
                                        shown_9.push_str("/");
                                        shown_9 += &shown(world, &card, ' ', "").await?;
                                        shown_9.push_str("/device/vendor");
                                        Val::from(shown_9)
                                    },
                                    Val::Int(16),
                                ]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                );
            }
            all_6
        }))
    })
}

/// `hermes_platform.host.facts:_hex_after`
fn hex_after(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let tag = locals.take("tag");
        Ok(if contains(world, &text_, &tag).await? {
            item(
                world,
                &item(
                    world,
                    &world
                        .call(&text_, "split", Args::new([tag.clone(), Val::Int(1)]))
                        .await?,
                    &Val::Int(1),
                )
                .await?,
                &slice(world, Val::None, Val::Int(4), Val::None).await?,
            )
            .await?
        } else {
            text("")
        })
    })
}

/// `hermes_platform.host.facts:parse_windows_display_adapters`
fn parse_windows_display_adapters(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let adapters = list(vec![]);
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let subkey = part_3;
            let matching_id = part_4;
            let description = part_5;
            let upper = world.call(&matching_id, "upper", Args::default()).await?;
            if contains(world, &upper, &text("VEN_")).await? {
                world
                    .call(
                        &adapters,
                        "append",
                        Args::new([Val::tuple([
                            call(
                                world,
                                "hermes_platform.host.facts:_hex_after",
                                Args::new([upper.clone(), text("VEN_")]),
                            )
                            .await?,
                            call(
                                world,
                                "hermes_platform.host.facts:_hex_after",
                                Args::new([upper.clone(), text("DEV_")]),
                            )
                            .await?,
                            description.clone(),
                        ])]),
                    )
                    .await?;
            } else if world
                .is_true(&world.call(&subkey, "isdigit", Args::default()).await?)
                .await?
                && !world.is_true(&matching_id).await?
            {
                world
                    .call(
                        &adapters,
                        "append",
                        Args::new([Val::tuple([text(""), text(""), description.clone()])]),
                    )
                    .await?;
            }
        }
        Ok(adapters.clone())
    })
}

/// `hermes_platform.host.facts:_windows_display_adapters`
fn windows_display_adapters(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let winreg = world.look_up("winreg").await?;
        let rows = list(vec![]);
        let mut done_1 = block(async {
            let scope_2 = world
                .call(
                    &winreg,
                    "OpenKey",
                    Args::new([
                        world.get(&winreg, "HKEY_LOCAL_MACHINE").await?,
                        world
                            .look_up("hermes_platform.host.facts:_DISPLAY_CLASS_KEY")
                            .await?,
                    ]),
                )
                .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let root = entered_4;
                let mut subkey = Val::None;
                let mut each_5 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:range",
                        Args::new([world
                            .look_up("hermes_platform.host.facts:_GPU_SCAN_LIMIT")
                            .await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let index = thing_6;
                    let mut done_7 = block(async {
                        subkey = world
                            .call(&winreg, "EnumKey", Args::new([root.clone(), index.clone()]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_8) = &done_7 {
                        let error_8 = error_8.clone();
                        if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                            done_7 = block(async {
                                return Ok(Flow::Break);
                            })
                            .await;
                        }
                    }
                    match done_7? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                    let path = {
                        let mut shown_9 = String::new();
                        shown_9 += &shown(
                            world,
                            &world
                                .look_up("hermes_platform.host.facts:_DISPLAY_CLASS_KEY")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_9.push_str("\\");
                        shown_9 += &shown(world, &subkey, ' ', "").await?;
                        Val::from(shown_9)
                    };
                    world
                        .call(
                            &rows,
                            "append",
                            Args::new([Val::tuple([
                                subkey.clone(),
                                call(
                                    world,
                                    "hermes_platform.host.facts:_winreg_str",
                                    Args::new([path.clone(), text("MatchingDeviceId")]),
                                )
                                .await?,
                                call(
                                    world,
                                    "hermes_platform.host.facts:_winreg_str",
                                    Args::new([path.clone(), text("DriverDesc")]),
                                )
                                .await?,
                            ])]),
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
        if let Err(error_10) = &done_1 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:OSError")?).await? {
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
        call(
            world,
            "builtins:tuple",
            Args::new([call(
                world,
                "hermes_platform.host.facts:parse_windows_display_adapters",
                Args::new([rows.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_platform.host.facts:gpu_class`
fn gpu_class(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut vendors = Val::None;
        let mut done_1 = block(async {
            if equal(
                world,
                &world.look_up("sys:platform").await?,
                &text("darwin"),
            )
            .await?
            {
                if equal(
                    world,
                    &call(
                        world,
                        "hermes_platform.host.facts:native_arch",
                        Args::default(),
                    )
                    .await?,
                    &text("arm64"),
                )
                .await?
                {
                    return Ok(Flow::Return(text("apple_silicon")));
                }
                vendors = world
                    .call(
                        &world
                            .look_up("hermes_platform.host.facts:darwin_pci")
                            .await?,
                        "display_vendor_ids",
                        Args::default(),
                    )
                    .await?;
            } else if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                let adapters = call(
                    world,
                    "hermes_platform.host.facts:_windows_display_adapters",
                    Args::default(),
                )
                .await?;
                vendors = if adapters.is_none() {
                    Val::None
                } else {
                    list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(world, &adapters).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let [part_5, part_6, part_7] = unpack(world, &thing_4).await?;
                            let vendor = part_5;
                            let _unused = part_6;
                            let _unused = part_7;
                            all_2.push(vendor.clone());
                        }
                        all_2
                    })
                };
            } else if world
                .is_true(
                    &call(
                        world,
                        "posixpath:exists",
                        Args::new([text("/proc/driver/nvidia/version")]),
                    )
                    .await?,
                )
                .await?
                || world
                    .is_true(
                        &call(
                            world,
                            "posixpath:exists",
                            Args::new([world
                                .look_up("hermes_platform.host.facts:_WSL_NVIDIA_CUDA")
                                .await?]),
                        )
                        .await?,
                    )
                    .await?
            {
                return Ok(Flow::Return(text("nvidia")));
            } else {
                vendors = call(
                    world,
                    "hermes_platform.host.facts:_linux_gpu_vendor_ids",
                    Args::default(),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(
                world,
                &error_8,
                &Val::tuple([
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:OSError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(text("unknown")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(if vendors.is_none() {
            text("unknown")
        } else {
            call(
                world,
                "hermes_platform.host.facts:classify_gpu_vendors",
                Args::new([vendors.clone()]),
            )
            .await?
        })
    })
}

/// `hermes_platform.host.facts:parse_nvidia_gpu_model`
fn parse_nvidia_gpu_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let information = locals.take("information");
        let mut each_1 = Each::of(
            world,
            &world
                .call(&information, "splitlines", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            if world
                .is_true(
                    &world
                        .call(&line, "startswith", Args::new([text("Model:")]))
                        .await?,
                )
                .await?
            {
                return world
                    .call(
                        &item(
                            world,
                            &world
                                .call(&line, "split", Args::new([text(":"), Val::Int(1)]))
                                .await?,
                            &Val::Int(1),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await;
            }
        }
        Ok(text(""))
    })
}

/// `hermes_platform.host.facts:_pci_id`
fn pci_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let device_hex = locals.take("device_hex");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                op(
                    world,
                    Op::Or,
                    &op(
                        world,
                        Op::Left,
                        &call(
                            world,
                            "builtins:int",
                            Args::new([device_hex.clone(), Val::Int(16)]),
                        )
                        .await?,
                        &Val::Int(16),
                    )
                    .await?,
                    &world
                        .look_up("hermes_platform.host.facts:_NVIDIA_PCI_VENDOR")
                        .await?,
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_platform.host.facts:nvidia_gpus_from_adapters`
fn nvidia_gpus_from_adapters(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapters = locals.take("adapters");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &adapters).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
                    let vendor = part_4;
                    let device = part_5;
                    let description = part_6;
                    if !(equal(
                        world,
                        &world.call(&vendor, "lower", Args::default()).await?,
                        &text("10de"),
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_1.push(
                        call(
                            world,
                            "hermes_platform.host.facts:NvidiaGpu",
                            Args::new([
                                description.clone(),
                                call(
                                    world,
                                    "hermes_platform.host.facts:_pci_id",
                                    Args::new([device.clone()]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_platform.host.facts:_linux_nvidia_gpus`
fn linux_nvidia_gpus(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut buses = Val::None;
        let mut done_1 = block(async {
            buses = item(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([call(
                        world,
                        "os:listdir",
                        Args::new([world
                            .look_up("hermes_platform.host.facts:_NVIDIA_PROC_GPUS")
                            .await?]),
                    )
                    .await?]),
                )
                .await?,
                &slice(
                    world,
                    Val::None,
                    world
                        .look_up("hermes_platform.host.facts:_GPU_SCAN_LIMIT")
                        .await?,
                    Val::None,
                )
                .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let gpus = world.iterator(&list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &buses).await?;
while let Some(thing_5) = each_4.next(world).await? {
let bus = thing_5;
all_3.push(call(world, "hermes_platform.host.facts:NvidiaGpu", Args::new([call(world, "hermes_platform.host.facts:parse_nvidia_gpu_model", Args::new([call(world, "hermes_platform.host.facts:_read_text", Args::new([{ let mut shown_6 = String::new();
shown_6 += &shown(world, &world.look_up("hermes_platform.host.facts:_NVIDIA_PROC_GPUS").await?, ' ', "").await?;
shown_6.push_str("/");
shown_6 += &shown(world, &bus, ' ', "").await?;
shown_6.push_str("/information");
Val::from(shown_6) }, Val::Int(4096)])).await?])).await?, call(world, "hermes_platform.host.facts:_pci_id", Args::new([world.call(&world.call(&call(world, "hermes_platform.host.facts:_read_text", Args::new([{ let mut shown_7 = String::new();
shown_7 += &shown(world, &world.look_up("hermes_platform.host.facts:_SYS_PCI_DEVICES").await?, ' ', "").await?;
shown_7.push_str("/");
shown_7 += &shown(world, &bus, ' ', "").await?;
shown_7.push_str("/device");
Val::from(shown_7) }, Val::Int(16)])).await?, "strip", Args::default()).await?, "removeprefix", Args::new([text("0x")])).await?])).await?])).await?);
}
all_3 })).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &gpus).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let gpu = thing_10;
                    if !(world.is_true(&world.get(&gpu, "name").await?).await?) {
                        continue;
                    }
                    all_8.push(gpu.clone());
                }
                all_8
            })]),
        )
        .await
    })
}

/// `hermes_platform.host.facts:nvidia_gpus`
fn nvidia_gpus(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let mut done_1 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_platform.host.facts:nvidia_gpus_from_adapters",
                        Args::new([call(
                            world,
                            "builtins:list",
                            Args::new([{
                                let first_2 = call(
                                    world,
                                    "hermes_platform.host.facts:_windows_display_adapters",
                                    Args::default(),
                                )
                                .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    Val::tuple([])
                                }
                            }]),
                        )
                        .await?]),
                    )
                    .await?,
                ));
            })
            .await;
            if let Err(error_3) = &done_1 {
                let error_3 = error_3.clone();
                if takes(
                    world,
                    &error_3,
                    &Val::tuple([
                        world.name("builtins:AttributeError")?,
                        world.name("builtins:OSError")?,
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_1 = block(async {
                        return Ok(Flow::Return(Val::tuple([])));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(
            if world
                .is_true(&call(world, "sys:platform.startswith", Args::new([text("linux")])).await?)
                .await?
            {
                call(
                    world,
                    "hermes_platform.host.facts:_linux_nvidia_gpus",
                    Args::default(),
                )
                .await?
            } else {
                Val::tuple([])
            },
        )
    })
}

/// `hermes_platform.host.facts:_windows_session_id`
fn windows_session_id(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ctypes = world.look_up("ctypes").await?;
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let kernel32 = world
            .call(
                &ctypes,
                "WinDLL",
                Args::new([text("kernel32")]).with("use_last_error", Val::Bool(true)),
            )
            .await?;
        let session_id = world.call(&wintypes, "DWORD", Args::default()).await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &kernel32,
                        "ProcessIdToSessionId",
                        Args::new([
                            world
                                .call(&kernel32, "GetCurrentProcessId", Args::default())
                                .await?,
                            world
                                .call(&ctypes, "byref", Args::new([session_id.clone()]))
                                .await?,
                        ]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        world.get(&session_id, "value").await
    })
}

/// `hermes_platform.host.facts:windows_session_id`
fn windows_session_id_2(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_platform.host.facts:_windows_session_id",
                    Args::default(),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:OSError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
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
        Ok(Val::None)
    })
}

/// `hermes_platform.host.facts:_windows_interactive_session`
fn windows_interactive_session(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ctypes = world.look_up("ctypes").await?;
        let session_id = call(
            world,
            "hermes_platform.host.facts:_windows_session_id",
            Args::default(),
        )
        .await?;
        if !world.is_true(&session_id).await? {
            return Ok(Val::Bool(false));
        }
        let kernel32 = world
            .call(
                &ctypes,
                "WinDLL",
                Args::new([text("kernel32")]).with("use_last_error", Val::Bool(true)),
            )
            .await?;
        let active_session = world
            .call(&kernel32, "WTSGetActiveConsoleSessionId", Args::default())
            .await?;
        if (!equal(world, &active_session, &Val::Int(4_294_967_295)).await?)
            && (equal(world, &active_session, &session_id).await?)
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(&kernel32, "GetProcessWindowStation", Args::default())
                .await?]),
        )
        .await
    })
}

/// `hermes_platform.host.facts:interactive_session`
fn interactive_session(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let mut done_1 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_platform.host.facts:_windows_interactive_session",
                        Args::default(),
                    )
                    .await?,
                ));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &Val::tuple([
                        world.name("builtins:AttributeError")?,
                        world.name("builtins:OSError")?,
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_1 = block(async {
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if world
            .is_true(&call(world, "sys:platform.startswith", Args::new([text("linux")])).await?)
            .await?
        {
            let session_id = world
                .call(
                    &call(
                        world,
                        "hermes_platform.host.facts:_read_text",
                        Args::new([text("/proc/self/sessionid"), Val::Int(64)]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            return call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_5 = session_id.clone();
                    if world.is_true(&first_5).await? {
                        {
                            let first_4 =
                                Val::Bool(!equal(world, &session_id, &text("4294967295")).await?);
                            if world.is_true(&first_4).await? {
                                call(
                                    world,
                                    "posixpath:isdir",
                                    Args::new([{
                                        let mut shown_3 = String::new();
                                        shown_3.push_str("/run/user/");
                                        shown_3 += &shown(
                                            world,
                                            &call(world, "os:getuid", Args::default()).await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        Val::from(shown_3)
                                    }]),
                                )
                                .await?
                            } else {
                                first_4
                            }
                        }
                    } else {
                        first_5
                    }
                }]),
            )
            .await;
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_platform.host.facts:clear_caches`
fn clear_caches(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                world
                    .look_up("hermes_platform.host.facts:os_family")
                    .await?,
                world
                    .look_up("hermes_platform.host.facts:machine_name")
                    .await?,
                world
                    .look_up("hermes_platform.host.facts:process_arch")
                    .await?,
                world
                    .look_up("hermes_platform.host.facts:native_arch")
                    .await?,
                world
                    .look_up("hermes_platform.host.facts:cpu_model")
                    .await?,
                world
                    .look_up("hermes_platform.host.facts:cpu_vendor")
                    .await?,
                world
                    .look_up("hermes_platform.host.facts:ram_total_bytes")
                    .await?,
                world
                    .look_up("hermes_platform.host.facts:gpu_class")
                    .await?,
                world
                    .look_up("hermes_platform.host.facts:nvidia_gpus")
                    .await?,
                world
                    .look_up("hermes_platform.host.facts:_windows_display_adapters")
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let fact = thing_2;
            world.call(&fact, "cache_clear", Args::default()).await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_platform.host.facts:normalize_arch", normalize_arch),
    code!(
        "hermes_platform.host.facts:has_interface_address",
        has_interface_address
    ),
    code!("hermes_platform.host.facts:os_family", os_family),
    code!("hermes_platform.host.facts:machine_name", machine_name),
    code!("hermes_platform.host.facts:process_arch", process_arch),
    code!(
        "hermes_platform.host.facts:windows_native_arch",
        windows_native_arch
    ),
    code!(
        "hermes_platform.host.facts:_wow64_native_machine",
        wow64_native_machine
    ),
    code!(
        "hermes_platform.host.facts:_darwin_translated",
        darwin_translated
    ),
    code!("hermes_platform.host.facts:native_arch", native_arch),
    code!("hermes_platform.host.facts:parse_cpuinfo", parse_cpuinfo),
    code!("hermes_platform.host.facts:_read_text", read_text),
    code!("hermes_platform.host.facts:_winreg_str", winreg_str),
    code!("hermes_platform.host.facts:_sysctl_int", sysctl_int),
    code!("hermes_platform.host.facts:_sysctl_u64", sysctl_u64),
    code!("hermes_platform.host.facts:_sysctl_str", sysctl_str),
    code!("hermes_platform.host.facts:cpu_model", cpu_model),
    code!(
        "hermes_platform.host.facts:parse_cpuinfo_vendor",
        parse_cpuinfo_vendor
    ),
    code!("hermes_platform.host.facts:cpu_vendor", cpu_vendor),
    code!(
        "hermes_platform.host.facts:parse_meminfo_total",
        parse_meminfo_total
    ),
    code!(
        "hermes_platform.host.facts:ram_total_bytes",
        ram_total_bytes
    ),
    code!(
        "hermes_platform.host.facts:classify_gpu_vendors",
        classify_gpu_vendors
    ),
    code!(
        "hermes_platform.host.facts:_linux_gpu_vendor_ids",
        linux_gpu_vendor_ids
    ),
    code!("hermes_platform.host.facts:_hex_after", hex_after),
    code!(
        "hermes_platform.host.facts:parse_windows_display_adapters",
        parse_windows_display_adapters
    ),
    code!(
        "hermes_platform.host.facts:_windows_display_adapters",
        windows_display_adapters
    ),
    code!("hermes_platform.host.facts:gpu_class", gpu_class),
    code!(
        "hermes_platform.host.facts:parse_nvidia_gpu_model",
        parse_nvidia_gpu_model
    ),
    code!("hermes_platform.host.facts:_pci_id", pci_id),
    code!(
        "hermes_platform.host.facts:nvidia_gpus_from_adapters",
        nvidia_gpus_from_adapters
    ),
    code!(
        "hermes_platform.host.facts:_linux_nvidia_gpus",
        linux_nvidia_gpus
    ),
    code!("hermes_platform.host.facts:nvidia_gpus", nvidia_gpus),
    code!(
        "hermes_platform.host.facts:_windows_session_id",
        windows_session_id
    ),
    code!(
        "hermes_platform.host.facts:windows_session_id",
        windows_session_id_2
    ),
    code!(
        "hermes_platform.host.facts:_windows_interactive_session",
        windows_interactive_session
    ),
    code!(
        "hermes_platform.host.facts:interactive_session",
        interactive_session
    ),
    code!("hermes_platform.host.facts:clear_caches", clear_caches),
];
