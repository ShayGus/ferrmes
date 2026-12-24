//! `plugins.platforms.telegram.telegram_media_group` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_media_group:tracking_album_item`
fn tracking_album_item(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let msg = locals.take("msg");
        let group = if !msg.is_none() {
            call(
                world,
                "builtins:getattr",
                Args::new([msg.clone(), text("media_group_id"), Val::None]),
            )
            .await?
        } else {
            Val::None
        };
        if group.is_none() {
            locals.give(Val::None).await?;
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(world, "builtins:str", Args::new([group.clone()])).await?,
                call(
                    world,
                    "plugins.platforms.telegram.telegram_media_group:_in_flight",
                    Args::new([adapter.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let key = part_1;
        let counts = part_2;
        put_item(
            world,
            &counts,
            &key,
            op(
                world,
                Op::Add,
                &world
                    .call(&counts, "get", Args::new([key.clone(), Val::Int(0)]))
                    .await?,
                &Val::Int(1),
            )
            .await?,
        )
        .await?;
        let done_3 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_4 = block(async {
            let left = op(
                world,
                Op::Sub,
                &world
                    .call(&counts, "get", Args::new([key.clone(), Val::Int(1)]))
                    .await?,
                &Val::Int(1),
            )
            .await?;
            if ordered(world, &left, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                put_item(world, &counts, &key, left.clone()).await?;
            } else {
                world
                    .call(&counts, "pop", Args::new([key.clone(), Val::None]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_4 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_media_group:tracking_album_item",
    tracking_album_item
)];
