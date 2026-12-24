//! `hermes_cli.observability.shared_metrics.store` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics.store:_writing_batch`
fn writing_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let scope_1 = world
            .look_up("hermes_cli.observability.shared_metrics.store:_DEFERRING_STORES_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let new_3 = op(
                world,
                Op::Add,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics.store:_IN_FLIGHT")
                            .await?,
                        "get",
                        Args::new([store.clone(), Val::Int(0)]),
                    )
                    .await?,
                &Val::Int(1),
            )
            .await?;
            put_item(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics.store:_IN_FLIGHT")
                    .await?,
                &store,
                new_3,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let done_4 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_5 = block(async {
let scope_6 = world.look_up("hermes_cli.observability.shared_metrics.store:_DEFERRING_STORES_LOCK").await?;
enter(world, &scope_6).await?;
let done_7 = block(async {
let own_8 = world.look_up("hermes_cli.observability.shared_metrics.store:_IN_FLIGHT").await?;
let index_9 = store.clone();
let new = change(world, Op::Sub, &item(world, &own_8, &index_9).await?, &Val::Int(1)).await?;
put_item(world, &own_8, &index_9, new).await?;
if !(world.is_true(&item(world, &world.look_up("hermes_cli.observability.shared_metrics.store:_IN_FLIGHT").await?, &store).await?).await?) {
remove_item(world, &world.look_up("hermes_cli.observability.shared_metrics.store:_IN_FLIGHT").await?, &store).await?;
world.call(&world.look_up("hermes_cli.observability.shared_metrics.store:_DEFERRING_STORES_LOCK").await?, "notify_all", Args::default()).await?;
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_6, done_7).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await?;
        match end_5 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:_utc_now`
fn utc_now(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .look_up("hermes_cli.observability.shared_metrics.store:datetime")
                    .await?,
                "now",
                Args::new([world
                    .look_up("hermes_cli.observability.shared_metrics.store:UTC")
                    .await?]),
            )
            .await
    })
}

/// `hermes_cli.observability.shared_metrics.store:_isoformat`
fn isoformat(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &value,
                                "astimezone",
                                Args::new([world
                                    .look_up("hermes_cli.observability.shared_metrics.store:UTC")
                                    .await?]),
                            )
                            .await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
                "replace",
                Args::new([text("+00:00"), text("Z")]),
            )
            .await
    })
}

/// `hermes_cli.observability.shared_metrics.store:_compact_json`
fn compact_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        call(
            world,
            "json:dumps",
            Args::new([value.clone()])
                .with("sort_keys", Val::Bool(true))
                .with("separators", Val::tuple([text(","), text(":")])),
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics.store:_row_resource`
fn row_resource(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics.store:_RESOURCE_COLUMNS")
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let column = thing_3;
                new_1.put(column.clone(), item(world, &row, &column).await?);
            }
            new_1.done()
        })
    })
}

/// `hermes_cli.observability.shared_metrics.store:_ensure_private`
fn ensure_private(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mode = locals.take("mode");
        if equal(world, &mode, &Val::Int(448)).await? {
            world
                .call(
                    &path,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true))
                        .with("mode", mode.clone()),
                )
                .await?;
        } else {
            world
                .call(
                    &path,
                    "touch",
                    Args::default()
                        .with("mode", mode.clone())
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
        }
        let mut done_1 = block(async {
            world
                .call(&path, "chmod", Args::new([mode.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.__init__`
fn shared_metrics_store_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let database_path = locals.take("database_path");
        let outbox_directory = locals.take("outbox_directory");
        let root = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli.observability.shared_metrics.store:get_hermes_home",
                    Args::default(),
                )
                .await?,
                &text("telemetry"),
            )
            .await?,
            &text("shared_metrics"),
        )
        .await?;
        world
            .set(&this, "database_path", {
                let first_1 = database_path.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    op(world, Op::Div, &root, &text("metrics.sqlite3")).await?
                }
            })
            .await?;
        world
            .set(&this, "outbox_directory", {
                let first_2 = outbox_directory.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    op(world, Op::Div, &root, &text("outbox")).await?
                }
            })
            .await?;
        call(
            world,
            "hermes_cli.observability.shared_metrics.store:_ensure_private",
            Args::new([
                world.get(&this, "database_path.parent").await?,
                Val::Int(448),
            ]),
        )
        .await?;
        call(
            world,
            "hermes_cli.observability.shared_metrics.store:_ensure_private",
            Args::new([world.get(&this, "outbox_directory").await?, Val::Int(448)]),
        )
        .await?;
        call(
            world,
            "hermes_cli.observability.shared_metrics.store:_ensure_private",
            Args::new([world.get(&this, "database_path").await?, Val::Int(384)]),
        )
        .await?;
        world.call(&this, "_ensure_schema", Args::default()).await?;
        world.set(&this, "_deferred", list(vec![])).await?;
        world
            .set(
                &this,
                "_deferred_lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        world.set(&this, "_drain_at_exit", Val::Bool(false)).await?;
        world.set(&this, "_overflow_lost", Val::Int(0)).await?;
        world.set(&this, "_overflow_resource", Val::None).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_model_call`
fn shared_metrics_store_record_model_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let dimensions = locals.take("dimensions");
        let resource = locals.take("resource");
        world
            .call(
                &this,
                "record_counter",
                Args::new([
                    world
                        .look_up("hermes_cli.observability.shared_metrics.store:MODEL_ROUTE_METRIC")
                        .await?,
                    dimensions.clone(),
                    resource.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_client_active`
fn shared_metrics_store_record_client_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let resource = locals.take("resource");
        world.call(&this, "_record_once_per_interval", Args::new([world.look_up("hermes_cli.observability.shared_metrics.store:_ACTIVE_INSTALL_STATE_KEY").await?, world.look_up("hermes_cli.observability.shared_metrics.store:CLIENT_ACTIVE_METRIC").await?, NewDict::default().done(), resource.clone()])).await
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_install_snapshot`
fn shared_metrics_store_record_install_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let dimensions = locals.take("dimensions");
        let resource = locals.take("resource");
        world.call(&this, "_record_once_per_interval", Args::new([world.look_up("hermes_cli.observability.shared_metrics.store:_INSTALL_SNAPSHOT_STATE_KEY").await?, world.look_up("hermes_cli.observability.shared_metrics.store:INSTALL_SNAPSHOT_METRIC").await?, dimensions.clone(), resource.clone()])).await
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.install_snapshot_due`
fn shared_metrics_store_install_snapshot_due(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut row = Val::None;
        let scope_1 = world.call(&this, "_connection", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let connection = entered_3;
row = world.call(&world.call(&connection, "execute", Args::new([text("SELECT value FROM telemetry_state WHERE key = ?"), Val::tuple([world.look_up("hermes_cli.observability.shared_metrics.store:_INSTALL_SNAPSHOT_STATE_KEY").await?])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let last = if !row.is_none() {
            world
                .call(
                    &this,
                    "_parse_state_timestamp",
                    Args::new([item(world, &row, &text("value")).await?]),
                )
                .await?
        } else {
            Val::None
        };
        let now = call(
            world,
            "hermes_cli.observability.shared_metrics.store:_utc_now",
            Args::default(),
        )
        .await?;
        Ok(Val::Bool(last.is_none() || (ordered(world, &last, &now, std::cmp::Ordering::is_gt).await?) || (ordered(world, &now, &op(world, Op::Add, &last, &world.look_up("hermes_cli.observability.shared_metrics.store:_ACTIVE_INSTALL_INTERVAL").await?).await?, std::cmp::Ordering::is_ge).await?)))
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._record_once_per_interval`
fn shared_metrics_store_record_once_per_interval(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let state_key = locals.take("state_key");
        let metric_name = locals.take("metric_name");
        let dimensions = locals.take("dimensions");
        let resource = locals.take("resource");
        world
            .call(
                &this,
                "_validate_counter",
                Args::new([metric_name.clone(), dimensions.clone(), resource.clone()]),
            )
            .await?;
        let now = call(
            world,
            "hermes_cli.observability.shared_metrics.store:_utc_now",
            Args::default(),
        )
        .await?;
        let scope_1 = world.call(&this, "_write", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let connection = entered_3;
let row = world.call(&world.call(&connection, "execute", Args::new([text("SELECT value FROM telemetry_state WHERE key = ?"), Val::tuple([state_key.clone()])])).await?, "fetchone", Args::default()).await?;
let last_recorded = if !row.is_none() { world.call(&this, "_parse_state_timestamp", Args::new([item(world, &row, &text("value")).await?])).await? } else { Val::None };
if !last_recorded.is_none() && (ordered(world, &last_recorded, &now, std::cmp::Ordering::is_gt).await?) {
world.call(&connection, "execute", Args::new([text("UPDATE telemetry_state SET value = ? WHERE key = ?"), Val::tuple([call(world, "hermes_cli.observability.shared_metrics.store:_isoformat", Args::new([now.clone()])).await?, state_key.clone()])])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
if !last_recorded.is_none() && (ordered(world, &now, &op(world, Op::Add, &last_recorded, &world.look_up("hermes_cli.observability.shared_metrics.store:_ACTIVE_INSTALL_INTERVAL").await?).await?, std::cmp::Ordering::is_lt).await?) {
return Ok(Flow::Return(Val::Bool(false)));
}
world.call(&this, "_install_id", Args::new([connection.clone()])).await?;
world.call(&this, "_record_counter_in_transaction", Args::new([connection.clone(), metric_name.clone(), dimensions.clone(), resource.clone(), world.call(&world.call(&now, "date", Args::default()).await?, "isoformat", Args::default()).await?])).await?;
world.call(&connection, "execute", Args::new([text("INSERT INTO telemetry_state(key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value"), Val::tuple([state_key.clone(), call(world, "hermes_cli.observability.shared_metrics.store:_isoformat", Args::new([now.clone()])).await?])])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_counter`
fn shared_metrics_store_record_counter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let metric_name = locals.shared("metric_name");
        let dimensions = locals.shared("dimensions");
        let resource = locals.shared("resource");
        let amount = locals.take("amount");
        world
            .call(
                &this.get(),
                "_validate_counter",
                Args::new([metric_name.get(), dimensions.get(), resource.get()]),
            )
            .await?;
        if world
            .is_instance(&amount, &world.name("builtins:bool")?)
            .await?
            || !(world
                .is_instance(&amount, &world.name("builtins:int")?)
                .await?)
            || (ordered(world, &amount, &Val::Int(1), std::cmp::Ordering::is_lt).await?)
            || ((!equal(world, &amount, &Val::Int(1)).await?)
                && (!contains(
                    world,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics.store:SUM_METRICS")
                        .await?,
                    &metric_name.get(),
                )
                .await?))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Unsupported amount for shared metric: ");
                        shown_1 += &shown(world, &metric_name.get(), ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let period_start = Shared::of(
            world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.observability.shared_metrics.store:_utc_now",
                                Args::default(),
                            )
                            .await?,
                            "date",
                            Args::default(),
                        )
                        .await?,
                    "isoformat",
                    Args::default(),
                )
                .await?,
        );
        let new_2 = resource.get();
        world.set(&this.get(), "_overflow_resource", new_2).await?;
        world.call(&this.get(), "_write_or_defer", Args::new([call(world, "hermes_cli.observability.shared_metrics.store:CounterWrite", Args::new([world.closure("hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_counter.<locals>.<lambda>", &[], shared_metrics_store_record_counter_lambda, vec![Param { name: "connection", kind: "", default: None }, Param { name: "total", kind: "", default: None }], &[("dimensions", &dimensions), ("metric_name", &metric_name), ("period_start", &period_start), ("resource", &resource), ("self", &this)]), Val::tuple({ let mut all_3 = Vec::new();
all_3.push(period_start.get());
all_3.push(metric_name.get());
all_3.push(call(world, "hermes_cli.observability.shared_metrics.store:_compact_json", Args::new([dimensions.get()])).await?);
all_3.extend(world.items(&world.iterator(&list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.look_up("hermes_cli.observability.shared_metrics.store:_RESOURCE_COLUMNS").await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let c = thing_6;
all_4.push(item(world, &resource.get(), &c).await?);
}
all_4 })).await?).await?);
all_3 }), amount.clone()])).await?])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_counter.<locals>.<lambda>`
fn shared_metrics_store_record_counter_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let total = locals.take("total");
        let dimensions = locals.shared("dimensions");
        let metric_name = locals.shared("metric_name");
        let period_start = locals.shared("period_start");
        let resource = locals.shared("resource");
        let this = locals.shared("self");
        Ok(world
            .call(
                &this.get(),
                "_record_counter_in_transaction",
                Args::new([
                    connection.clone(),
                    metric_name.get(),
                    dimensions.get(),
                    resource.get(),
                    period_start.get(),
                    total.clone(),
                ]),
            )
            .await?)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.update_rollup_state`
fn shared_metrics_store_update_rollup_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let state_key = locals.shared("state_key");
        let update = locals.shared("update");
        world.call(&this.get(), "_write_or_defer", Args::new([world.closure("hermes_cli.observability.shared_metrics.store:SharedMetricsStore.update_rollup_state.<locals>.<lambda>", &[], shared_metrics_store_update_rollup_state_lambda, vec![Param { name: "connection", kind: "", default: None }], &[("self", &this), ("state_key", &state_key), ("update", &update)])])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.update_rollup_state.<locals>.<lambda>`
fn shared_metrics_store_update_rollup_state_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let this = locals.shared("self");
        let state_key = locals.shared("state_key");
        let update = locals.shared("update");
        Ok(world
            .call(
                &this.get(),
                "_update_rollup_state",
                Args::new([connection.clone(), state_key.get(), update.get()]),
            )
            .await?)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._update_rollup_state`
fn shared_metrics_store_update_rollup_state_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let connection = locals.take("connection");
        let state_key = locals.take("state_key");
        let update = locals.take("update");
        let row = world
            .call(
                &world
                    .call(
                        &connection,
                        "execute",
                        Args::new([
                            text("SELECT value FROM telemetry_state WHERE key = ?"),
                            Val::tuple([state_key.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let mut state = Val::None;
        let mut done_1 = block(async {
            state = if !row.is_none() {
                call(
                    world,
                    "json:loads",
                    Args::new([item(world, &row, &text("value")).await?]),
                )
                .await?
            } else {
                Val::None
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    state = Val::None;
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
        let [part_3, part_4] = unpack(
            world,
            &world
                .call(
                    &update,
                    "__call__",
                    Args::new([
                        if world
                            .is_instance(&state, &world.name("builtins:dict")?)
                            .await?
                        {
                            state.clone()
                        } else {
                            Val::None
                        },
                    ]),
                )
                .await?,
        )
        .await?;
        let new_state = part_3;
        let rows = part_4;
        let valid = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &rows).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let r = thing_7;
                if !(world.is_true(&call(world, "hermes_cli.observability.shared_metrics.store:counter_dimensions_are_valid", Args::new([item(world, &r, &Val::Int(0)).await?, item(world, &r, &Val::Int(1)).await?])).await?).await? && world.is_true(&call(world, "hermes_cli.observability.shared_metrics.store:client_resource_is_valid", Args::new([item(world, &r, &Val::Int(2)).await?])).await?).await? && ((equal(world, &call(world, "builtins:len", Args::new([r.clone()])).await?, &Val::Int(4)).await?) || (equal(world, &item(world, &r, &Val::Int(4)).await?, &Val::Int(1)).await?) || ((contains(world, &world.look_up("hermes_cli.observability.shared_metrics.store:SUM_METRICS").await?, &item(world, &r, &Val::Int(0)).await?).await?) && (is_same(&call(world, "builtins:type", Args::new([item(world, &r, &Val::Int(4)).await?])).await?, &world.name("builtins:int")?)) && (ordered(world, &item(world, &r, &Val::Int(4)).await?, &Val::Int(1), std::cmp::Ordering::is_gt).await?)))) { continue; }
                all_5.push(r.clone());
            }
            all_5
        });
        if world.is_true(&valid).await? {
            world
                .call(&this, "_install_id", Args::new([connection.clone()]))
                .await?;
        }
        let mut each_8 = Each::of(world, &valid).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let [part_10, part_11, part_12, part_13, part_14] =
                unpack_rest(world, &thing_9, 4).await?;
            let metric_name = part_10;
            let dimensions = part_11;
            let resource = part_12;
            let period_start = part_13;
            let amount = part_14;
            world
                .call(
                    &this,
                    "_record_counter_in_transaction",
                    Args::new([
                        connection.clone(),
                        metric_name.clone(),
                        dimensions.clone(),
                        resource.clone(),
                        period_start.clone(),
                    ])
                    .all(&amount, world)
                    .await?,
                )
                .await?;
        }
        world.call(&connection, "execute", Args::new([text("INSERT INTO telemetry_state(key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value"), Val::tuple([state_key.clone(), call(world, "hermes_cli.observability.shared_metrics.store:_compact_json", Args::new([new_state.clone()])).await?])])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.recorded_milestones`
fn shared_metrics_store_recorded_milestones(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "_latched",
                Args::new([world
                    .look_up(
                        "hermes_cli.observability.shared_metrics.store:_MILESTONE_STATE_PREFIX",
                    )
                    .await?]),
            )
            .await
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_milestone`
fn shared_metrics_store_record_milestone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let milestone = locals.take("milestone");
        let install_age_bucket = locals.take("install_age_bucket");
        let resource = locals.take("resource");
        let dimensions = {
            let new_1 = NewDict::default();
            new_1.put(text("install_age_bucket"), install_age_bucket.clone());
            new_1.put(text("milestone"), milestone.clone());
            new_1.done()
        };
        world.call(&this, "_record_once_ever", Args::new([{ let mut shown_2 = String::new();
shown_2 += &shown(world, &world.look_up("hermes_cli.observability.shared_metrics.store:_MILESTONE_STATE_PREFIX").await?, ' ', "").await?;
shown_2 += &shown(world, &milestone, ' ', "").await?;
Val::from(shown_2) }, world.look_up("hermes_cli.observability.shared_metrics.store:MILESTONE_METRIC").await?, dimensions.clone(), resource.clone()])).await
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.recorded_features`
fn shared_metrics_store_recorded_features(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "_latched",
                Args::new([world
                    .look_up("hermes_cli.observability.shared_metrics.store:_FEATURE_STATE_PREFIX")
                    .await?]),
            )
            .await
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_feature_adoption`
fn shared_metrics_store_record_feature_adoption(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let feature = locals.take("feature");
        let days_bucket = locals.take("days_bucket");
        let resource = locals.take("resource");
        let dimensions = {
            let new_1 = NewDict::default();
            new_1.put(text("days_since_install_bucket"), days_bucket.clone());
            new_1.put(text("feature"), feature.clone());
            new_1.done()
        };
        world.call(&this, "_record_once_ever", Args::new([{ let mut shown_2 = String::new();
shown_2 += &shown(world, &world.look_up("hermes_cli.observability.shared_metrics.store:_FEATURE_STATE_PREFIX").await?, ' ', "").await?;
shown_2 += &shown(world, &feature, ' ', "").await?;
Val::from(shown_2) }, world.look_up("hermes_cli.observability.shared_metrics.store:FEATURE_ADOPTION_METRIC").await?, dimensions.clone(), resource.clone()])).await
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_counter_once_per_day`
fn shared_metrics_store_record_counter_once_per_day(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let metric_name = locals.shared("metric_name");
        let dimensions = locals.shared("dimensions");
        let resource = locals.shared("resource");
        world
            .call(
                &this.get(),
                "_validate_counter",
                Args::new([metric_name.get(), dimensions.get(), resource.get()]),
            )
            .await?;
        let today = Shared::of(
            world
                .call(
                    &call(
                        world,
                        "hermes_cli.observability.shared_metrics.store:_utc_now",
                        Args::default(),
                    )
                    .await?,
                    "date",
                    Args::default(),
                )
                .await?,
        );
        let base = Shared::of(op(world, Op::Add, &{ let mut shown_1 = String::new();
shown_1 += &shown(world, &world.look_up("hermes_cli.observability.shared_metrics.store:_DAILY_ONCE_STATE_PREFIX").await?, ' ', "").await?;
shown_1 += &shown(world, &metric_name.get(), ' ', "").await?;
shown_1.push_str(":");
Val::from(shown_1) }, &call(world, "hermes_cli.observability.shared_metrics.store:_compact_json", Args::new([{ let new_2 = NewDict::default();
let mut each_3 = Each::of(world, &world.call(&dimensions.get(), "items", Args::default()).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let [part_5, part_6] = unpack(world, &thing_4).await?;
let k = part_5;
let v = part_6;
if !(!equal(world, &k, &text("surface")).await?) { continue; }
new_2.put(k.clone(), v.clone());
}
new_2.done() }])).await?).await?);
        let recorded = Shared::of(list(vec![]));
        let write = world.closure("hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_counter_once_per_day.<locals>.write", &[], shared_metrics_store_record_counter_once_per_day_write, vec![Param { name: "connection", kind: "", default: None }], &[("base", &base), ("dimensions", &dimensions), ("metric_name", &metric_name), ("recorded", &recorded), ("resource", &resource), ("self", &this), ("today", &today)]);
        world
            .call(&this.get(), "_write_or_defer", Args::new([write.clone()]))
            .await?;
        call(world, "builtins:bool", Args::new([recorded.get()])).await
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_counter_once_per_day.<locals>.write`
fn shared_metrics_store_record_counter_once_per_day_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let base = locals.shared("base");
        let dimensions = locals.shared("dimensions");
        let metric_name = locals.shared("metric_name");
        let recorded = locals.shared("recorded");
        let resource = locals.shared("resource");
        let this = locals.shared("self");
        let today = locals.shared("today");
        let day = world
            .call(&today.get(), "isoformat", Args::default())
            .await?;
        let cutoff = world.call(&op(world, Op::Sub, &today.get(), &call(world, "hermes_cli.observability.shared_metrics.store:timedelta", Args::default().with("days", world.look_up("hermes_cli.observability.shared_metrics.store:_LOCAL_HISTORY_RETENTION_DAYS").await?)).await?).await?, "isoformat", Args::default()).await?;
        world.call(&connection, "execute", Args::new([text("INSERT OR IGNORE INTO telemetry_state(key, value) SELECT ? || '@' || value, value FROM telemetry_state WHERE key = ?"), Val::tuple([base.get(), base.get()])])).await?;
        world.call(&connection, "execute", Args::new([text("DELETE FROM telemetry_state WHERE key = ? OR (key > ? AND key < ? AND value < ?)"), Val::tuple([base.get(), { let mut shown_1 = String::new();
shown_1 += &shown(world, &base.get(), ' ', "").await?;
shown_1.push_str("@");
Val::from(shown_1) }, { let mut shown_2 = String::new();
shown_2 += &shown(world, &base.get(), ' ', "").await?;
shown_2.push_str("@\u{ffff}");
Val::from(shown_2) }, cutoff.clone()])])).await?;
        if world.is_true(&world.get(&world.call(&connection, "execute", Args::new([text("INSERT OR IGNORE INTO telemetry_state(key, value) VALUES (?, ?)"), Val::tuple([{ let mut shown_3 = String::new();
shown_3 += &shown(world, &base.get(), ' ', "").await?;
shown_3.push_str("@");
shown_3 += &shown(world, &day, ' ', "").await?;
Val::from(shown_3) }, day.clone()])])).await?, "rowcount").await?).await? {
world.call(&this.get(), "_install_id", Args::new([connection.clone()])).await?;
world.call(&this.get(), "_record_counter_in_transaction", Args::new([connection.clone(), metric_name.get(), dimensions.get(), resource.get(), day.clone()])).await?;
world.call(&recorded.get(), "append", Args::new([Val::Bool(true)])).await?;
}
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._latched`
fn shared_metrics_store_latched(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let prefix = locals.take("prefix");
        let mut rows = Val::None;
        let scope_1 = world.call(&this, "_connection", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let connection = entered_3;
            rows = world
                .call(
                    &world
                        .call(
                            &connection,
                            "execute",
                            Args::new([
                                text("SELECT key FROM telemetry_state WHERE key LIKE ?"),
                                Val::tuple([{
                                    let mut shown_4 = String::new();
                                    shown_4 += &shown(world, &prefix, ' ', "").await?;
                                    shown_4.push_str("%");
                                    Val::from(shown_4)
                                }]),
                            ]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &rows).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let row = thing_7;
                    all_5.push(
                        item(
                            world,
                            &item(world, &row, &text("key")).await?,
                            &slice(
                                world,
                                call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    );
                }
                all_5
            })]),
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_once_ever`
fn shared_metrics_store_record_once_ever(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let state_key = locals.take("state_key");
        let metric_name = locals.take("metric_name");
        let dimensions = locals.take("dimensions");
        let resource = locals.take("resource");
        world
            .call(
                &this,
                "_record_once_ever",
                Args::new([
                    state_key.clone(),
                    metric_name.clone(),
                    dimensions.clone(),
                    resource.clone(),
                ]),
            )
            .await
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.forget_latches`
fn shared_metrics_store_forget_latches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let prefix = locals.take("prefix");
        let scope_1 = world.call(&this, "_write", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let connection = entered_3;
            world
                .call(
                    &connection,
                    "execute",
                    Args::new([
                        text("DELETE FROM telemetry_state WHERE key LIKE ?"),
                        Val::tuple([{
                            let mut shown_4 = String::new();
                            shown_4 += &shown(world, &prefix, ' ', "").await?;
                            shown_4.push_str("%");
                            Val::from(shown_4)
                        }]),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._record_once_ever`
fn shared_metrics_store_record_once_ever_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let state_key = locals.take("state_key");
        let metric_name = locals.take("metric_name");
        let dimensions = locals.take("dimensions");
        let resource = locals.take("resource");
        world
            .call(
                &this,
                "_validate_counter",
                Args::new([metric_name.clone(), dimensions.clone(), resource.clone()]),
            )
            .await?;
        let now = call(
            world,
            "hermes_cli.observability.shared_metrics.store:_utc_now",
            Args::default(),
        )
        .await?;
        let scope_1 = world.call(&this, "_write", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let connection = entered_3;
let inserted = world.get(&world.call(&connection, "execute", Args::new([text("INSERT INTO telemetry_state(key, value) VALUES (?, ?) ON CONFLICT(key) DO NOTHING"), Val::tuple([state_key.clone(), call(world, "hermes_cli.observability.shared_metrics.store:_isoformat", Args::new([now.clone()])).await?])])).await?, "rowcount").await?;
if !world.is_true(&inserted).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
world.call(&this, "_install_id", Args::new([connection.clone()])).await?;
world.call(&this, "_record_counter_in_transaction", Args::new([connection.clone(), metric_name.clone(), dimensions.clone(), resource.clone(), world.call(&world.call(&now, "date", Args::default()).await?, "isoformat", Args::default()).await?])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._validate_counter`
fn shared_metrics_store_validate_counter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let metric_name = locals.take("metric_name");
        let dimensions = locals.take("dimensions");
        let resource = locals.take("resource");
        if !contains(
            world,
            &world
                .look_up("hermes_cli.observability.shared_metrics.store:COUNTER_METRICS")
                .await?,
            &metric_name,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Unsupported shared metric: ");
                        shown_1 += &shown(world, &metric_name, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.observability.shared_metrics.store:counter_dimensions_are_valid",
                    Args::new([metric_name.clone(), dimensions.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("Unsupported dimensions for shared metric: ");
                        shown_2 += &shown(world, &metric_name, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.observability.shared_metrics.store:client_resource_is_valid",
                    Args::new([resource.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Unsupported shared-metrics client resource")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._record_counter_in_transaction`
fn shared_metrics_store_record_counter_in_transaction(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let metric_name = locals.take("metric_name");
        let dimensions = locals.take("dimensions");
        let resource = locals.take("resource");
        let period_start = locals.take("period_start");
        let amount = locals.take("amount");
        world.call(&connection, "execute", Args::new([world.look_up("hermes_cli.observability.shared_metrics.store:_INCREMENT_COUNTER_SQL").await?, Val::tuple({ let mut all_1 = Vec::new();
all_1.push(period_start.clone());
all_1.push(metric_name.clone());
all_1.extend(world.items(&world.iterator(&list({ let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &world.look_up("hermes_cli.observability.shared_metrics.store:_RESOURCE_COLUMNS").await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let column = thing_4;
all_2.push(item(world, &resource, &column).await?);
}
all_2 })).await?).await?);
all_1.push(call(world, "hermes_cli.observability.shared_metrics.store:_compact_json", Args::new([dimensions.clone()])).await?);
all_1.push(amount.clone());
all_1 })])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.create_and_export_package`
fn shared_metrics_store_create_and_export_package(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut row = Val::None;
        let scope_1 = world.call(&this, "_connection", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let connection = entered_3;
row = world.call(&world.call(&connection, "execute", Args::new([world.look_up("hermes_cli.observability.shared_metrics.store:_PENDING_PERIOD_COUNT_SQL").await?])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_4 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([if !row.is_none() {
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("period_count")).await?]),
                    )
                    .await?
                } else {
                    Val::Int(0)
                }]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let _unused = thing_5;
            if world
                .call(&this, "_create_package", Args::default())
                .await?
                .is_none()
            {
                break;
            }
        }
        world
            .call(&this, "_export_and_prune", Args::default())
            .await
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._write_or_defer`
fn shared_metrics_store_write_or_defer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let write = locals.take("write");
        let scope_1 = call(
            world,
            "hermes_cli.observability.shared_metrics.store:_writing_batch",
            Args::new([this.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&this, "_write_batch", Args::new([write.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._write_batch`
fn shared_metrics_store_write_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let write = locals.take("write");
        let mut pending = Val::None;
        let scope_1 = world.get(&this, "_deferred_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_4, part_5] = unpack(
                world,
                &Val::tuple([
                    list({
                        let mut all_3 = Vec::new();
                        all_3.extend(world.items(&world.get(&this, "_deferred").await?).await?);
                        all_3.push(write.clone());
                        all_3
                    }),
                    list(vec![]),
                ]),
            )
            .await?;
            pending = part_4;
            world.set(&this, "_deferred", part_5).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let [part_6, part_7] = unpack(
            world,
            &world
                .call(&this, "_claim_overflow", Args::default())
                .await?,
        )
        .await?;
        let claimed = part_6;
        let resource = part_7;
        let mut done_8 = block(async {
            let mut done_9 = block(async {
                let scope_10 = world.call(&this, "_write", Args::default()).await?;
                let entered_12 = enter(world, &scope_10).await?;
                let done_11 = block(async {
                    let connection = entered_12;
                    let mut each_13 = Each::of(world, &pending).await?;
                    while let Some(thing_14) = each_13.next(world).await? {
                        let item_ = thing_14;
                        world
                            .call(&item_, "__call__", Args::new([connection.clone()]))
                            .await?;
                    }
                    world
                        .call(
                            &this,
                            "_record_overflow",
                            Args::new([connection.clone(), claimed.clone(), resource.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_10, done_11).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_15) = &done_9 {
                let error_15 = error_15.clone();
                if takes(world, &error_15, &world.name("builtins:BaseException")?).await? {
                    done_9 = block(async {
                        world
                            .call(&this, "_restore_overflow", Args::new([claimed.clone()]))
                            .await?;
                        return Err(error_15.clone());
                    })
                    .await;
                }
            }
            match done_9? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_16) = &done_8 {
            let error_16 = error_16.clone();
            if takes(
                world,
                &error_16,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_16.clone());
                done_8 = block(async {
let busy = Val::Bool((contains(world, &call(world, "builtins:str", Args::new([exc.clone()])).await?, &text("locked")).await?) || (contains(world, &call(world, "builtins:str", Args::new([exc.clone()])).await?, &text("busy")).await?));
let mut register = Val::None;
let scope_17 = world.get(&this, "_deferred_lock").await?;
enter(world, &scope_17).await?;
let done_18 = block(async {
world.call(&this, "_requeue", Args::new([list({ let mut all_19 = Vec::new();
all_19.extend(world.items(&if world.is_true(&busy).await? { pending.clone() } else { item(world, &pending, &slice(world, Val::None, Val::Int(-1), Val::None).await?).await? }).await?);
all_19.extend(world.items(&world.get(&this, "_deferred").await?).await?);
all_19 })])).await?;
let [part_20, part_21] = unpack(world, &Val::tuple([Val::Bool(!(world.is_true(&world.get(&this, "_drain_at_exit").await?).await?)), Val::Bool(true)])).await?;
register = part_20;
world.set(&this, "_drain_at_exit", part_21).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_17, done_18).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
if world.is_true(&register).await? {
call(world, "atexit:register", Args::new([world.get(&this, "drain_deferred").await?])).await?;
let scope_22 = world.look_up("hermes_cli.observability.shared_metrics.store:_DEFERRING_STORES_LOCK").await?;
enter(world, &scope_22).await?;
let done_23 = block(async {
world.call(&world.look_up("hermes_cli.observability.shared_metrics.store:_DEFERRING_STORES").await?, "append", Args::new([this.clone()])).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_22, done_23).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
if !world.is_true(&busy).await? {
return Err(error_16.clone());
}
Ok(Flow::Next)
}).await;
            }
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._requeue`
fn shared_metrics_store_requeue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pending = locals.take("pending");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.observability.shared_metrics.store:bound_deferred_writes",
                Args::new([
                    pending.clone(),
                    world
                        .look_up(
                            "hermes_cli.observability.shared_metrics.store:_DEFERRED_WRITES_MAX",
                        )
                        .await?,
                ]),
            )
            .await?,
        )
        .await?;
        world.set(&this, "_deferred", part_1).await?;
        let lost = part_2;
        if world.is_true(&lost).await? {
            let own_3 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_3, "_overflow_lost").await?,
                &lost,
            )
            .await?;
            world.set(&own_3, "_overflow_lost", new).await?;
            world
                .call(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics.store:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("Shared-metrics store stayed busy; dropped %d deferred updates"),
                        lost.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._claim_overflow`
fn shared_metrics_store_claim_overflow(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_deferred_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let resource = world.get(&this, "_overflow_resource").await?;
            if resource.is_none()
                || (ordered(
                    world,
                    &world.get(&this, "_overflow_lost").await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::tuple([Val::Int(0), resource.clone()])));
            }
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([world.get(&this, "_overflow_lost").await?, Val::Int(0)]),
            )
            .await?;
            let claimed = part_3;
            world.set(&this, "_overflow_lost", part_4).await?;
            return Ok(Flow::Return(Val::tuple([
                claimed.clone(),
                resource.clone(),
            ])));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._restore_overflow`
fn shared_metrics_store_restore_overflow(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let claimed = locals.take("claimed");
        if world.is_true(&claimed).await? {
            let scope_1 = world.get(&this, "_deferred_lock").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                let own_3 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_3, "_overflow_lost").await?,
                    &claimed,
                )
                .await?;
                world.set(&own_3, "_overflow_lost", new).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._record_overflow`
fn shared_metrics_store_record_overflow(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let connection = locals.take("connection");
        let claimed = locals.take("claimed");
        let resource = locals.take("resource");
        if (ordered(world, &claimed, &Val::Int(0), std::cmp::Ordering::is_le).await?)
            || resource.is_none()
        {
            return Ok(Val::None);
        }
        world
            .call(
                &this,
                "_record_counter_in_transaction",
                Args::new([
                    connection.clone(),
                    world
                        .look_up("hermes_cli.observability.shared_metrics.store:DELIVERY_METRIC")
                        .await?,
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics.store:delivery_dimensions",
                        Args::new([text("overflow")]),
                    )
                    .await?,
                    resource.clone(),
                    world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.observability.shared_metrics.store:_utc_now",
                                        Args::default(),
                                    )
                                    .await?,
                                    "date",
                                    Args::default(),
                                )
                                .await?,
                            "isoformat",
                            Args::default(),
                        )
                        .await?,
                    claimed.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_delivery`
fn shared_metrics_store_record_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let connection = locals.take("connection");
        let event = locals.take("event");
        let resource = locals.take("resource");
        if resource.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.observability.shared_metrics.store:client_resource_is_valid",
                        Args::new([resource.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        world
            .call(
                &this,
                "_record_counter_in_transaction",
                Args::new([
                    connection.clone(),
                    world
                        .look_up("hermes_cli.observability.shared_metrics.store:DELIVERY_METRIC")
                        .await?,
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics.store:delivery_dimensions",
                        Args::new([event.clone()]),
                    )
                    .await?,
                    resource.clone(),
                    world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.observability.shared_metrics.store:_utc_now",
                                        Args::default(),
                                    )
                                    .await?,
                                    "date",
                                    Args::default(),
                                )
                                .await?,
                            "isoformat",
                            Args::default(),
                        )
                        .await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.drain_deferred`
fn shared_metrics_store_drain_deferred(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let busy_timeout_ms = locals.take("busy_timeout_ms");
        let scope_1 = call(
            world,
            "hermes_cli.observability.shared_metrics.store:_writing_batch",
            Args::new([this.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&this, "_drain_batch", Args::new([busy_timeout_ms.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._drain_batch`
fn shared_metrics_store_drain_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let busy_timeout_ms = locals.take("busy_timeout_ms");
        let mut pending = Val::None;
        let scope_1 = world.get(&this, "_deferred_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([world.get(&this, "_deferred").await?, list(vec![])]),
            )
            .await?;
            pending = part_3;
            world.set(&this, "_deferred", part_4).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&pending).await? {
            return Ok(Val::None);
        }
        let [part_5, part_6] = unpack(
            world,
            &world
                .call(&this, "_claim_overflow", Args::default())
                .await?,
        )
        .await?;
        let claimed = part_5;
        let resource = part_6;
        let mut done_7 = block(async {
            let mut done_8 = block(async {
                let scope_9 = world
                    .call(
                        &this,
                        "_write",
                        Args::default().with("busy_timeout_ms", busy_timeout_ms.clone()),
                    )
                    .await?;
                let entered_11 = enter(world, &scope_9).await?;
                let done_10 = block(async {
                    let connection = entered_11;
                    let mut each_12 = Each::of(world, &pending).await?;
                    while let Some(thing_13) = each_12.next(world).await? {
                        let item_ = thing_13;
                        world
                            .call(&item_, "__call__", Args::new([connection.clone()]))
                            .await?;
                    }
                    world
                        .call(
                            &this,
                            "_record_overflow",
                            Args::new([connection.clone(), claimed.clone(), resource.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_9, done_10).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_14) = &done_8 {
                let error_14 = error_14.clone();
                if takes(world, &error_14, &world.name("builtins:BaseException")?).await? {
                    done_8 = block(async {
                        world
                            .call(&this, "_restore_overflow", Args::new([claimed.clone()]))
                            .await?;
                        return Err(error_14.clone());
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_15) = &done_7 {
            let error_15 = error_15.clone();
            if takes(world, &error_15, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_15.clone());
                done_7 = block(async {
                    if world
                        .is_instance(&exc, &world.look_up("sqlite3:OperationalError").await?)
                        .await?
                        && ((contains(
                            world,
                            &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            &text("locked"),
                        )
                        .await?)
                            || (contains(
                                world,
                                &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                &text("busy"),
                            )
                            .await?))
                    {
                        let scope_16 = world.get(&this, "_deferred_lock").await?;
                        enter(world, &scope_16).await?;
                        let done_17 = block(async {
                            world
                                .call(
                                    &this,
                                    "_requeue",
                                    Args::new([list({
                                        let mut all_18 = Vec::new();
                                        all_18.extend(world.items(&pending).await?);
                                        all_18.extend(
                                            world
                                                .items(&world.get(&this, "_deferred").await?)
                                                .await?,
                                        );
                                        all_18
                                    })]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        match leave(world, &scope_16, done_17).await? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
                        return Ok(Flow::Return(Val::None));
                    }
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics.store:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("Unable to write %d deferred shared-metrics updates"),
                                call(world, "builtins:len", Args::new([pending.clone()])).await?,
                            ])
                            .with("exc_info", error_15.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.create_and_export_package_if_due`
fn shared_metrics_store_create_and_export_package_if_due(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "drain_deferred",
                Args::new([world
                    .look_up("hermes_cli.observability.shared_metrics.store:_BUSY_TIMEOUT_MS")
                    .await?]),
            )
            .await?;
        world
            .call(&this, "_create_pending_packages_if_due", Args::default())
            .await?;
        world
            .call(&this, "_export_and_prune", Args::default())
            .await
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._export_and_prune`
fn shared_metrics_store_export_and_prune(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let exported = world
            .call(&this, "_export_pending_packages", Args::default())
            .await?;
        let mut done_1 = block(async {
            world
                .call(&this, "_prune_expired_history", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics.store:logger")
                                .await?,
                            "warning",
                            Args::new([text("Unable to prune expired shared-metrics history")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        Ok(exported.clone())
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore.counter_snapshot`
fn shared_metrics_store_counter_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut rows = Val::None;
        let scope_1 = world.call(&this, "_connection", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let connection = entered_3;
rows = world.call(&world.call(&connection, "execute", Args::new([text("\n                SELECT period_start, metric_name, hermes_version, os_family, architecture,\n                    install_method, dimensions_json, value, packaged_value\n                FROM counter_aggregates\n                ORDER BY period_start, hermes_version, os_family, architecture, install_method,\n                    metric_name, dimensions_json\n                ")])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &rows).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let row = thing_6;
                all_4.push({
                    let new_7 = NewDict::default();
                    new_7.put(
                        text("period_start"),
                        item(world, &row, &text("period_start")).await?,
                    );
                    new_7.put(
                        text("metric_name"),
                        item(world, &row, &text("metric_name")).await?,
                    );
                    new_7.put(
                        text("resource"),
                        call(
                            world,
                            "hermes_cli.observability.shared_metrics.store:_row_resource",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    );
                    new_7.put(
                        text("dimensions"),
                        call(
                            world,
                            "json:loads",
                            Args::new([item(world, &row, &text("dimensions_json")).await?]),
                        )
                        .await?,
                    );
                    new_7.put(text("value"), item(world, &row, &text("value")).await?);
                    new_7.put(
                        text("packaged_value"),
                        item(world, &row, &text("packaged_value")).await?,
                    );
                    new_7.done()
                });
            }
            all_4
        }))
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._connection`
fn shared_metrics_store_connection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let busy_timeout_ms = locals.take("busy_timeout_ms");
        let connection = call(
            world,
            "sqlite3:connect",
            Args::new([world.get(&this, "database_path").await?]).with(
                "timeout",
                op(world, Op::Div, &busy_timeout_ms, &Val::Int(1000)).await?,
            ),
        )
        .await?;
        let done_1 = block(async {
            world
                .set(
                    &connection,
                    "row_factory",
                    world.look_up("sqlite3:Row").await?,
                )
                .await?;
            world
                .call(
                    &connection,
                    "execute",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("PRAGMA busy_timeout=");
                        shown_2 += &shown(world, &busy_timeout_ms, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?;
            let scope_3 = connection.clone();
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                locals.give(connection.clone()).await?;
                Ok(Flow::Next)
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
        let end_5 = block(async {
            world.call(&connection, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_5 {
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

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._write`
fn shared_metrics_store_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let busy_timeout_ms = locals.take("busy_timeout_ms");
        let scope_1 = world
            .call(
                &this,
                "_connection",
                Args::default().with("busy_timeout_ms", busy_timeout_ms.clone()),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let connection = entered_3;
            let scope_4 = call(
                world,
                "hermes_cli.observability.shared_metrics.store:write_txn",
                Args::new([connection.clone()]),
            )
            .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                locals.give(connection.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._ensure_schema`
fn shared_metrics_store_ensure_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world
            .call(
                &this,
                "_write",
                Args::default().with(
                    "busy_timeout_ms",
                    world
                        .look_up(
                            "hermes_cli.observability.shared_metrics.store:_SCHEMA_BUSY_TIMEOUT_MS",
                        )
                        .await?,
                ),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let connection = entered_3;
world.call(&connection, "execute", Args::new([world.look_up("hermes_cli.observability.shared_metrics.store:_CREATE_TELEMETRY_STATE_SQL").await?])).await?;
let schema_row = world.call(&world.call(&connection, "execute", Args::new([text("SELECT value FROM telemetry_state WHERE key = 'schema_version'")])).await?, "fetchone", Args::default()).await?;
let mut schema_version = if !schema_row.is_none() { call(world, "builtins:str", Args::new([item(world, &schema_row, &text("value")).await?])).await? } else { Val::None };
let mut statement = Val::None;
if equal(world, &schema_version, &text("1")).await? {
let mut each_4 = Each::of(world, &world.look_up("hermes_cli.observability.shared_metrics.store:_MIGRATE_V1_SQL").await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
statement = thing_5;
world.call(&connection, "execute", Args::new([statement.clone()])).await?;
}
schema_version = world.look_up("hermes_cli.observability.shared_metrics.store:_STORE_SCHEMA_VERSION").await?;
}
if !schema_version.is_none() && (!equal(world, &schema_version, &world.look_up("hermes_cli.observability.shared_metrics.store:_STORE_SCHEMA_VERSION").await?).await?) {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("Unsupported shared-metrics store schema version: ");
shown_6 += &shown(world, &schema_version, ' ', "").await?;
Val::from(shown_6) }])).await?).await);
}
world.call(&connection, "execute", Args::new([world.look_up("hermes_cli.observability.shared_metrics.store:_CREATE_COUNTER_AGGREGATES_SQL").await?])).await?;
world.call(&connection, "execute", Args::new([world.look_up("hermes_cli.observability.shared_metrics.store:_CREATE_PACKAGE_OUTBOX_SQL").await?])).await?;
let existing = set(world, { let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &world.call(&connection, "execute", Args::new([text("PRAGMA table_info(package_outbox)")])).await?).await?;
while let Some(thing_9) = each_8.next(world).await? {
let row = thing_9;
all_7.push(call(world, "builtins:str", Args::new([item(world, &row, &text("name")).await?])).await?);
}
all_7 }).await?;
let mut each_10 = Each::of(world, &world.look_up("hermes_cli.observability.shared_metrics.store:_SEND_COLUMNS").await?).await?;
while let Some(thing_11) = each_10.next(world).await? {
let [part_12, part_13] = unpack(world, &thing_11).await?;
let column = part_12;
let declaration = part_13;
if !contains(world, &existing, &column).await? {
call(world, "hermes_cli.observability.shared_metrics.store:add_column_if_missing", Args::new([connection.clone(), text("package_outbox"), column.clone(), { let mut shown_14 = String::new();
shown_14 += &shown(world, &column, ' ', "").await?;
shown_14.push_str(" ");
shown_14 += &shown(world, &declaration, ' ', "").await?;
Val::from(shown_14) }])).await?;
}
}
let mut each_15 = Each::of(world, &world.look_up("hermes_cli.observability.shared_metrics.store:_CREATE_CONSENT_TABLES_SQL").await?).await?;
while let Some(thing_16) = each_15.next(world).await? {
statement = thing_16;
world.call(&connection, "execute", Args::new([statement.clone()])).await?;
}
world.call(&connection, "execute", Args::new([text("INSERT INTO telemetry_state(key, value) VALUES ('schema_version', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value"), Val::tuple([world.look_up("hermes_cli.observability.shared_metrics.store:_STORE_SCHEMA_VERSION").await?])])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._install_id`
fn shared_metrics_store_install_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let query = text("SELECT value FROM telemetry_state WHERE key = 'install_id'");
        let mut row = world
            .call(
                &world
                    .call(&connection, "execute", Args::new([query.clone()]))
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            world.call(&connection, "execute", Args::new([text("INSERT OR IGNORE INTO telemetry_state(key, value) VALUES ('install_id', ?)"), Val::tuple([call(world, "builtins:str", Args::new([call(world, "uuid:uuid4", Args::default()).await?])).await?])])).await?;
            row = world
                .call(
                    &world
                        .call(&connection, "execute", Args::new([query.clone()]))
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
        }
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("Unable to create the shared-metrics install identity")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "builtins:str",
            Args::new([item(world, &row, &text("value")).await?]),
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._parse_state_timestamp`
fn shared_metrics_store_parse_state_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mut parsed = Val::None;
        let mut done_1 = block(async {
            parsed = world
                .call(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics.store:datetime")
                        .await?,
                    "fromisoformat",
                    Args::new([call(world, "builtins:str", Args::new([value.clone()])).await?]),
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
        Ok(if world.get(&parsed, "tzinfo").await?.is_none() {
            Val::None
        } else {
            world
                .call(
                    &parsed,
                    "astimezone",
                    Args::new([world
                        .look_up("hermes_cli.observability.shared_metrics.store:UTC")
                        .await?]),
                )
                .await?
        })
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._create_pending_packages_if_due`
fn shared_metrics_store_create_pending_packages_if_due(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = call(
            world,
            "hermes_cli.observability.shared_metrics.store:_utc_now",
            Args::default(),
        )
        .await?;
        let scope_1 = world.call(&this, "_write", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let connection = entered_3;
let package_created_today = world.call(&world.call(&connection, "execute", Args::new([text("SELECT 1 FROM package_outbox WHERE substr(created_at, 1, 10) >= ? LIMIT 1"), Val::tuple([world.call(&world.call(&now, "date", Args::default()).await?, "isoformat", Args::default()).await?])])).await?, "fetchone", Args::default()).await?;
if package_created_today.is_none() {
while !world.call(&this, "_create_package_in_transaction", Args::new([connection.clone(), now.clone()])).await?.is_none() {
}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._create_package`
fn shared_metrics_store_create_package(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.call(&this, "_write", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let connection = entered_3;
            return Ok(Flow::Return(
                world
                    .call(
                        &this,
                        "_create_package_in_transaction",
                        Args::new([
                            connection.clone(),
                            call(
                                world,
                                "hermes_cli.observability.shared_metrics.store:_utc_now",
                                Args::default(),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._create_package_in_transaction`
fn shared_metrics_store_create_package_in_transaction(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let connection = locals.take("connection");
        let now = locals.take("now");
        let period_row = world.call(&world.call(&connection, "execute", Args::new([text("\n                SELECT period_start, hermes_version, os_family, architecture, install_method\n                FROM counter_aggregates WHERE value > packaged_value AND metric_name != ?\n                ORDER BY period_start, hermes_version, os_family, architecture, install_method\n                LIMIT 1\n                "), Val::tuple([world.look_up("hermes_cli.observability.shared_metrics.store:DELIVERY_METRIC").await?])])).await?, "fetchone", Args::default()).await?;
        if period_row.is_none()
            || !(world
                .is_true(&item(world, &period_row, &text("period_start")).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let period_value = item(world, &period_row, &text("period_start")).await?;
        let resource = call(
            world,
            "hermes_cli.observability.shared_metrics.store:_row_resource",
            Args::new([period_row.clone()]),
        )
        .await?;
        let resource_values = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics.store:_RESOURCE_COLUMNS")
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let column = thing_3;
                    all_1.push(item(world, &resource, &column).await?);
                }
                all_1
            })]),
        )
        .await?;
        let rows = world.call(&world.call(&connection, "execute", Args::new([text("\n                SELECT metric_name, dimensions_json, value, packaged_value FROM counter_aggregates\n                WHERE period_start = ? AND hermes_version = ? AND os_family = ?\n                  AND architecture = ? AND install_method = ? AND value > packaged_value\n                ORDER BY metric_name, dimensions_json\n                "), Val::tuple({ let mut all_4 = Vec::new();
all_4.push(period_value.clone());
all_4.extend(world.items(&resource_values).await?);
all_4 })])).await?, "fetchall", Args::default()).await?;
        let period_start = world
            .call(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics.store:datetime")
                            .await?,
                        "fromisoformat",
                        Args::new([
                            call(world, "builtins:str", Args::new([period_value.clone()])).await?,
                        ]),
                    )
                    .await?,
                "replace",
                Args::default().with(
                    "tzinfo",
                    world
                        .look_up("hermes_cli.observability.shared_metrics.store:UTC")
                        .await?,
                ),
            )
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.observability.shared_metrics.store:client_resource_is_valid",
                    Args::new([resource.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Unsupported shared-metrics client resource")]),
                )
                .await?,
            )
            .await);
        }
        let metrics = world
            .call(&this, "_package_metrics", Args::new([rows.clone()]))
            .await?;
        if !world.is_true(&metrics).await? {
            world
                .call(
                    &this,
                    "_mark_packaged",
                    Args::new([
                        connection.clone(),
                        rows.clone(),
                        period_value.clone(),
                        resource_values.clone(),
                    ]),
                )
                .await?;
            return world
                .call(
                    &this,
                    "_create_package_in_transaction",
                    Args::new([connection.clone(), now.clone()]),
                )
                .await;
        }
        let payload = {
            let new_5 = NewDict::default();
            new_5.put(
                text("schema_version"),
                world
                    .look_up(
                        "hermes_cli.observability.shared_metrics.store:_PACKAGE_SCHEMA_VERSION",
                    )
                    .await?,
            );
            new_5.put(
                text("package_id"),
                call(
                    world,
                    "builtins:str",
                    Args::new([call(world, "uuid:uuid4", Args::default()).await?]),
                )
                .await?,
            );
            new_5.put(
                text("install_id"),
                world
                    .call(&this, "_install_id", Args::new([connection.clone()]))
                    .await?,
            );
            new_5.put(
                text("period_start"),
                call(
                    world,
                    "hermes_cli.observability.shared_metrics.store:_isoformat",
                    Args::new([period_start.clone()]),
                )
                .await?,
            );
            new_5.put(
                text("period_end"),
                call(
                    world,
                    "hermes_cli.observability.shared_metrics.store:_isoformat",
                    Args::new([op(
                        world,
                        Op::Add,
                        &period_start,
                        &call(
                            world,
                            "hermes_cli.observability.shared_metrics.store:timedelta",
                            Args::default().with("days", Val::Int(1)),
                        )
                        .await?,
                    )
                    .await?]),
                )
                .await?,
            );
            new_5.put(
                text("generated_at"),
                call(
                    world,
                    "hermes_cli.observability.shared_metrics.store:_isoformat",
                    Args::new([now.clone()]),
                )
                .await?,
            );
            new_5.put(text("resource"), resource.clone());
            new_5.put(text("metrics"), metrics.clone());
            new_5.done()
        };
        world.call(&connection, "execute", Args::new([text("INSERT INTO package_outbox( package_id, period_start, period_end, payload_json, created_at ) VALUES (?, ?, ?, ?, ?)"), Val::tuple([item(world, &payload, &text("package_id")).await?, item(world, &payload, &text("period_start")).await?, item(world, &payload, &text("period_end")).await?, call(world, "hermes_cli.observability.shared_metrics.store:_compact_json", Args::new([payload.clone()])).await?, item(world, &payload, &text("generated_at")).await?])])).await?;
        world.call(&connection, "execute", Args::new([text("INSERT INTO consent_marks(name, stamp) VALUES ('data', ?) ON CONFLICT(name) DO UPDATE SET stamp = MAX(stamp, excluded.stamp)"), Val::tuple([item(world, &payload, &text("period_end")).await?])])).await?;
        world
            .call(
                &this,
                "_mark_packaged",
                Args::new([
                    connection.clone(),
                    rows.clone(),
                    period_value.clone(),
                    resource_values.clone(),
                ]),
            )
            .await?;
        Ok(payload.clone())
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._mark_packaged`
fn shared_metrics_store_mark_packaged(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let rows = locals.take("rows");
        let period_value = locals.take("period_value");
        let resource_values = locals.take("resource_values");
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            world.call(&connection, "execute", Args::new([text("\n                    UPDATE counter_aggregates SET packaged_value = value\n                    WHERE period_start = ? AND metric_name = ? AND hermes_version = ?\n                      AND os_family = ? AND architecture = ? AND install_method = ?\n                      AND dimensions_json = ?\n                    "), Val::tuple({ let mut all_3 = Vec::new();
all_3.push(period_value.clone());
all_3.push(item(world, &row, &text("metric_name")).await?);
all_3.extend(world.items(&resource_values).await?);
all_3.push(item(world, &row, &text("dimensions_json")).await?);
all_3 })])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._package_metrics`
fn shared_metrics_store_package_metrics(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let rows = locals.take("rows");
        let merged = NewDict::default().done();
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let metric = world
                .call(&cls, "_package_metric", Args::new([row.clone()]))
                .await?;
            if metric.is_none() {
                continue;
            }
            let key = Val::tuple([
                item(world, &metric, &text("name")).await?,
                call(
                    world,
                    "hermes_cli.observability.shared_metrics.store:_compact_json",
                    Args::new([item(world, &metric, &text("dimensions")).await?]),
                )
                .await?,
            ]);
            if contains(world, &merged, &key).await? {
                let own_3 = item(world, &merged, &key).await?;
                let index_4 = text("value");
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_3, &index_4).await?,
                    &item(world, &metric, &text("value")).await?,
                )
                .await?;
                put_item(world, &own_3, &index_4, new).await?;
            } else {
                put_item(world, &merged, &key, metric.clone()).await?;
            }
        }
        call(
            world,
            "builtins:list",
            Args::new([world.call(&merged, "values", Args::default()).await?]),
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._package_metric`
fn shared_metrics_store_package_metric(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let metric_name = call(
            world,
            "builtins:str",
            Args::new([item(world, &row, &text("metric_name")).await?]),
        )
        .await?;
        let mut dimensions = call(
            world,
            "json:loads",
            Args::new([item(world, &row, &text("dimensions_json")).await?]),
        )
        .await?;
        if !(world.is_instance(&dimensions, &world.name("builtins:dict")?).await?) || !(world.is_true(&call(world, "hermes_cli.observability.shared_metrics.store:counter_dimensions_shape_is_known", Args::new([metric_name.clone(), dimensions.clone()])).await?).await?) {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Unsupported dimensions for shared metric: ");
shown_1 += &shown(world, &metric_name, ' ', "").await?;
Val::from(shown_1) }])).await?).await);
}
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.observability.shared_metrics.store:counter_dimensions_are_valid",
                    Args::new([metric_name.clone(), dimensions.clone()]),
                )
                .await?,
            )
            .await?)
        {
            let conformed = call(
                world,
                "hermes_cli.observability.shared_metrics.store:conform_counter_dimensions",
                Args::new([metric_name.clone(), dimensions.clone()]),
            )
            .await?;
            if conformed.is_none() {
                world.call(&world.look_up("hermes_cli.observability.shared_metrics.store:logger").await?, "info", Args::new([text("Shared-metric %s row holds a retired value with no bucket; not packaged"), metric_name.clone()])).await?;
                return Ok(Val::None);
            }
            world.call(&world.look_up("hermes_cli.observability.shared_metrics.store:logger").await?, "info", Args::new([text("Shared-metric %s row drifted out of the contract since it was recorded; packaged with bucketed dimensions %s"), metric_name.clone(), call(world, "hermes_cli.observability.shared_metrics.store:_compact_json", Args::new([conformed.clone()])).await?])).await?;
            dimensions = conformed.clone();
        }
        Ok({
            let new_2 = NewDict::default();
            new_2.put(text("name"), metric_name.clone());
            new_2.put(text("type"), text("counter"));
            new_2.put(text("dimensions"), dimensions.clone());
            new_2.put(
                text("value"),
                op(
                    world,
                    Op::Sub,
                    &item(world, &row, &text("value")).await?,
                    &item(world, &row, &text("packaged_value")).await?,
                )
                .await?,
            );
            new_2.done()
        })
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._export_pending_packages`
fn shared_metrics_store_export_pending_packages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut connection = Val::None;
        let mut rows = Val::None;
        let scope_1 = world.call(&this, "_connection", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
connection = entered_3;
rows = world.call(&world.call(&connection, "execute", Args::new([text("SELECT package_id, payload_json FROM package_outbox WHERE exported_at IS NULL ORDER BY created_at, package_id")])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let exported = list(vec![]);
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let row = thing_5;
            let package_id = call(
                world,
                "builtins:str",
                Args::new([item(world, &row, &text("package_id")).await?]),
            )
            .await?;
            let path = op(
                world,
                Op::Div,
                &world.get(&this, "outbox_directory").await?,
                &{
                    let mut shown_6 = String::new();
                    shown_6 += &shown(world, &package_id, ' ', "").await?;
                    shown_6.push_str(".json");
                    Val::from(shown_6)
                },
            )
            .await?;
            call(
                world,
                "hermes_cli.observability.shared_metrics.store:atomic_json_write",
                Args::new([
                    path.clone(),
                    call(
                        world,
                        "json:loads",
                        Args::new([item(world, &row, &text("payload_json")).await?]),
                    )
                    .await?,
                ])
                .with("indent", Val::None)
                .with("separators", Val::tuple([text(","), text(":")]))
                .with("sort_keys", Val::Bool(true))
                .with("mode", Val::Int(384)),
            )
            .await?;
            let scope_7 = world.call(&this, "_connection", Args::default()).await?;
            let entered_9 = enter(world, &scope_7).await?;
            let done_8 = block(async {
connection = entered_9;
world.call(&connection, "execute", Args::new([text("UPDATE package_outbox SET exported_at = ? WHERE package_id = ? AND exported_at IS NULL"), Val::tuple([call(world, "hermes_cli.observability.shared_metrics.store:_isoformat", Args::new([call(world, "hermes_cli.observability.shared_metrics.store:_utc_now", Args::default()).await?])).await?, package_id.clone()])])).await?;
Ok(Flow::Next)
}).await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            world
                .call(&exported, "append", Args::new([path.clone()]))
                .await?;
        }
        Ok(exported.clone())
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._prune_expired_history`
fn shared_metrics_store_prune_expired_history(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = locals.take("now");
        let cutoff = op(world, Op::Sub, &{ let first_1 = now.clone();
if world.is_true(&first_1).await? { first_1 } else { call(world, "hermes_cli.observability.shared_metrics.store:_utc_now", Args::default()).await? } }, &call(world, "hermes_cli.observability.shared_metrics.store:timedelta", Args::default().with("days", world.look_up("hermes_cli.observability.shared_metrics.store:_LOCAL_HISTORY_RETENTION_DAYS").await?)).await?).await?;
        let cutoff_timestamp = call(
            world,
            "hermes_cli.observability.shared_metrics.store:_isoformat",
            Args::new([cutoff.clone()]),
        )
        .await?;
        let mut connection = Val::None;
        let mut rows = Val::None;
        let scope_2 = world.call(&this, "_connection", Args::default()).await?;
        let entered_4 = enter(world, &scope_2).await?;
        let done_3 = block(async {
connection = entered_4;
rows = world.call(&world.call(&connection, "execute", Args::new([text("SELECT package_id FROM package_outbox WHERE exported_at IS NOT NULL AND exported_at < ? ORDER BY exported_at, package_id"), Val::tuple([cutoff_timestamp.clone()])])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let removable_package_ids = list(vec![]);
        let mut package_id = Val::None;
        let mut each_5 = Each::of(world, &rows).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let row = thing_6;
            package_id = call(
                world,
                "builtins:str",
                Args::new([item(world, &row, &text("package_id")).await?]),
            )
            .await?;
            let mut done_7 = block(async {
                world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &world.get(&this, "outbox_directory").await?,
                            &{
                                let mut shown_8 = String::new();
                                shown_8 += &shown(world, &package_id, ' ', "").await?;
                                shown_8.push_str(".json");
                                Val::from(shown_8)
                            },
                        )
                        .await?,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
                world
                    .call(
                        &removable_package_ids,
                        "append",
                        Args::new([package_id.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_7 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:OSError")?).await? {
                    done_7 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("hermes_cli.observability.shared_metrics.store:logger")
                                    .await?,
                                "warning",
                                Args::new([
                                    text("Unable to prune expired shared-metrics package %s"),
                                    package_id.clone(),
                                ])
                                .with("exc_info", error_9.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_7? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        let scope_10 = world.call(&this, "_write", Args::default()).await?;
        let entered_12 = enter(world, &scope_10).await?;
        let done_11 = block(async {
connection = entered_12;
if world.is_true(&removable_package_ids).await? {
world.call(&this, "_count_expired_unsent", Args::new([connection.clone(), removable_package_ids.clone(), cutoff_timestamp.clone()])).await?;
}
world.call(&connection, "execute", Args::new([text("UPDATE package_outbox SET payload_json = '' WHERE exported_at IS NOT NULL AND send_state IN ('sent', 'rejected') AND payload_json != ''")])).await?;
let mut each_13 = Each::of(world, &removable_package_ids).await?;
while let Some(thing_14) = each_13.next(world).await? {
package_id = thing_14;
world.call(&connection, "execute", Args::new([text("DELETE FROM package_outbox WHERE package_id = ? AND exported_at IS NOT NULL AND exported_at < ?"), Val::tuple([package_id.clone(), cutoff_timestamp.clone()])])).await?;
}
world.call(&connection, "execute", Args::new([text("\n                    DELETE FROM counter_aggregates\n                    WHERE period_start < ? AND (value = packaged_value OR metric_name = ?) AND NOT EXISTS (\n                        SELECT 1 FROM package_outbox WHERE exported_at IS NULL\n                          AND substr(package_outbox.period_start, 1, 10)\n                              = counter_aggregates.period_start\n                    )\n                    "), Val::tuple([world.call(&world.call(&cutoff, "date", Args::default()).await?, "isoformat", Args::default()).await?, world.look_up("hermes_cli.observability.shared_metrics.store:DELIVERY_METRIC").await?])])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_10, done_11).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.store:SharedMetricsStore._count_expired_unsent`
fn shared_metrics_store_count_expired_unsent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let connection = locals.take("connection");
        let package_ids = locals.take("package_ids");
        let cutoff_timestamp = locals.take("cutoff_timestamp");
        let consent_gate_sql = world
            .look_up("hermes_cli.observability.shared_metrics_sender:CONSENT_GATE_SQL")
            .await?;
        let placeholders = world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &package_ids).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let _unused = thing_3;
                        all_1.push(text("?"));
                    }
                    all_1
                })]),
            )
            .await?;
        let rows = world.call(&world.call(&connection, "execute", Args::new([op(world, Op::Add, &{ let mut shown_4 = String::new();
shown_4.push_str("SELECT payload_json FROM package_outbox WHERE package_id IN (");
shown_4 += &shown(world, &placeholders, ' ', "").await?;
shown_4.push_str(") AND exported_at IS NOT NULL AND exported_at < ? AND (send_state IS NULL OR send_state = 'pending') AND ");
Val::from(shown_4) }, &consent_gate_sql).await?, Val::tuple({ let mut all_5 = Vec::new();
all_5.extend(world.items(&package_ids).await?);
all_5.push(cutoff_timestamp.clone());
all_5 })])).await?, "fetchall", Args::default()).await?;
        let mut resource = world.get(&this, "_overflow_resource").await?;
        let mut each_6 = Each::of(world, &rows).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let row = thing_7;
            if resource.is_none() {
                let mut done_8 = block(async {
                    resource = world
                        .call(
                            &call(
                                world,
                                "json:loads",
                                Args::new([item(world, &row, &text("payload_json")).await?]),
                            )
                            .await?,
                            "get",
                            Args::new([text("resource")]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_9) = &done_8 {
                    let error_9 = error_9.clone();
                    if takes(
                        world,
                        &error_9,
                        &Val::tuple([
                            world.name("builtins:TypeError")?,
                            world.name("builtins:ValueError")?,
                            world.name("builtins:AttributeError")?,
                        ]),
                    )
                    .await?
                    {
                        done_8 = block(async {
                            resource = Val::None;
                            Ok(Flow::Next)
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
            world
                .call(
                    &this,
                    "record_delivery",
                    Args::new([connection.clone(), text("expired"), resource.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics.store:_writing_batch",
        writing_batch
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:_utc_now",
        utc_now
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:_isoformat",
        isoformat
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:_compact_json",
        compact_json
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:_row_resource",
        row_resource
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:_ensure_private",
        ensure_private
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.__init__",
        shared_metrics_store_init
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_model_call",
        shared_metrics_store_record_model_call
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_client_active",
        shared_metrics_store_record_client_active
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_install_snapshot",
        shared_metrics_store_record_install_snapshot
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.install_snapshot_due",
        shared_metrics_store_install_snapshot_due
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._record_once_per_interval",
        shared_metrics_store_record_once_per_interval
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_counter",
        shared_metrics_store_record_counter
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.update_rollup_state",
        shared_metrics_store_update_rollup_state
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._update_rollup_state",
        shared_metrics_store_update_rollup_state_2
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.recorded_milestones",
        shared_metrics_store_recorded_milestones
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_milestone",
        shared_metrics_store_record_milestone
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.recorded_features",
        shared_metrics_store_recorded_features
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_feature_adoption",
        shared_metrics_store_record_feature_adoption
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_counter_once_per_day",
        shared_metrics_store_record_counter_once_per_day
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._latched",
        shared_metrics_store_latched
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_once_ever",
        shared_metrics_store_record_once_ever
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.forget_latches",
        shared_metrics_store_forget_latches
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._record_once_ever",
        shared_metrics_store_record_once_ever_2
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._validate_counter",
        shared_metrics_store_validate_counter
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._record_counter_in_transaction",
        shared_metrics_store_record_counter_in_transaction
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.create_and_export_package",
        shared_metrics_store_create_and_export_package
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._write_or_defer",
        shared_metrics_store_write_or_defer
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._write_batch",
        shared_metrics_store_write_batch
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._requeue",
        shared_metrics_store_requeue
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._claim_overflow",
        shared_metrics_store_claim_overflow
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._restore_overflow",
        shared_metrics_store_restore_overflow
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._record_overflow",
        shared_metrics_store_record_overflow
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.record_delivery",
        shared_metrics_store_record_delivery
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.drain_deferred",
        shared_metrics_store_drain_deferred
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._drain_batch",
        shared_metrics_store_drain_batch
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.create_and_export_package_if_due",
        shared_metrics_store_create_and_export_package_if_due
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._export_and_prune",
        shared_metrics_store_export_and_prune
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore.counter_snapshot",
        shared_metrics_store_counter_snapshot
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._connection",
        shared_metrics_store_connection
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._write",
        shared_metrics_store_write
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._ensure_schema",
        shared_metrics_store_ensure_schema
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._install_id",
        shared_metrics_store_install_id
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._parse_state_timestamp",
        shared_metrics_store_parse_state_timestamp
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._create_pending_packages_if_due",
        shared_metrics_store_create_pending_packages_if_due
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._create_package",
        shared_metrics_store_create_package
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._create_package_in_transaction",
        shared_metrics_store_create_package_in_transaction
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._mark_packaged",
        shared_metrics_store_mark_packaged
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._package_metrics",
        shared_metrics_store_package_metrics
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._package_metric",
        shared_metrics_store_package_metric
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._export_pending_packages",
        shared_metrics_store_export_pending_packages
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._prune_expired_history",
        shared_metrics_store_prune_expired_history
    ),
    code!(
        "hermes_cli.observability.shared_metrics.store:SharedMetricsStore._count_expired_unsent",
        shared_metrics_store_count_expired_unsent
    ),
];
