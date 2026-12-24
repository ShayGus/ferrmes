//! `hermes_cli.observability.shared_metrics.delivery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics.delivery:delivery_dimensions`
fn delivery_dimensions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        if !contains(
            world,
            &world
                .look_up("hermes_cli.observability.shared_metrics.delivery:DELIVERY_EVENTS")
                .await?,
            &event,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Unsupported delivery event: ");
                        shown_1 += &shown(world, &event, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let new_2 = NewDict::default();
            new_2.put(text("event"), event.clone());
            new_2.done()
        })
    })
}

/// `hermes_cli.observability.shared_metrics.delivery:bound_deferred_writes`
fn bound_deferred_writes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pending = locals.take("pending");
        let limit = locals.take("limit");
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([pending.clone()])).await?,
            &limit,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::tuple([pending.clone(), Val::Int(0)]));
        }
        let folded = list(vec![]);
        let first = NewDict::default().done();
        let mut each_1 = Each::of(world, &pending).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let item_ = thing_2;
            if !(world
                .is_instance(
                    &item_,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics.delivery:CounterWrite")
                        .await?,
                )
                .await?)
                || (world.get(&item_, "coalesce_key").await?.is_none())
            {
                world
                    .call(&folded, "append", Args::new([item_.clone()]))
                    .await?;
                continue;
            }
            let key = world.get(&item_, "coalesce_key").await?;
            if contains(world, &first, &key).await? {
                let own_3 = item(world, &first, &key).await?;
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_3, "amount").await?,
                    &world.get(&item_, "amount").await?,
                )
                .await?;
                world.set(&own_3, "amount", new).await?;
                let own_4 = item(world, &first, &key).await?;
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_4, "operations").await?,
                    &world.get(&item_, "operations").await?,
                )
                .await?;
                world.set(&own_4, "operations", new).await?;
            } else {
                put_item(world, &first, &key, item_.clone()).await?;
                world
                    .call(&folded, "append", Args::new([item_.clone()]))
                    .await?;
            }
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([folded.clone()])).await?,
            &limit,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::tuple([folded.clone(), Val::Int(0)]));
        }
        let dropped = item(
            world,
            &folded,
            &slice(
                world,
                Val::None,
                op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:len", Args::new([folded.clone()])).await?,
                    &limit,
                )
                .await?,
                Val::None,
            )
            .await?,
        )
        .await?;
        let lost = call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &dropped).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let item__2 = thing_7;
                    all_5.push(
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([item__2.clone(), text("operations"), Val::Int(1)]),
                        )
                        .await?,
                    );
                }
                all_5
            })]),
        )
        .await?;
        Ok(Val::tuple([
            item(
                world,
                &folded,
                &slice(
                    world,
                    op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([folded.clone()])).await?,
                        &limit,
                    )
                    .await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?,
            lost.clone(),
        ]))
    })
}

/// `hermes_cli.observability.shared_metrics.delivery:CounterWrite.__init__`
fn counter_write_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let apply = locals.take("apply");
        let coalesce_key = locals.take("coalesce_key");
        let amount = locals.take("amount");
        world.set(&this, "_apply", apply.clone()).await?;
        world
            .set(&this, "coalesce_key", coalesce_key.clone())
            .await?;
        world.set(&this, "amount", amount.clone()).await?;
        world.set(&this, "operations", Val::Int(1)).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.delivery:CounterWrite.__call__`
fn counter_write_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let connection = locals.take("connection");
        world
            .call(
                &this,
                "_apply",
                Args::new([connection.clone(), world.get(&this, "amount").await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics.delivery:delivery_dimensions",
        delivery_dimensions
    ),
    code!(
        "hermes_cli.observability.shared_metrics.delivery:bound_deferred_writes",
        bound_deferred_writes
    ),
    code!(
        "hermes_cli.observability.shared_metrics.delivery:CounterWrite.__init__",
        counter_write_init
    ),
    code!(
        "hermes_cli.observability.shared_metrics.delivery:CounterWrite.__call__",
        counter_write_call
    ),
];
