//! `cron.fire_claim_loss` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.fire_claim_loss:adopt_fire_claim_owner`
fn adopt_fire_claim_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.shared("job_id");
        let expected_owner = locals.shared("expected_owner");
        let apply = Shared::of(world.closure(
            "cron.fire_claim_loss:adopt_fire_claim_owner.<locals>.apply",
            &[],
            adopt_fire_claim_owner_apply,
            vec![
                Param {
                    name: "jobs",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "_i",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "job",
                    kind: "",
                    default: None,
                },
            ],
            &[("expected_owner", &expected_owner)],
        ));
        call(
            world,
            "cron.fire_claim_loss:_under_fire_fence",
            Args::new([
                job_id.get(),
                world.closure(
                    "cron.fire_claim_loss:adopt_fire_claim_owner.<locals>.<lambda>",
                    &[],
                    adopt_fire_claim_owner_lambda,
                    vec![],
                    &[("apply", &apply), ("job_id", &job_id)],
                ),
            ]),
        )
        .await
    })
}

/// `cron.fire_claim_loss:adopt_fire_claim_owner.<locals>.apply`
fn adopt_fire_claim_owner_apply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let jobs = locals.take("jobs");
        let job = locals.take("job");
        let expected_owner = locals.shared("expected_owner");
        let claim = world
            .call(&job, "get", Args::new([text("fire_claim")]))
            .await?;
        if !(world
            .is_instance(&claim, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &world.call(&claim, "get", Args::new([text("by")])).await?,
                &expected_owner.get(),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        put_item(
            world,
            &claim,
            &text("at"),
            world
                .call(
                    &call(world, "cron.fire_claim_loss:_hermes_now", Args::default()).await?,
                    "isoformat",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        put_item(
            world,
            &claim,
            &text("adopted_by"),
            call(world, "cron.fire_claim_loss:_machine_id", Args::default()).await?,
        )
        .await?;
        call(
            world,
            "cron.fire_claim_loss:save_jobs",
            Args::new([jobs.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.fire_claim_loss:adopt_fire_claim_owner.<locals>.<lambda>`
fn adopt_fire_claim_owner_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let apply = locals.shared("apply");
        let job_id = locals.shared("job_id");
        Ok(call(
            world,
            "cron.fire_claim_loss:_with_job",
            Args::new([job_id.get(), apply.get(), Val::Bool(false)]),
        )
        .await?)
    })
}

/// `cron.fire_claim_loss:adopt_worker_fire_claim`
fn adopt_worker_fire_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let execution_id = locals.take("execution_id");
        let claim = world
            .call(&job, "get", Args::new([text("fire_claim")]))
            .await?;
        let gateway_owner = if world
            .is_instance(&claim, &world.name("builtins:dict")?)
            .await?
        {
            call(
                world,
                "builtins:str",
                Args::new([{
                    let first_1 = world.call(&claim, "get", Args::new([text("by")])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await?
        } else {
            text("")
        };
        if !world.is_true(&gateway_owner).await?
            || world
                .is_true(
                    &call(
                        world,
                        "cron.fire_claim_loss:adopt_fire_claim_owner",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &job, &text("id")).await?]),
                        )
                        .await?])
                        .with("expected_owner", gateway_owner.clone()),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        world.call(&world.look_up("cron.fire_claim_loss:logger").await?, "error", Args::new([text("Cron external worker refused execution %s: fire claim ownership could not be adopted from %s"), execution_id.clone(), gateway_owner.clone()])).await?;
        call(
            world,
            "cron.fire_claim_loss:finish_lost_execution",
            Args::new([
                execution_id.clone(),
                text("Fire claim ownership lost before the worker started."),
            ]),
        )
        .await?;
        Ok(Val::Bool(false))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.fire_claim_loss:adopt_fire_claim_owner",
        adopt_fire_claim_owner
    ),
    code!(
        "cron.fire_claim_loss:adopt_fire_claim_owner.<locals>.apply",
        adopt_fire_claim_owner_apply
    ),
    code!(
        "cron.fire_claim_loss:adopt_fire_claim_owner.<locals>.<lambda>",
        adopt_fire_claim_owner_lambda
    ),
    code!(
        "cron.fire_claim_loss:adopt_worker_fire_claim",
        adopt_worker_fire_claim
    ),
];
