//! `persistence.sqlite.conversation.usage` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation.usage:_apply_usage_delta`
fn apply_usage_delta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let kwargs = locals.take("kwargs");
        call(
            world,
            "persistence.sqlite.conversation.usage:update_token_counts",
            Args::new([holder.clone(), session_id.clone()])
                .all_named(&kwargs, world)
                .await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage:_delta_kwargs`
fn delta_kwargs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let delta = locals.take("delta");
        let route = world.get(&delta, "route").await?;
        let tokens = world.get(&delta, "tokens").await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("source"), world.get(&delta, "source").await?);
            new_1.put(
                text("input_tokens"),
                world.get(&tokens, "input_tokens").await?,
            );
            new_1.put(
                text("output_tokens"),
                world.get(&tokens, "output_tokens").await?,
            );
            new_1.put(
                text("cache_read_tokens"),
                world.get(&tokens, "cache_read_tokens").await?,
            );
            new_1.put(
                text("cache_write_tokens"),
                world.get(&tokens, "cache_write_tokens").await?,
            );
            new_1.put(
                text("reasoning_tokens"),
                world.get(&tokens, "reasoning_tokens").await?,
            );
            new_1.put(
                text("estimated_cost_usd"),
                world.get(&delta, "estimated_cost_usd").await?,
            );
            new_1.put(
                text("actual_cost_usd"),
                world.get(&delta, "actual_cost_usd").await?,
            );
            new_1.put(text("cost_status"), world.get(&delta, "cost_status").await?);
            new_1.put(text("cost_source"), world.get(&delta, "cost_source").await?);
            new_1.put(
                text("pricing_version"),
                world.get(&delta, "pricing_version").await?,
            );
            new_1.put(
                text("billing_provider"),
                if !route.is_none() {
                    world.get(&route, "billing_provider").await?
                } else {
                    Val::None
                },
            );
            new_1.put(
                text("billing_base_url"),
                if !route.is_none() {
                    world.get(&route, "billing_base_url").await?
                } else {
                    Val::None
                },
            );
            new_1.put(
                text("billing_mode"),
                if !route.is_none() {
                    world.get(&route, "billing_mode").await?
                } else {
                    Val::None
                },
            );
            new_1.put(
                text("model"),
                if !route.is_none() {
                    world.get(&route, "model").await?
                } else {
                    Val::None
                },
            );
            new_1.put(
                text("api_call_count"),
                world.get(&delta, "api_call_count").await?,
            );
            new_1.put(text("task"), world.get(&delta, "task").await?);
            new_1.put(
                text("prompt_cache_clock"),
                world.get(&delta, "prompt_cache_clock").await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.conversation.usage:SQLiteUsageRepository.__init__`
fn sqlite_usage_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage:SQLiteUsageRepository.record_auxiliary_usage`
fn sqlite_usage_repository_record_auxiliary_usage(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let task = locals.take("task");
        let model = locals.take("model");
        let billing_provider = locals.take("billing_provider");
        let billing_base_url = locals.take("billing_base_url");
        let tokens = locals.take("tokens");
        let estimated_cost_usd = locals.take("estimated_cost_usd");
        let api_call_count = locals.take("api_call_count");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.usage:record_auxiliary_usage",
                Args::new([holder.clone(), session_id.clone(), task.clone()])
                    .with("model", model.clone())
                    .with("billing_provider", billing_provider.clone())
                    .with("billing_base_url", billing_base_url.clone())
                    .with("input_tokens", world.get(&tokens, "input_tokens").await?)
                    .with("output_tokens", world.get(&tokens, "output_tokens").await?)
                    .with(
                        "cache_read_tokens",
                        world.get(&tokens, "cache_read_tokens").await?,
                    )
                    .with(
                        "cache_write_tokens",
                        world.get(&tokens, "cache_write_tokens").await?,
                    )
                    .with(
                        "reasoning_tokens",
                        world.get(&tokens, "reasoning_tokens").await?,
                    )
                    .with("estimated_cost_usd", estimated_cost_usd.clone())
                    .with("api_call_count", api_call_count.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage:SQLiteUsageRepository.set_billing_route`
fn sqlite_usage_repository_set_billing_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let billing_mode = locals.take("billing_mode");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.usage:update_session_billing_route",
                Args::new([holder.clone(), session_id.clone()])
                    .with("provider", provider.clone())
                    .with("base_url", base_url.clone())
                    .with("billing_mode", billing_mode.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage:SQLiteUsageRepository.recent_route`
fn sqlite_usage_repository_recent_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = call(
                world,
                "persistence.sqlite.conversation.usage:get_recent_session_model_route",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if row.is_none() {
            return Ok(Val::None);
        }
        let route = call(
            world,
            "persistence.sqlite.conversation.usage:BillingRoute",
            Args::default()
                .with("model", item(world, &row, &text("model")).await?)
                .with("billing_provider", {
                    let first_3 = item(world, &row, &text("billing_provider")).await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        Val::None
                    }
                })
                .with("billing_base_url", {
                    let first_4 = item(world, &row, &text("billing_base_url")).await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        Val::None
                    }
                })
                .with("billing_mode", {
                    let first_5 = item(world, &row, &text("billing_mode")).await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        Val::None
                    }
                }),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation.usage:RouteUsage",
            Args::default().with("route", route.clone()).with(
                "api_call_count",
                call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_6 = item(world, &row, &text("api_call_count")).await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?,
            ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.usage:SQLiteUsageRepository.usage_totals`
fn sqlite_usage_repository_usage_totals(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let query = locals.take("query");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut totals = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            totals = call(
                world,
                "persistence.sqlite.conversation.usage:usage_totals",
                Args::new([holder.clone()])
                    .with(
                        "min_message_count",
                        world.get(&query, "min_message_count").await?,
                    )
                    .with(
                        "include_archived",
                        world.get(&query, "include_archived").await?,
                    ),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.usage:UsageTotals",
            Args::default()
                .with(
                    "tokens",
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &totals, &text("tokens")).await?]),
                    )
                    .await?,
                )
                .with(
                    "cost_usd",
                    call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &totals, &text("cost_usd")).await?]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.usage:SQLiteUsageRepository.auxiliary_usage_by_task`
fn sqlite_usage_repository_auxiliary_usage_by_task(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = call(
                world,
                "persistence.sqlite.conversation.usage:auxiliary_usage_by_task",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let new_3 = NewDict::default();
            let mut each_4 =
                Each::of(world, &world.call(&rows, "items", Args::default()).await?).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let task = part_6;
                let row = part_7;
                new_3.put(
                    task.clone(),
                    call(
                        world,
                        "persistence.sqlite.conversation.usage:AuxiliaryTaskUsage",
                        Args::default()
                            .with("task", task.clone())
                            .with(
                                "api_call_count",
                                call(
                                    world,
                                    "builtins:int",
                                    Args::new([item(world, &row, &text("api_calls")).await?]),
                                )
                                .await?,
                            )
                            .with(
                                "tokens",
                                call(
                                    world,
                                    "persistence.sqlite.conversation.usage:TokenCounts",
                                    Args::default()
                                        .with(
                                            "input_tokens",
                                            call(
                                                world,
                                                "builtins:int",
                                                Args::new([item(
                                                    world,
                                                    &row,
                                                    &text("input_tokens"),
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                        )
                                        .with(
                                            "output_tokens",
                                            call(
                                                world,
                                                "builtins:int",
                                                Args::new([item(
                                                    world,
                                                    &row,
                                                    &text("output_tokens"),
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                        )
                                        .with(
                                            "cache_read_tokens",
                                            call(
                                                world,
                                                "builtins:int",
                                                Args::new([item(
                                                    world,
                                                    &row,
                                                    &text("cache_read_tokens"),
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                        )
                                        .with(
                                            "cache_write_tokens",
                                            call(
                                                world,
                                                "builtins:int",
                                                Args::new([item(
                                                    world,
                                                    &row,
                                                    &text("cache_write_tokens"),
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                        )
                                        .with(
                                            "reasoning_tokens",
                                            call(
                                                world,
                                                "builtins:int",
                                                Args::new([item(
                                                    world,
                                                    &row,
                                                    &text("reasoning_tokens"),
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                        ),
                                )
                                .await?,
                            )
                            .with(
                                "estimated_cost_usd",
                                call(
                                    world,
                                    "builtins:float",
                                    Args::new([
                                        item(world, &row, &text("estimated_cost_usd")).await?
                                    ]),
                                )
                                .await?,
                            ),
                    )
                    .await?,
                );
            }
            new_3.done()
        })
    })
}

/// `persistence.sqlite.conversation.usage:SQLiteUsageRepository.prompt_cache_clock`
fn sqlite_usage_repository_prompt_cache_clock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = call(
                world,
                "persistence.sqlite.conversation.usage:get_prompt_cache_clock",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if !world.is_true(&row).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "persistence.sqlite.conversation.usage:PromptCacheClockRecord",
            Args::default()
                .with("clock", item(world, &row, &text("clock")).await?)
                .with(
                    "last_assistant_at",
                    item(world, &row, &text("last_assistant_at")).await?,
                )
                .with("generation", item(world, &row, &text("generation")).await?),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.usage:SQLiteUsageRepository.prompt_cache_generation`
fn sqlite_usage_repository_prompt_cache_generation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.usage:prompt_cache_generation",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage:SQLiteUsageRepository.queue_usage`
fn sqlite_usage_repository_queue_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let delta = locals.take("delta");
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage:refusals",
            Args::default().with("session_id", session_id.clone()),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "queue_token_counts",
                    Args::new([session_id.clone()])
                        .all_named(
                            &call(
                                world,
                                "persistence.sqlite.conversation.usage:_delta_kwargs",
                                Args::new([delta.clone()]),
                            )
                            .await?,
                            world,
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage:SQLiteUsageRepository.flush_usage`
fn sqlite_usage_repository_flush_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let timeout = locals.take("timeout");
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage:refusals",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        "flush_token_counts",
                        Args::new([timeout.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation.usage:_apply_usage_delta",
        apply_usage_delta
    ),
    code!(
        "persistence.sqlite.conversation.usage:_delta_kwargs",
        delta_kwargs
    ),
    code!(
        "persistence.sqlite.conversation.usage:SQLiteUsageRepository.__init__",
        sqlite_usage_repository_init
    ),
    code!(
        "persistence.sqlite.conversation.usage:SQLiteUsageRepository.record_auxiliary_usage",
        sqlite_usage_repository_record_auxiliary_usage
    ),
    code!(
        "persistence.sqlite.conversation.usage:SQLiteUsageRepository.set_billing_route",
        sqlite_usage_repository_set_billing_route
    ),
    code!(
        "persistence.sqlite.conversation.usage:SQLiteUsageRepository.recent_route",
        sqlite_usage_repository_recent_route
    ),
    code!(
        "persistence.sqlite.conversation.usage:SQLiteUsageRepository.usage_totals",
        sqlite_usage_repository_usage_totals
    ),
    code!(
        "persistence.sqlite.conversation.usage:SQLiteUsageRepository.auxiliary_usage_by_task",
        sqlite_usage_repository_auxiliary_usage_by_task
    ),
    code!(
        "persistence.sqlite.conversation.usage:SQLiteUsageRepository.prompt_cache_clock",
        sqlite_usage_repository_prompt_cache_clock
    ),
    code!(
        "persistence.sqlite.conversation.usage:SQLiteUsageRepository.prompt_cache_generation",
        sqlite_usage_repository_prompt_cache_generation
    ),
    code!(
        "persistence.sqlite.conversation.usage:SQLiteUsageRepository.queue_usage",
        sqlite_usage_repository_queue_usage
    ),
    code!(
        "persistence.sqlite.conversation.usage:SQLiteUsageRepository.flush_usage",
        sqlite_usage_repository_flush_usage
    ),
];
