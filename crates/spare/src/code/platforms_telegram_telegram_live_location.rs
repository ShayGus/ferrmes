//! `plugins.platforms.telegram.telegram_live_location` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_live_location:is_redundant_live_refresh`
fn is_redundant_live_refresh(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let msg = locals.take("msg");
        let location = locals.take("location");
        let lat = locals.take("lat");
        let lon = locals.take("lon");
        let shares = world
            .call(
                &world.get(&adapter, "__dict__").await?,
                "setdefault",
                Args::new([
                    text("_telegram_live_location_shares"),
                    call(
                        world,
                        "plugins.platforms.telegram.telegram_live_location:OrderedDict",
                        Args::default(),
                    )
                    .await?,
                ]),
            )
            .await?;
        let chat_id = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([msg.clone(), text("chat"), Val::None]),
                    )
                    .await?,
                    text("id"),
                    Val::None,
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "builtins:getattr",
                    Args::new([msg.clone(), text("chat_id"), Val::None]),
                )
                .await?
            }
        };
        let key = Val::tuple([
            call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
            call(
                world,
                "builtins:str",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([msg.clone(), text("message_id"), text("")]),
                )
                .await?]),
            )
            .await?,
        ]);
        let edited_at = call(
            world,
            "plugins.platforms.telegram.telegram_live_location:_stamp",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([msg.clone(), text("edit_date"), Val::None]),
            )
            .await?]),
        )
        .await?;
        let live = Val::Bool(
            !call(
                world,
                "builtins:getattr",
                Args::new([location.clone(), text("live_period"), Val::None]),
            )
            .await?
            .is_none(),
        );
        if !edited_at.is_none() && !world.is_true(&live).await? {
            world
                .call(&shares, "pop", Args::new([key.clone(), Val::None]))
                .await?;
            return Ok(Val::Bool(true));
        }
        if !world.is_true(&live).await? {
            return Ok(Val::Bool(false));
        }
        let now = if !edited_at.is_none() {
            edited_at.clone()
        } else {
            call(
                world,
                "plugins.platforms.telegram.telegram_live_location:_stamp",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([msg.clone(), text("date"), Val::None]),
                )
                .await?]),
            )
            .await?
        };
        let previous = world.call(&shares, "get", Args::new([key.clone()])).await?;
        let redundant = {
            let first_3 = Val::Bool(!edited_at.is_none());
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(previous.is_none());
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::Bool(!now.is_none() && (!item(world, &previous, &Val::Int(0)).await?.is_none()) && (ordered(world, &op(world, Op::Sub, &now, &item(world, &previous, &Val::Int(0)).await?).await?, &world.look_up("plugins.platforms.telegram.telegram_live_location:LIVE_REFRESH_MIN_SECONDS").await?, std::cmp::Ordering::is_lt).await?) && (ordered(world, &call(world, "plugins.platforms.telegram.telegram_live_location:_meters_between", Args::new([item(world, &previous, &Val::Int(1)).await?, item(world, &previous, &Val::Int(2)).await?, lat.clone(), lon.clone()])).await?, &world.look_up("plugins.platforms.telegram.telegram_live_location:LIVE_REFRESH_MIN_METERS").await?, std::cmp::Ordering::is_lt).await?))
                    }
                }
            } else {
                first_3
            }
        };
        if !world.is_true(&redundant).await? || previous.is_none() {
            put_item(
                world,
                &shares,
                &key,
                Val::tuple([now.clone(), lat.clone(), lon.clone()]),
            )
            .await?;
            world
                .call(&shares, "move_to_end", Args::new([key.clone()]))
                .await?;
            while ordered(
                world,
                &call(world, "builtins:len", Args::new([shares.clone()])).await?,
                &world
                    .look_up(
                        "plugins.platforms.telegram.telegram_live_location:_MAX_TRACKED_SHARES",
                    )
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world
                    .call(
                        &shares,
                        "popitem",
                        Args::default().with("last", Val::Bool(false)),
                    )
                    .await?;
            }
        }
        Ok(redundant.clone())
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_live_location:is_redundant_live_refresh",
    is_redundant_live_refresh
)];
