//! `persistence.sqlite.admin._schema_history` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.admin._schema_history:_apply`
fn apply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let columns = locals.take("columns");
        let edits = locals.take("edits");
        let mut each_1 = Each::of(world, &edits).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let edit = thing_2;
            if equal(world, &item(world, &edit, &Val::Int(0)).await?, &text("-")).await? {
                world
                    .call(
                        &columns,
                        "remove",
                        Args::new([item(world, &edit, &Val::Int(1)).await?]),
                    )
                    .await?;
                continue;
            }
            let [part_3, part_4, part_5] = unpack(world, &edit).await?;
            let _unused = part_3;
            let column = part_4;
            let after = part_5;
            world
                .call(
                    &columns,
                    "insert",
                    Args::new([
                        if after.is_none() {
                            Val::Int(0)
                        } else {
                            op(
                                world,
                                Op::Add,
                                &world
                                    .call(&columns, "index", Args::new([after.clone()]))
                                    .await?,
                                &Val::Int(1),
                            )
                            .await?
                        },
                        column.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._schema_history:declared_snapshots`
fn declared_snapshots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let table = locals.take("table");
        let history = item(
            world,
            &world
                .look_up("persistence.sqlite.admin._schema_history:SCHEMA_HISTORY")
                .await?,
            &table,
        )
        .await?;
        let columns = call(
            world,
            "builtins:list",
            Args::new([world.get(&history, "base").await?]),
        )
        .await?;
        let snapshots = list(vec![
            call(world, "builtins:tuple", Args::new([columns.clone()])).await?,
        ]);
        let mut each_1 = Each::of(world, &world.get(&history, "events").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let _label = part_3;
            let edits = part_4;
            call(
                world,
                "persistence.sqlite.admin._schema_history:_apply",
                Args::new([columns.clone(), edits.clone()]),
            )
            .await?;
            world
                .call(
                    &snapshots,
                    "append",
                    Args::new([call(world, "builtins:tuple", Args::new([columns.clone()])).await?]),
                )
                .await?;
        }
        Ok(snapshots.clone())
    })
}

/// `persistence.sqlite.admin._schema_history:current_declared_columns`
fn current_declared_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let table = locals.take("table");
        item(
            world,
            &call(
                world,
                "persistence.sqlite.admin._schema_history:declared_snapshots",
                Args::new([table.clone()]),
            )
            .await?,
            &Val::Int(-1),
        )
        .await
    })
}

/// `persistence.sqlite.admin._schema_history:reachable_physical_layouts`
fn reachable_physical_layouts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let table = locals.take("table");
        let accept = locals.take("accept");
        let snapshots = call(
            world,
            "persistence.sqlite.admin._schema_history:declared_snapshots",
            Args::new([table.clone()]),
        )
        .await?;
        let seen = NewDict::default().done();
        let mut frontier = list(vec![]);
        let mut index = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([snapshots.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            index = part_3;
            let snapshot = part_4;
            if contains(world, &seen, &snapshot).await? {
                continue;
            }
            if !accept.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(
                                &accept,
                                "__call__",
                                Args::new([snapshot.clone(), Val::Int(0)]),
                            )
                            .await?,
                    )
                    .await?)
            {
                continue;
            }
            put_item(world, &seen, &snapshot, index.clone()).await?;
            world
                .call(
                    &frontier,
                    "append",
                    Args::new([Val::tuple([snapshot.clone(), index.clone()])]),
                )
                .await?;
            locals.give(snapshot.clone()).await?;
        }
        let mut layout = Val::None;
        let mut have = Val::None;
        let mut later = Val::None;
        let mut added = Val::None;
        let mut candidate = Val::None;
        while world.is_true(&frontier).await? {
            let next_frontier = list(vec![]);
            let mut each_5 = Each::of(world, &frontier).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                layout = part_7;
                index = part_8;
                have = call(world, "builtins:set", Args::new([layout.clone()])).await?;
                let mut each_9 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:range",
                        Args::new([
                            op(world, Op::Add, &index, &Val::Int(1)).await?,
                            call(world, "builtins:len", Args::new([snapshots.clone()])).await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    later = thing_10;
                    added = call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_11 = Vec::new();
                            let mut each_12 =
                                Each::of(world, &item(world, &snapshots, &later).await?).await?;
                            while let Some(thing_13) = each_12.next(world).await? {
                                let c = thing_13;
                                if !(!contains(world, &have, &c).await?) {
                                    continue;
                                }
                                all_11.push(c.clone());
                            }
                            all_11
                        })]),
                    )
                    .await?;
                    if !world.is_true(&added).await? {
                        continue;
                    }
                    candidate = op(world, Op::Add, &layout, &added).await?;
                    if (contains(world, &seen, &candidate).await?)
                        && (ordered(
                            world,
                            &item(world, &seen, &candidate).await?,
                            &later,
                            std::cmp::Ordering::is_le,
                        )
                        .await?)
                    {
                        continue;
                    }
                    if !accept.is_none()
                        && !(world
                            .is_true(
                                &world
                                    .call(
                                        &accept,
                                        "__call__",
                                        Args::new([
                                            candidate.clone(),
                                            call(
                                                world,
                                                "builtins:len",
                                                Args::new([layout.clone()]),
                                            )
                                            .await?,
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    put_item(world, &seen, &candidate, later.clone()).await?;
                    world
                        .call(
                            &next_frontier,
                            "append",
                            Args::new([Val::tuple([candidate.clone(), later.clone()])]),
                        )
                        .await?;
                    locals.give(candidate.clone()).await?;
                }
            }
            frontier = next_frontier.clone();
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite.admin._schema_history:_apply", apply),
    code!(
        "persistence.sqlite.admin._schema_history:declared_snapshots",
        declared_snapshots
    ),
    code!(
        "persistence.sqlite.admin._schema_history:current_declared_columns",
        current_declared_columns
    ),
    code!(
        "persistence.sqlite.admin._schema_history:reachable_physical_layouts",
        reachable_physical_layouts
    ),
];
