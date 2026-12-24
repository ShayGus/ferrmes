//! `plugins.platforms.whatsapp.adapter` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.whatsapp.adapter:_kill_port_process`
fn kill_port_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let port = locals.take("port");
        let signalled = list(vec![]);
        let mut pid = Val::None;
        let scope_1 = call(
            world,
            "plugins.platforms.whatsapp.adapter:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let mut windows_hide_flags = Val::None;
let mut each_3 = Each::of(world, &call(world, "plugins.platforms.whatsapp.adapter:_port_listener_pids", Args::new([port.clone()])).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
pid = thing_4;
if (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?) || !(world.is_true(&call(world, "plugins.platforms.whatsapp.adapter:_pid_looks_like_node_bridge", Args::new([pid.clone()])).await?).await?) {
world.call(&world.look_up("plugins.platforms.whatsapp.adapter:logger").await?, "warning", Args::new([text("[whatsapp] Not killing PID %s on port %d: process is not a node bridge (or identity unverifiable)"), pid.clone(), port.clone()])).await?;
continue;
}
if world.is_true(&world.look_up("plugins.platforms.whatsapp.adapter:_IS_WINDOWS").await?).await? {
windows_hide_flags = world.look_up("hermes_cli._subprocess_compat:windows_hide_flags").await?;
let scope_5 = call(world, "plugins.platforms.whatsapp.adapter:suppress", Args::new([world.look_up("subprocess:SubprocessError").await?])).await?;
enter(world, &scope_5).await?;
let done_6 = block(async {
call(world, "subprocess:run", Args::new([list(vec![text("taskkill"), text("/PID"), call(world, "builtins:str", Args::new([pid.clone()])).await?, text("/F")])]).with("capture_output", Val::Bool(true)).with("stdin", world.look_up("subprocess:DEVNULL").await?).with("timeout", Val::Int(5)).with("creationflags", world.call(&windows_hide_flags, "__call__", Args::default()).await?).with("check", Val::Bool(false))).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_5, done_6).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
Flow::Break => break,
Flow::Continue => continue,
}
}
else {
let scope_7 = call(world, "plugins.platforms.whatsapp.adapter:suppress", Args::new([world.name("builtins:OSError")?])).await?;
enter(world, &scope_7).await?;
let done_8 = block(async {
call(world, "os:kill", Args::new([pid.clone(), world.look_up("signal:SIGTERM").await?])).await?;
world.call(&signalled, "append", Args::new([pid.clone()])).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_7, done_8).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
Flow::Break => break,
Flow::Continue => continue,
}
}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&signalled).await? {
            return Ok(Val::None);
        }
        let survivors = call(
            world,
            "plugins.platforms.whatsapp.adapter:_wait_pids_exit",
            Args::new([signalled.clone()]),
        )
        .await?;
        let mut each_9 = Each::of(world, &survivors).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            pid = thing_10;
            if !(world
                .is_true(
                    &call(
                        world,
                        "plugins.platforms.whatsapp.adapter:_pid_looks_like_node_bridge",
                        Args::new([pid.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                world.call(&world.look_up("plugins.platforms.whatsapp.adapter:logger").await?, "warning", Args::new([text("[whatsapp] Not SIGKILLing PID %s on port %d: identity no longer verifiable"), pid.clone(), port.clone()])).await?;
                continue;
            }
            let scope_11 = call(
                world,
                "plugins.platforms.whatsapp.adapter:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_11).await?;
            let done_12 = block(async {
call(world, "os:kill", Args::new([pid.clone(), world.look_up("plugins.platforms.whatsapp.adapter:_SIGKILL").await?])).await?;
world.call(&world.look_up("plugins.platforms.whatsapp.adapter:logger").await?, "warning", Args::new([text("[whatsapp] SIGKILLed node bridge PID %d on port %d after it ignored SIGTERM"), pid.clone(), port.clone()])).await?;
Ok(Flow::Next)
}).await;
            match leave(world, &scope_11, done_12).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        call(
            world,
            "plugins.platforms.whatsapp.adapter:_wait_pids_exit",
            Args::new([survivors.clone()]).with("timeout", Val::Float(1.0)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.whatsapp.adapter:_terminate_bridge_process`
fn terminate_bridge_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let force = locals.take("force");
        let action = if world.is_true(&force).await? {
            text("kill")
        } else {
            text("terminate")
        };
        if world
            .is_true(
                &world
                    .look_up("plugins.platforms.whatsapp.adapter:_IS_WINDOWS")
                    .await?,
            )
            .await?
        {
            let mut result = Val::None;
            let mut done_1 = block(async {
                result = call(
                    world,
                    "subprocess:run",
                    Args::new([op(
                        world,
                        Op::Add,
                        &list(vec![
                            text("taskkill"),
                            text("/PID"),
                            call(
                                world,
                                "builtins:str",
                                Args::new([world.get(&proc, "pid").await?]),
                            )
                            .await?,
                            text("/T"),
                        ]),
                        &if world.is_true(&force).await? {
                            list(vec![text("/F")])
                        } else {
                            list(vec![])
                        },
                    )
                    .await?])
                    .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                    .with("capture_output", Val::Bool(true))
                    .with("text", Val::Bool(true))
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace"))
                    .with("timeout", Val::Int(10))
                    .with("check", Val::Bool(false)),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(
                            world
                                .call(
                                    &call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([proc.clone(), action.clone()]),
                                    )
                                    .await?,
                                    "__call__",
                                    Args::default(),
                                )
                                .await?,
                        ));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !equal(
                world,
                &world.get(&result, "returncode").await?,
                &Val::Int(0),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:OSError",
                        Args::new([{
                            let first_4 = world
                                .call(
                                    &{
                                        let first_6 = world.get(&result, "stderr").await?;
                                        if world.is_true(&first_6).await? {
                                            first_6
                                        } else {
                                            {
                                                let first_5 = world.get(&result, "stdout").await?;
                                                if world.is_true(&first_5).await? {
                                                    first_5
                                                } else {
                                                    text("")
                                                }
                                            }
                                        }
                                    },
                                    "strip",
                                    Args::default(),
                                )
                                .await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                {
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("taskkill failed for PID ");
                                    shown_3 +=
                                        &shown(world, &world.get(&proc, "pid").await?, ' ', "")
                                            .await?;
                                    Val::from(shown_3)
                                }
                            }
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Val::None);
        }
        let psutil = world.look_up("psutil").await?;
        let scope_7 = call(
            world,
            "plugins.platforms.whatsapp.adapter:suppress",
            Args::new([world.get(&psutil, "NoSuchProcess").await?]),
        )
        .await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            let parent = world
                .call(
                    &psutil,
                    "Process",
                    Args::new([world.get(&proc, "pid").await?]),
                )
                .await?;
            let mut each_9 = Each::of(
                world,
                &world
                    .call(
                        &parent,
                        "children",
                        Args::default().with("recursive", Val::Bool(true)),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let child = thing_10;
                let scope_11 = call(
                    world,
                    "plugins.platforms.whatsapp.adapter:suppress",
                    Args::new([world.get(&psutil, "NoSuchProcess").await?]),
                )
                .await?;
                enter(world, &scope_11).await?;
                let done_12 = block(async {
                    world
                        .call(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([child.clone(), action.clone()]),
                            )
                            .await?,
                            "__call__",
                            Args::default(),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_11, done_12).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            world
                .call(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([parent.clone(), action.clone()]),
                    )
                    .await?,
                    "__call__",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.whatsapp.adapter:_bridge_auth_proof`
fn bridge_auth_proof(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let challenge = locals.take("challenge");
        let hashlib = world.look_up("hashlib").await?;
        let hmac = world.look_up("hmac").await?;
        world
            .call(
                &world
                    .call(
                        &hmac,
                        "new",
                        Args::new([
                            world
                                .call(&token, "encode", Args::new([text("utf-8")]))
                                .await?,
                            world
                                .call(&challenge, "encode", Args::new([text("utf-8")]))
                                .await?,
                            world.get(&hashlib, "sha256").await?,
                        ]),
                    )
                    .await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `plugins.platforms.whatsapp.adapter:_authenticated_bridge_health`
fn authenticated_bridge_health(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let base_url = locals.take("base_url");
        let token = locals.take("token");
        let timeout = locals.take("timeout");
        let hmac = world.look_up("hmac").await?;
        let secrets = world.look_up("secrets").await?;
        let aiohttp = world.look_up("aiohttp").await?;
        let challenge = world
            .call(&secrets, "token_urlsafe", Args::new([Val::Int(24)]))
            .await?;
        let mut resp = Val::None;
        let mut proof = Val::None;
        let scope_1 = world
            .call(
                &session,
                "get",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3 += &shown(world, &base_url, ' ', "").await?;
                    shown_3.push_str("/auth-proof");
                    Val::from(shown_3)
                }])
                .with("headers", {
                    let new_4 = NewDict::default();
                    new_4.put(text("X-Hermes-Bridge-Challenge"), challenge.clone());
                    new_4.done()
                })
                .with("timeout", timeout.clone()),
            )
            .await?;
        let entered_5 = enter_async(world, &scope_1).await?;
        let done_2 = block(async {
            resp = entered_5;
            if !equal(world, &world.get(&resp, "status").await?, &Val::Int(200)).await? {
                return Ok(Flow::Return(Val::tuple([Val::Bool(false), Val::None])));
            }
            let mut done_6 = block(async {
                proof = world
                    .call(
                        &world
                            .wait(world.call(&resp, "json", Args::default()).await?)
                            .await?,
                        "get",
                        Args::new([text("authProof")]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:TimeoutError")?).await? {
                    done_6 = block(async {
                        return Err(error_7.clone());
                    })
                    .await;
                } else if takes(
                    world,
                    &error_7,
                    &Val::tuple([
                        world.get(&aiohttp, "ClientError").await?,
                        world.name("builtins:ValueError")?,
                        world.name("builtins:AttributeError")?,
                    ]),
                )
                .await?
                {
                    done_6 = block(async {
                        return Ok(Flow::Return(Val::tuple([Val::Bool(false), Val::None])));
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave_async(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let expected = world
            .call(
                &call(
                    world,
                    "plugins.platforms.whatsapp.adapter:_bridge_auth_proof",
                    Args::new([token.clone(), challenge.clone()]),
                )
                .await?,
                "encode",
                Args::new([text("utf-8")]),
            )
            .await?;
        if !(world
            .is_instance(&proof, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &hmac,
                            "compare_digest",
                            Args::new([
                                world
                                    .call(
                                        &proof,
                                        "encode",
                                        Args::new([text("utf-8"), text("surrogatepass")]),
                                    )
                                    .await?,
                                expected.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::tuple([Val::Bool(false), Val::None]));
        }
        let scope_8 = world
            .call(
                &session,
                "get",
                Args::new([{
                    let mut shown_10 = String::new();
                    shown_10 += &shown(world, &base_url, ' ', "").await?;
                    shown_10.push_str("/health");
                    Val::from(shown_10)
                }])
                .with(
                    "headers",
                    call(
                        world,
                        "plugins.platforms.whatsapp.adapter:_bridge_auth_headers",
                        Args::new([token.clone()]),
                    )
                    .await?,
                )
                .with("timeout", timeout.clone()),
            )
            .await?;
        let entered_11 = enter_async(world, &scope_8).await?;
        let done_9 = block(async {
            resp = entered_11;
            if !equal(world, &world.get(&resp, "status").await?, &Val::Int(200)).await? {
                return Ok(Flow::Return(Val::tuple([Val::Bool(false), Val::None])));
            }
            let mut done_12 = block(async {
                return Ok(Flow::Return(Val::tuple([
                    Val::Bool(true),
                    world
                        .wait(world.call(&resp, "json", Args::default()).await?)
                        .await?,
                ])));
            })
            .await;
            if let Err(error_13) = &done_12 {
                let error_13 = error_13.clone();
                if takes(world, &error_13, &world.name("builtins:TimeoutError")?).await? {
                    done_12 = block(async {
                        return Err(error_13.clone());
                    })
                    .await;
                } else if takes(
                    world,
                    &error_13,
                    &Val::tuple([
                        world.get(&aiohttp, "ClientError").await?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_12 = block(async {
                        return Ok(Flow::Return(Val::tuple([Val::Bool(true), Val::None])));
                    })
                    .await;
                }
            }
            match done_12? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave_async(world, &scope_8, done_9).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.whatsapp.adapter:WhatsAppAdapter._classify_bridge_message`
fn whats_app_adapter_classify_bridge_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let media_type = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world
                    .call(&data, "get", Args::new([text("mediaType"), text("")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if contains(
            world,
            &world
                .look_up("plugins.platforms.whatsapp.adapter:_NATIVE_MEDIA_TYPES")
                .await?,
            &media_type,
        )
        .await?
        {
            return item(
                world,
                &world
                    .look_up("plugins.platforms.whatsapp.adapter:_NATIVE_MEDIA_TYPES")
                    .await?,
                &media_type,
            )
            .await;
        }
        if !(world
            .is_true(
                &world
                    .call(&data, "get", Args::new([text("hasMedia")]))
                    .await?,
            )
            .await?)
        {
            return world
                .get(
                    &world
                        .look_up("plugins.platforms.whatsapp.adapter:MessageType")
                        .await?,
                    "TEXT",
                )
                .await;
        }
        Ok({
            let mut found_2 = None;
            let mut each_4 = Each::of(
                world,
                &world
                    .look_up("plugins.platforms.whatsapp.adapter:_MEDIA_NEEDLES")
                    .await?,
            )
            .await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let needle = part_6;
                let kind = part_7;
                if !(contains(world, &media_type, &needle).await?) {
                    continue;
                }
                found_2 = Some(kind.clone());
                break 'search_3;
            }
            match found_2 {
                Some(found_2) => found_2,
                None => {
                    world
                        .get(
                            &world
                                .look_up("plugins.platforms.whatsapp.adapter:MessageType")
                                .await?,
                            "DOCUMENT",
                        )
                        .await?
                }
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.whatsapp.adapter:_kill_port_process",
        kill_port_process
    ),
    code!(
        "plugins.platforms.whatsapp.adapter:_terminate_bridge_process",
        terminate_bridge_process
    ),
    code!(
        "plugins.platforms.whatsapp.adapter:_bridge_auth_proof",
        bridge_auth_proof
    ),
    code!(
        "plugins.platforms.whatsapp.adapter:_authenticated_bridge_health",
        authenticated_bridge_health
    ),
    code!(
        "plugins.platforms.whatsapp.adapter:WhatsAppAdapter._classify_bridge_message",
        whats_app_adapter_classify_bridge_message
    ),
];
