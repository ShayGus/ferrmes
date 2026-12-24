//! `hermes_cli.config_secret_display` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_secret_display:_maskable_secret_text`
fn maskable_secret_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:bool")?)
            .await?
        {
            return Ok(text(""));
        }
        if world
            .is_instance(
                &value,
                &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
            )
            .await?
        {
            return call(world, "builtins:str", Args::new([value.clone()])).await;
        }
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            {
                value.clone()
            } else {
                text("")
            },
        )
    })
}

/// `hermes_cli.config_secret_display:redact_config_value`
fn redact_config_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let depth = locals.take("_depth");
        let mask_secret = world.look_up("agent.redact:mask_secret").await?;
        let env_placeholder_re = world
            .look_up("hermes_cli.config:_ENV_PLACEHOLDER_RE")
            .await?;
        let is_secret_config_key = world
            .look_up("hermes_cli.config:_is_secret_config_key")
            .await?;
        if ordered(world, &depth, &Val::Int(20), std::cmp::Ordering::is_gt).await? {
            return Ok(value.clone());
        }
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            let mut text_ = Val::None;
            return Ok({
                let new_1 = NewDict::default();
                let mut each_2 =
                    Each::of(world, &world.call(&value, "items", Args::default()).await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let k = part_4;
                    let v = part_5;
                    new_1.put(
                        k.clone(),
                        if world.is_instance(&k, &world.name("builtins:str")?).await?
                            && world
                                .is_true(
                                    &world
                                        .call(
                                            &is_secret_config_key,
                                            "__call__",
                                            Args::new([k.clone()]),
                                        )
                                        .await?,
                                )
                                .await?
                            && world
                                .is_true(&{
                                    text_ = call(
                                        world,
                                        "hermes_cli.config_secret_display:_maskable_secret_text",
                                        Args::new([v.clone()]),
                                    )
                                    .await?;
                                    text_.clone()
                                })
                                .await?
                            && !(world
                                .is_true(
                                    &world
                                        .call(
                                            &env_placeholder_re,
                                            "match",
                                            Args::new([text_.clone()]),
                                        )
                                        .await?,
                                )
                                .await?)
                        {
                            world
                                .call(&mask_secret, "__call__", Args::new([text_.clone()]))
                                .await?
                        } else {
                            call(
                                world,
                                "hermes_cli.config_secret_display:redact_config_value",
                                Args::new([
                                    v.clone(),
                                    op(world, Op::Add, &depth, &Val::Int(1)).await?,
                                ]),
                            )
                            .await?
                        },
                    );
                }
                new_1.done()
            });
        }
        if world
            .is_instance(&value, &world.name("builtins:list")?)
            .await?
        {
            return Ok(list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(world, &value).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let v = thing_8;
                    all_6.push(
                        call(
                            world,
                            "hermes_cli.config_secret_display:redact_config_value",
                            Args::new([v.clone(), op(world, Op::Add, &depth, &Val::Int(1)).await?]),
                        )
                        .await?,
                    );
                }
                all_6
            }));
        }
        Ok(value.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.config_secret_display:_maskable_secret_text",
        maskable_secret_text
    ),
    code!(
        "hermes_cli.config_secret_display:redact_config_value",
        redact_config_value
    ),
];
