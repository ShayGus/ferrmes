//! `gateway.session_results` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_results:record_unexecuted_failure`
fn record_unexecuted_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reply = locals.take("reply");
        let reason = locals.take("reason");
        let error = locals.take("error");
        let captured = world
            .call(
                &world
                    .look_up("gateway.session_results:execution_result")
                    .await?,
                "get",
                Args::default(),
            )
            .await?;
        if !captured.is_none() && (!contains(world, &captured, &text("result")).await?) {
            put_item(world, &captured, &text("result"), {
                let new_1 = NewDict::default();
                new_1.put(text("final_response"), text(""));
                new_1.put(text("messages"), list(vec![]));
                new_1.put(text("failed"), Val::Bool(true));
                new_1.put(text("completed"), Val::Bool(false));
                new_1.put(
                    text("error"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_3 = error.clone();
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                {
                                    let first_2 = reply.clone();
                                    if world.is_true(&first_2).await? {
                                        first_2
                                    } else {
                                        text("The admitted turn failed.")
                                    }
                                }
                            }
                        }]),
                    )
                    .await?,
                );
                new_1.done()
            })
            .await?;
            if world.is_true(&reason).await? {
                let stamp_failure = world
                    .look_up("agent.turn_failure_copy:stamp_failure")
                    .await?;
                world
                    .call(
                        &stamp_failure,
                        "__call__",
                        Args::new([
                            item(world, &captured, &text("result")).await?,
                            reason.clone(),
                            Val::Bool(false),
                        ]),
                    )
                    .await?;
            }
        }
        Ok(reply.clone())
    })
}

/// `gateway.session_results:record_terminal_failure`
fn record_terminal_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        let captured = world
            .call(
                &world
                    .look_up("gateway.session_results:execution_result")
                    .await?,
                "get",
                Args::default(),
            )
            .await?;
        if !captured.is_none() {
            put_item(world, &captured, &text("terminal_result"), result.clone()).await?;
        }
        Ok(result.clone())
    })
}

/// `gateway.session_results:_redacted`
fn redacted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("gateway.session_results:_INLINE_MEDIA")
                                .await?,
                            "fullmatch",
                            Args::new([value.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(value.clone());
            }
            let redact_sensitive_text = world.look_up("agent.redact:redact_sensitive_text").await?;
            return world
                .call(
                    &redact_sensitive_text,
                    "__call__",
                    Args::new([value.clone()]),
                )
                .await;
        }
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            return Ok({
                let new_1 = NewDict::default();
                let mut each_2 =
                    Each::of(world, &world.call(&value, "items", Args::default()).await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let k = part_4;
                    let v = part_5;
                    new_1.put(
                        k.clone(),
                        call(
                            world,
                            "gateway.session_results:_redacted",
                            Args::new([v.clone()]),
                        )
                        .await?,
                    );
                }
                new_1.done()
            });
        }
        if world
            .is_instance(&value, &world.name("builtins:list")?)
            .await?
        {
            return Ok(list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(world, &value).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let v = thing_8;
                    all_6.push(
                        call(
                            world,
                            "gateway.session_results:_redacted",
                            Args::new([v.clone()]),
                        )
                        .await?,
                    );
                }
                all_6
            }));
        }
        Ok(value.clone())
    })
}

/// `gateway.session_results:admission_result`
fn admission_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut store = locals.take("store");
        let admission_id = locals.take("admission_id");
        let persistence = locals.take("persistence");
        store = if !persistence.is_none() {
            persistence.clone()
        } else {
            store.clone()
        };
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([store.clone(), text("admissions")]),
                )
                .await?,
            )
            .await?)
        {
            let storeunavailable = world
                .look_up("persistence.core.errors:StoreUnavailable")
                .await?;
            return Err(raised(
                world,
                &world
                    .call(
                        &storeunavailable,
                        "__call__",
                        Args::new([text("no storage interface handle for the admission result")]),
                    )
                    .await?,
            )
            .await);
        }
        let saved = world
            .call(
                &world.get(&store, "admissions").await?,
                "settled_result",
                Args::default().with("admission_id", admission_id.clone()),
            )
            .await?;
        Ok(if saved.is_none() {
            Val::None
        } else {
            world.get(&saved, "result").await?
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_results:record_unexecuted_failure",
        record_unexecuted_failure
    ),
    code!(
        "gateway.session_results:record_terminal_failure",
        record_terminal_failure
    ),
    code!("gateway.session_results:_redacted", redacted),
    code!("gateway.session_results:admission_result", admission_result),
];
