//! `hermes_cli.observability.shared_metrics_sender` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_sender:_post`
fn post(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let endpoint = locals.take("endpoint");
        let payload = locals.take("payload");
        let timeout = locals.take("timeout");
        let headers = {
            let new_1 = NewDict::default();
            new_1.put(text("Content-Type"), text("application/json"));
            new_1.put(text("User-Agent"), text("hermes-agent-shared-metrics/1"));
            new_1.done()
        };
        let mut body = payload.clone();
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([payload.clone()])).await?,
            &world
                .look_up("hermes_cli.observability.shared_metrics_sender:GZIP_THRESHOLD_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            body = call(
                world,
                "gzip:compress",
                Args::new([payload.clone()]).with("mtime", Val::Int(0)),
            )
            .await?;
            put_item(world, &headers, &text("Content-Encoding"), text("gzip")).await?;
        }
        let request = call(
            world,
            "urllib.request:Request",
            Args::new([endpoint.clone()])
                .with("data", body.clone())
                .with("headers", headers.clone())
                .with("method", text("POST")),
        )
        .await?;
        let mut done_2 = block(async {
            let scope_3 = call(
                world,
                "urllib.request:urlopen",
                Args::new([request.clone()]).with("timeout", timeout.clone()),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let response = entered_5;
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics_sender:_Response",
                        Args::new([
                            world.get(&response, "status").await?,
                            world
                                .call(
                                    &world.get(&response, "headers").await?,
                                    "get",
                                    Args::new([text("Retry-After")]),
                                )
                                .await?,
                            world
                                .call(
                                    &world
                                        .call(&response, "read", Args::new([Val::Int(2048)]))
                                        .await?,
                                    "decode",
                                    Args::new([text("utf-8"), text("replace")]),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                ));
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &world.look_up("urllib.error:HTTPError").await?,
            )
            .await?
            {
                let exc = Val::from(error_6.clone());
                done_2 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.observability.shared_metrics_sender:_Response",
                            Args::new([
                                world.get(&exc, "code").await?,
                                if world.is_true(&world.get(&exc, "headers").await?).await? {
                                    world
                                        .call(
                                            &world.get(&exc, "headers").await?,
                                            "get",
                                            Args::new([text("Retry-After")]),
                                        )
                                        .await?
                                } else {
                                    Val::None
                                },
                                if world.is_true(&world.get(&exc, "fp").await?).await? {
                                    world
                                        .call(
                                            &world
                                                .call(&exc, "read", Args::new([Val::Int(2048)]))
                                                .await?,
                                            "decode",
                                            Args::new([text("utf-8"), text("replace")]),
                                        )
                                        .await?
                                } else {
                                    text("")
                                },
                            ]),
                        )
                        .await?,
                    ));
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

pub(super) static NAMES: Names = &[code!(
    "hermes_cli.observability.shared_metrics_sender:_post",
    post
)];
