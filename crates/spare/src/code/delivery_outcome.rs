//! `cron.delivery_outcome` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.delivery_outcome:record_delivery_result`
fn record_delivery_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let execution_id = locals.take("execution_id");
        let delivery_error = locals.take("delivery_error");
        let for_failure = locals.take("for_failure");
        let direct = locals.take("direct");
        let uncertain = locals.take("uncertain");
        if world.is_true(&for_failure).await? {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
if !world.is_true(&delivery_error).await? {
let parked_outcome = world.look_up("cron.bot_chat_legacy:parked_outcome").await?;
let resolve_delivery_incidents = world.look_up("cron.incidents:resolve_delivery_incidents").await?;
if world.is_true(&world.call(&job, "get", Args::new([text("_bot_chat_delivery_receipts")])).await?).await? && world.is_true(&world.call(&parked_outcome, "__call__", Args::new([execution_id.clone()])).await?).await? {
return Ok(Flow::Return(Val::None));
}
world.call(&resolve_delivery_incidents, "__call__", Args::new([item(world, &job, &text("id")).await?])).await?;
return Ok(Flow::Return(Val::None));
}
let [part_2, part_3] = unpack(world, &call(world, "cron.delivery_outcome:_notice_lane", Args::new([job.clone()])).await?).await?;
let lane = part_2;
let built = part_3;
let incident_id = call(world, "cron.delivery_outcome:_due_delivery_incident", Args::new([job.clone()]).with("has_lane", Val::Bool(!lane.is_none()))).await?;
if incident_id.is_none() || lane.is_none() {
world.call(&world.look_up("cron.delivery_outcome:logger").await?, "info", Args::new([text("Cron delivery %s: no failure notice (no lane other than the refused target, or the incident was already raised)"), execution_id.clone()])).await?;
return Ok(Flow::Return(Val::None));
}
let redact_sensitive_text = world.look_up("agent.redact:redact_sensitive_text").await?;
let enqueue = world.look_up("cron.delivery_queue:enqueue").await?;
let delivery_failed_notice = world.look_up("cron.scheduler_failure_copy:delivery_failed_notice").await?;
let notice_id = { let mut shown_4 = String::new();
shown_4 += &shown(world, &execution_id, ' ', "").await?;
shown_4.push_str(":delivery-failure");
Val::from(shown_4) };
let cleaned = world.call(&redact_sensitive_text, "__call__", Args::new([call(world, "builtins:str", Args::new([delivery_error.clone()])).await?]).with("force", Val::Bool(true)).with("redact_url_credentials", Val::Bool(true))).await?;
let content = world.call(&delivery_failed_notice, "__call__", Args::new([{ let first_5 = world.call(&job, "get", Args::new([text("name")])).await?;
if world.is_true(&first_5).await? { first_5 } else { item(world, &job, &text("id")).await? } }, item(world, &job, &text("id")).await?, item(world, &world.call(&text(" "), "join", Args::new([world.call(&cleaned, "split", Args::default()).await?])).await?, &slice(world, Val::None, Val::Int(180), Val::None).await?).await?]).with("uncertain", uncertain.clone())).await?;
let notice_job = call(world, "builtins:dict", Args::new([job.clone()]).with("failure_deliver", lane.clone()).with("_failure_incident_id", incident_id.clone())).await?;
if world.is_true(&built).await? {
put_item(world, &notice_job, &text("attach_to_session"), Val::Bool(false)).await?;
}
world.call(&enqueue, "__call__", Args::new([notice_id.clone(), notice_job.clone(), content.clone()]).with("for_failure", Val::Bool(true))).await?;
if world.is_true(&direct).await? {
call(world, "cron.delivery_outcome:_send_notice_now", Args::new([notice_id.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.delivery_outcome:logger").await?,
                            "warning",
                            Args::new([
                                text("Cron delivery %s: could not record delivery result"),
                                execution_id.clone(),
                            ])
                            .with("exc_info", error_6.clone()),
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

/// `cron.delivery_outcome:reported_outcomes`
fn reported_outcomes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let outcomes = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                new_1.put(
                    item(world, &row, &text("id")).await?,
                    world
                        .call(&row, "get", Args::new([text("delivery_outcome")]))
                        .await?,
                );
            }
            new_1.done()
        };
        let candidates = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &world.call(&outcomes, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let key_2 = part_7;
                let value = part_8;
                if !(contains(world, &Val::tuple([text("failed"), text("queued")]), &value).await?)
                {
                    continue;
                }
                all_4.push(key_2.clone());
            }
            all_4
        });
        let mut unknown = Val::None;
        let mut done_9 = block(async {
            unknown = call(
                world,
                "cron.delivery_outcome:_unknown_deliveries",
                Args::new([candidates.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(
                world,
                &error_10,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("sqlite3:Error").await?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_10.clone());
                done_9 = block(async {
world.call(&world.look_up("cron.delivery_outcome:logger").await?, "warning", Args::new([text("Cron delivery queue %s could not be read (%s); failed sends are shown as 'failed or cut off' until it can. Check the file's permissions and integrity."), call(world, "cron.delivery_outcome:queue_path", Args::default()).await?, exc.clone()])).await?;
return Ok(Flow::Return({ let new_11 = NewDict::default();
let mut each_12 = Each::of(world, &world.call(&outcomes, "items", Args::default()).await?).await?;
while let Some(thing_13) = each_12.next(world).await? {
let [part_14, part_15] = unpack(world, &thing_13).await?;
let key_2 = part_14;
let value = part_15;
new_11.put(key_2.clone(), if equal(world, &value, &text("failed")).await? { text("unverified") } else { value.clone() });
}
new_11.done() }));
}).await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_16 = Each::of(world, &unknown).await?;
        while let Some(thing_17) = each_16.next(world).await? {
            let key = thing_17;
            put_item(world, &outcomes, &key, text("unknown")).await?;
        }
        Ok(outcomes.clone())
    })
}

/// `cron.delivery_outcome:previous_output_delivery_note`
fn previous_output_delivery_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let mut outcome = Val::None;
        let mut done_1 = block(async {
            outcome = call(
                world,
                "cron.delivery_outcome:_last_message_outcome",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = world.call(&job, "get", Args::new([text("id")])).await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.delivery_outcome:logger").await?,
                            "debug",
                            Args::new([
                                text("Cron job %s: ledger unreadable for continuity note"),
                                world.call(&job, "get", Args::new([text("id")])).await?,
                            ])
                            .with("exc_info", error_3.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let note = world
            .call(
                &world
                    .look_up("cron.delivery_outcome:_UNDELIVERED_NOTES")
                    .await?,
                "get",
                Args::new([{
                    let first_4 = outcome.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
        if note.is_none() {
            return Ok(text(""));
        }
        let error = item(
            world,
            &world
                .call(
                    &text(" "),
                    "join",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_5 = world
                                        .call(&job, "get", Args::new([text("last_delivery_error")]))
                                        .await?;
                                    if world.is_true(&first_5).await? {
                                        first_5
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "split",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            &slice(world, Val::None, Val::Int(160), Val::None).await?,
        )
        .await?;
        world
            .call(
                &note,
                "format",
                Args::default().with(
                    "reason",
                    if world.is_true(&error).await? {
                        {
                            let mut shown_6 = String::new();
                            shown_6.push_str(" (");
                            shown_6 += &shown(world, &error, ' ', "").await?;
                            shown_6.push_str(")");
                            Val::from(shown_6)
                        }
                    } else {
                        text("")
                    },
                ),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.delivery_outcome:record_delivery_result",
        record_delivery_result
    ),
    code!("cron.delivery_outcome:reported_outcomes", reported_outcomes),
    code!(
        "cron.delivery_outcome:previous_output_delivery_note",
        previous_output_delivery_note
    ),
];
