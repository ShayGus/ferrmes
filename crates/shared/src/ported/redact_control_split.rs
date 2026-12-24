//! `agent.redact_control_split` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.redact_control_split:mask_prefix_matches`
fn mask_prefix_matches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let mask_fn = locals.take("mask_fn");
        let sub_re = locals.take("sub_re");
        let skip = locals.take("skip");
        let [part_1, part_2] = unpack(world, &Val::tuple([list(vec![]), Val::Int(0)])).await?;
        let mut out = part_1;
        let mut pos = part_2;
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "agent.redact_control_split:_union",
                Args::new([list({
                    let mut all_8 = Vec::new();
                    let mut each_9 = Each::of(
                        world,
                        &call(
                            world,
                            "agent.redact_control_split:_iter_with_swallowed",
                            Args::new([sub_re.clone(), text_.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let m = thing_10;
                        if !(!(world
                            .is_true(
                                &world
                                    .call(&skip, "__call__", Args::new([m.clone()]))
                                    .await?,
                            )
                            .await?))
                        {
                            continue;
                        }
                        all_8.push(Val::tuple([
                            world.call(&m, "start", Args::new([Val::Int(1)])).await?,
                            world.call(&m, "end", Args::new([Val::Int(1)])).await?,
                            Val::Bool(true),
                        ]));
                    }
                    all_8
                })]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6, part_7] = unpack(world, &thing_4).await?;
            let start = part_5;
            let end = part_6;
            let _unused = part_7;
            out = change(
                world,
                Op::Add,
                &out,
                &list(vec![
                    item(
                        world,
                        &text_,
                        &slice(world, pos.clone(), start.clone(), Val::None).await?,
                    )
                    .await?,
                    world
                        .call(
                            &mask_fn,
                            "__call__",
                            Args::new([item(
                                world,
                                &text_,
                                &slice(world, start.clone(), end.clone(), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?,
                ]),
            )
            .await?;
            pos = end.clone();
        }
        world
            .call(
                &out,
                "append",
                Args::new([item(
                    world,
                    &text_,
                    &slice(world, pos.clone(), Val::None, Val::None).await?,
                )
                .await?]),
            )
            .await?;
        world
            .call(&text(""), "join", Args::new([out.clone()]))
            .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "agent.redact_control_split:mask_prefix_matches",
    mask_prefix_matches
)];
