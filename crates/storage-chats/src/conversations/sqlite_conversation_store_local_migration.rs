//! `persistence.sqlite.conversation._store.local_migration` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.local_migration:legacy_lineage_root`
fn legacy_lineage_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let receipt = locals.take("receipt");
        let root = world
            .call(
                &receipt,
                "get",
                Args::new([
                    text("legacy_session_id"),
                    item(world, &receipt, &text("session_id")).await?,
                ]),
            )
            .await?;
        if contains(world, &receipt, &text("legacy_session_id")).await? {
            if !equal(
                world,
                &root,
                &item(world, &receipt, &text("session_id")).await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.local_migration:AuthorityRefusal",
                        Args::new([text("storage_unavailable")]),
                    )
                    .await?,
                )
                .await);
            }
            let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT value FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.local_migration:LEGACY_PREFIX").await?, &root).await?])])).await?, "fetchone", Args::default()).await?;
            let expected = {
                let new_1 = NewDict::default();
                let mut each_2 = Each::of(
                    world,
                    &Val::tuple([
                        text("session_id"),
                        text("profile_id"),
                        text("principal_id"),
                        text("legacy_session_id"),
                    ]),
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let k = thing_3;
                    new_1.put(k.clone(), item(world, &receipt, &k).await?);
                }
                new_1.done()
            };
            if row.is_none()
                || (!equal(
                    world,
                    &call(
                        world,
                        "json:loads",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                    &expected,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.local_migration:AuthorityRefusal",
                        Args::new([text("storage_unavailable")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(root.clone())
    })
}

pub(super) static NAMES: Names = &[code!(
    "persistence.sqlite.conversation._store.local_migration:legacy_lineage_root",
    legacy_lineage_root
)];
