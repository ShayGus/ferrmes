//! `hermes_cli.reasoning_persistent` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.reasoning_persistent:persistent_available`
fn persistent_available(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let model = locals.take("model");
        let base_url = locals.take("base_url");
        let api_mode = locals.take("api_mode");
        let persistent_offered = world
            .look_up("agent.codex_service_tiers:persistent_offered")
            .await?;
        let is_gpt63_astra_model = world
            .look_up("agent.reasoning_effort:is_gpt63_astra_model")
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &is_gpt63_astra_model,
                        "__call__",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = model.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mode = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = api_mode.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if world.is_true(&mode).await?
            && (!contains(
                world,
                &world
                    .look_up("hermes_cli.reasoning_persistent:_RUNTIME_WORDS")
                    .await?,
                &mode,
            )
            .await?)
            && (!contains(
                world,
                &set(
                    world,
                    vec![text("codex_responses"), text("codex_app_server")],
                )
                .await?,
                &mode,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &persistent_offered,
                "__call__",
                Args::new([model.clone()])
                    .with("provider", provider.clone())
                    .with("base_url", base_url.clone()),
            )
            .await
    })
}

/// `hermes_cli.reasoning_persistent:filter_persistent`
fn filter_persistent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut levels = locals.take("levels");
        let provider = locals.take("provider");
        let model = locals.take("model");
        let base_url = locals.take("base_url");
        let api_mode = locals.take("api_mode");
        levels = call(world, "builtins:tuple", Args::new([levels.clone()])).await?;
        if (!contains(
            world,
            &levels,
            &world
                .look_up("hermes_cli.reasoning_persistent:PERSISTENT")
                .await?,
        )
        .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.reasoning_persistent:persistent_available",
                        Args::new([
                            provider.clone(),
                            model.clone(),
                            base_url.clone(),
                            api_mode.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(levels.clone());
        }
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &levels).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let lv = thing_3;
                    if !(!equal(
                        world,
                        &lv,
                        &world
                            .look_up("hermes_cli.reasoning_persistent:PERSISTENT")
                            .await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_1.push(lv.clone());
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.reasoning_persistent:is_persistent`
fn is_persistent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let effort = locals.take("effort");
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_1 = effort.clone();
                                        if world.is_true(&first_1).await? {
                                            first_1
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &world
                    .look_up("hermes_cli.reasoning_persistent:PERSISTENT")
                    .await?,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.reasoning_persistent:persistent_rejection`
fn persistent_rejection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let effort = locals.take("effort");
        let provider = locals.take("provider");
        let model = locals.take("model");
        let base_url = locals.take("base_url");
        let api_mode = locals.take("api_mode");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.reasoning_persistent:is_persistent",
                    Args::new([effort.clone()]),
                )
                .await?,
            )
            .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.reasoning_persistent:persistent_available",
                        Args::new([
                            provider.clone(),
                            model.clone(),
                            base_url.clone(),
                            api_mode.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        world
            .call(
                &world
                    .look_up("hermes_cli.reasoning_persistent:PERSISTENT_UNAVAILABLE")
                    .await?,
                "format",
                Args::default().with("model", {
                    let first_1 = world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_2 = model.clone();
                                    if world.is_true(&first_2).await? {
                                        first_2
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("unknown")
                    }
                }),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.reasoning_persistent:persistent_available",
        persistent_available
    ),
    code!(
        "hermes_cli.reasoning_persistent:filter_persistent",
        filter_persistent
    ),
    code!(
        "hermes_cli.reasoning_persistent:is_persistent",
        is_persistent
    ),
    code!(
        "hermes_cli.reasoning_persistent:persistent_rejection",
        persistent_rejection
    ),
];
