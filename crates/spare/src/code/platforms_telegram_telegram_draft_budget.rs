//! `plugins.platforms.telegram.telegram_draft_budget` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_draft_budget:claim_ai_action`
fn claim_ai_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        let calls_by_chat = world
            .call(
                &world.get(&adapter, "__dict__").await?,
                "setdefault",
                Args::new([text("_telegram_ai_action_calls"), NewDict::default().done()]),
            )
            .await?;
        let key = call(
            world,
            "builtins:str",
            Args::new([call(
                world,
                "plugins.platforms.telegram.telegram_draft_budget:normalize_telegram_chat_id",
                Args::new([chat_id.clone()]),
            )
            .await?]),
        )
        .await?;
        let now = world
            .call(
                &call(world, "asyncio:get_running_loop", Args::default()).await?,
                "time",
                Args::default(),
            )
            .await?;
        let calls = world
            .call(
                &calls_by_chat,
                "setdefault",
                Args::new([
                    key.clone(),
                    call(
                        world,
                        "plugins.platforms.telegram.telegram_draft_budget:deque",
                        Args::default(),
                    )
                    .await?,
                ]),
            )
            .await?;
        while world.is_true(&calls).await?
            && (ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &now,
                    &item(world, &calls, &Val::Int(0)).await?,
                )
                .await?,
                &world
                    .look_up("plugins.platforms.telegram.telegram_draft_budget:_LONGEST")
                    .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            world.call(&calls, "popleft", Args::default()).await?;
        }
        let delay = call(
            world,
            "builtins:max",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .look_up("plugins.platforms.telegram.telegram_draft_budget:_WINDOWS")
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let seconds = part_4;
                    let limit = part_5;
                    if !(ordered(
                        world,
                        &call(world, "builtins:len", Args::new([calls.clone()])).await?,
                        &limit,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_1.push(
                        op(
                            world,
                            Op::Sub,
                            &op(
                                world,
                                Op::Add,
                                &item(world, &calls, &negative(world, &limit).await?).await?,
                                &seconds,
                            )
                            .await?,
                            &now,
                        )
                        .await?,
                    );
                }
                all_1
            })])
            .with("default", Val::Float(0.0)),
        )
        .await?;
        if ordered(world, &delay, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            return Ok(delay.clone());
        }
        world
            .call(&calls, "append", Args::new([now.clone()]))
            .await?;
        let mut each_6 = Each::of(
            world,
            &list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(
                    world,
                    &world.call(&calls_by_chat, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let [part_11, part_12] = unpack(world, &thing_10).await?;
                    let k = part_11;
                    let q = part_12;
                    if !(!world.is_true(&q).await?
                        || (ordered(
                            world,
                            &op(world, Op::Sub, &now, &item(world, &q, &Val::Int(-1)).await?)
                                .await?,
                            &world
                                .look_up(
                                    "plugins.platforms.telegram.telegram_draft_budget:_LONGEST",
                                )
                                .await?,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_8.push(k.clone());
                }
                all_8
            }),
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let stale = thing_7;
            remove_item(world, &calls_by_chat, &stale).await?;
        }
        Ok(Val::Float(0.0))
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_draft_budget:claim_ai_action",
    claim_ai_action
)];
