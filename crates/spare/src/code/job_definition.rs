//! `cron.job_definition` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.job_definition:retire_paused_drafts`
fn retire_paused_drafts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs = locals.take("jobs");
        let removed_ids = locals.take("removed_ids");
        if jobs.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text(
                        "Cannot verify deleted draft keys in a corrupt cron store.",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let mut each_1 = Each::of(world, &jobs).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let job = thing_2;
            if !(world
                .is_instance(&job, &world.name("builtins:dict")?)
                .await?)
                || (!contains(
                    world,
                    &removed_ids,
                    &world.call(&job, "get", Args::new([text("id")])).await?,
                )
                .await?)
            {
                continue;
            }
            let receipt = world
                .call(&job, "get", Args::new([text("paused_draft")]))
                .await?;
            if world
                .is_instance(&receipt, &world.name("builtins:dict")?)
                .await?
                && world
                    .is_instance(
                        &world.call(&receipt, "get", Args::new([text("id")])).await?,
                        &world.name("builtins:str")?,
                    )
                    .await?
            {
                call(
                    world,
                    "cron.job_definition:atomic_write_text",
                    Args::new([
                        call(
                            world,
                            "cron.job_definition:_retired_draft",
                            Args::new([item(world, &receipt, &text("id")).await?]),
                        )
                        .await?,
                        text(""),
                    ])
                    .with("mode", Val::Int(384))
                    .with("fsync_dir", Val::Bool(true)),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `cron.job_definition:create_paused_draft`
fn create_paused_draft(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let draft_id = locals.take("draft_id");
        let fields = locals.take("fields");
        if !matches!(
            world
                .call(&fields, "get", Args::new([text("paused")]))
                .await?,
            Val::Bool(true)
        ) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Paused creation requires paused=true.")]),
                )
                .await?,
            )
            .await);
        }
        let digest = world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "json:dumps",
                                Args::new([fields.clone()]).with("sort_keys", Val::Bool(true)),
                            )
                            .await?,
                            "encode",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await?;
        let receipt = {
            let new_1 = NewDict::default();
            new_1.put(text("id"), draft_id.clone());
            new_1.put(text("digest"), digest.clone());
            new_1.done()
        };
        let scope_2 = call(
            world,
            "cron.job_definition:_fire_job_lock",
            Args::new([text("paused-drafts")]),
        )
        .await?;
        let entered_4 = enter(world, &scope_2).await?;
        let done_3 = block(async {
let locked = entered_4;
if !world.is_true(&locked).await? {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("Could not lock the routine store. Retry saving paused.")])).await?).await);
}
let scope_5 = call(world, "cron.job_definition:_jobs_lock", Args::default()).await?;
enter(world, &scope_5).await?;
let done_6 = block(async {
let mut each_7 = Each::of(world, &call(world, "cron.job_definition:load_jobs", Args::default()).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let job = thing_8;
let saved = world.call(&job, "get", Args::new([text("paused_draft")])).await?;
if !(world.is_instance(&saved, &world.name("builtins:dict")?).await?) || (!equal(world, &world.call(&saved, "get", Args::new([text("id")])).await?, &draft_id).await?) {
continue;
}
if (!equal(world, &saved, &receipt).await?) || world.is_true(&world.call(&job, "get", Args::new([text("enabled")])).await?).await? || (!equal(world, &world.call(&job, "get", Args::new([text("state")])).await?, &text("paused")).await?) || world.is_true(&world.call(&job, "get", Args::new([text("next_run_at")])).await?).await? {
return Err(raised(world, &call(world, "cron.job_definition:PausedDraftConflict", Args::new([text("This routine was already saved. Open it in Routines to review or edit it.")])).await?).await);
}
return Ok(Flow::Return(job.clone()));
}
let mut done_9 = block(async {
world.call(&call(world, "cron.job_definition:_retired_draft", Args::new([draft_id.clone()])).await?, "lstat", Args::default()).await?;
Ok(Flow::Next)
}).await;
if let Err(error_10) = &done_9 {
let error_10 = error_10.clone();
if takes(world, &error_10, &world.name("builtins:FileNotFoundError")?).await? {
done_9 = block(async {
return Ok(Flow::Return(call(world, "cron.job_definition:create_job", Args::default().all_named(&fields, world).await?.with("_paused_draft", receipt.clone())).await?));
}).await;
}
}
match done_9? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
return Err(raised(world, &call(world, "cron.job_definition:PausedDraftConflict", Args::new([text("This routine was deleted. Start a new draft to create another routine.")])).await?).await);
}).await;
match leave(world, &scope_5, done_6).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.job_definition:retire_paused_drafts",
        retire_paused_drafts
    ),
    code!(
        "cron.job_definition:create_paused_draft",
        create_paused_draft
    ),
];
