//! `cron.occurrences` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.occurrences:scheduled_instant`
fn scheduled_instant(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let instant = world
                .call(
                    &world.look_up("cron.occurrences:datetime").await?,
                    "fromisoformat",
                    Args::new([value.clone()]),
                )
                .await?;
            if world.get(&instant, "tzinfo").await?.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &instant,
                                "astimezone",
                                Args::new([world.look_up("cron.occurrences:UTC").await?]),
                            )
                            .await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        Ok(Val::None)
    })
}

/// `cron.occurrences:completed_occurrence`
fn completed_occurrence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let mut instant = locals.take("instant");
        let fire_claim_skew_seconds = world
            .look_up("cron.constants:FIRE_CLAIM_SKEW_SECONDS")
            .await?;
        let transaction = world.look_up("cron.executions:_transaction").await?;
        instant = call(
            world,
            "cron.occurrences:scheduled_instant",
            Args::new([instant.clone()]),
        )
        .await?;
        if instant.is_none() {
            return Ok(Val::Bool(false));
        }
        let earliest_real = op(
            world,
            Op::Sub,
            &world
                .call(
                    &world.look_up("cron.occurrences:datetime").await?,
                    "fromisoformat",
                    Args::new([instant.clone()]),
                )
                .await?,
            &call(
                world,
                "cron.occurrences:timedelta",
                Args::default().with("seconds", fire_claim_skew_seconds.clone()),
            )
            .await?,
        )
        .await?;
        let mut done_1 = block(async {
let mut rows = Val::None;
let scope_2 = world.call(&transaction, "__call__", Args::default()).await?;
let entered_4 = enter(world, &scope_2).await?;
let done_3 = block(async {
let conn = entered_4;
rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, finished_at, claimed_at FROM executions WHERE job_id=? AND scheduled_instant=? AND status='completed'"), Val::tuple([call(world, "builtins:str", Args::new([item(world, &job, &text("id")).await?])).await?, instant.clone()])])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_2, done_3).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let mut each_5 = Each::of(world, &rows).await?;
while let Some(thing_6) = each_5.next(world).await? {
let row = thing_6;
let completed_at = call(world, "cron.occurrences:scheduled_instant", Args::new([{ let first_7 = item(world, &row, &text("finished_at")).await?;
if world.is_true(&first_7).await? { first_7 } else { item(world, &row, &text("claimed_at")).await? } }])).await?;
if completed_at.is_none() || (ordered(world, &world.call(&world.look_up("cron.occurrences:datetime").await?, "fromisoformat", Args::new([completed_at.clone()])).await?, &earliest_real, std::cmp::Ordering::is_ge).await?) {
world.call(&world.look_up("cron.occurrences:logger").await?, "warning", Args::new([text("Job '%s' (%s): scheduled occurrence %s was already completed by execution %s (finished %s); skipping the due slot without a new run"), world.call(&job, "get", Args::new([text("name"), world.call(&job, "get", Args::new([text("id")])).await?])).await?, world.call(&job, "get", Args::new([text("id")])).await?, instant.clone(), item(world, &row, &text("id")).await?, { let first_8 = item(world, &row, &text("finished_at")).await?;
if world.is_true(&first_8).await? { first_8 } else { item(world, &row, &text("claimed_at")).await? } }])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
}
return Ok(Flow::Return(Val::Bool(false)));
}).await;
        if let Err(error_9) = &done_1 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.occurrences:logger").await?,
                            "warning",
                            Args::new([
                                text("Cannot check completed occurrence for job %s"),
                                item(world, &job, &text("id")).await?,
                            ])
                            .with("exc_info", error_9.clone()),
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
    code!("cron.occurrences:scheduled_instant", scheduled_instant),
    code!(
        "cron.occurrences:completed_occurrence",
        completed_occurrence
    ),
];
