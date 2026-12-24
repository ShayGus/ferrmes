//! `plugins.platforms.a2a.tools` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.a2a.tools:_auth_header`
fn auth_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auth = locals.take("auth");
        Ok(
            if world.is_true(&auth).await?
                && (equal(
                    world,
                    &world.call(&auth, "get", Args::new([text("type")])).await?,
                    &text("bearer"),
                )
                .await?)
                && world
                    .is_true(&world.call(&auth, "get", Args::new([text("token")])).await?)
                    .await?
            {
                {
                    let new_1 = NewDict::default();
                    new_1.put(text("Authorization"), {
                        let mut shown_2 = String::new();
                        shown_2.push_str("Bearer ");
                        shown_2 +=
                            &shown(world, &item(world, &auth, &text("token")).await?, ' ', "")
                                .await?;
                        Val::from(shown_2)
                    });
                    new_1.done()
                }
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `plugins.platforms.a2a.tools:_reply_text_from_result`
fn reply_text_from_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut result = locals.take("result");
        result = world
            .call(
                &world
                    .look_up("plugins.platforms.a2a.tools:protocol")
                    .await?,
                "unwrap_send_message_response",
                Args::new([result.clone()]),
            )
            .await?;
        if !(world
            .is_instance(&result, &world.name("builtins:dict")?)
            .await?)
        {
            return call(world, "builtins:str", Args::new([result.clone()])).await;
        }
        let mut each_1 = Each::of(world, &{
            let first_3 = world
                .call(&result, "get", Args::new([text("artifacts"), list(vec![])]))
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                list(vec![])
            }
        })
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let artifact = thing_2;
            let txt = world
                .call(
                    &world
                        .look_up("plugins.platforms.a2a.tools:protocol")
                        .await?,
                    "extract_text",
                    Args::new([artifact.clone()]),
                )
                .await?;
            if world.is_true(&txt).await? {
                return Ok(txt.clone());
            }
        }
        world
            .call(
                &world
                    .look_up("plugins.platforms.a2a.tools:protocol")
                    .await?,
                "extract_text",
                Args::new([{
                    let first_4 = world
                        .call(
                            &{
                                let first_5 = world
                                    .call(
                                        &result,
                                        "get",
                                        Args::new([text("status"), NewDict::default().done()]),
                                    )
                                    .await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([text("message")]),
                        )
                        .await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        result.clone()
                    }
                }]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("plugins.platforms.a2a.tools:_auth_header", auth_header),
    code!(
        "plugins.platforms.a2a.tools:_reply_text_from_result",
        reply_text_from_result
    ),
];
