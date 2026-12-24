//! `persistence.sqlite.gateway._hosted_rooms_common` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway._hosted_rooms_common:fenced_update`
fn fenced_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sql = locals.take("sql");
        let params = locals.take("params");
        let error = locals.take("error");
        if !equal(
            world,
            &world
                .get(
                    &world
                        .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                        .await?,
                    "rowcount",
                )
                .await?,
            &Val::Int(1),
        )
        .await?
        {
            return Err(raised(world, &error).await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_common:table_exists`
fn table_exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT 1 FROM sqlite_master WHERE type='table' AND name=?"),
                            Val::tuple([table.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(Val::Bool(!row.is_none()))
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_common:table_columns`
fn table_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("PRAGMA table_info(");
                                shown_4 += &shown(world, &table, ' ', "").await?;
                                shown_4.push_str(")");
                                Val::from(shown_4)
                            }]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(item(world, &row, &Val::Int(1)).await?);
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_common:_epoch`
fn epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.take("epoch");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("SELECT epoch FROM runtime_epoch WHERE singleton=1")]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if (!is_same(
            &call(world, "builtins:type", Args::new([epoch.clone()])).await?,
            &world.name("builtins:int")?,
        )) || row.is_none()
            || (!equal(world, &item(world, &row, &Val::Int(0)).await?, &epoch).await?)
        {
            return Err(raised(world, &call(world, "persistence.sqlite.gateway._hosted_rooms_common:FenceStale", Args::new([world.get(&world.look_up("persistence.sqlite.gateway._hosted_rooms_common:StaleFenceKind").await?, "STALE_EPOCH").await?, text("runtime_epoch"), text("singleton")])).await?).await);
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway._hosted_rooms_common:fenced_update",
        fenced_update
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_common:table_exists",
        table_exists
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_common:table_columns",
        table_columns
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_common:_epoch",
        epoch
    ),
];
