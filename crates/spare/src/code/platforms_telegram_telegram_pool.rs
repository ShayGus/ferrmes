//! `plugins.platforms.telegram.telegram_pool` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_pool:PoolGeneration._release`
fn pool_generation_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let own_1 = this.clone();
        let new = change(
            world,
            Op::Sub,
            &world.get(&own_1, "_active").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "_active", new).await?;
        if world.is_true(&world.get(&this, "_retired").await?).await?
            && (ordered(
                world,
                &world.get(&this, "_active").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            call(
                world,
                "plugins.platforms.telegram.telegram_pool:_spawn",
                Args::new([world.call(&this, "_close", Args::default()).await?]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_pool:PoolGeneration._release",
    pool_generation_release
)];
