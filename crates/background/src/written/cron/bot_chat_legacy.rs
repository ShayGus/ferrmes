//! `cron.bot_chat_legacy` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.bot_chat_legacy:_records`
fn records(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let statuses = locals.take("statuses");
        let found = list(vec![]);
        let mut record = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(&root, "glob", Args::new([text("*.json")]))
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            let mut done_3 = block(async {
                record = call(
                    world,
                    "json:loads",
                    Args::new([world
                        .call(
                            &path,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?]),
                )
                .await?;
                if !(world
                    .is_instance(&record, &world.name("builtins:dict")?)
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("expected a JSON object, got ");
                                shown_4 += &shown(
                                    world,
                                    &world
                                        .get(
                                            &call(
                                                world,
                                                "builtins:type",
                                                Args::new([record.clone()]),
                                            )
                                            .await?,
                                            "__name__",
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_4)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(
                    world,
                    &error_5,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    exc = Val::from(error_5.clone());
                    done_3 = block(async {
if !contains(world, &world.look_up("cron.bot_chat_legacy:_warned").await?, &path).await? {
world.call(&world.look_up("cron.bot_chat_legacy:_warned").await?, "add", Args::new([path.clone()])).await?;
world.call(&world.look_up("cron.bot_chat_legacy:logger").await?, "error", Args::new([text("Unreadable legacy Bot Chat pending record %s kept as evidence: %s"), path.clone(), exc.clone()])).await?;
}
return Ok(Flow::Continue);
}).await;
                }
            }
            match done_3? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            if contains(
                world,
                &statuses,
                &world
                    .call(&record, "get", Args::new([text("status")]))
                    .await?,
            )
            .await?
            {
                world
                    .call(
                        &found,
                        "append",
                        Args::new([Val::tuple([path.clone(), record.clone()])]),
                    )
                    .await?;
            }
        }
        call(
            world,
            "builtins:sorted",
            Args::new([found.clone()]).with(
                "key",
                world.closure(
                    "cron.bot_chat_legacy:_records.<locals>.<lambda>",
                    &[],
                    records_lambda,
                    vec![Param {
                        name: "item",
                        kind: "",
                        default: None,
                    }],
                    &[],
                ),
            ),
        )
        .await
    })
}

/// `cron.bot_chat_legacy:_records.<locals>.<lambda>`
fn records_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        Ok(Val::tuple([
            world
                .call(
                    &item(world, &item_, &Val::Int(1)).await?,
                    "get",
                    Args::new([text("sequence"), Val::Int(0)]),
                )
                .await?,
            world
                .get(&item(world, &item_, &Val::Int(0)).await?, "name")
                .await?,
        ]))
    })
}

/// `cron.bot_chat_legacy:_retry`
fn retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let exc = locals.take("exc");
        let gatewayrpcerror = world
            .look_up("hermes_cli.gateway_client:GatewayRPCError")
            .await?;
        if world.is_instance(&exc, &gatewayrpcerror).await?
            && (!matches!(
                world
                    .call(
                        &world.get(&exc, "data").await?,
                        "get",
                        Args::new([text("admitted")])
                    )
                    .await?,
                Val::Bool(true)
            ))
        {
            let mut reason = call(world, "builtins:str", Args::new([exc.clone()])).await?;
            if (contains(
                world,
                &Val::tuple([text("admission_conflict"), text("not_found")]),
                &reason,
            )
            .await?)
                && (equal(
                    world,
                    &world
                        .call(
                            &world.get(&exc, "data").await?,
                            "get",
                            Args::new([text("field")]),
                        )
                        .await?,
                    &text("session_id"),
                )
                .await?)
            {
                reason = world
                    .call(
                        &world.get(&exc, "data").await?,
                        "get",
                        Args::new([text("detail")]),
                    )
                    .await?;
            }
            if contains(
                world,
                &Val::tuple([
                    text("permission_denied"),
                    text("invalid_params"),
                    text("profile_mismatch"),
                    text("session_missing"),
                    text("session_reset"),
                    text("session_ended"),
                ]),
                &reason,
            )
            .await?
            {
                put_item(
                    world,
                    &record,
                    &text("refusals"),
                    op(
                        world,
                        Op::Add,
                        &world
                            .call(&record, "get", Args::new([text("refusals"), Val::Int(0)]))
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?;
                if ordered(
                    world,
                    &item(world, &record, &text("refusals")).await?,
                    &Val::Int(3),
                    std::cmp::Ordering::is_ge,
                )
                .await?
                {
                    world
                        .call(
                            &record,
                            "update",
                            Args::default()
                                .with("status", text("failed"))
                                .with("error", {
                                    let mut shown_1 = String::new();
                                    shown_1.push_str("Bot Chat delivery refused: ");
                                    shown_1 += &shown(world, &reason, ' ', "").await?;
                                    Val::from(shown_1)
                                }),
                        )
                        .await?;
                    return Ok(Val::None);
                }
            }
        }
        put_item(
            world,
            &record,
            &text("delay"),
            call(
                world,
                "builtins:min",
                Args::new([
                    Val::Int(900),
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Int(30),
                            op(
                                world,
                                Op::Mul,
                                &world
                                    .call(&record, "get", Args::new([text("delay"), Val::Int(0)]))
                                    .await?,
                                &Val::Int(2),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        if ordered(
            world,
            &item(world, &record, &text("delay")).await?,
            &Val::Int(30),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            put_item(
                world,
                &record,
                &text("retry_at"),
                op(
                    world,
                    Op::Add,
                    &call(world, "cron.bot_chat_legacy:_now", Args::default()).await?,
                    &item(world, &record, &text("delay")).await?,
                )
                .await?,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.bot_chat_legacy:_records", records),
    code!(
        "cron.bot_chat_legacy:_records.<locals>.<lambda>",
        records_lambda
    ),
    code!("cron.bot_chat_legacy:_retry", retry),
];
