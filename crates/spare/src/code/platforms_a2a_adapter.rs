//! `plugins.platforms.a2a.adapter` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.a2a.adapter:_clean_slug`
fn clean_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let slug = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = value.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "strip",
                Args::new([text("/")]),
            )
            .await?;
        Ok(
            if contains(
                world,
                &Val::tuple([text(""), text("default"), text("root")]),
                &slug,
            )
            .await?
            {
                text("")
            } else {
                item(
                    world,
                    &world.call(&slug, "split", Args::new([text("/")])).await?,
                    &Val::Int(0),
                )
                .await?
            },
        )
    })
}

/// `plugins.platforms.a2a.adapter:_safe_context_slug`
fn safe_context_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let max_len = locals.take("max_len");
        let slug = world
            .call(
                &call(
                    world,
                    "re:sub",
                    Args::new([
                        text("[^A-Za-z0-9_.-]+"),
                        text("-"),
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = value.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    ]),
                )
                .await?,
                "strip",
                Args::new([text("-._")]),
            )
            .await?;
        item(
            world,
            &{
                let first_2 = slug.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("ctx")
                }
            },
            &slice(world, Val::None, max_len.clone(), Val::None).await?,
        )
        .await
    })
}

/// `plugins.platforms.a2a.adapter:A2AAdapter.authorization_is_upstream`
fn a2_aadapter_authorization_is_upstream(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `plugins.platforms.a2a.adapter:A2AAdapter._await_future`
fn a2_aadapter_await_future(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fut = locals.take("fut");
        let deadline = locals.take("deadline");
        let keepalive = locals.take("keepalive");
        let on_timeout = locals.take("on_timeout");
        loop {
            let mut done_1 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(
                            &fut,
                            "result",
                            Args::default().with(
                                "timeout",
                                if world.is_true(&keepalive).await? {
                                    world
                                        .look_up("plugins.platforms.a2a.adapter:_SSE_KEEPALIVE")
                                        .await?
                                } else {
                                    call(
                                        world,
                                        "builtins:max",
                                        Args::new([
                                            Val::Float(0.0),
                                            op(
                                                world,
                                                Op::Sub,
                                                &deadline,
                                                &call(world, "time:time", Args::default()).await?,
                                            )
                                            .await?,
                                        ]),
                                    )
                                    .await?
                                },
                            ),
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
                    &world
                        .look_up("plugins.platforms.a2a.adapter:FuturesTimeout")
                        .await?,
                )
                .await?
                {
                    done_1 = block(async {
if ordered(world, &call(world, "time:time", Args::default()).await?, &deadline, std::cmp::Ordering::is_ge).await? {
return Ok(Flow::Return(on_timeout.clone()));
}
if world.is_true(&keepalive).await? {
let mut done_3 = block(async {
world.call(&keepalive, "__call__", Args::default()).await?;
Ok(Flow::Next)
}).await;
if let Err(error_4) = &done_3 {
let error_4 = error_4.clone();
if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
done_3 = block(async {
return Ok(Flow::Return(Val::tuple([world.get(&world.look_up("plugins.platforms.a2a.adapter:protocol").await?, "STATE_FAILED").await?, text("[client disconnected]")])));
}).await;
}
}
match done_3? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
Ok(Flow::Next)
}).await;
                } else if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(on_timeout.clone()));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
        }
    })
}

/// `plugins.platforms.a2a.adapter:A2AAdapter._sse_write`
fn a2_aadapter_sse_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handler = locals.take("handler");
        let chunk = locals.take("chunk");
        world
            .call(
                &world.get(&handler, "wfile").await?,
                "write",
                Args::new([world
                    .call(&chunk, "encode", Args::new([text("utf-8")]))
                    .await?]),
            )
            .await?;
        world
            .call(
                &world.get(&handler, "wfile").await?,
                "flush",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("plugins.platforms.a2a.adapter:_clean_slug", clean_slug),
    code!(
        "plugins.platforms.a2a.adapter:_safe_context_slug",
        safe_context_slug
    ),
    code!(
        "plugins.platforms.a2a.adapter:A2AAdapter.authorization_is_upstream",
        a2_aadapter_authorization_is_upstream
    ),
    code!(
        "plugins.platforms.a2a.adapter:A2AAdapter._await_future",
        a2_aadapter_await_future
    ),
    code!(
        "plugins.platforms.a2a.adapter:A2AAdapter._sse_write",
        a2_aadapter_sse_write
    ),
];
