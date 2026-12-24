//! `persistence.sqlite.housekeeping._retirement` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.housekeeping._retirement:prune_retired_tombstones`
fn prune_retired_tombstones(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let older_than = locals.take("older_than");
        let prefixes = Val::tuple([
            world
                .look_up("persistence.sqlite.housekeeping._retirement:ADMISSION_PREFIX")
                .await?,
            world
                .look_up("persistence.sqlite.housekeeping._retirement:WORKER_PREFIX")
                .await?,
        ]);
        let now = call(world, "time:time", Args::default()).await?;
        let mut prefix = Val::None;
        let mut each_1 = Each::of(world, &prefixes).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            prefix = thing_2;
            world.call(&conn, "execute", Args::new([text("UPDATE state_meta SET value=json_set(value, '$.retired_at', ?) WHERE key GLOB ? AND json_valid(value) AND json_extract(value, '$.retired_at') IS NULL"), Val::tuple([now.clone(), op(world, Op::Add, &prefix, &text("*")).await?])])).await?;
        }
        let cutoff = op(world, Op::Sub, &now, &older_than).await?;
        let mut each_3 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("SELECT key,value FROM state_meta WHERE key GLOB ? AND ");
shown_7 += &shown(world, &world.look_up("persistence.sqlite.housekeeping._retirement:_EXPIRED").await?, ' ', "").await?;
Val::from(shown_7) }, Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.housekeeping._retirement:ADMISSION_PREFIX").await?, &text("*")).await?, cutoff.clone()])])).await?, "fetchall", Args::default()).await?).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let key = part_5;
            let raw = part_6;
            let row = call(world, "json:loads", Args::new([raw.clone()])).await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM state_meta WHERE key IN (?,?,?)"),
                        Val::tuple([
                            key.clone(),
                            op(
                                world,
                                Op::Add,
                                &world
                                    .look_up(
                                        "persistence.sqlite.housekeeping._retirement:RESULT_PREFIX",
                                    )
                                    .await?,
                                &item(world, &row, &text("admission_id")).await?,
                            )
                            .await?,
                            call(
                                world,
                                "persistence.sqlite.housekeeping._retirement:identity_key",
                                Args::new([
                                    item(world, &row, &text("principal_id")).await?,
                                    item(world, &row, &text("target_session_id")).await?,
                                    item(world, &row, &text("request_id")).await?,
                                ]),
                            )
                            .await?,
                        ]),
                    ]),
                )
                .await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    {
                        let mut shown_8 = String::new();
                        shown_8.push_str("DELETE FROM state_meta WHERE key GLOB ? AND ");
                        shown_8 += &shown(
                            world,
                            &world
                                .look_up("persistence.sqlite.housekeeping._retirement:_EXPIRED")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_8)
                    },
                    Val::tuple([
                        op(
                            world,
                            Op::Add,
                            &world
                                .look_up(
                                    "persistence.sqlite.housekeeping._retirement:WORKER_PREFIX",
                                )
                                .await?,
                            &text("*"),
                        )
                        .await?,
                        cutoff.clone(),
                    ]),
                ]),
            )
            .await?;
        let mut each_9 = Each::of(
            world,
            &Val::tuple([
                world
                    .look_up("persistence.sqlite.housekeeping._retirement:RETIRED_PREFIX")
                    .await?,
                world
                    .look_up("persistence.sqlite.housekeeping._retirement:ROUTE_FENCE_PREFIX")
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            prefix = thing_10;
            call(
                world,
                "persistence.sqlite.housekeeping._retirement:_reclaim_expired",
                Args::new([conn.clone(), prefix.clone(), cutoff.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "persistence.sqlite.housekeeping._retirement:prune_retired_tombstones",
    prune_retired_tombstones
)];
