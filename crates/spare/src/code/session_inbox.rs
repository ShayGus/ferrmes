//! `gateway.session_inbox` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_inbox:_list`
fn list_(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let limit = locals.take("limit");
        let ids = world
            .call(
                &world.get(&store, "sessions").await?,
                "recent_model_config_key_ids",
                Args::new([
                    world.look_up("gateway.session_inbox:INBOX_MARKER").await?,
                    world.look_up("gateway.session_inbox:LIST_MAX").await?,
                ]),
            )
            .await?;
        let mut item_ = Val::None;
        let items = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &ids).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let sid = thing_3;
                if !(!{
                    item_ = call(
                        world,
                        "gateway.session_inbox:_item",
                        Args::new([store.clone(), sid.clone()]),
                    )
                    .await?;
                    item_.clone()
                }
                .is_none())
                {
                    continue;
                }
                all_1.push(item_.clone());
            }
            all_1
        });
        world
            .call(
                &items,
                "sort",
                Args::default()
                    .with(
                        "key",
                        world.closure(
                            "gateway.session_inbox:_list.<locals>.<lambda>",
                            &[],
                            list_lambda,
                            vec![Param {
                                name: "item",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    )
                    .with("reverse", Val::Bool(true)),
            )
            .await?;
        Ok({
            let new_4 = NewDict::default();
            new_4.put(
                text("items"),
                item(
                    world,
                    &items,
                    &slice(world, Val::None, limit.clone(), Val::None).await?,
                )
                .await?,
            );
            new_4.put(
                text("unread_count"),
                call(
                    world,
                    "builtins:sum",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &items).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let item__2 = thing_7;
                            all_5.push(item(world, &item__2, &text("unread")).await?);
                        }
                        all_5
                    })]),
                )
                .await?,
            );
            new_4.done()
        })
    })
}

/// `gateway.session_inbox:_list.<locals>.<lambda>`
fn list_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        Ok(item(world, &item_, &text("delivered_at")).await?)
    })
}

/// `gateway.session_inbox:list_items`
fn list_items(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let params = locals.take("params");
        if !contains(
            world,
            &world.get(&connection, "actor.capabilities").await?,
            &text("session:read"),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_inbox:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let limit = world
            .call(
                &params,
                "get",
                Args::new([
                    text("limit"),
                    world.look_up("gateway.session_inbox:LIST_LIMIT").await?,
                ]),
            )
            .await?;
        if (!is_same(
            &call(world, "builtins:type", Args::new([limit.clone()])).await?,
            &world.name("builtins:int")?,
        )) || !('compare: {
            let side_4 = Val::Int(1);
            let side_2 = limit.clone();
            if !(ordered(world, &side_4, &side_2, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_3 = world.look_up("gateway.session_inbox:LIST_MAX").await?;
            if !(ordered(world, &side_2, &side_3, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_inbox:AuthorityRefusal",
                    Args::new([text("invalid_params")])
                        .with("field", text("limit"))
                        .with("detail", {
                            let mut shown_1 = String::new();
                            shown_1.push_str("must be an integer 1..");
                            shown_1 += &shown(
                                world,
                                &world.look_up("gateway.session_inbox:LIST_MAX").await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_1)
                        }),
                )
                .await?,
            )
            .await);
        }
        world
            .wait(
                call(
                    world,
                    "asyncio:to_thread",
                    Args::new([
                        world.look_up("gateway.session_inbox:_list").await?,
                        call(
                            world,
                            "gateway.session_inbox:authority_persistence",
                            Args::new([world.get(&connection, "authority").await?]),
                        )
                        .await?,
                        limit.clone(),
                    ]),
                )
                .await?,
            )
            .await
    })
}

/// `gateway.session_inbox:_mark`
fn mark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let session_id = locals.take("session_id");
        let read = locals.take("read");
        if call(
            world,
            "gateway.session_inbox:_item",
            Args::new([store.clone(), session_id.clone()]),
        )
        .await?
        .is_none()
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_inbox:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &world.get(&store, "sessions").await?,
                "set_read",
                Args::new([session_id.clone(), read.clone()]),
            )
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("session_id"), session_id.clone());
            new_1.put(text("unread"), Val::Bool(!world.is_true(&read).await?));
            new_1.done()
        })
    })
}

/// `gateway.session_inbox:mark_read`
fn mark_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let params = locals.take("params");
        if !contains(
            world,
            &world.get(&connection, "actor.capabilities").await?,
            &text("session:control"),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_inbox:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let read = world
            .call(&params, "get", Args::new([text("read"), Val::Bool(true)]))
            .await?;
        if !(world
            .is_instance(
                &world
                    .call(&params, "get", Args::new([text("session_id")]))
                    .await?,
                &world.name("builtins:str")?,
            )
            .await?)
            || (!is_same(
                &call(world, "builtins:type", Args::new([read.clone()])).await?,
                &world.name("builtins:bool")?,
            ))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_inbox:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        world
            .wait(
                call(
                    world,
                    "asyncio:to_thread",
                    Args::new([
                        world.look_up("gateway.session_inbox:_mark").await?,
                        call(
                            world,
                            "gateway.session_inbox:authority_persistence",
                            Args::new([world.get(&connection, "authority").await?]),
                        )
                        .await?,
                        item(world, &params, &text("session_id")).await?,
                        read.clone(),
                    ]),
                )
                .await?,
            )
            .await
    })
}

/// `gateway.session_inbox:_continuable`
fn continuable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let session_id = locals.take("session_id");
        let lineage = world
            .call(
                &world.get(&store, "lineage").await?,
                "lineage",
                Args::new([session_id.clone()]),
            )
            .await?;
        let owner = if world.is_true(&lineage).await? {
            item(world, &lineage, &Val::Int(0)).await?
        } else {
            session_id.clone()
        };
        let record = world
            .call(
                &world.get(&store, "sessions").await?,
                "get",
                Args::new([{
                    let first_1 = world
                        .call(
                            &world.get(&store, "lineage").await?,
                            "tip",
                            Args::new([owner.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        owner.clone()
                    }
                }]),
            )
            .await?;
        if record.is_none()
            || (world.get(&record, "ended_at").await?.is_none())
            || !(world
                .is_instance(
                    &world
                        .call(
                            &{
                                let first_2 = world.get(&record, "model_config").await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([world
                                .look_up("gateway.session_inbox:INBOX_MARKER")
                                .await?]),
                        )
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let stored = world
            .get(
                &world
                    .call(
                        &world.get(&store, "bindings").await?,
                        "receipt",
                        Args::new([owner.clone()]),
                    )
                    .await?,
                "policy",
            )
            .await?;
        if !equal(
            world,
            &world
                .call(&stored, "get", Args::new([text("source")]))
                .await?,
            &text("cron"),
        )
        .await?
        {
            return Ok(Val::None);
        }
        Ok(Val::tuple([
            owner.clone(),
            stored.clone(),
            world
                .get(
                    &world
                        .call(
                            &world.get(&store, "sessions").await?,
                            "get",
                            Args::new([owner.clone()]),
                        )
                        .await?,
                    "runtime_generation",
                )
                .await?,
        ]))
    })
}

/// `gateway.session_inbox:continue_if_inbox`
fn continue_if_inbox(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.shared("ref");
        let authority = Shared::of(world.get(&connection, "authority").await?);
        let store = call(
            world,
            "gateway.session_inbox:authority_persistence",
            Args::new([authority.get()]),
        )
        .await?;
        let found = world
            .wait(
                call(
                    world,
                    "asyncio:to_thread",
                    Args::new([
                        world.look_up("gateway.session_inbox:_continuable").await?,
                        store.clone(),
                        world.get(&ref_.get(), "session_id").await?,
                    ]),
                )
                .await?,
            )
            .await?;
        if found.is_none() {
            return Ok(Val::None);
        }
        let surface = call(
            world,
            "gateway.session_inbox:continuing_surface",
            Args::new([
                world.get(&connection, "actor").await?,
                world.get(&connection, "transport").await?,
            ]),
        )
        .await?;
        if !contains(
            world,
            &world
                .look_up("gateway.session_inbox:CONTINUE_SOURCES")
                .await?,
            &surface,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let [part_1, part_2, part_3] = unpack(world, &found).await?;
        let owner = part_1;
        let stored = part_2;
        let generation = part_3;
        let owner_scope = world
            .look_up("gateway.session_authorities:owner_scope")
            .await?;
        let publish = Shared::of(
            world
                .look_up("gateway.session_policy_refresh:_publish")
                .await?,
        );
        let tracked_write = world
            .look_up("gateway.session_runtime_workers:tracked_write")
            .await?;
        let mut policy = Val::None;
        let scope_4 = world
            .call(&owner_scope, "__call__", Args::new([authority.get()]))
            .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            policy = world
                .wait(
                    call(
                        world,
                        "asyncio:to_thread",
                        Args::new([
                            world
                                .look_up("gateway.session_inbox:_interactive_policy")
                                .await?,
                            authority.get(),
                            owner.clone(),
                            stored.clone(),
                            surface.clone(),
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    world.get(&connection, "transport").await?,
                                    text("desktop_local"),
                                    Val::Bool(false),
                                ]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .wait(
                call(
                    world,
                    "asyncio:to_thread",
                    Args::new([
                        world
                            .look_up("gateway.session_inbox:_clear_prompt_snapshot")
                            .await?,
                        store.clone(),
                        owner.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
        let mut done_6 = block(async {
            world
                .wait(
                    world
                        .call(
                            &tracked_write,
                            "__call__",
                            Args::new([
                                authority.get(),
                                call(
                                    world,
                                    "gateway.session_inbox:partial",
                                    Args::new([
                                        world
                                            .get(&store, "runtime.commit_refreshed_policy")
                                            .await?,
                                        world.get(&authority.get(), "epoch").await?,
                                    ])
                                    .with("session_id", owner.clone())
                                    .with("old", stored.clone())
                                    .with(
                                        "new",
                                        call(
                                            world,
                                            "gateway.session_inbox:asdict",
                                            Args::new([policy.clone()]),
                                        )
                                        .await?,
                                    )
                                    .with("generation", generation.clone()),
                                )
                                .await?,
                            ])
                            .with(
                                "then",
                                world.closure(
                                    "gateway.session_inbox:continue_if_inbox.<locals>.<lambda>",
                                    &[],
                                    continue_if_inbox_lambda,
                                    vec![Param {
                                        name: "_generation",
                                        kind: "",
                                        default: None,
                                    }],
                                    &[
                                        ("_publish", &publish),
                                        ("authority", &authority),
                                        ("ref", &ref_),
                                    ],
                                ),
                            ),
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &world
                    .look_up("gateway.session_inbox:AuthorityRefusal")
                    .await?,
            )
            .await?
            {
                let refusal = Val::from(error_7.clone());
                done_6 = block(async {
                    if (!equal(
                        world,
                        &world.get(&refusal, "reason").await?,
                        &text("revision_conflict"),
                    )
                    .await?)
                        || world
                            .is_true(
                                &world
                                    .wait(
                                        call(
                                            world,
                                            "asyncio:to_thread",
                                            Args::new([
                                                world
                                                    .look_up("gateway.session_inbox:_continuable")
                                                    .await?,
                                                store.clone(),
                                                world.get(&ref_.get(), "session_id").await?,
                                            ]),
                                        )
                                        .await?,
                                    )
                                    .await?,
                            )
                            .await?
                    {
                        return Err(error_7.clone());
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_inbox:continue_if_inbox.<locals>.<lambda>`
fn continue_if_inbox_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let publish = locals.shared("_publish");
        let authority = locals.shared("authority");
        let ref_ = locals.shared("ref");
        Ok(world
            .call(
                &publish.get(),
                "__call__",
                Args::new([authority.get(), ref_.get()]),
            )
            .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_inbox:_list", list_),
    code!("gateway.session_inbox:list_items", list_items),
    code!("gateway.session_inbox:_mark", mark),
    code!("gateway.session_inbox:mark_read", mark_read),
    code!("gateway.session_inbox:_continuable", continuable),
    code!("gateway.session_inbox:continue_if_inbox", continue_if_inbox),
];
