//! `hermes_cli.secret_snapshot` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.secret_snapshot:_expand_winning_templates`
fn expand_winning_templates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let values = locals.take("values");
        let provenance = locals.take("provenance");
        let layers = locals.take("layers");
        let process_home = locals.take("process_home");
        let template_env = locals.take("template_env");
        let templated = list({
            let mut all_1 = Vec::new();
            let mut each_2 =
                Each::of(world, &world.call(&values, "items", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                if !((contains(
                    world,
                    &world
                        .look_up("hermes_cli.secret_snapshot:_DOTENV_LAYERS")
                        .await?,
                    &item(world, &provenance, &k).await?,
                )
                .await?)
                    && (contains(world, &v, &text("${")).await?))
                {
                    continue;
                }
                all_1.push(k.clone());
            }
            all_1
        });
        if !world.is_true(&templated).await? {
            return Ok(Val::None);
        }
        let resolve_home_dotenv_layers = world
            .look_up("hermes_cli.env_loader:resolve_home_dotenv_layers")
            .await?;
        let owned = call(
            world,
            "hermes_cli.secret_snapshot:_owns",
            Args::new([home.clone(), process_home.clone()]),
        )
        .await?;
        let live_names = if world.is_true(&owned).await? && !template_env.is_none() {
            world
                .get(
                    &world
                        .look_up("hermes_cli.secret_snapshot:profile_env")
                        .await?,
                    "is_global_env",
                )
                .await?
        } else {
            Val::None
        };
        let [part_6, part_7] = unpack(
            world,
            &world
                .call(
                    &resolve_home_dotenv_layers,
                    "__call__",
                    Args::new([home.clone()])
                        .with("process_home", owned.clone())
                        .with(
                            "lookup_env",
                            if world.is_true(&owned).await? {
                                template_env.clone()
                            } else {
                                Val::None
                            },
                        )
                        .with("live_names", live_names.clone())
                        .with(
                            "source_fill",
                            if world.is_true(&owned).await? {
                                Val::None
                            } else {
                                item(
                                    world,
                                    &layers,
                                    &world
                                        .get(
                                            &world
                                                .look_up("hermes_cli.secret_snapshot:Layer")
                                                .await?,
                                            "SOURCE_FILL",
                                        )
                                        .await?,
                                )
                                .await?
                            },
                        )
                        .with(
                            "source_overrides",
                            if world.is_true(&owned).await? {
                                Val::None
                            } else {
                                item(
                                    world,
                                    &layers,
                                    &world
                                        .get(
                                            &world
                                                .look_up("hermes_cli.secret_snapshot:Layer")
                                                .await?,
                                            "SECRET_SOURCES",
                                        )
                                        .await?,
                                )
                                .await?
                            },
                        ),
                )
                .await?,
        )
        .await?;
        let own = part_6;
        let managed = part_7;
        let managed_dropped = {
            let new_8 = NewDict::default();
            let mut each_9 = Each::of(
                world,
                &world.call(&managed, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                let k = part_11;
                let v = part_12;
                if !(!contains(
                    world,
                    &item(
                        world,
                        &layers,
                        &world
                            .get(
                                &world.look_up("hermes_cli.secret_snapshot:Layer").await?,
                                "MANAGED_DOTENV",
                            )
                            .await?,
                    )
                    .await?,
                    &k,
                )
                .await?)
                {
                    continue;
                }
                new_8.put(k.clone(), v.clone());
            }
            new_8.done()
        };
        let resolved = {
            let new_13 = NewDict::default();
            new_13.put(
                world
                    .get(
                        &world.look_up("hermes_cli.secret_snapshot:Layer").await?,
                        "PROFILE_DOTENV",
                    )
                    .await?,
                {
                    let new_14 = NewDict::default();
                    new_14.all(&own, world).await?;
                    new_14.all(&managed_dropped, world).await?;
                    new_14.done()
                },
            );
            new_13.put(
                world
                    .get(
                        &world.look_up("hermes_cli.secret_snapshot:Layer").await?,
                        "MANAGED_DOTENV",
                    )
                    .await?,
                managed.clone(),
            );
            new_13.done()
        };
        let mut each_15 = Each::of(world, &templated).await?;
        while let Some(thing_16) = each_15.next(world).await? {
            let name = thing_16;
            if contains(
                world,
                &item(world, &resolved, &item(world, &provenance, &name).await?).await?,
                &name,
            )
            .await?
            {
                put_item(
                    world,
                    &values,
                    &name,
                    item(
                        world,
                        &item(world, &resolved, &item(world, &provenance, &name).await?).await?,
                        &name,
                    )
                    .await?,
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "hermes_cli.secret_snapshot:_expand_winning_templates",
    expand_winning_templates
)];
