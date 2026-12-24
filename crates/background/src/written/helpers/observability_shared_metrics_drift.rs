//! `hermes_cli.observability.shared_metrics_drift` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_drift:counter_dimensions_shape_is_known`
fn counter_dimensions_shape_is_known(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let metric_name = locals.take("metric_name");
        let dimensions = locals.take("dimensions");
        let fields = call(world, "builtins:frozenset", Args::new([dimensions.clone()])).await?;
        Ok(Val::Bool((equal(world, &fields, &world.call(&world.look_up("hermes_cli.observability.shared_metrics_drift:_METRIC_FIELDS").await?, "get", Args::new([metric_name.clone()])).await?).await?) || (contains(world, &world.call(&world.look_up("hermes_cli.observability.shared_metrics_drift:_LEGACY_METRIC_FIELDS").await?, "get", Args::new([metric_name.clone(), Val::tuple([])])).await?, &fields).await?)))
    })
}

/// `hermes_cli.observability.shared_metrics_drift:conform_counter_dimensions`
fn conform_counter_dimensions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let metric_name = locals.take("metric_name");
        let dimensions = locals.take("dimensions");
        let conformed = call(world, "builtins:dict", Args::new([dimensions.clone()])).await?;
        let identifiers = world
            .call(
                &world
                    .look_up("hermes_cli.observability.shared_metrics_drift:_IDENTIFIER_FIELDS")
                    .await?,
                "get",
                Args::new([metric_name.clone(), NewDict::default().done()]),
            )
            .await?;
        let contract = item(
            world,
            &world
                .look_up("hermes_cli.observability.shared_metrics_drift:_COUNTER_DIMENSION_VALUES")
                .await?,
            &metric_name,
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &world.call(&conformed, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let field = part_3;
            let value = part_4;
            if !(world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?)
            {
                return Ok(Val::None);
            }
            if contains(world, &identifiers, &field).await? {
                if !equal(
                    world,
                    &value,
                    &call(
                        world,
                        "hermes_cli.observability.shared_metrics_drift:_metric_identifier",
                        Args::new([value.clone()])
                            .with("max_length", item(world, &identifiers, &field).await?),
                    )
                    .await?,
                )
                .await?
                {
                    return Ok(Val::None);
                }
                continue;
            }
            let allowed = item(world, &contract, &field).await?;
            if contains(world, &allowed, &value).await? {
                continue;
            }
            let fallback = {
                let mut found_5 = None;
                let mut each_7 = Each::of(
                    world,
                    &Val::tuple([text("custom"), text("other"), text("unknown")]),
                )
                .await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let bucket = thing_8;
                    if !(contains(world, &allowed, &bucket).await?) {
                        continue;
                    }
                    found_5 = Some(bucket.clone());
                    break 'search_6;
                }
                match found_5 {
                    Some(found_5) => found_5,
                    None => Val::None,
                }
            };
            if fallback.is_none() {
                return Ok(Val::None);
            }
            put_item(world, &conformed, &field, fallback.clone()).await?;
        }
        Ok(conformed.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics_drift:counter_dimensions_shape_is_known",
        counter_dimensions_shape_is_known
    ),
    code!(
        "hermes_cli.observability.shared_metrics_drift:conform_counter_dimensions",
        conform_counter_dimensions
    ),
];
