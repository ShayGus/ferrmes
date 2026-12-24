//! `plugins.platforms.telegram.telegram_chunking` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_chunking:split_raw_carrying_emphasis`
fn split_raw_carrying_emphasis(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.shared("content");
        let max_length = locals.shared("max_length");
        let truncate = locals.take("truncate");
        let len_fn = locals.shared("len_fn");
        let formatted_len = locals.shared("formatted_len");
        let carry = world.closure("plugins.platforms.telegram.telegram_chunking:split_raw_carrying_emphasis.<locals>.carry", &[], split_raw_carrying_emphasis_carry, vec![Param { name: "chunks", kind: "", default: None }], &[("content", &content)]);
        let worst_formatted = world.closure("plugins.platforms.telegram.telegram_chunking:split_raw_carrying_emphasis.<locals>.worst_formatted", &[], split_raw_carrying_emphasis_worst_formatted, vec![Param { name: "chunks", kind: "", default: None }], &[("formatted_len", &formatted_len), ("len_fn", &len_fn), ("max_length", &max_length)]);
        let mut raw = world
            .call(
                &truncate,
                "__call__",
                Args::new([content.get(), max_length.get()]).with("len_fn", len_fn.get()),
            )
            .await?;
        let mut carried = world
            .call(&carry, "__call__", Args::new([raw.clone()]))
            .await?;
        let mut budget = if !equal(world, &carried, &raw).await? {
            op(
                world,
                Op::Sub,
                &max_length.get(),
                &world
                    .look_up("plugins.platforms.telegram.telegram_chunking:ENTITY_CARRY_RESERVE")
                    .await?,
            )
            .await?
        } else {
            max_length.get()
        };
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(16)])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            if !equal(world, &budget, &max_length.get()).await? {
                raw = world
                    .call(
                        &truncate,
                        "__call__",
                        Args::new([content.get(), budget.clone()]).with("len_fn", len_fn.get()),
                    )
                    .await?;
                carried = world
                    .call(&carry, "__call__", Args::new([raw.clone()]))
                    .await?;
            }
            let formatted = world
                .call(&worst_formatted, "__call__", Args::new([carried.clone()]))
                .await?;
            if ordered(
                world,
                &formatted,
                &max_length.get(),
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                break;
            }
            budget = call(world, "builtins:max", Args::new([Val::Int(1), call(world, "builtins:min", Args::new([op(world, Op::Sub, &budget, &Val::Int(1)).await?, op(world, Op::Floor, &op(world, Op::Mul, &budget, &op(world, Op::Sub, &max_length.get(), &world.look_up("plugins.platforms.telegram.telegram_chunking:ENTITY_CARRY_RESERVE").await?).await?).await?, &formatted).await?])).await?])).await?;
        }
        Ok(Val::tuple([raw.clone(), carried.clone()]))
    })
}

/// `plugins.platforms.telegram.telegram_chunking:split_raw_carrying_emphasis.<locals>.carry`
fn split_raw_carrying_emphasis_carry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chunks = locals.take("chunks");
        let content = locals.shared("content");
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([chunks.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(chunks.clone());
        }
        let pieces = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &chunks).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let chunk = thing_3;
                all_1.push(
                    world
                        .call(
                            &world
                                .look_up(
                                    "plugins.platforms.telegram.telegram_chunking:_INDICATOR_RE",
                                )
                                .await?,
                            "sub",
                            Args::new([text(""), chunk.clone()]),
                        )
                        .await?,
                );
            }
            all_1
        });
        let plan = Shared::of(
            call(
                world,
                "plugins.platforms.telegram.telegram_chunking:_raw_carry_plan",
                Args::new([
                    pieces.clone(),
                    call(
                        world,
                        "plugins.platforms.telegram.telegram_chunking:_cut_whitespace",
                        Args::new([content.get(), pieces.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?,
        );
        call(world, "plugins.platforms.telegram.telegram_chunking:_carry", Args::new([chunks.clone(), world.closure("plugins.platforms.telegram.telegram_chunking:split_raw_carrying_emphasis.<locals>.carry.<locals>.<lambda>", &[], split_raw_carrying_emphasis_carry_lambda, vec![Param { name: "index", kind: "", default: None }, Param { name: "_body", kind: "", default: None }], &[("plan", &plan)]), text(" (%s/%s)")]).with("raw", Val::Bool(true))).await
    })
}

/// `plugins.platforms.telegram.telegram_chunking:split_raw_carrying_emphasis.<locals>.carry.<locals>.<lambda>`
fn split_raw_carrying_emphasis_carry_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let index = locals.take("index");
        let plan = locals.shared("plan");
        Ok(item(world, &plan.get(), &index).await?)
    })
}

/// `plugins.platforms.telegram.telegram_chunking:split_raw_carrying_emphasis.<locals>.worst_formatted`
fn split_raw_carrying_emphasis_worst_formatted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chunks = locals.take("chunks");
        let formatted_len = locals.shared("formatted_len");
        let len_fn = locals.shared("len_fn");
        let max_length = locals.shared("max_length");
        if formatted_len.get().is_none() {
            return Ok(Val::Int(0));
        }
        call(world, "builtins:max", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &chunks).await?;
while let Some(thing_3) = each_2.next(world).await? {
let c = thing_3;
if !(ordered(world, &op(world, Op::Add, &world.call(&len_fn.get(), "__call__", Args::new([c.clone()])).await?, &call(world, "builtins:len", Args::new([world.call(&world.look_up("plugins.platforms.telegram.telegram_chunking:_MDV2_SPECIAL_RE").await?, "findall", Args::new([c.clone()])).await?])).await?).await?, &max_length.get(), std::cmp::Ordering::is_gt).await?) { continue; }
all_1.push(world.call(&formatted_len.get(), "__call__", Args::new([c.clone()])).await?);
}
all_1 })]).with("default", Val::Int(0))).await
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_chunking:split_raw_carrying_emphasis",
    split_raw_carrying_emphasis
)];
