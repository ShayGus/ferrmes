//! `hermes_cli.observability.shared_metrics_sender` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_sender:_parse_stamp`
fn parse_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        world
            .call(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_sender:datetime")
                            .await?,
                        "fromisoformat",
                        Args::new([value.clone()]),
                    )
                    .await?,
                "astimezone",
                Args::new([world
                    .look_up("hermes_cli.observability.shared_metrics_sender:UTC")
                    .await?]),
            )
            .await
    })
}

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

/// `hermes_cli.observability.shared_metrics_sender:_retry_after_seconds`
fn retry_after_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let default = locals.take("default");
        let seconds = call(
            world,
            "hermes_cli.observability.shared_metrics_sender:parse_retry_after_seconds",
            Args::new([value.clone()]),
        )
        .await?;
        if seconds.is_none() {
            return Ok(default.clone());
        }
        call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(1),
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        call(world, "builtins:int", Args::new([seconds.clone()])).await?,
                        Val::Int(86_400),
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_sender:reconcile_send_consent`
fn reconcile_send_consent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let send_enabled = locals.take("send_enabled");
        let now = locals.take("now");
        let mut stamp = call(
            world,
            "hermes_cli.observability.shared_metrics_sender:_isoformat",
            Args::new([{
                let first_1 = now.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics_sender:_utc_now",
                        Args::default(),
                    )
                    .await?
                }
            }]),
        )
        .await?;
        let raw_stamp = stamp.clone();
        let previous_obs = world
            .call(
                &world
                    .call(
                        &connection,
                        "execute",
                        Args::new([text("SELECT stamp FROM consent_marks WHERE name = 'obs'")]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !previous_obs.is_none() {
            let ceiling = call(world, "hermes_cli.observability.shared_metrics_sender:_isoformat", Args::new([op(world, Op::Add, &call(world, "hermes_cli.observability.shared_metrics_sender:_parse_stamp", Args::new([call(world, "builtins:str", Args::new([item(world, &previous_obs, &Val::Int(0)).await?])).await?])).await?, &call(world, "hermes_cli.observability.shared_metrics_sender:timedelta", Args::default().with("seconds", world.look_up("hermes_cli.observability.shared_metrics_sender:MAX_OBS_ADVANCE_SECONDS").await?)).await?).await?])).await?;
            stamp = call(
                world,
                "builtins:min",
                Args::new([stamp.clone(), ceiling.clone()]),
            )
            .await?;
        }
        world.call(&connection, "execute", Args::new([text("\n        INSERT INTO consent_marks(name, stamp) VALUES ('obs', ?)\n        ON CONFLICT(name) DO UPDATE SET stamp = MAX(stamp, excluded.stamp)\n        "), Val::tuple([stamp.clone()])])).await?;
        let marks = call(
            world,
            "builtins:dict",
            Args::new([world
                .call(
                    &world
                        .call(
                            &connection,
                            "execute",
                            Args::new([text("SELECT name, stamp FROM consent_marks")]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        let obs = item(world, &marks, &text("obs")).await?;
        let data = world.call(&marks, "get", Args::new([text("data")])).await?;
        let open_row = world
            .call(
                &world
                    .call(
                        &connection,
                        "execute",
                        Args::new([text(
                            "SELECT rowid FROM send_consent_windows WHERE closed_at IS NULL",
                        )]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if world.is_true(&send_enabled).await? {
            if open_row.is_none() {
                let opened = call(
                    world,
                    "builtins:max",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 =
                            Each::of(world, &Val::tuple([obs.clone(), data.clone()])).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let x = thing_4;
                            if !!x.is_none() {
                                continue;
                            }
                            all_2.push(x.clone());
                        }
                        all_2
                    })]),
                )
                .await?;
                world.call(&connection, "execute", Args::new([text("INSERT INTO send_consent_windows(opened_at, last_confirmed_at) VALUES (?, ?)"), Val::tuple([opened.clone(), opened.clone()])])).await?;
            } else {
                world.call(&connection, "execute", Args::new([text("UPDATE send_consent_windows SET last_confirmed_at = MAX(last_confirmed_at, ?) WHERE rowid = ?"), Val::tuple([obs.clone(), item(world, &open_row, &Val::Int(0)).await?])])).await?;
            }
        } else if !open_row.is_none() {
            world.call(&connection, "execute", Args::new([text("UPDATE send_consent_windows SET closed_at = MIN(last_confirmed_at, ?) WHERE rowid = ?"), Val::tuple([raw_stamp.clone(), item(world, &open_row, &Val::Int(0)).await?])])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender.__init__`
fn shared_metrics_sender_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        let endpoint = locals.take("endpoint");
        let post = locals.take("post");
        let sleep = locals.take("sleep");
        let now = locals.take("now");
        let max_attempts = locals.take("max_attempts");
        let consent_check = locals.take("consent_check");
        let resource = locals.take("resource");
        world.set(&this, "_store", store.clone()).await?;
        world.set(&this, "_endpoint", endpoint.clone()).await?;
        world.set(&this, "_post", post.clone()).await?;
        world.set(&this, "_sleep", sleep.clone()).await?;
        world.set(&this, "_now", now.clone()).await?;
        world
            .set(&this, "_max_attempts", max_attempts.clone())
            .await?;
        world
            .set(&this, "_consent_check", consent_check.clone())
            .await?;
        world.set(&this, "_resource", resource.clone()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._write`
fn shared_metrics_sender_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world
            .call(
                &world.get(&this, "_store").await?,
                "_connection",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let connection = entered_3;
            let scope_4 = call(
                world,
                "hermes_cli.observability.shared_metrics_sender:write_txn",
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

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._claim_next`
fn shared_metrics_sender_claim_next(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = locals.take("now");
        let seen = locals.take("seen");
        let scope_1 = world.call(&this, "_write", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let connection = entered_3;
let stamp = call(world, "hermes_cli.observability.shared_metrics_sender:_isoformat", Args::new([now.clone()])).await?;
let lease_until = op(world, Op::Add, &now, &call(world, "hermes_cli.observability.shared_metrics_sender:timedelta", Args::default().with("seconds", world.look_up("hermes_cli.observability.shared_metrics_sender:_CLAIM_LEASE_SECONDS").await?)).await?).await?;
world.call(&this, "_rescue_legacy_exhausted", Args::new([connection.clone(), stamp.clone()])).await?;
world.call(&this, "_expire_exhausted", Args::new([connection.clone(), stamp.clone()])).await?;
let placeholders = world.call(&text(","), "join", Args::new([list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &seen).await?;
while let Some(thing_6) = each_5.next(world).await? {
let _unused = thing_6;
all_4.push(text("?"));
}
all_4 })])).await?;
let exclusion = if world.is_true(&seen).await? { { let mut shown_7 = String::new();
shown_7.push_str(" AND package_id NOT IN (");
shown_7 += &shown(world, &placeholders, ' ', "").await?;
shown_7.push_str(")");
Val::from(shown_7) } } else { text("") };
let row = world.call(&world.call(&connection, "execute", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("\n                    SELECT package_id, payload_json, sent_install_id, transient_failures\n                    FROM package_outbox\n                    WHERE exported_at IS NOT NULL\n                      AND (send_state IS NULL OR send_state = 'pending')\n                      AND (next_attempt_at IS NULL OR next_attempt_at <= ?)\n                      AND ");
shown_8 += &shown(world, &world.look_up("hermes_cli.observability.shared_metrics_sender:CONSENT_GATE_SQL").await?, ' ', "").await?;
shown_8.push_str("\n                      AND send_attempts < ?\n                      ");
shown_8 += &shown(world, &exclusion, ' ', "").await?;
shown_8.push_str("\n                    ORDER BY created_at, package_id\n                    LIMIT 1\n                    ");
Val::from(shown_8) }, Val::tuple({ let mut all_9 = Vec::new();
all_9.push(stamp.clone());
all_9.push(world.look_up("hermes_cli.observability.shared_metrics_sender:MAX_SEND_ATTEMPTS").await?);
all_9.extend(world.items(&call(world, "builtins:sorted", Args::new([seen.clone()])).await?).await?);
all_9 })])).await?, "fetchone", Args::default()).await?;
if row.is_none() {
return Ok(Flow::Return(Val::None));
}
let package_id = call(world, "builtins:str", Args::new([item(world, &row, &Val::Int(0)).await?])).await?;
let derived = { let first_10 = item(world, &row, &Val::Int(2)).await?;
if world.is_true(&first_10).await? { first_10 } else { world.call(&this, "_freeze_identity", Args::new([connection.clone(), package_id.clone(), item(world, &row, &Val::Int(1)).await?])).await? } };
if derived.is_none() {
return Ok(Flow::Return({ let new_11 = NewDict::default();
new_11.put(text("package_id"), package_id.clone());
new_11.put(text("skip"), Val::Bool(true));
new_11.done() }));
}
let token = call(world, "builtins:str", Args::new([call(world, "uuid:uuid4", Args::default()).await?])).await?;
world.call(&connection, "execute", Args::new([text("\n                    UPDATE package_outbox\n                    SET send_state = 'pending',\n                        send_attempts = send_attempts + 1,\n                        next_attempt_at = ?,\n                        claim_token = ?\n                    WHERE package_id = ?\n                    "), Val::tuple([call(world, "hermes_cli.observability.shared_metrics_sender:_isoformat", Args::new([lease_until.clone()])).await?, token.clone(), package_id.clone()])])).await?;
return Ok(Flow::Return({ let new_12 = NewDict::default();
new_12.put(text("package_id"), package_id.clone());
new_12.put(text("payload_json"), call(world, "builtins:str", Args::new([item(world, &row, &Val::Int(1)).await?])).await?);
new_12.put(text("derived"), call(world, "builtins:str", Args::new([derived.clone()])).await?);
new_12.put(text("claim_token"), token.clone());
new_12.put(text("skip"), Val::Bool(false));
new_12.put(text("transient_failures"), call(world, "builtins:int", Args::new([{ let first_13 = item(world, &row, &Val::Int(3)).await?;
if world.is_true(&first_13).await? { first_13 } else { Val::Int(0) } }])).await?);
new_12.done() }));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._rescue_legacy_exhausted`
fn shared_metrics_sender_rescue_legacy_exhausted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let stamp = locals.take("stamp");
        world.call(&connection, "execute", Args::new([text("\n                UPDATE package_outbox\n                SET send_attempts = 0, transient_failures = 1\n                WHERE exported_at IS NOT NULL\n                  AND (send_state IS NULL OR send_state = 'pending')\n                  AND send_attempts >= ? AND transient_failures = 0\n                  AND last_error IS NOT NULL\n                  AND (next_attempt_at IS NULL OR next_attempt_at <= ?)\n                "), Val::tuple([world.look_up("hermes_cli.observability.shared_metrics_sender:MAX_SEND_ATTEMPTS").await?, stamp.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._expire_exhausted`
fn shared_metrics_sender_expire_exhausted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let connection = locals.take("connection");
        let stamp = locals.take("stamp");
        let rows = world.call(&world.call(&connection, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("\n                SELECT package_id FROM package_outbox\n                WHERE exported_at IS NOT NULL\n                  AND (send_state IS NULL OR send_state = 'pending')\n                  AND send_attempts >= ? AND ");
shown_1 += &shown(world, &world.look_up("hermes_cli.observability.shared_metrics_sender:CONSENT_GATE_SQL").await?, ' ', "").await?;
shown_1.push_str("\n                  AND (next_attempt_at IS NULL OR next_attempt_at <= ?)\n                ");
Val::from(shown_1) }, Val::tuple([world.look_up("hermes_cli.observability.shared_metrics_sender:MAX_SEND_ATTEMPTS").await?, stamp.clone()])])).await?, "fetchall", Args::default()).await?;
        let mut each_2 = Each::of(world, &rows).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let row = thing_3;
            world
                .call(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_sender:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("Shared-metrics package %s abandoned after %d unsettled send claims"),
                        item(world, &row, &Val::Int(0)).await?,
                        world
                            .look_up(
                                "hermes_cli.observability.shared_metrics_sender:MAX_SEND_ATTEMPTS",
                            )
                            .await?,
                    ]),
                )
                .await?;
            world.call(&connection, "execute", Args::new([text("UPDATE package_outbox SET send_state = 'expired', last_error = ? WHERE package_id = ?"), Val::tuple([text("claim budget exhausted"), item(world, &row, &Val::Int(0)).await?])])).await?;
            world
                .call(
                    &this,
                    "_record",
                    Args::new([connection.clone(), text("expired")]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._freeze_identity`
fn shared_metrics_sender_freeze_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let connection = locals.take("connection");
        let package_id = locals.take("package_id");
        let payload_json = locals.take("payload_json");
        let mut install_id = Val::None;
        let mut payload = Val::None;
        let mut reason = Val::None;
        let mut done_1 = block(async {
            payload = call(world, "json:loads", Args::new([payload_json.clone()])).await?;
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
                    reason = text("unreadable payload");
                    Ok(Flow::Next)
                })
                .await;
            }
        } else if matches!(done_1, Ok(Flow::Next)) {
            done_1 = block(async {
                install_id = if world
                    .is_instance(&payload, &world.name("builtins:dict")?)
                    .await?
                {
                    world
                        .call(&payload, "get", Args::new([text("install_id")]))
                        .await?
                } else {
                    Val::None
                };
                if !(world
                    .is_instance(&payload, &world.name("builtins:dict")?)
                    .await?)
                {
                    reason = {
                        let mut shown_3 = String::new();
                        shown_3.push_str("payload is ");
                        shown_3 += &shown(
                            world,
                            &world
                                .get(
                                    &call(world, "builtins:type", Args::new([payload.clone()]))
                                        .await?,
                                    "__name__",
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_3.push_str(", expected object");
                        Val::from(shown_3)
                    };
                } else if !(world
                    .is_instance(&install_id, &world.name("builtins:str")?)
                    .await?)
                    || !(world
                        .is_true(&world.call(&install_id, "strip", Args::default()).await?)
                        .await?)
                {
                    reason = text("payload has no usable install_id");
                } else {
                    reason = Val::None;
                }
                Ok(Flow::Next)
            })
            .await;
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !reason.is_none() {
            world
                .call(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_sender:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("Shared-metrics package %s cannot be sent (%s)"),
                        package_id.clone(),
                        reason.clone(),
                    ]),
                )
                .await?;
            world.call(&connection, "execute", Args::new([text("\n                UPDATE package_outbox\n                SET send_state = 'rejected', last_error = ?\n                WHERE package_id = ?\n                "), Val::tuple([reason.clone(), package_id.clone()])])).await?;
            world
                .call(
                    &this,
                    "_record",
                    Args::new([connection.clone(), text("rejected")]),
                )
                .await?;
            return Ok(Val::None);
        }
        world
            .call(
                &connection,
                "execute",
                Args::new([
                    text("UPDATE package_outbox SET sent_install_id = ? WHERE package_id = ?"),
                    Val::tuple([install_id.clone(), package_id.clone()]),
                ]),
            )
            .await?;
        call(world, "builtins:str", Args::new([install_id.clone()])).await
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._body`
fn shared_metrics_sender_body(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload_json = locals.take("payload_json");
        let transmitted_id = locals.take("transmitted_id");
        let payload = call(
            world,
            "builtins:dict",
            Args::new([call(world, "json:loads", Args::new([payload_json.clone()])).await?]),
        )
        .await?;
        put_item(world, &payload, &text("install_id"), transmitted_id.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "json:dumps",
                    Args::new([payload.clone()])
                        .with("indent", Val::Int(2))
                        .with("sort_keys", Val::Bool(true)),
                )
                .await?,
                "encode",
                Args::new([text("utf-8")]),
            )
            .await
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._mark`
fn shared_metrics_sender_mark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let package_id = locals.take("package_id");
        let token = locals.take("token");
        let event = locals.take("event");
        let refund_claim = locals.take("refund_claim");
        let columns = locals.take("columns");
        let mut assignments = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &columns).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let name = thing_3;
                        all_1.push({
                            let mut shown_4 = String::new();
                            shown_4 += &shown(world, &name, ' ', "").await?;
                            shown_4.push_str(" = ?");
                            Val::from(shown_4)
                        });
                    }
                    all_1
                })]),
            )
            .await?;
        if world.is_true(&refund_claim).await? {
            assignments = change(world, Op::Add, &assignments, &text(", send_attempts = MAX(send_attempts - 1, 0), transient_failures = transient_failures + 1")).await?;
        }
        let mut predicate = text(" AND (send_state IS NULL OR send_state = 'pending')");
        let params = list({
            let mut all_5 = Vec::new();
            all_5.extend(
                world
                    .items(&world.call(&columns, "values", Args::default()).await?)
                    .await?,
            );
            all_5.push(package_id.clone());
            all_5
        });
        if !token.is_none() {
            predicate = change(world, Op::Add, &predicate, &text(" AND claim_token = ?")).await?;
            world
                .call(&params, "append", Args::new([token.clone()]))
                .await?;
        }
        let scope_6 = world.call(&this, "_write", Args::default()).await?;
        let entered_8 = enter(world, &scope_6).await?;
        let done_7 = block(async {
            let connection = entered_8;
            let cursor = world
                .call(
                    &connection,
                    "execute",
                    Args::new([
                        {
                            let mut shown_9 = String::new();
                            shown_9.push_str("UPDATE package_outbox SET ");
                            shown_9 += &shown(world, &assignments, ' ', "").await?;
                            shown_9.push_str(" WHERE package_id = ?");
                            shown_9 += &shown(world, &predicate, ' ', "").await?;
                            Val::from(shown_9)
                        },
                        params.clone(),
                    ]),
                )
                .await?;
            if !event.is_none()
                && (equal(world, &world.get(&cursor, "rowcount").await?, &Val::Int(1)).await?)
            {
                world
                    .call(
                        &this,
                        "_record",
                        Args::new([connection.clone(), event.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._renew_claim`
fn shared_metrics_sender_renew_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let package_id = locals.take("package_id");
        let token = locals.take("token");
        if token.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
let now = world.call(&this, "_now", Args::default()).await?;
let lease_until = op(world, Op::Add, &now, &call(world, "hermes_cli.observability.shared_metrics_sender:timedelta", Args::default().with("seconds", world.look_up("hermes_cli.observability.shared_metrics_sender:_CLAIM_LEASE_SECONDS").await?)).await?).await?;
let scope_2 = world.call(&this, "_write", Args::default()).await?;
let entered_4 = enter(world, &scope_2).await?;
let done_3 = block(async {
let connection = entered_4;
let cursor = world.call(&connection, "execute", Args::new([text("\n                        UPDATE package_outbox\n                        SET next_attempt_at = ?\n                        WHERE package_id = ?\n                          AND claim_token = ?\n                          AND (send_state IS NULL OR send_state = 'pending')\n                          AND next_attempt_at > ?\n                        "), Val::tuple([call(world, "hermes_cli.observability.shared_metrics_sender:_isoformat", Args::new([lease_until.clone()])).await?, package_id.clone(), token.clone(), call(world, "hermes_cli.observability.shared_metrics_sender:_isoformat", Args::new([now.clone()])).await?])])).await?;
return Ok(Flow::Return(Val::Bool(equal(world, &world.get(&cursor, "rowcount").await?, &Val::Int(1)).await?)));
}).await;
match leave(world, &scope_2, done_3).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_sender:logger")
                                .await?,
                            "warning",
                            Args::new([text("Unable to renew shared-metrics claim")])
                                .with("exc_info", error_5.clone()),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._defer`
fn shared_metrics_sender_defer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let package_id = locals.take("package_id");
        let delay_seconds = locals.take("delay_seconds");
        let reason = locals.take("reason");
        let token = locals.take("token");
        let count = locals.take("count");
        let retry_at = op(
            world,
            Op::Add,
            &world
                .call(
                    &world.call(&this, "_now", Args::default()).await?,
                    "timestamp",
                    Args::default(),
                )
                .await?,
            &call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(1),
                    call(world, "builtins:int", Args::new([delay_seconds.clone()])).await?,
                ]),
            )
            .await?,
        )
        .await?;
        world.call(&this, "_mark", Args::new([package_id.clone()]).with("token", token.clone()).with("event", if world.is_true(&count).await? { text("deferred") } else { Val::None }).with("refund_claim", Val::Bool(true)).with("send_state", text("pending")).with("next_attempt_at", call(world, "hermes_cli.observability.shared_metrics_sender:_isoformat", Args::new([world.call(&world.look_up("hermes_cli.observability.shared_metrics_sender:datetime").await?, "fromtimestamp", Args::new([retry_at.clone()]).with("tz", world.look_up("hermes_cli.observability.shared_metrics_sender:UTC").await?)).await?])).await?).with("last_error", item(world, &reason, &slice(world, Val::None, Val::Int(500), Val::None).await?).await?)).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._send_one`
fn shared_metrics_sender_send_one(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let package = locals.take("package");
        let package_id = Shared::of(item(world, &package, &text("package_id")).await?);
        let token = Shared::of(
            world
                .call(&package, "get", Args::new([text("claim_token")]))
                .await?,
        );
        let body = world
            .call(
                &this.get(),
                "_body",
                Args::new([
                    item(world, &package, &text("payload_json")).await?,
                    item(world, &package, &text("derived")).await?,
                ]),
            )
            .await?;
        let failures = Shared::of(
            world
                .call(
                    &package,
                    "get",
                    Args::new([text("transient_failures"), Val::Int(0)]),
                )
                .await?,
        );
        let defer = world.closure("hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._send_one.<locals>.defer", &[], shared_metrics_sender_send_one_defer, vec![Param { name: "delay", kind: "", default: None }, Param { name: "reason", kind: "", default: None }, Param { name: "count", kind: "=", default: Some(Val::Bool(true)) }], &[("failures", &failures), ("package_id", &package_id), ("self", &this), ("token", &token)]);
        let max_attempts = if world.is_true(&failures.get()).await? {
            Val::Int(1)
        } else {
            world.get(&this.get(), "_max_attempts").await?
        };
        let mut response = Val::None;
        let mut exc = Val::None;
        let mut reason = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    Val::Int(1),
                    op(world, Op::Add, &max_attempts, &Val::Int(1)).await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let attempt = thing_2;
            if !(world
                .is_true(
                    &world
                        .call(
                            &this.get(),
                            "_renew_claim",
                            Args::new([package_id.get(), token.get()]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_sender:logger")
                            .await?,
                        "info",
                        Args::new([
                            text("Shared-metrics claim on %s superseded or expired; yielding"),
                            package_id.get(),
                        ]),
                    )
                    .await?;
                return Ok(text("deferred"));
            }
            let mut done_3 = block(async {
response = world.call(&this.get(), "_post", Args::new([world.get(&this.get(), "_endpoint").await?, body.clone()]).with("timeout", world.look_up("hermes_cli.observability.shared_metrics_sender:REQUEST_TIMEOUT_SECONDS").await?)).await?;
Ok(Flow::Next)
}).await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_4.clone());
                    done_3 = block(async {
                        reason = {
                            let mut shown_5 = String::new();
                            shown_5 += &shown(
                                world,
                                &world
                                    .get(
                                        &call(world, "builtins:type", Args::new([exc.clone()]))
                                            .await?,
                                        "__name__",
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_5.push_str(": ");
                            shown_5 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_5)
                        };
                        Ok(Flow::Next)
                    })
                    .await;
                }
            } else if matches!(done_3, Ok(Flow::Next)) {
                done_3 = block(async {
if equal(world, &world.get(&response, "status").await?, &Val::Int(202)).await? {
world.call(&this.get(), "_mark", Args::new([package_id.get()]).with("token", token.get()).with("event", text("sent")).with("send_state", text("sent")).with("sent_at", call(world, "hermes_cli.observability.shared_metrics_sender:_isoformat", Args::new([world.call(&this.get(), "_now", Args::default()).await?])).await?).with("last_error", Val::None)).await?;
return Ok(Flow::Return(text("sent")));
}
if contains(world, &world.look_up("hermes_cli.observability.shared_metrics_sender:_PERMANENT_STATUSES").await?, &world.get(&response, "status").await?).await? {
world.call(&world.look_up("hermes_cli.observability.shared_metrics_sender:logger").await?, "warning", Args::new([text("Telemetry package %s rejected with HTTP %s; not retrying"), package_id.get(), world.get(&response, "status").await?])).await?;
world.call(&this.get(), "_mark", Args::new([package_id.get()]).with("token", token.get()).with("event", text("rejected")).with("send_state", text("rejected")).with("last_error", { let mut shown_6 = String::new();
shown_6.push_str("HTTP ");
shown_6 += &shown(world, &world.get(&response, "status").await?, ' ', "").await?;
shown_6.push_str(": ");
shown_6 += &shown(world, &item(world, &world.get(&response, "body").await?, &slice(world, Val::None, Val::Int(400), Val::None).await?).await?, ' ', "").await?;
Val::from(shown_6) })).await?;
return Ok(Flow::Return(text("rejected")));
}
if equal(world, &world.get(&response, "status").await?, &Val::Int(429)).await? {
return Ok(Flow::Return(world.call(&defer, "__call__", Args::new([call(world, "hermes_cli.observability.shared_metrics_sender:_retry_after_seconds", Args::new([world.get(&response, "retry_after").await?, world.look_up("hermes_cli.observability.shared_metrics_sender:_FAILURE_BACKOFF_SECONDS").await?])).await?, text("rate limited")])).await?));
}
reason = { let mut shown_7 = String::new();
shown_7.push_str("HTTP ");
shown_7 += &shown(world, &world.get(&response, "status").await?, ' ', "").await?;
Val::from(shown_7) };
Ok(Flow::Next)
}).await;
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if ordered(world, &attempt, &max_attempts, std::cmp::Ordering::is_ge).await? {
                return world.call(&defer, "__call__", Args::new([world.look_up("hermes_cli.observability.shared_metrics_sender:_FAILURE_BACKOFF_SECONDS").await?, reason.clone()])).await;
            }
            world
                .call(
                    &this.get(),
                    "_sleep",
                    Args::new([world
                        .call(&this.get(), "_backoff", Args::new([attempt.clone()]))
                        .await?]),
                )
                .await?;
            if !(world
                .is_true(
                    &world
                        .call(&this.get(), "_still_consented", Args::default())
                        .await?,
                )
                .await?)
            {
                return world.call(&defer, "__call__", Args::new([world.look_up("hermes_cli.observability.shared_metrics_sender:_FAILURE_BACKOFF_SECONDS").await?, text("send consent withdrawn")]).with("count", Val::Bool(false))).await;
            }
            world
                .call(&this.get(), "_count_retry", Args::default())
                .await?;
        }
        world.call(&defer, "__call__", Args::new([world.look_up("hermes_cli.observability.shared_metrics_sender:_FAILURE_BACKOFF_SECONDS").await?, text("attempts exhausted")])).await
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._send_one.<locals>.defer`
fn shared_metrics_sender_send_one_defer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let delay = locals.take("delay");
        let reason = locals.take("reason");
        let count = locals.take("count");
        let failures = locals.shared("failures");
        let package_id = locals.shared("package_id");
        let this = locals.shared("self");
        let token = locals.shared("token");
        let floor = if world.is_true(&failures.get()).await? {
            call(world, "builtins:min", Args::new([op(world, Op::Mul, &world.look_up("hermes_cli.observability.shared_metrics_sender:_FAILURE_BACKOFF_SECONDS").await?, &op(world, Op::Pow, &Val::Int(2), &call(world, "builtins:min", Args::new([failures.get(), Val::Int(16)])).await?).await?).await?, world.look_up("hermes_cli.observability.shared_metrics_sender:_MAX_FAILURE_BACKOFF_SECONDS").await?])).await?
        } else {
            Val::Int(0)
        };
        world
            .call(
                &this.get(),
                "_defer",
                Args::new([
                    package_id.get(),
                    call(
                        world,
                        "builtins:max",
                        Args::new([delay.clone(), floor.clone()]),
                    )
                    .await?,
                    reason.clone(),
                ])
                .with("token", token.get())
                .with("count", count.clone()),
            )
            .await?;
        Ok(text("deferred"))
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._record`
fn shared_metrics_sender_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let connection = locals.take("connection");
        let event = locals.take("event");
        if (!world.get(&this, "_resource").await?.is_none())
            && world
                .is_true(
                    &world
                        .call(&this, "_still_consented", Args::default())
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &world.get(&this, "_store").await?,
                    "record_delivery",
                    Args::new([
                        connection.clone(),
                        event.clone(),
                        world.get(&this, "_resource").await?,
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._count_retry`
fn shared_metrics_sender_count_retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "_resource").await?.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let scope_2 = world.call(&this, "_write", Args::default()).await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let connection = entered_4;
                world
                    .call(
                        &this,
                        "_record",
                        Args::new([connection.clone(), text("retried")]),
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
            if takes(world, &error_5, &world.look_up("sqlite3:Error").await?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_sender:logger")
                                .await?,
                            "debug",
                            Args::new([text("Unable to count a shared-metrics retry")])
                                .with("exc_info", error_5.clone()),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._backoff`
fn shared_metrics_sender_backoff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let attempt = locals.take("attempt");
        call(
            world,
            "random:uniform",
            Args::new([
                Val::Int(0),
                op(
                    world,
                    Op::Mul,
                    &world
                        .look_up(
                            "hermes_cli.observability.shared_metrics_sender:_BACKOFF_BASE_SECONDS",
                        )
                        .await?,
                    &op(
                        world,
                        Op::Pow,
                        &world
                            .look_up(
                                "hermes_cli.observability.shared_metrics_sender:_BACKOFF_FACTOR",
                            )
                            .await?,
                        &op(world, Op::Sub, &attempt, &Val::Int(1)).await?,
                    )
                    .await?,
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender.send_pending`
fn shared_metrics_sender_send_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let outcome = call(
            world,
            "hermes_cli.observability.shared_metrics_sender:SendOutcome",
            Args::default(),
        )
        .await?;
        let seen = call(world, "builtins:set", Args::default()).await?;
        let mut package = Val::None;
        let mut result = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([world
                    .look_up("hermes_cli.observability.shared_metrics_sender:MAX_PACKAGES_PER_PASS")
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            if !(world
                .is_true(
                    &world
                        .call(&this, "_still_consented", Args::default())
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_sender:logger")
                            .await?,
                        "info",
                        Args::new([text("Shared-metrics sending disabled mid-pass; stopping")]),
                    )
                    .await?;
                world
                    .call(
                        &this,
                        "_reconcile",
                        Args::default().with("send_enabled", Val::Bool(false)),
                    )
                    .await?;
                break;
            }
            let mut done_3 = block(async {
                package = world
                    .call(
                        &this,
                        "_claim_next",
                        Args::new([
                            world.call(&this, "_now", Args::default()).await?,
                            seen.clone(),
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        world
                            .call(
                                &world
                                    .look_up(
                                        "hermes_cli.observability.shared_metrics_sender:logger",
                                    )
                                    .await?,
                                "warning",
                                Args::new([text("Unable to select shared-metrics packages")])
                                    .with("exc_info", error_4.clone()),
                            )
                            .await?;
                        return Ok(Flow::Break);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if package.is_none() {
                break;
            }
            world
                .call(
                    &seen,
                    "add",
                    Args::new([item(world, &package, &text("package_id")).await?]),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(&package, "get", Args::new([text("skip")]))
                        .await?,
                )
                .await?
            {
                result = text("rejected");
            } else {
                let mut done_5 = block(async {
                    result = world
                        .call(&this, "_send_one", Args::new([package.clone()]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_5 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                        done_5 = block(async {
                            world
                                .call(
                                    &world
                                        .look_up(
                                            "hermes_cli.observability.shared_metrics_sender:logger",
                                        )
                                        .await?,
                                    "warning",
                                    Args::new([text("Unable to send shared-metrics package")])
                                        .with("exc_info", error_6.clone()),
                                )
                                .await?;
                            result = text("deferred");
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_5? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            call(
                world,
                "builtins:setattr",
                Args::new([
                    outcome.clone(),
                    result.clone(),
                    op(
                        world,
                        Op::Add,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([outcome.clone(), result.clone()]),
                        )
                        .await?,
                        &Val::Int(1),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        Ok(outcome.clone())
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._reconcile`
fn shared_metrics_sender_reconcile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let send_enabled = locals.take("send_enabled");
        let mut done_1 = block(async {
            let scope_2 = world.call(&this, "_write", Args::default()).await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let connection = entered_4;
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_sender:reconcile_send_consent",
                    Args::new([connection.clone(), send_enabled.clone()])
                        .with("now", world.call(&this, "_now", Args::default()).await?),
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
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_sender:logger")
                                .await?,
                            "warning",
                            Args::new([text("Unable to reconcile shared-metrics consent")])
                                .with("exc_info", error_5.clone()),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._still_consented`
fn shared_metrics_sender_still_consented(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "_consent_check").await?.is_none() {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world.call(&this, "_consent_check", Args::default()).await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_sender:logger")
                                .await?,
                            "warning",
                            Args::new([text(
                                "Unable to confirm shared-metrics send consent; stopping",
                            )])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics_sender:_parse_stamp",
        parse_stamp
    ),
    code!("hermes_cli.observability.shared_metrics_sender:_post", post),
    code!(
        "hermes_cli.observability.shared_metrics_sender:_retry_after_seconds",
        retry_after_seconds
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:reconcile_send_consent",
        reconcile_send_consent
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender.__init__",
        shared_metrics_sender_init
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._write",
        shared_metrics_sender_write
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._claim_next",
        shared_metrics_sender_claim_next
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._rescue_legacy_exhausted",
        shared_metrics_sender_rescue_legacy_exhausted
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._expire_exhausted",
        shared_metrics_sender_expire_exhausted
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._freeze_identity",
        shared_metrics_sender_freeze_identity
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._body",
        shared_metrics_sender_body
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._mark",
        shared_metrics_sender_mark
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._renew_claim",
        shared_metrics_sender_renew_claim
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._defer",
        shared_metrics_sender_defer
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._send_one",
        shared_metrics_sender_send_one
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._record",
        shared_metrics_sender_record
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._count_retry",
        shared_metrics_sender_count_retry
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._backoff",
        shared_metrics_sender_backoff
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender.send_pending",
        shared_metrics_sender_send_pending
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._reconcile",
        shared_metrics_sender_reconcile
    ),
    code!(
        "hermes_cli.observability.shared_metrics_sender:SharedMetricsSender._still_consented",
        shared_metrics_sender_still_consented
    ),
];
