//! `plugins.platforms.telegram.telegram_typing_gate` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_typing_gate:_typing_in_cooldown`
fn typing_in_cooldown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        let until_by_chat = world
            .call(
                &world.get(&adapter, "__dict__").await?,
                "setdefault",
                Args::new([
                    text("_telegram_typing_cooldown_until"),
                    NewDict::default().done(),
                ]),
            )
            .await?;
        let until = world
            .call(
                &until_by_chat,
                "get",
                Args::new([call(world, "builtins:str", Args::new([chat_id.clone()])).await?]),
            )
            .await?;
        if until.is_none() {
            return Ok(Val::Bool(false));
        }
        if ordered(
            world,
            &world
                .call(
                    &call(world, "asyncio:get_running_loop", Args::default()).await?,
                    "time",
                    Args::default(),
                )
                .await?,
            &until,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        world
            .call(
                &until_by_chat,
                "pop",
                Args::new([
                    call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
                    Val::None,
                ]),
            )
            .await?;
        Ok(Val::Bool(false))
    })
}

/// `plugins.platforms.telegram.telegram_typing_gate:typing_may_fire`
fn typing_may_fire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        if world
            .is_true(
                &call(
                    world,
                    "plugins.platforms.telegram.telegram_typing_gate:_typing_in_cooldown",
                    Args::new([adapter.clone(), chat_id.clone()]),
                )
                .await?,
            )
            .await?
            || (!world
                .call(
                    &adapter,
                    "_send_flood_cooldown_remaining",
                    Args::new([chat_id.clone()]),
                )
                .await?
                .is_none())
        {
            return Ok(Val::Bool(false));
        }
        if ordered(
            world,
            &world
                .call(
                    &adapter,
                    "_chat_outbound_slot_remaining",
                    Args::new([chat_id.clone()]),
                )
                .await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let normalize_telegram_chat_id = world
            .look_up("plugins.platforms.telegram.telegram_ids:normalize_telegram_chat_id")
            .await?;
        let last = world
            .call(
                &world.get(&adapter, "__dict__").await?,
                "setdefault",
                Args::new([
                    text("_telegram_typing_last_sent"),
                    NewDict::default().done(),
                ]),
            )
            .await?;
        let key = call(
            world,
            "builtins:str",
            Args::new([world
                .call(
                    &normalize_telegram_chat_id,
                    "__call__",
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
        if ordered(
            world,
            &op(
                world,
                Op::Sub,
                &now,
                &world
                    .call(
                        &last,
                        "get",
                        Args::new([
                            key.clone(),
                            call(world, "builtins:float", Args::new([text("-inf")])).await?,
                        ]),
                    )
                    .await?,
            )
            .await?,
            &world
                .look_up(
                    "plugins.platforms.telegram.telegram_typing_gate:TYPING_CHAT_MIN_INTERVAL_SECS",
                )
                .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "plugins.platforms.telegram.telegram_typing_gate:claim_ai_action",
                    Args::new([adapter.clone(), chat_id.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let mut each_1 = Each::of(world, &list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &world.call(&last, "items", Args::default()).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let [part_6, part_7] = unpack(world, &thing_5).await?;
let k = part_6;
let t = part_7;
if !(ordered(world, &op(world, Op::Sub, &now, &t).await?, &world.look_up("plugins.platforms.telegram.telegram_typing_gate:TYPING_CHAT_MIN_INTERVAL_SECS").await?, std::cmp::Ordering::is_ge).await?) { continue; }
all_3.push(k.clone());
}
all_3 })).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let stale = thing_2;
            remove_item(world, &last, &stale).await?;
        }
        put_item(world, &last, &key, now.clone()).await?;
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.telegram_typing_gate:_typing_in_cooldown",
        typing_in_cooldown
    ),
    code!(
        "plugins.platforms.telegram.telegram_typing_gate:typing_may_fire",
        typing_may_fire
    ),
];
