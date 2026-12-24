//! `agent.markdown_tables` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.markdown_tables:_disp_width`
fn disp_width(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        call(
            world,
            "builtins:max",
            Args::new([
                call(
                    world,
                    "agent.markdown_tables:wcswidth",
                    Args::new([s.clone()]),
                )
                .await?,
                Val::Int(0),
            ]),
        )
        .await
    })
}

/// `agent.markdown_tables:_fills_cell`
fn fills_cell(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let start = locals.take("start");
        let end = locals.take("end");
        let mut left = start.clone();
        while (ordered(world, &left, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            && world
                .is_true(
                    &world
                        .call(
                            &item(world, &row, &op(world, Op::Sub, &left, &Val::Int(1)).await?)
                                .await?,
                            "isspace",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            left = change(world, Op::Sub, &left, &Val::Int(1)).await?;
        }
        let mut right = end.clone();
        while (ordered(
            world,
            &right,
            &call(world, "builtins:len", Args::new([row.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &item(world, &row, &right).await?,
                            "isspace",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            right = change(world, Op::Add, &right, &Val::Int(1)).await?;
        }
        Ok({
            let first_2 = {
                let first_3 = Val::Bool(equal(world, &left, &Val::Int(0)).await?);
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    Val::Bool(
                        (equal(
                            world,
                            &item(world, &row, &op(world, Op::Sub, &left, &Val::Int(1)).await?)
                                .await?,
                            &text("|"),
                        )
                        .await?)
                            && (ordered(world, &left, &start, std::cmp::Ordering::is_lt).await?),
                    )
                }
            };
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(
                        equal(
                            world,
                            &right,
                            &call(world, "builtins:len", Args::new([row.clone()])).await?,
                        )
                        .await?,
                    );
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::Bool(
                            (equal(world, &item(world, &row, &right).await?, &text("|")).await?)
                                && (ordered(world, &right, &end, std::cmp::Ordering::is_gt)
                                    .await?),
                        )
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `agent.markdown_tables:_is_apostrophe`
fn is_apostrophe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let start = locals.take("start");
        let end = locals.take("end");
        Ok({
            let first_4 = Val::Bool(
                equal(
                    world,
                    &op(world, Op::Sub, &end, &start).await?,
                    &Val::Int(1),
                )
                .await?,
            );
            if world.is_true(&first_4).await? {
                {
                    let first_3 = Val::Bool(
                        ordered(world, &start, &Val::Int(0), std::cmp::Ordering::is_gt).await?,
                    );
                    if world.is_true(&first_3).await? {
                        {
                            let first_2 = world
                                .call(
                                    &item(
                                        world,
                                        &row,
                                        &op(world, Op::Sub, &start, &Val::Int(1)).await?,
                                    )
                                    .await?,
                                    "isascii",
                                    Args::default(),
                                )
                                .await?;
                            if world.is_true(&first_2).await? {
                                {
                                    let first_1 = world
                                        .call(
                                            &item(
                                                world,
                                                &row,
                                                &op(world, Op::Sub, &start, &Val::Int(1)).await?,
                                            )
                                            .await?,
                                            "isalpha",
                                            Args::default(),
                                        )
                                        .await?;
                                    if world.is_true(&first_1).await? {
                                        Val::Bool(!world.call(&world.look_up("agent.markdown_tables:_CONTRACTION_TAIL_RE").await?, "match", Args::new([row.clone(), end.clone()])).await?.is_none())
                                    } else {
                                        first_1
                                    }
                                }
                            } else {
                                first_2
                            }
                        }
                    } else {
                        first_3
                    }
                }
            } else {
                first_4
            }
        })
    })
}

/// `agent.markdown_tables:_is_space`
fn is_space(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let pos = locals.take("pos");
        Ok({
            let first_2 =
                Val::Bool(ordered(world, &pos, &Val::Int(0), std::cmp::Ordering::is_lt).await?);
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = Val::Bool(
                        ordered(
                            world,
                            &pos,
                            &call(world, "builtins:len", Args::new([row.clone()])).await?,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?,
                    );
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(&item(world, &row, &pos).await?, "isspace", Args::default())
                            .await?
                    }
                }
            }
        })
    })
}

/// `agent.markdown_tables:_crossing_span`
fn crossing_span(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let opener = locals.take("opener");
        let opener_end = locals.take("opener_end");
        let closing_end = locals.take("closing_end");
        let closer = op(
            world,
            Op::Sub,
            &closing_end,
            &op(world, Op::Sub, &opener_end, &opener).await?,
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "agent.markdown_tables:_fills_cell",
                    Args::new([row.clone(), opener.clone(), opener_end.clone()]),
                )
                .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "agent.markdown_tables:_fills_cell",
                        Args::new([row.clone(), closer.clone(), closing_end.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                opener_end.clone(),
                op(world, Op::Sub, &closer, &Val::Int(1)).await?,
            ]),
        )
        .await?;
        let mut left = part_1;
        let mut right = part_2;
        while (ordered(world, &left, &closer, std::cmp::Ordering::is_lt).await?)
            && world
                .is_true(
                    &world
                        .call(&item(world, &row, &left).await?, "isspace", Args::default())
                        .await?,
                )
                .await?
        {
            left = change(world, Op::Add, &left, &Val::Int(1)).await?;
        }
        while (ordered(world, &right, &opener_end, std::cmp::Ordering::is_ge).await?)
            && world
                .is_true(
                    &world
                        .call(
                            &item(world, &row, &right).await?,
                            "isspace",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            right = change(world, Op::Sub, &right, &Val::Int(1)).await?;
        }
        if (ordered(world, &left, &opener_end, std::cmp::Ordering::is_gt).await?)
            && (ordered(
                world,
                &right,
                &op(world, Op::Sub, &closer, &Val::Int(1)).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
            && (ordered(world, &left, &right, std::cmp::Ordering::is_lt).await?)
            && (!equal(world, &item(world, &row, &left).await?, &text("|")).await?)
            && (!equal(world, &item(world, &row, &right).await?, &text("|")).await?)
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            !((world
                .is_true(
                    &call(
                        world,
                        "agent.markdown_tables:_is_space",
                        Args::new([row.clone(), opener_end.clone()]),
                    )
                    .await?,
                )
                .await?
                && !(world
                    .is_true(
                        &call(
                            world,
                            "agent.markdown_tables:_is_space",
                            Args::new([
                                row.clone(),
                                op(world, Op::Sub, &opener, &Val::Int(1)).await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?)
                && (!equal(
                    world,
                    &item(
                        world,
                        &row,
                        &op(world, Op::Sub, &opener, &Val::Int(1)).await?,
                    )
                    .await?,
                    &text("|"),
                )
                .await?))
                || (world
                    .is_true(
                        &call(
                            world,
                            "agent.markdown_tables:_is_space",
                            Args::new([
                                row.clone(),
                                op(world, Op::Sub, &closer, &Val::Int(1)).await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "agent.markdown_tables:_is_space",
                                Args::new([row.clone(), closing_end.clone()]),
                            )
                            .await?,
                        )
                        .await?))),
        ))
    })
}

/// `agent.markdown_tables:_split_plain_row`
fn split_plain_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let cells = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world.call(&row, "split", Args::new([text("|")])).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let cell = thing_3;
                all_1.push(world.call(&cell, "strip", Args::default()).await?);
            }
            all_1
        });
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([cells.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && !(world
                .is_true(&item(world, &cells, &Val::Int(-1)).await?)
                .await?)
        {
            world.call(&cells, "pop", Args::default()).await?;
        }
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([cells.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && !(world
                .is_true(&item(world, &cells, &Val::Int(0)).await?)
                .await?)
        {
            remove_item(world, &cells, &Val::Int(0)).await?;
        }
        Ok(cells.clone())
    })
}

/// `agent.markdown_tables:split_table_row`
fn split_table_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.shared("row");
        if (!contains(world, &row.get(), &text("`")).await?)
            && (!contains(world, &row.get(), &text("\\")).await?)
        {
            return call(
                world,
                "agent.markdown_tables:_split_plain_row",
                Args::new([row.get()]),
            )
            .await;
        }
        let next_run = NewDict::default().done();
        let matching_ends = Shared::of(NewDict::default().done());
        let mut scan = op(
            world,
            Op::Sub,
            &call(world, "builtins:len", Args::new([row.get()])).await?,
            &Val::Int(1),
        )
        .await?;
        let mut end = Val::None;
        let mut start = Val::None;
        while ordered(world, &scan, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
            if !equal(world, &item(world, &row.get(), &scan).await?, &text("`")).await? {
                scan = change(world, Op::Sub, &scan, &Val::Int(1)).await?;
                continue;
            }
            end = op(world, Op::Add, &scan, &Val::Int(1)).await?;
            while (ordered(world, &scan, &Val::Int(0), std::cmp::Ordering::is_ge).await?)
                && (equal(world, &item(world, &row.get(), &scan).await?, &text("`")).await?)
            {
                scan = change(world, Op::Sub, &scan, &Val::Int(1)).await?;
            }
            start = op(world, Op::Add, &scan, &Val::Int(1)).await?;
            let width = op(world, Op::Sub, &end, &start).await?;
            if (ordered(world, &width, &Val::Int(1), std::cmp::Ordering::is_gt).await?)
                && (contains(
                    world,
                    &next_run,
                    &op(world, Op::Sub, &width, &Val::Int(1)).await?,
                )
                .await?)
            {
                let new_1 = item(
                    world,
                    &next_run,
                    &op(world, Op::Sub, &width, &Val::Int(1)).await?,
                )
                .await?;
                put_item(
                    world,
                    &matching_ends.get(),
                    &op(world, Op::Add, &start, &Val::Int(1)).await?,
                    new_1,
                )
                .await?;
            }
            if contains(world, &next_run, &width).await? {
                let new_2 = item(world, &next_run, &width).await?;
                put_item(world, &matching_ends.get(), &start, new_2).await?;
            }
            put_item(world, &next_run, &width, end.clone()).await?;
        }
        let cell_edges = Shared::of(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("agent.markdown_tables:_SPACED_PIPE_RE")
                            .await?,
                        "finditer",
                        Args::new([row.get()]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let m = thing_5;
                all_3.push(world.call(&m, "start", Args::default()).await?);
            }
            all_3
        }));
        let pairs_as_code = Shared::of(Val::None);
        pairs_as_code.set(world.closure(
            "agent.markdown_tables:split_table_row.<locals>.pairs_as_code",
            &[],
            split_table_row_pairs_as_code,
            vec![
                Param {
                    name: "opener",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "opener_end",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "closing_end",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("cell_edges", &cell_edges),
                ("matching_ends", &matching_ends),
                ("pairs_as_code", &pairs_as_code),
                ("row", &row),
            ],
        ));
        let separators = list(vec![]);
        let mut i = Val::Int(0);
        let mut slash_start = Val::None;
        let mut closing_end = Val::None;
        while ordered(
            world,
            &i,
            &call(world, "builtins:len", Args::new([row.get()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if equal(world, &item(world, &row.get(), &i).await?, &text("\\")).await? {
                slash_start = i.clone();
                while (ordered(
                    world,
                    &i,
                    &call(world, "builtins:len", Args::new([row.get()])).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                    && (equal(world, &item(world, &row.get(), &i).await?, &text("\\")).await?)
                {
                    i = change(world, Op::Add, &i, &Val::Int(1)).await?;
                }
                if world
                    .is_true(
                        &op(
                            world,
                            Op::Mod,
                            &op(world, Op::Sub, &i, &slash_start).await?,
                            &Val::Int(2),
                        )
                        .await?,
                    )
                    .await?
                    && (ordered(
                        world,
                        &i,
                        &call(world, "builtins:len", Args::new([row.get()])).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                {
                    i = change(world, Op::Add, &i, &Val::Int(1)).await?;
                }
                continue;
            }
            if equal(world, &item(world, &row.get(), &i).await?, &text("`")).await? {
                end = op(world, Op::Add, &i, &Val::Int(1)).await?;
                while (ordered(
                    world,
                    &end,
                    &call(world, "builtins:len", Args::new([row.get()])).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                    && (equal(world, &item(world, &row.get(), &end).await?, &text("`")).await?)
                {
                    end = change(world, Op::Add, &end, &Val::Int(1)).await?;
                }
                closing_end = world
                    .call(&matching_ends.get(), "get", Args::new([i.clone()]))
                    .await?;
                if !closing_end.is_none()
                    && world
                        .is_true(
                            &world
                                .call(
                                    &pairs_as_code.get(),
                                    "__call__",
                                    Args::new([i.clone(), end.clone(), closing_end.clone()]),
                                )
                                .await?,
                        )
                        .await?
                {
                    i = closing_end.clone();
                    continue;
                }
                i = end.clone();
                continue;
            }
            if equal(world, &item(world, &row.get(), &i).await?, &text("|")).await? {
                world
                    .call(&separators, "append", Args::new([i.clone()]))
                    .await?;
            }
            i = change(world, Op::Add, &i, &Val::Int(1)).await?;
        }
        let [part_6, part_7] = unpack(
            world,
            &Val::tuple([
                Val::Int(0),
                call(world, "builtins:len", Args::new([row.get()])).await?,
            ]),
        )
        .await?;
        start = part_6;
        end = part_7;
        if world.is_true(&separators).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &item(
                                world,
                                &row.get(),
                                &slice(
                                    world,
                                    Val::None,
                                    item(world, &separators, &Val::Int(0)).await?,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            start = op(
                world,
                Op::Add,
                &item(world, &separators, &Val::Int(0)).await?,
                &Val::Int(1),
            )
            .await?;
        }
        if world.is_true(&separators).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &item(
                                world,
                                &row.get(),
                                &slice(
                                    world,
                                    op(
                                        world,
                                        Op::Add,
                                        &item(world, &separators, &Val::Int(-1)).await?,
                                        &Val::Int(1),
                                    )
                                    .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            end = item(world, &separators, &Val::Int(-1)).await?;
        }
        if ordered(world, &start, &end, std::cmp::Ordering::is_gt).await? {
            return Ok(list(vec![text("")]));
        }
        let cells = list(vec![]);
        let mut cell_start = start.clone();
        let mut each_8 = Each::of(world, &separators).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let separator = thing_9;
            if 'compare: {
                let side_12 = start.clone();
                let side_10 = separator.clone();
                if !(ordered(world, &side_12, &side_10, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_11 = end.clone();
                if !(ordered(world, &side_10, &side_11, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                true
            } {
                world
                    .call(
                        &cells,
                        "append",
                        Args::new([world
                            .call(
                                &item(
                                    world,
                                    &row.get(),
                                    &slice(world, cell_start.clone(), separator.clone(), Val::None)
                                        .await?,
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?;
                cell_start = op(world, Op::Add, &separator, &Val::Int(1)).await?;
            }
        }
        world
            .call(
                &cells,
                "append",
                Args::new([world
                    .call(
                        &item(
                            world,
                            &row.get(),
                            &slice(world, cell_start.clone(), end.clone(), Val::None).await?,
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
        Ok(cells.clone())
    })
}

/// `agent.markdown_tables:split_table_row.<locals>.pairs_as_code`
fn split_table_row_pairs_as_code(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let opener = locals.take("opener");
        let opener_end = locals.take("opener_end");
        let closing_end = locals.take("closing_end");
        let cell_edges = locals.shared("cell_edges");
        let matching_ends = locals.shared("matching_ends");
        let pairs_as_code = locals.shared("pairs_as_code");
        let row = locals.shared("row");
        let closer = op(
            world,
            Op::Sub,
            &closing_end,
            &op(world, Op::Sub, &opener_end, &opener).await?,
        )
        .await?;
        let edge = call(
            world,
            "agent.markdown_tables:bisect_left",
            Args::new([cell_edges.get(), opener_end.clone()]),
        )
        .await?;
        if (equal(
            world,
            &edge,
            &call(world, "builtins:len", Args::new([cell_edges.get()])).await?,
        )
        .await?)
            || (ordered(
                world,
                &item(world, &cell_edges.get(), &edge).await?,
                &closer,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &call(
                    world,
                    "agent.markdown_tables:_is_apostrophe",
                    Args::new([row.get(), closer.clone(), closing_end.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok({
                let first_1 = Val::Bool(
                    !(world
                        .is_true(
                            &call(
                                world,
                                "agent.markdown_tables:_is_apostrophe",
                                Args::new([row.get(), opener.clone(), opener_end.clone()]),
                            )
                            .await?,
                        )
                        .await?),
                );
                if world.is_true(&first_1).await? {
                    call(
                        world,
                        "agent.markdown_tables:_crossing_span",
                        Args::new([
                            row.get(),
                            opener.clone(),
                            opener_end.clone(),
                            closing_end.clone(),
                        ]),
                    )
                    .await?
                } else {
                    first_1
                }
            });
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.markdown_tables:_is_apostrophe",
                    Args::new([row.get(), opener.clone(), opener_end.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return call(
                world,
                "agent.markdown_tables:_crossing_span",
                Args::new([
                    row.get(),
                    opener.clone(),
                    opener_end.clone(),
                    closing_end.clone(),
                ]),
            )
            .await;
        }
        if world
            .is_true(
                &call(
                    world,
                    "agent.markdown_tables:_is_space",
                    Args::new([row.get(), op(world, Op::Sub, &closer, &Val::Int(1)).await?]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let following = world
            .call(&matching_ends.get(), "get", Args::new([closer.clone()]))
            .await?;
        Ok({
            let first_3 = Val::Bool(following.is_none());
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_2 = call(
                        world,
                        "agent.markdown_tables:_is_apostrophe",
                        Args::new([
                            row.get(),
                            op(
                                world,
                                Op::Sub,
                                &following,
                                &op(world, Op::Sub, &opener_end, &opener).await?,
                            )
                            .await?,
                            following.clone(),
                        ]),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::Bool(
                            !(world
                                .is_true(
                                    &world
                                        .call(
                                            &pairs_as_code.get(),
                                            "__call__",
                                            Args::new([
                                                closer.clone(),
                                                closing_end.clone(),
                                                following.clone(),
                                            ]),
                                        )
                                        .await?,
                                )
                                .await?),
                        )
                    }
                }
            }
        })
    })
}

/// `agent.markdown_tables:is_table_divider`
fn is_table_divider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let cells = call(
            world,
            "agent.markdown_tables:split_table_row",
            Args::new([row.clone()]),
        )
        .await?;
        Ok({
            let first_5 = Val::Bool(
                ordered(
                    world,
                    &call(world, "builtins:len", Args::new([cells.clone()])).await?,
                    &Val::Int(1),
                    std::cmp::Ordering::is_gt,
                )
                .await?,
            );
            if world.is_true(&first_5).await? {
                Val::Bool({
                    let mut found_1 = true;
                    let mut each_3 = Each::of(world, &cells).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let c = thing_4;
                        if !(world
                            .is_true(
                                &world
                                    .call(
                                        &world
                                            .look_up("agent.markdown_tables:_DIVIDER_CELL_RE")
                                            .await?,
                                        "match",
                                        Args::new([c.clone()]),
                                    )
                                    .await?,
                            )
                            .await?)
                        {
                            found_1 = false;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            } else {
                first_5
            }
        })
    })
}

/// `agent.markdown_tables:looks_like_table_row`
fn looks_like_table_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let stripped = world.call(&row, "strip", Args::default()).await?;
        Ok({
            let first_2 = call(world, "builtins:bool", Args::new([stripped.clone()])).await?;
            if world.is_true(&first_2).await? {
                {
                    let first_1 = world
                        .call(&stripped, "startswith", Args::new([text("|")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::Bool(
                            ordered(
                                world,
                                &world
                                    .call(&stripped, "count", Args::new([text("|")]))
                                    .await?,
                                &Val::Int(2),
                                std::cmp::Ordering::is_ge,
                            )
                            .await?,
                        )
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `agent.markdown_tables:_render_block`
fn render_block(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut rows = locals.take("rows");
        let available_width = locals.take("available_width");
        let ncols = call(
            world,
            "builtins:max",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &rows).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let r = thing_3;
                    all_1.push(call(world, "builtins:len", Args::new([r.clone()])).await?);
                }
                all_1
            })]),
        )
        .await?;
        rows = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &rows).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let r = thing_6;
                all_4.push(
                    op(
                        world,
                        Op::Add,
                        &r,
                        &op(
                            world,
                            Op::Mul,
                            &list(vec![text("")]),
                            &op(
                                world,
                                Op::Sub,
                                &ncols,
                                &call(world, "builtins:len", Args::new([r.clone()])).await?,
                            )
                            .await?,
                        )
                        .await?,
                    )
                    .await?,
                );
            }
            all_4
        });
        let widths = Shared::of(list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(
                world,
                &call(world, "builtins:range", Args::new([ncols.clone()])).await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let c = thing_9;
                all_7.push(
                    call(
                        world,
                        "builtins:max",
                        Args::new([world
                            .look_up("agent.markdown_tables:_MIN_COL_WIDTH")
                            .await?])
                        .all(
                            &world
                                .iterator(&list({
                                    let mut all_10 = Vec::new();
                                    let mut each_11 = Each::of(world, &rows).await?;
                                    while let Some(thing_12) = each_11.next(world).await? {
                                        let r = thing_12;
                                        all_10.push(
                                            call(
                                                world,
                                                "agent.markdown_tables:_disp_width",
                                                Args::new([item(world, &r, &c).await?]),
                                            )
                                            .await?,
                                        );
                                    }
                                    all_10
                                }))
                                .await?,
                            world,
                        )
                        .await?,
                    )
                    .await?,
                );
            }
            all_7
        }));
        if !available_width.is_none()
            && (ordered(
                world,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &call(world, "builtins:sum", Args::new([widths.get()])).await?,
                        &op(world, Op::Mul, &Val::Int(3), &ncols).await?,
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?,
                &call(
                    world,
                    "builtins:max",
                    Args::new([available_width.clone(), Val::Int(20)]),
                )
                .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return call(
                world,
                "agent.markdown_tables:_render_vertical",
                Args::new([rows.clone(), ncols.clone(), available_width.clone()]),
            )
            .await;
        }
        let row = world.closure(
            "agent.markdown_tables:_render_block.<locals>._row",
            &[],
            render_block_row,
            vec![Param {
                name: "cells",
                kind: "",
                default: None,
            }],
            &[("widths", &widths)],
        );
        let out = list(vec![
            world
                .call(
                    &row,
                    "__call__",
                    Args::new([item(world, &rows, &Val::Int(0)).await?]),
                )
                .await?,
            op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &text("|"),
                    &world
                        .call(
                            &text("|"),
                            "join",
                            Args::new([list({
                                let mut all_13 = Vec::new();
                                let mut each_14 = Each::of(world, &widths.get()).await?;
                                while let Some(thing_15) = each_14.next(world).await? {
                                    let w = thing_15;
                                    all_13.push(
                                        op(
                                            world,
                                            Op::Mul,
                                            &text("-"),
                                            &op(world, Op::Add, &w, &Val::Int(2)).await?,
                                        )
                                        .await?,
                                    );
                                }
                                all_13
                            })]),
                        )
                        .await?,
                )
                .await?,
                &text("|"),
            )
            .await?,
        ]);
        world
            .call(
                &out,
                "extend",
                Args::new([list({
                    let mut all_16 = Vec::new();
                    let mut each_17 = Each::of(
                        world,
                        &item(
                            world,
                            &rows,
                            &slice(world, Val::Int(1), Val::None, Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_18) = each_17.next(world).await? {
                        let r = thing_18;
                        all_16.push(world.call(&row, "__call__", Args::new([r.clone()])).await?);
                    }
                    all_16
                })]),
            )
            .await?;
        Ok(out.clone())
    })
}

/// `agent.markdown_tables:_render_block.<locals>._row`
fn render_block_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cells = locals.take("cells");
        let widths = locals.shared("widths");
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &text("| "),
                &world
                    .call(
                        &text(" | "),
                        "join",
                        Args::new([list({
                            let mut all_1 = Vec::new();
                            let mut each_2 = Each::of(
                                world,
                                &call(world, "builtins:enumerate", Args::new([cells.clone()]))
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let [part_4, part_5] = unpack(world, &thing_3).await?;
                                let k = part_4;
                                let c = part_5;
                                all_1.push(
                                    op(
                                        world,
                                        Op::Add,
                                        &c,
                                        &op(
                                            world,
                                            Op::Mul,
                                            &text(" "),
                                            &call(
                                                world,
                                                "builtins:max",
                                                Args::new([
                                                    Val::Int(0),
                                                    op(
                                                        world,
                                                        Op::Sub,
                                                        &item(world, &widths.get(), &k).await?,
                                                        &call(
                                                            world,
                                                            "agent.markdown_tables:_disp_width",
                                                            Args::new([c.clone()]),
                                                        )
                                                        .await?,
                                                    )
                                                    .await?,
                                                ]),
                                            )
                                            .await?,
                                        )
                                        .await?,
                                    )
                                    .await?,
                                );
                            }
                            all_1
                        })]),
                    )
                    .await?,
            )
            .await?,
            &text(" |"),
        )
        .await
    })
}

/// `agent.markdown_tables:_hard_break`
fn hard_break(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let word = locals.take("word");
        let w = locals.take("w");
        let out = list(vec![]);
        let [part_1, part_2] = unpack(world, &Val::tuple([text(""), Val::Int(0)])).await?;
        let mut buf = part_1;
        let mut bw = part_2;
        let mut each_3 = Each::of(world, &word).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let ch = thing_4;
            let cw = {
                let first_5 = call(
                    world,
                    "agent.markdown_tables:_disp_width",
                    Args::new([ch.clone()]),
                )
                .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    Val::Int(1)
                }
            };
            if (ordered(
                world,
                &op(world, Op::Add, &bw, &cw).await?,
                &w,
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && world.is_true(&buf).await?
            {
                world.call(&out, "append", Args::new([buf.clone()])).await?;
                let [part_6, part_7] = unpack(world, &Val::tuple([ch.clone(), cw.clone()])).await?;
                buf = part_6;
                bw = part_7;
            } else {
                let [part_8, part_9] = unpack(
                    world,
                    &Val::tuple([
                        op(world, Op::Add, &buf, &ch).await?,
                        op(world, Op::Add, &bw, &cw).await?,
                    ]),
                )
                .await?;
                buf = part_8;
                bw = part_9;
            }
        }
        Ok(if world.is_true(&buf).await? {
            op(world, Op::Add, &out, &list(vec![buf.clone()])).await?
        } else {
            out.clone()
        })
    })
}

/// `agent.markdown_tables:_wrap_to_width`
fn wrap_to_width(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let width = locals.shared("width");
        if (ordered(world, &width.get(), &Val::Int(0), std::cmp::Ordering::is_le).await?)
            || !world.is_true(&text_).await?
        {
            return Ok(list(vec![text_.clone()]));
        }
        let words = world.call(&text_, "split", Args::default()).await?;
        if !world.is_true(&words).await? {
            return Ok(list(vec![text("")]));
        }
        let lines = Shared::of(list(vec![]));
        let [part_1, part_2] = unpack(world, &Val::tuple([text(""), Val::Int(0)])).await?;
        let current = Shared::of(part_1);
        let current_w = Shared::of(part_2);
        let start = world.closure(
            "agent.markdown_tables:_wrap_to_width.<locals>._start",
            &[],
            wrap_to_width_start,
            vec![
                Param {
                    name: "word",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "ww",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("current", &current),
                ("current_w", &current_w),
                ("lines", &lines),
                ("width", &width),
            ],
        );
        let mut each_3 = Each::of(world, &words).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let word = thing_4;
            let ww = call(
                world,
                "agent.markdown_tables:_disp_width",
                Args::new([word.clone()]),
            )
            .await?;
            if !world.is_true(&current.get()).await? {
                world
                    .call(&start, "__call__", Args::new([word.clone(), ww.clone()]))
                    .await?;
            } else if ordered(
                world,
                &op(
                    world,
                    Op::Add,
                    &op(world, Op::Add, &current_w.get(), &Val::Int(1)).await?,
                    &ww,
                )
                .await?,
                &width.get(),
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                current.set(
                    change(
                        world,
                        Op::Add,
                        &current.get(),
                        &op(world, Op::Add, &text(" "), &word).await?,
                    )
                    .await?,
                );
                current_w.set(
                    change(
                        world,
                        Op::Add,
                        &current_w.get(),
                        &op(world, Op::Add, &Val::Int(1), &ww).await?,
                    )
                    .await?,
                );
            } else {
                world
                    .call(&lines.get(), "append", Args::new([current.get()]))
                    .await?;
                world
                    .call(&start, "__call__", Args::new([word.clone(), ww.clone()]))
                    .await?;
            }
        }
        if world.is_true(&current.get()).await? {
            world
                .call(&lines.get(), "append", Args::new([current.get()]))
                .await?;
        }
        Ok({
            let first_5 = lines.get();
            if world.is_true(&first_5).await? {
                first_5
            } else {
                list(vec![text("")])
            }
        })
    })
}

/// `agent.markdown_tables:_wrap_to_width.<locals>._start`
fn wrap_to_width_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let word = locals.take("word");
        let ww = locals.take("ww");
        let current = locals.shared("current");
        let _current_w = locals.shared("current_w");
        let lines = locals.shared("lines");
        let width = locals.shared("width");
        if ordered(world, &ww, &width.get(), std::cmp::Ordering::is_le).await? {
            let [part_1, part_2] = unpack(world, &Val::tuple([word.clone(), ww.clone()])).await?;
            current.set(part_1);
            _current_w.set(part_2);
        } else {
            let pieces = call(
                world,
                "agent.markdown_tables:_hard_break",
                Args::new([word.clone(), width.get()]),
            )
            .await?;
            world
                .call(
                    &lines.get(),
                    "extend",
                    Args::new([item(
                        world,
                        &pieces,
                        &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
            current.set(if world.is_true(&pieces).await? {
                item(world, &pieces, &Val::Int(-1)).await?
            } else {
                text("")
            });
            _current_w.set(
                call(
                    world,
                    "agent.markdown_tables:_disp_width",
                    Args::new([current.get()]),
                )
                .await?,
            );
        }
        Ok(Val::None)
    })
}

/// `agent.markdown_tables:_render_vertical`
fn render_vertical(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let ncols = locals.take("ncols");
        let available_width = locals.take("available_width");
        if !world.is_true(&rows).await? {
            return Ok(list(vec![]));
        }
        let labels = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([op(
                        world,
                        Op::Add,
                        &item(world, &rows, &Val::Int(0)).await?,
                        &op(
                            world,
                            Op::Mul,
                            &list(vec![text("")]),
                            &op(
                                world,
                                Op::Sub,
                                &ncols,
                                &call(
                                    world,
                                    "builtins:len",
                                    Args::new([item(world, &rows, &Val::Int(0)).await?]),
                                )
                                .await?,
                            )
                            .await?,
                        )
                        .await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let i = part_4;
                let h = part_5;
                all_1.push({
                    let first_7 = h.clone();
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        {
                            let mut shown_6 = String::new();
                            shown_6.push_str("Column ");
                            shown_6 += &shown(
                                world,
                                &op(world, Op::Add, &i, &Val::Int(1)).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_6)
                        }
                    }
                });
            }
            all_1
        });
        let separator = op(
            world,
            Op::Mul,
            &text("─"),
            &if world.is_true(&available_width).await? {
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(20),
                        call(
                            world,
                            "builtins:min",
                            Args::new([
                                Val::Int(40),
                                op(world, Op::Sub, &available_width, &Val::Int(2)).await?,
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?
            } else {
                Val::Int(30)
            },
        )
        .await?;
        let cont_budget = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(10),
                op(world, Op::Sub, &available_width, &Val::Int(2)).await?,
            ]),
        )
        .await?;
        let out = list(vec![]);
        let mut ci = Val::None;
        let mut label = Val::None;
        let mut value = Val::None;
        let mut wrapped = Val::None;
        let mut cl = Val::None;
        let mut each_8 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([item(
                    world,
                    &rows,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let [part_10, part_11] = unpack(world, &thing_9).await?;
            let ri = part_10;
            let row = part_11;
            if ordered(world, &ri, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                world
                    .call(&out, "append", Args::new([separator.clone()]))
                    .await?;
            }
            let mut each_12 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([labels.clone()])).await?,
            )
            .await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let [part_14, part_15] = unpack(world, &thing_13).await?;
                ci = part_14;
                label = part_15;
                value = if ordered(
                    world,
                    &ci,
                    &call(world, "builtins:len", Args::new([row.clone()])).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?
                {
                    item(world, &row, &ci).await?
                } else {
                    text("")
                };
                if !world.is_true(&value).await? {
                    world
                        .call(
                            &out,
                            "append",
                            Args::new([{
                                let mut shown_16 = String::new();
                                shown_16 += &shown(world, &label, ' ', "").await?;
                                shown_16.push_str(":");
                                Val::from(shown_16)
                            }]),
                        )
                        .await?;
                    continue;
                }
                wrapped = call(
                    world,
                    "agent.markdown_tables:_wrap_to_width",
                    Args::new([
                        value.clone(),
                        call(
                            world,
                            "builtins:max",
                            Args::new([
                                Val::Int(10),
                                op(
                                    world,
                                    Op::Sub,
                                    &op(
                                        world,
                                        Op::Sub,
                                        &available_width,
                                        &call(
                                            world,
                                            "agent.markdown_tables:_disp_width",
                                            Args::new([label.clone()]),
                                        )
                                        .await?,
                                    )
                                    .await?,
                                    &Val::Int(2),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                world
                    .call(
                        &out,
                        "append",
                        Args::new([{
                            let mut shown_17 = String::new();
                            shown_17 += &shown(world, &label, ' ', "").await?;
                            shown_17.push_str(": ");
                            shown_17 +=
                                &shown(world, &item(world, &wrapped, &Val::Int(0)).await?, ' ', "")
                                    .await?;
                            Val::from(shown_17)
                        }]),
                    )
                    .await?;
                let mut each_18 = Each::of(
                    world,
                    &if ordered(
                        world,
                        &call(world, "builtins:len", Args::new([wrapped.clone()])).await?,
                        &Val::Int(1),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?
                    {
                        call(
                            world,
                            "agent.markdown_tables:_wrap_to_width",
                            Args::new([
                                world
                                    .call(
                                        &text(" "),
                                        "join",
                                        Args::new([item(
                                            world,
                                            &wrapped,
                                            &slice(world, Val::Int(1), Val::None, Val::None)
                                                .await?,
                                        )
                                        .await?]),
                                    )
                                    .await?,
                                cont_budget.clone(),
                            ]),
                        )
                        .await?
                    } else {
                        Val::tuple([])
                    },
                )
                .await?;
                while let Some(thing_19) = each_18.next(world).await? {
                    cl = thing_19;
                    if world
                        .is_true(&world.call(&cl, "strip", Args::default()).await?)
                        .await?
                    {
                        world
                            .call(
                                &out,
                                "append",
                                Args::new([{
                                    let mut shown_20 = String::new();
                                    shown_20.push_str("  ");
                                    shown_20 += &shown(world, &cl, ' ', "").await?;
                                    Val::from(shown_20)
                                }]),
                            )
                            .await?;
                    }
                }
            }
        }
        Ok(out.clone())
    })
}

/// `agent.markdown_tables:realign_markdown_tables`
fn realign_markdown_tables(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let available_width = locals.take("available_width");
        if !contains(world, &text_, &text("|")).await? {
            return Ok(text_.clone());
        }
        let lines = world.call(&text_, "split", Args::new([text("\n")])).await?;
        let out = list(vec![]);
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                Val::Int(0),
                call(world, "builtins:len", Args::new([lines.clone()])).await?,
            ]),
        )
        .await?;
        let mut i = part_1;
        let n = part_2;
        let mut header = Val::None;
        let mut body = Val::None;
        let mut j = Val::None;
        while ordered(world, &i, &n, std::cmp::Ordering::is_lt).await? {
            let line = item(world, &lines, &i).await?;
            if (contains(world, &line, &text("|")).await?)
                && (ordered(
                    world,
                    &op(world, Op::Add, &i, &Val::Int(1)).await?,
                    &n,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "agent.markdown_tables:is_table_divider",
                            Args::new([item(
                                world,
                                &lines,
                                &op(world, Op::Add, &i, &Val::Int(1)).await?,
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?
            {
                header = call(
                    world,
                    "agent.markdown_tables:split_table_row",
                    Args::new([line.clone()]),
                )
                .await?;
                body = list(vec![]);
                j = op(world, Op::Add, &i, &Val::Int(2)).await?;
                while (ordered(world, &j, &n, std::cmp::Ordering::is_lt).await?)
                    && (contains(world, &item(world, &lines, &j).await?, &text("|")).await?)
                    && world
                        .is_true(
                            &world
                                .call(&item(world, &lines, &j).await?, "strip", Args::default())
                                .await?,
                        )
                        .await?
                {
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "agent.markdown_tables:is_table_divider",
                                Args::new([item(world, &lines, &j).await?]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        world
                            .call(
                                &body,
                                "append",
                                Args::new([call(
                                    world,
                                    "agent.markdown_tables:split_table_row",
                                    Args::new([item(world, &lines, &j).await?]),
                                )
                                .await?]),
                            )
                            .await?;
                    }
                    j = change(world, Op::Add, &j, &Val::Int(1)).await?;
                }
                if world
                    .is_true(&call(world, "builtins:any", Args::new([header.clone()])).await?)
                    .await?
                    || world.is_true(&body).await?
                {
                    world
                        .call(
                            &out,
                            "extend",
                            Args::new([call(
                                world,
                                "agent.markdown_tables:_render_block",
                                Args::new([
                                    op(world, Op::Add, &list(vec![header.clone()]), &body).await?,
                                    available_width.clone(),
                                ]),
                            )
                            .await?]),
                        )
                        .await?;
                    i = j.clone();
                    continue;
                }
            }
            world
                .call(&out, "append", Args::new([line.clone()]))
                .await?;
            i = change(world, Op::Add, &i, &Val::Int(1)).await?;
        }
        world
            .call(&text("\n"), "join", Args::new([out.clone()]))
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.markdown_tables:_disp_width", disp_width),
    code!("agent.markdown_tables:_fills_cell", fills_cell),
    code!("agent.markdown_tables:_is_apostrophe", is_apostrophe),
    code!("agent.markdown_tables:_is_space", is_space),
    code!("agent.markdown_tables:_crossing_span", crossing_span),
    code!("agent.markdown_tables:_split_plain_row", split_plain_row),
    code!("agent.markdown_tables:split_table_row", split_table_row),
    code!(
        "agent.markdown_tables:split_table_row.<locals>.pairs_as_code",
        split_table_row_pairs_as_code
    ),
    code!("agent.markdown_tables:is_table_divider", is_table_divider),
    code!(
        "agent.markdown_tables:looks_like_table_row",
        looks_like_table_row
    ),
    code!("agent.markdown_tables:_render_block", render_block),
    code!(
        "agent.markdown_tables:_render_block.<locals>._row",
        render_block_row
    ),
    code!("agent.markdown_tables:_hard_break", hard_break),
    code!("agent.markdown_tables:_wrap_to_width", wrap_to_width),
    code!(
        "agent.markdown_tables:_wrap_to_width.<locals>._start",
        wrap_to_width_start
    ),
    code!("agent.markdown_tables:_render_vertical", render_vertical),
    code!(
        "agent.markdown_tables:realign_markdown_tables",
        realign_markdown_tables
    ),
];
