//! `approval.threat_patterns` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `approval.threat_patterns:mask_negated_forget`
fn mask_negated_forget(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        world
            .call(
                &world
                    .look_up("approval.threat_patterns:_NEGATED_FORGET")
                    .await?,
                "sub",
                Args::new([
                    world.closure(
                        "approval.threat_patterns:mask_negated_forget.<locals>.<lambda>",
                        &[],
                        mask_negated_forget_lambda,
                        vec![Param {
                            name: "m",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                    text_.clone(),
                ]),
            )
            .await
    })
}

/// `approval.threat_patterns:mask_negated_forget.<locals>.<lambda>`
fn mask_negated_forget_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok(op(
            world,
            Op::Add,
            &item(world, &m, &Val::Int(1)).await?,
            &op(world, Op::Mul, &text(" "), &Val::Int(6)).await?,
        )
        .await?)
    })
}

/// `approval.threat_patterns:_compile`
fn compile(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let compiled = {
            let new_1 = NewDict::default();
            new_1.put(text("all"), list(vec![]));
            new_1.put(text("context"), list(vec![]));
            new_1.put(text("strict"), list(vec![]));
            new_1.done()
        };
        let mut width = Val::None;
        let mut s = Val::None;
        let mut each_2 = Each::of(
            world,
            &world.look_up("approval.threat_patterns:_PATTERNS").await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
            let pattern = part_4;
            let pid = part_5;
            let scope = part_6;
            if !contains(
                world,
                &world
                    .look_up("approval.threat_patterns:_SCOPE_SETS")
                    .await?,
                &scope,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("threat_patterns: unknown scope ");
                            shown_7 += &shown(world, &scope, 'r', "").await?;
                            shown_7.push_str(" for pattern ");
                            shown_7 += &shown(world, &pid, 'r', "").await?;
                            Val::from(shown_7)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if ordered(
                world,
                &{
                    width = item(
                        world,
                        &world
                            .call(
                                &call(world, "re._parser:parse", Args::new([pattern.clone()]))
                                    .await?,
                                "getwidth",
                                Args::default(),
                            )
                            .await?,
                        &Val::Int(1),
                    )
                    .await?;
                    width.clone()
                },
                &world
                    .look_up("approval.threat_patterns:_CHUNK_OVERLAP")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_8 = String::new();
                            shown_8.push_str("threat_patterns: pattern ");
                            shown_8 += &shown(world, &pid, 'r', "").await?;
                            shown_8.push_str(" can match ");
                            shown_8 += &shown(world, &width, ' ', "").await?;
                            shown_8.push_str(" chars, wider than the ");
                            shown_8 += &shown(
                                world,
                                &world
                                    .look_up("approval.threat_patterns:_CHUNK_OVERLAP")
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_8.push_str("-char chunk overlap");
                            Val::from(shown_8)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let mut each_9 = Each::of(
                world,
                &item(
                    world,
                    &world
                        .look_up("approval.threat_patterns:_SCOPE_SETS")
                        .await?,
                    &scope,
                )
                .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                s = thing_10;
                world
                    .call(
                        &item(world, &compiled, &s).await?,
                        "append",
                        Args::new([Val::tuple([
                            call(
                                world,
                                "re:compile",
                                Args::new([pattern.clone(), world.look_up("re:IGNORECASE").await?]),
                            )
                            .await?,
                            pid.clone(),
                        ])]),
                    )
                    .await?;
            }
        }
        Ok(compiled.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "approval.threat_patterns:mask_negated_forget",
        mask_negated_forget
    ),
    code!(
        "approval.threat_patterns:mask_negated_forget.<locals>.<lambda>",
        mask_negated_forget_lambda
    ),
    code!("approval.threat_patterns:_compile", compile),
];
