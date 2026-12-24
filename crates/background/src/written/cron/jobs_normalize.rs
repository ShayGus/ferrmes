//! `cron.jobs_normalize` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.jobs_normalize:_normalize_job_optional_text`
fn normalize_job_optional_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let strip_trailing_slash = locals.take("strip_trailing_slash");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(Val::None);
        }
        Ok({
            let first_1 = if world.is_true(&strip_trailing_slash).await? {
                world
                    .call(
                        &world.call(&value, "strip", Args::default()).await?,
                        "rstrip",
                        Args::new([text("/")]),
                    )
                    .await?
            } else {
                world.call(&value, "strip", Args::default()).await?
            };
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        })
    })
}

/// `cron.jobs_normalize:_normalize_base_url`
fn normalize_base_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        call(
            world,
            "cron.jobs_normalize:_normalize_job_optional_text",
            Args::new([value.clone()]).with("strip_trailing_slash", Val::Bool(true)),
        )
        .await
    })
}

/// `cron.jobs_normalize:_normalize_str_list`
fn normalize_str_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        Ok({
            let first_1 = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(world, &items).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let j = thing_4;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([j.clone()])).await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_2.push(
                        world
                            .call(
                                &call(world, "builtins:str", Args::new([j.clone()])).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    );
                }
                all_2
            });
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        })
    })
}

/// `cron.jobs_normalize:_normalize_context_from`
fn normalize_context_from(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            value = list(vec![value.clone()]);
        }
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:list")?)
                .await?
            {
                call(
                    world,
                    "cron.jobs_normalize:_normalize_str_list",
                    Args::new([value.clone()]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `cron.jobs_normalize:_normalize_failure_deliver`
fn normalize_failure_deliver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(
                &value,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            return Ok({
                let first_1 = world
                    .call(
                        &text(","),
                        "join",
                        Args::new([list({
                            let mut all_2 = Vec::new();
                            let mut each_3 = Each::of(world, &value).await?;
                            while let Some(thing_4) = each_3.next(world).await? {
                                let p = thing_4;
                                if !(world
                                    .is_true(
                                        &world
                                            .call(
                                                &call(
                                                    world,
                                                    "builtins:str",
                                                    Args::new([p.clone()]),
                                                )
                                                .await?,
                                                "strip",
                                                Args::default(),
                                            )
                                            .await?,
                                    )
                                    .await?)
                                {
                                    continue;
                                }
                                all_2.push(
                                    world
                                        .call(
                                            &call(world, "builtins:str", Args::new([p.clone()]))
                                                .await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                );
                            }
                            all_2
                        })]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::None
                }
            });
        }
        call(
            world,
            "cron.jobs_normalize:_normalize_job_optional_text",
            Args::new([value.clone()]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.jobs_normalize:_normalize_job_optional_text",
        normalize_job_optional_text
    ),
    code!(
        "cron.jobs_normalize:_normalize_base_url",
        normalize_base_url
    ),
    code!(
        "cron.jobs_normalize:_normalize_str_list",
        normalize_str_list
    ),
    code!(
        "cron.jobs_normalize:_normalize_context_from",
        normalize_context_from
    ),
    code!(
        "cron.jobs_normalize:_normalize_failure_deliver",
        normalize_failure_deliver
    ),
];
