//! `cron.scheduler_gateway_gate` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_gateway_gate:_gateway_unavailable`
fn gateway_unavailable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let discover_gateway_endpoint = world
            .look_up("hermes_cli.gateway_runtime:discover_gateway_endpoint")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "os:environ.get",
                            Args::new([text("HERMES_TUI_GATEWAY_URL"), text("")]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let observed = world
            .call(
                &discover_gateway_endpoint,
                "__call__",
                Args::new([home.clone()]).with(
                    "timeout",
                    world
                        .look_up("cron.scheduler_gateway_gate:_HEADLESS_PROBE_TIMEOUT_S")
                        .await?,
                ),
            )
            .await?;
        if equal(world, &world.get(&observed, "state").await?, &text("ready")).await? {
            return Ok(Val::None);
        }
        if equal(
            world,
            &world.get(&observed, "state").await?,
            &text("absent"),
        )
        .await?
        {
            return world
                .look_up("cron.scheduler_gateway_gate:GATEWAY_DOWN_HINT")
                .await;
        }
        let reason = op(
            world,
            Op::Add,
            &world.get(&observed, "state").await?,
            &if world
                .is_true(&world.get(&observed, "reason_code").await?)
                .await?
            {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str(" (");
                    shown_1 +=
                        &shown(world, &world.get(&observed, "reason_code").await?, ' ', "").await?;
                    shown_1.push_str(")");
                    Val::from(shown_1)
                }
            } else {
                text("")
            },
        )
        .await?;
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("the gateway is ");
            shown_2 += &shown(world, &reason, ' ', "").await?;
            shown_2.push_str(", so agent jobs cannot fire; they run at the next tick once it is ready. Check it with `hermes gateway status`.");
            Val::from(shown_2)
        })
    })
}

/// `cron.scheduler_gateway_gate:refuse_agent_jobs_without_gateway`
fn refuse_agent_jobs_without_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let due_jobs = locals.take("due_jobs");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let agent_jobs = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &due_jobs).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let job = thing_3;
                if !(!(world
                    .is_true(
                        &world
                            .call(&job, "get", Args::new([text("no_agent")]))
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(job.clone());
            }
            all_1
        });
        if !world.is_true(&agent_jobs).await? {
            return Ok(due_jobs.clone());
        }
        let home = world
            .call(
                &world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let hint = call(
            world,
            "cron.scheduler_gateway_gate:_gateway_unavailable",
            Args::new([home.clone()]),
        )
        .await?;
        if hint.is_none() {
            return Ok(due_jobs.clone());
        }
        let ids = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &agent_jobs).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let job = thing_6;
                all_4.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &job, &text("id")).await?]),
                    )
                    .await?,
                );
            }
            all_4
        });
        call(
            world,
            "cron.scheduler_gateway_gate:_note_fire_refused",
            Args::new([ids.clone(), {
                let mut shown_7 = String::new();
                shown_7.push_str("Skipped: ");
                shown_7 += &shown(world, &hint, ' ', "").await?;
                Val::from(shown_7)
            }]),
        )
        .await?;
        world
            .call(
                &world.look_up("cron.scheduler_gateway_gate:logger").await?,
                "warning",
                Args::new([
                    text("Cron tick for %s skipped %d agent job(s) (%s): %s"),
                    home.clone(),
                    call(world, "builtins:len", Args::new([ids.clone()])).await?,
                    world
                        .call(&text(", "), "join", Args::new([ids.clone()]))
                        .await?,
                    hint.clone(),
                ]),
            )
            .await?;
        Ok(list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(world, &due_jobs).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let job = thing_10;
                if !(world
                    .is_true(
                        &world
                            .call(&job, "get", Args::new([text("no_agent")]))
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_8.push(job.clone());
            }
            all_8
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.scheduler_gateway_gate:_gateway_unavailable",
        gateway_unavailable
    ),
    code!(
        "cron.scheduler_gateway_gate:refuse_agent_jobs_without_gateway",
        refuse_agent_jobs_without_gateway
    ),
];
